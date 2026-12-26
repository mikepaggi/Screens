//! `screens init`: the starter project, or with `--from` the guided setup the
//! Mac app and the MCP server share. It never asks: what isn't given as an
//! option is suggested.

use crate::print_json;
use anyhow::{Context, Result};
use clap::Args;
use screens_core::setup::{
    self, Answers, Content, Created, SetupError, Suggestion, TokenSource, in_the_way, starter,
};
use screens_render::SkiaRasterRenderer;
use serde::de::DeserializeOwned;
use serde_json::{Value as Json, json};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

#[derive(Args)]
pub struct Init {
    /// The new project's folder, such as `app.screens`. With `--from`, it can be
    /// left out: the top of the app's git repository is suggested.
    #[arg(required_unless_present = "from")]
    dir: Option<PathBuf>,
    #[arg(long)]
    name: Option<String>,
    /// Look for an app and its design tokens in this folder, and suggest a project
    /// for it.
    #[arg(long, value_name = "FOLDER")]
    from: Option<PathBuf>,
    /// Only show what was found and what would be created.
    #[arg(long, requires = "from")]
    suggest: bool,
    /// An app the project is for, by the file it was found in. Repeat for several.
    /// Default: all of them.
    #[arg(long = "app", value_name = "FILE", requires = "from")]
    apps: Vec<String>,
    /// Platforms to design for, the one to design first in front.
    #[arg(long = "platform", value_delimiter = ',', requires = "from",
          value_parser = ["ios", "ipados", "android", "macos", "web"])]
    platforms: Vec<String>,
    /// Import the app's tokens, use the starter tokens, or start without any.
    #[arg(long, requires = "from", value_parser = ["import", "starter", "none"])]
    tokens: Option<String>,
    /// A token file to import, as `--suggest` names it, or another JSON or CSS file
    /// in the folder, by its path from there. Repeat for several.
    #[arg(long = "token-file", value_name = "FILE", requires = "from")]
    token_files: Vec<String>,
    /// What to start with. All but `blank` need the starter tokens.
    #[arg(long, requires = "from", value_parser = ["starter", "form", "list", "blank"])]
    start: Option<String>,
    /// Don't link the project to the app's code (`codeRoot`).
    #[arg(long, requires = "from")]
    no_code_link: bool,
}

pub fn run(options: &Init, json: bool) -> Result<ExitCode> {
    match &options.from {
        Some(from) => guided(options, from, json),
        None => {
            let dir = options.dir.as_deref().expect("required without --from");
            let name = options.name.clone().unwrap_or_else(|| name_of(dir));
            write_starter(dir, &name)?;
            finish(dir, json!({ "created": dir }), json);
            Ok(ExitCode::SUCCESS)
        }
    }
}

fn name_of(dir: &Path) -> String {
    dir.file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Untitled")
        .trim_end_matches(".screens")
        .to_owned()
}

/// Writes nothing if `dir` already has any part of a project: files in it would
/// be replaced, or become part of the new one.
pub fn write_starter(dir: &Path, name: &str) -> Result<()> {
    let names = in_the_way(dir);
    if names == ["."] {
        return Err(SetupError::NotAFolder(dir.to_owned()).into());
    }
    if !names.is_empty() {
        let folder = dir.to_owned();
        return Err(SetupError::InTheWay { folder, names }.into());
    }
    for (rel, contents) in starter::files(name) {
        let path = dir.join(rel);
        std::fs::create_dir_all(path.parent().unwrap())?;
        std::fs::write(&path, contents)?;
    }
    Ok(())
}

fn guided(options: &Init, from: &Path, json: bool) -> Result<ExitCode> {
    let found = setup::scan(from).map_err(explain)?;
    let answers = Answers {
        // A folder given by name also names the project, as without `--from`.
        name: options
            .name
            .clone()
            .or_else(|| options.dir.as_deref().map(name_of)),
        // Relative to where the command runs, not to the app.
        folder: options
            .dir
            .as_ref()
            .map(std::path::absolute)
            .transpose()
            .context("the project's folder")?,
        apps: options.apps.clone(),
        platforms: options
            .platforms
            .iter()
            .map(|p| named(p))
            .collect::<Result<_>>()?,
        tokens: options.tokens.as_deref().map(named).transpose()?,
        token_files: options.token_files.clone(),
        start: options.start.as_deref().map(named).transpose()?,
        link_code: options.no_code_link.then_some(false),
    };
    let suggestion = setup::plan(&found, &answers).map_err(explain)?;
    if options.suggest {
        if json {
            print_json(&json!({ "found": found, "suggestion": suggestion }));
        } else {
            show(&suggestion);
            for app in &found.apps {
                let library = if app.library { ", a library" } else { "" };
                println!("Found app: {} ({}{library})", app.file, app.made_with);
            }
            for t in &found.tokens {
                let theme = match &t.dark_for {
                    Some(light) => format!(", the dark theme of {light}"),
                    None => String::new(),
                };
                println!("Found tokens: {} ({}{theme})", t.file, t.count);
            }
            explain_tokens(&suggestion);
            for p in &found.projects {
                println!("Found a Screens project: {}", found.root.join(p).display());
            }
            for s in &found.skipped {
                println!("Not read: {} ({})", s.path, s.reason);
            }
            if found.truncated {
                println!("The folder is large, so not all of it was looked at.");
            }
            if !suggestion.in_the_way.is_empty() {
                println!(
                    "In the way: {}. Choose another folder or name.",
                    suggestion.in_the_way.join(", ")
                );
            }
            println!("Nothing was written. Run it again without --suggest to create it.");
        }
        return Ok(ExitCode::SUCCESS);
    }
    let Created {
        folder,
        screen,
        skipped,
        diagnostics,
    } = setup::create_with(&suggestion.setup, &SkiaRasterRenderer::new()).map_err(explain)?;
    if !json {
        show(&suggestion);
        // Someone who chose no tokens knows.
        if options.tokens.is_none() {
            explain_tokens(&suggestion);
        }
        for s in &skipped {
            println!("Not imported: {s}");
        }
    }
    let reply = json!({
        "created": folder,
        "screen": screen,
        "setup": suggestion.setup,
        "skipped": skipped,
        "diagnostics": diagnostics,
    });
    finish(&folder, reply, json);
    Ok(ExitCode::SUCCESS)
}

