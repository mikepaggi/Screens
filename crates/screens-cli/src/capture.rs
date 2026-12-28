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
    /// should have the size that is printed to stderr.
    Script,
    /// Add what the script returned as a new screen, in the section "Imported".
    /// It never replaces a screen. Problems the app has, such as low contrast,
    /// are kept and listed.
    Import {
        /// A file for each page, or `-` for stdin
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
                print_json(&json!({ "script": reply["script"], "size": reply["size"] }));
            } else {
                let size = &reply["size"];
                eprintln!(
                    "Show the page {} wide and {} high, and run this in it.",
                    size["width"], size["height"]
                );
                print!("{}", reply["script"].as_str().unwrap_or_default());
            }
        }
        CaptureCommand::Import { files } => {
            let mut screens = Vec::new();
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
                let found = call(json!({ "cmd": "captured_page", "url": read["url"] }))?;
                let request =
                    json!({ "cmd": "import_capture", "capture": read, "page": found["page"] });
                let mut reply = call(request).with_context(|| format!("importing {name}"))?;
                if !cli.json {
                    print(&reply);
                }
                reply.as_object_mut().map(|r| r.remove("ok"));
                screens.push(reply);
            }
            if cli.json {
                print_json(&json!({ "screens": screens }));
            }
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn print(reply: &Json) {
    let text = |v: &Json| v.as_str().unwrap_or_default().to_owned();
    let list = |v: &Json| v.as_array().cloned().unwrap_or_default();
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
    if report["raw"] != 0 {
        println!(
            "  {} values are no token's, and stay as they are",
            report["raw"]
        );
    }
    if reply["inOtherModes"] != 0 {
        println!(
            "  {} problems in modes the page wasn't captured in, such as dark",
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
