//! Turns what a person decided into a setup to create. For front ends that get
//! the answers in one go, such as command-line flags or an agent's request.

use super::detect::read_tokens;
use super::scan::read_text;
use super::{
    BreakpointWidth, Choices, Content, Found, Limits, Platform, Reason, SetupError, Suggestion,
    TokenSource, code_root, default_parent, folder_in, in_the_way, suggest,
};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// What a person decided. Everything left out is suggested.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct Answers {
    pub name: Option<String>,
    /// The project folder itself. A relative one starts at the scanned folder.
    pub folder: Option<PathBuf>,
    /// See [`Choices`].
    pub apps: Vec<String>,
    /// See [`Choices`].
    pub platforms: Vec<Platform>,
    pub tokens: Option<TokenChoice>,
    /// The files to import, as the scan names them, or by their path from the
    /// scanned folder when it missed them. Implies `tokens: import`.
    pub token_files: Vec<String>,
    pub start: Option<Start>,
    /// Whether to link to the code with `codeRoot`. Left out, a project for an
    /// app that was found does.
    pub link_code: Option<bool>,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum TokenChoice {
    Import,
    Starter,
    None,
}

/// What the project has in it to begin with, as [`Content`] by one name.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Start {
    /// The starter screens.
    Starter,
    Form,
    List,
    Blank,
}

/// The suggestion for what was found, with the answers in it. Its setup is
/// ready for [`super::create`], unless something is `in_the_way`. Writes nothing.
pub fn plan(found: &Found, answers: &Answers) -> Result<Suggestion, SetupError> {
    let choices = Choices {
        apps: answers.apps.clone(),
        platforms: answers.platforms.clone(),
    };
    let parent = default_parent(&found.root);
    let mut s = suggest(found, &parent, &choices)?;
    let mut answered = Vec::new();
    if let Some(name) = &answers.name {
        s.setup.name = name.trim().to_owned();
        answered.push("name");
    }
    s.setup.folder = match &answers.folder {
        Some(folder) => crate::modes::tidy(&found.root.join(folder)),
        None => folder_in(&parent, &s.setup.name),
    };

    let chosen = match (answers.tokens, answers.token_files.is_empty()) {
        (Some(TokenChoice::Starter | TokenChoice::None), false) => {
            return Err(SetupError::invalid(
                "tokenFiles",
                "files are only for importing tokens",
            ));
        }
        (None, false) => Some(TokenChoice::Import),
        (tokens, _) => tokens,
    };
    if let Some(chosen) = chosen {
        s.setup.tokens = match chosen {
            TokenChoice::Starter => TokenSource::Starter,
            TokenChoice::None => TokenSource::None,
            TokenChoice::Import if answers.token_files.is_empty() => {
                suggested(found, &s.setup.tokens)?
            }
            TokenChoice::Import => {
                let (files, breakpoints) = named(found, &answers.token_files)?;
                if !breakpoints.is_empty() {
                    s.setup.breakpoints = breakpoints;
                    s.reasons.retain(|r| r.field != "breakpoints");
                    s.reasons.push(Reason {
                        field: "breakpoints",
                        message: "Already among the tokens".into(),
                        files: answers.token_files.clone(),
                    });
                }
                s.token_help = None;
                TokenSource::Import { files }
            }
        };
        answered.push("tokens");
    }
    // The starter screens and templates are drawn with the starter tokens.
    s.setup.content = match answers.start {
        Some(Start::Starter) => Content::Starter,
        Some(Start::Form) => Content::Template { id: "form".into() },
        Some(Start::List) => Content::Template { id: "list".into() },
        Some(Start::Blank) => Content::Blank,
        None if s.setup.tokens == TokenSource::Starter => Content::Starter,
        None => Content::Blank,
    };
    if s.setup.content != Content::Blank && s.setup.tokens != TokenSource::Starter {
        return Err(SetupError::invalid(
            "start",
            "starter screens and templates need the starter tokens; use `blank`, or the `starter` tokens",
        ));
    }
    if answers.start.is_some() || s.setup.tokens == TokenSource::Starter {
        answered.push("content");
    }

    s.in_the_way = in_the_way(&s.setup.folder);
    s.code_root = code_root(&found.root, &s.setup.folder);
    if answers.link_code == Some(true) && s.code_root.is_none() {
        return Err(SetupError::invalid(
            "linkCode",
            "the code can only be linked from another folder in the same repository",
        ));
    }
    if answers.link_code.unwrap_or(!found.apps.is_empty()) {
        s.setup.code_root = s.code_root.clone();
    }
    s.reasons.retain(|r| !answered.contains(&r.field));
    Ok(s)
}

fn suggested(found: &Found, suggested: &TokenSource) -> Result<TokenSource, SetupError> {
    match suggested {
        TokenSource::Import { .. } => Ok(suggested.clone()),
        _ if found.tokens.is_empty() => Err(SetupError::invalid(
            "tokens",
            "no tokens to import were found",
        )),
        _ => Err(SetupError::invalid(
            "tokens",
            "the tokens found are another app's; name the files to import",
        )),
    }
}

/// The files a person named, and the breakpoints in them. The scan goes by
/// names, so it can miss some: those are read here.
fn named(
    found: &Found,
    files: &[String],
) -> Result<(Vec<PathBuf>, Vec<BreakpointWidth>), SetupError> {
    let invalid = |reason: String| SetupError::invalid("tokenFiles", reason);
    let mut paths = Vec::new();
    let mut breakpoints: Vec<BreakpointWidth> = Vec::new();
    for file in files {
        let path = crate::modes::tidy(&found.root.join(file));
        let there = found.tokens.iter().find(|t| t.file == *file);
        let widths = match there {
            Some(tokens) => tokens.breakpoints.clone(),
            None => {
                if !file.ends_with(".json") && !file.ends_with(".css") {
                    let why = "only JSON and CSS files can be imported";
                    return Err(invalid(format!("`{file}`: {why}")));
                }
                // Links count as where they lead: nothing outside is ever read.
                let real = |path: &Path| path.canonicalize();
                let outside = match (real(&path), real(&found.root)) {
                    (Ok(path), Ok(root)) => !path.starts_with(root),
                    _ => !path.starts_with(&found.root),
                };
                if outside {
                    let why = "is not in the folder that was looked at";
                    return Err(invalid(format!("`{file}` {why}")));
                }
                let text = read_text(&path, Limits::default().file_bytes)
                    .map_err(|e| invalid(format!("`{file}`: {e}")))?;
                let tokens = read_tokens(file, &text).map_err(invalid)?;
                let none = || invalid(format!("no tokens were found in `{file}`"));
                tokens.ok_or_else(none)?.breakpoints
            }
        };
        for width in widths {
            if !breakpoints.iter().any(|b| b.name == width.name) {
                breakpoints.push(width);
            }
        }
        paths.push(path);
    }
    breakpoints.sort_by(|a, b| a.min_width.total_cmp(&b.min_width));
    Ok((paths, breakpoints))
}