/// One of the values clap allows, as the core's own type.
fn named<T: DeserializeOwned>(value: &str) -> Result<T> {
    Ok(serde_json::from_value(value.into())?)
}

/// Names the option to change where the core names its own field.
fn explain(e: SetupError) -> anyhow::Error {
    let option = match &e {
        SetupError::Invalid { field, .. } => match *field {
            "apps" => "--app",
            "platforms" => "--platform",
            "tokenFiles" => "--token-file",
            "start" | "content" => "--start",
            "tokens" => "--tokens",
            "name" => "--name",
            _ => return e.into(),
        },
        _ => return e.into(),
    };
    match e {
        SetupError::Invalid { reason, .. } => anyhow::anyhow!("{option}: {reason}"),
        e => e.into(),
    }
}

/// Says what to do about files that look like tokens but can't be imported.
fn explain_tokens(s: &Suggestion) {
    if let Some(help) = &s.token_help {
        println!("{}\nSee {}", help.text, help.link);
    }
}

fn show(s: &Suggestion) {
    let setup = &s.setup;
    let because = |field: &str| {
        let reasons: Vec<String> = s
            .reasons
            .iter()
            .filter(|r| r.field == field)
            .map(|r| match r.files.is_empty() {
                true => r.message.clone(),
                false => format!("{} ({})", r.message, r.files.join(", ")),
            })
            .collect();
        match reasons.is_empty() {
            true => String::new(),
            false => format!("  # {}", reasons.join("; ")),
        }
    };
    let row = |label: &str, value: String, field: &str| {
        println!("{label:<14}{value}{}", because(field));
    };
    let platforms: Vec<&str> = setup.platforms.iter().map(|p| p.label()).collect();
    row("Name", setup.name.clone(), "name");
    row("Folder", setup.folder.display().to_string(), "folder");
    row(
        "Platforms",
        match platforms.is_empty() {
            true => "none".into(),
            false => platforms.join(", "),
        },
        "platforms",
    );
    row(
        "First screen",
        format!("{} x {}", setup.screen.width, setup.screen.height),
        "screen",
    );
    let breakpoints: Vec<String> = setup
        .breakpoints
        .iter()
        .map(|b| format!("{} from {}", b.name, b.min_width))
        .collect();
    row(
        "Breakpoints",
        match breakpoints.is_empty() {
            true => "defaults".into(),
            false => breakpoints.join(", "),
        },
        "breakpoints",
    );
    row(
        "Touch target",
        setup.min_touch_target.to_string(),
        "minTouchTarget",
    );
    let tokens = match &setup.tokens {
        TokenSource::Starter => "starter".to_owned(),
        TokenSource::None => "none".to_owned(),
        TokenSource::Import { files } => {
            let files: Vec<String> = files.iter().map(|f| f.display().to_string()).collect();
            format!("import {}", files.join(", "))
        }
    };
    row("Tokens", tokens, "tokens");
    let start = match &setup.content {
        Content::Starter => "starter",
        Content::Blank => "blank",
        Content::Template { id } => id,
    };
    row("Start with", start.to_owned(), "content");
    row(
        "Code",
        setup.code_root.clone().unwrap_or("not linked".into()),
        "codeRoot",
    );
}

/// Gives the new project a history if it needs one, and says what was made.
fn finish(dir: &Path, mut reply: Json, json: bool) {
    // The project is there and works without git.
    let history = match screens_core::git::local::prepare(dir) {
        Ok(created) => created,
        Err(e) => {
            eprintln!("No local history: {e}");
            false
        }
    };
    let synced = screens_core::git::local::history(dir, None)
        .ok()
        .and_then(|h| h.synced)
        .map(|s| s.service);
    if json {
        reply["localHistory"] = history.into();
        if let Some(s) = &synced {
            reply["synced"] = s.as_str().into();
        }
        print_json(&reply);
        return;
    }
    println!(
        "Created {} — try `screens -C {} render home`",
        dir.display(),
        dir.display()
    );
    if history {
        println!(
            "It is not in a git repository, so it has a local one of its own. Nothing is committed yet."
        );
    }
    if let Some(s) = &synced {
        println!(
            "Warning: {s} syncs this folder, which can damage git history. Move the project, or add a remote and push to it."
        );
    }
}
