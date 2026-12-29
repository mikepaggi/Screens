//! `screens capture`: pages of a running web app as screens.

use crate::{Cli, print_json};
use anyhow::{Context, Result, bail};
use clap::Subcommand;
use serde_json::{Value as Json, json};
use std::path::PathBuf;
use std::process::ExitCode;

#[derive(Subcommand)]
pub enum CaptureCommand {
    /// Print the script to run in the page: the body of an async JavaScript
    /// function that returns text, to save for `import`. The browser window
    /// should have the first size that is printed to stderr, and for a screen
    /// with breakpoints the others in turn.
    Script,
    /// Add what the script returned as a new screen, in the section "Imported".
    /// It never replaces a screen. Problems the app has, such as low contrast,
    /// are kept and listed. Files of one page become one screen: the narrowest is
    /// its base design, wider ones its breakpoints, and those in dark give tokens
    /// without a value in dark mode theirs.
    Import {
        /// A file for each page and size, or `-` for stdin
        #[arg(required = true)]
        files: Vec<PathBuf>,
    },
}

pub fn run(cli: &Cli, command: &CaptureCommand) -> Result<ExitCode> {
    let mut session = screens_ffi::Session::open(&cli.project).map_err(anyhow::Error::msg)?;
    let mut call = |request: Json| -> Result<Json> {
        let reply = session.handle(&request);
        match reply["ok"].as_bool() {
            Some(true) => Ok(reply),
            _ => bail!("{}", reply["error"].as_str().unwrap_or("failed")),
        }
    };
    match command {
        CaptureCommand::Script => {
            let reply = call(json!({ "cmd": "capture_script" }))?;
            if cli.json {
                print_json(
                    &json!({ "script": reply["script"], "size": reply["size"], "sizes": reply["sizes"] }),
                );
            } else {
                let size = &reply["size"];
                eprintln!(
                    "Show the page {} wide and {} high, and run this in it.",
                    size["width"], size["height"]
                );
                let sizes = reply["sizes"].as_array().cloned().unwrap_or_default();
                let wider: Vec<String> = sizes[1.min(sizes.len())..]
                    .iter()
                    .map(|s| format!("{} wide ({})", s["width"], text(&s["breakpoint"])))
                    .collect();
                if !wider.is_empty() {
                    eprintln!("For the breakpoints, do it again {}.", wider.join(", "));
                }
                eprintln!("For tokens' dark values, do it again in the page's dark appearance.");
                print!("{}", reply["script"].as_str().unwrap_or_default());
            }
        }
        CaptureCommand::Import { files } => {
            // Of one page together, by its address without what comes after `?`.
            let mut pages: Vec<(String, Vec<Json>)> = Vec::new();
            for file in files {
                let name = file.display();
                let text = if file.as_os_str() == "-" {
                    std::io::read_to_string(std::io::stdin())?
                } else {
                    std::fs::read_to_string(file).with_context(|| format!("reading {name}"))?
                };
                let mut read: Json =
                    serde_json::from_str(&text).with_context(|| format!("{name} isn't JSON"))?;
                // Browser tools often give the text a script returned as JSON again.
                if let Some(inner) = read.as_str() {
                    read = serde_json::from_str(inner)
                        .with_context(|| format!("{name} isn't JSON"))?;
                }
                let url = read["url"].as_str().unwrap_or_default();
                let url = url.split(['?', '#']).next().unwrap_or_default().to_owned();
                match pages.iter_mut().find(|(known, _)| *known == url) {
                    Some((_, all)) => all.push(read),
                    None => pages.push((url, vec![read])),
                }
            }
            let mut screens = Vec::new();
            for (url, all) in pages {
                let found = call(json!({ "cmd": "captured_page", "url": url }))?;
                let request =
                    json!({ "cmd": "import_capture", "captures": all, "page": found["page"] });
                let mut reply = call(request).with_context(|| format!("importing {url}"))?;
                reply.as_object_mut().map(|r| r.remove("ok"));
                if !cli.json {
                    print(&reply);
                    for apart in reply["apart"].as_array().into_iter().flatten() {
                        println!(
                            "Too different to be one screen with {}, so it has its own:",
                            text(&reply["screen"])
                        );
                        print(apart);
                    }
                    print_dark(&reply["dark"]);
                }
                screens.push(reply);
            }
            if cli.json {
                print_json(&json!({ "screens": screens }));
            }
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn text(v: &Json) -> String {
    v.as_str().unwrap_or_default().to_owned()
}

fn list(v: &Json) -> Vec<Json> {
    v.as_array().cloned().unwrap_or_default()
}

/// What the page's dark appearance changed in the tokens.
fn print_dark(dark: &Json) {
    let Some(set) = dark["set"].as_object() else {
        return;
    };
    if let Some(why) = dark["problem"].as_str() {
        println!("Dark values of {} tokens were left out: {why}", set.len());
    } else if set.is_empty() {
        println!("No token needed a value in dark mode");
    } else {
        let place = &dark["mode"];
        println!(
            "Added values in {} ({}) for {} tokens:",
            text(&place["mode"]),
            text(&place["collection"]),
            set.len()
        );
        for (token, value) in set {
            println!("  {token}: {}", text(value));
        }
    }
    for left in list(&dark["left"]) {
        println!("  left as it is: {}", text(&left["text"]));
    }
}

fn print(reply: &Json) {
    let report = &reply["report"];
    println!(
        "Added {} ({}): {} layers, {} of {} frames use auto layout, {} values use tokens",
        text(&reply["screen"]),
        text(&reply["name"]),
        report["layers"],
        report["autoLayout"],
        report["frames"],
        report["linked"],
    );
    let widths = list(&report["widths"]);
    if widths.len() > 1 {
        for width in &widths {
            println!(
                "  {} wide ({}): {} of {} frames use auto layout",
                width["width"],
                width["breakpoint"].as_str().unwrap_or("base"),
                width["autoLayout"],
                width["frames"],
            );
        }
    }
    if report["raw"] != 0 {
        println!(
            "  {} values are no token's, and stay as they are",
            report["raw"]
        );
    }
    if reply["inOtherModes"] != 0 {
        println!(
            "  {} problems in other modes, such as dark, where colors with no token stay the same",
            reply["inOtherModes"]
        );
    }
    if report["moved"] != 0 {
        println!("  {} layers are more than 2 points off", report["moved"]);
    }
    for lost in list(&report["lost"]) {
        println!("  lost: {} ({})", text(&lost["text"]), lost["count"]);
    }
    for value in list(&report["unclear"]) {
        let tokens = list(&value["tokens"]);
        let tokens: Vec<_> = tokens.iter().map(text).collect();
        println!(
            "  left as it is: {} {} could be {}",
            text(&value["field"]),
            text(&value["value"]),
            tokens.join(" or ")
        );
    }
    for problem in list(&reply["problems"]) {
        println!("  problem: {}", text(&problem["message"]));
    }
}
