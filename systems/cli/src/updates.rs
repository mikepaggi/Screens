//! Preview and apply component definitions and images from files.
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
};
use systems_core::components::{Edit, UpdatePlan};

#[derive(clap::Args)]
pub struct Args {
    /// Component definition files. Each one's id decides where it is saved.
    #[arg(value_name = "DEFINITION")]
    pub(super) definitions: Vec<PathBuf>,
    /// Save a local image in the library. Repeat for multiple images.
    #[arg(long = "image", value_name = "assets/NAME=SOURCE", value_parser = image)]
    pub(super) images: Vec<(String, PathBuf)>,
    /// Allow replacing existing definitions and images.
    #[arg(long)]
    pub(super) overwrite: bool,
    /// Only apply the change with this plan ID from a preview.
    #[arg(long, value_name = "ID")]
    pub(super) plan: Option<String>,
}

pub(super) fn image(arg: &str) -> Result<(String, PathBuf)> {
    let (file, source) = super::pair(arg).context("expected assets/NAME=SOURCE")?;
    Ok((file.into(), source.into()))
}

impl Args {
    pub fn run(&self, root: &Path, check: bool) -> Result<Value> {
        let read =
            |file: &Path| fs::read(file).with_context(|| format!("reading {}", file.display()));
        let mut sources = Vec::new();
        for file in &self.definitions {
            sources.push((file.display().to_string(), read(file)?));
        }
        let mut edits = Vec::new();
        for (source, bytes) in &sources {
            edits.push(Edit::Component {
                source,
                bytes: bytes.clone(),
            });
        }
        for (file, source) in &self.images {
            edits.push(Edit::Image {
                file,
                bytes: read(source)?,
            });
        }
        let plan = UpdatePlan::prepare(root, edits)?;
        if let Some(expected) = &self.plan {
            ensure!(
                *expected == plan.report().plan,
                "this is not the change that was previewed: the library or an input changed. Preview it again"
            );
        }
        if check {
            let mut report = plan.report().clone();
            for change in report.changes.iter().filter(|c| c.replaces) {
                if !self.overwrite {
                    report.warnings.push(format!(
                        "applying replaces {}. Use --overwrite to allow it",
                        change.file
                    ));
                }
            }
            return reply(&report, true);
        }
        reply(&plan.apply(self.overwrite)?, false)
    }
}

fn reply(report: &systems_core::components::Report, check: bool) -> Result<Value> {
    let mut reply = serde_json::to_value(report)?;
    reply["check"] = json!(check);
    Ok(reply)
}

/// Print an update, and say whether the reply was one.
pub fn display(reply: &Value) -> bool {
    let (Some(plan), Some(changes)) = (reply["plan"].as_str(), reply["changes"].as_array()) else {
        return false;
    };
    let text = |v: &Value| v.as_str().unwrap_or_default().to_owned();
    let check = reply["check"] == true;
    for change in changes {
        let action = match (check, change["replaces"] == true) {
            (true, true) => "Would replace",
            (true, false) => "Would add",
            (false, true) => "Replaced",
            (false, false) => "Added",
        };
        println!("{action} {}", text(&change["file"]));
        if change["kind"] == "image" {
            if !change["before"].is_null() {
                println!("  before  {}", identity(&change["before"]));
            }
            println!("  after   {}", identity(&change["after"]));
        } else if change["before"].is_null() {
            if check {
                println!("{:#}", change["after"]);
            }
        } else {
            for field in change["fields"].as_array().into_iter().flatten() {
                let side = |key: &str| field.get(key).map_or("(none)".into(), Value::to_string);
                println!(
                    "  {}  {} → {}",
                    text(&field["field"]),
                    side("before"),
                    side("after")
                );
            }
        }
        for used in change["uses"].as_array().into_iter().flatten() {
            println!(
                "  used by {} at {}",
                text(&used["component"]),
                text(&used["field"])
            );
        }
        let affects: Vec<_> = change["affects"]
            .as_array()
            .into_iter()
            .flatten()
            .map(text)
            .collect();
        if !affects.is_empty() {
            println!("  affects {}", affects.join(", "));
        }
    }
    for file in reply["unchanged"].as_array().into_iter().flatten() {
        println!("Unchanged {}", text(file));
    }
    if changes.is_empty() {
        println!("No changes.");
    } else if reply["contract"].is_null() {
        println!("The library had no valid contract to compare with.");
    } else {
        super::compatibility::display(&reply["contract"]);
    }
    if check && !changes.is_empty() {
        println!("Plan {plan}");
    }
    if !changes.is_empty() {
        println!("Only uses in this library are listed. Check each project that attaches it too.");
    }
    warnings(reply);
    true
}

fn warnings(reply: &Value) {
    for warning in reply["warnings"].as_array().into_iter().flatten() {
        eprintln!("warning: {}", warning.as_str().unwrap_or_default());
    }
}

fn identity(image: &Value) -> String {
    let size = match (image["width"].as_f64(), image["height"].as_f64()) {
        (Some(w), Some(h)) => format!("{w} × {h}"),
        _ => "no set size".into(),
    };
    format!(
        "{}, {size}, {} bytes, sha256 {}",
        image["format"].as_str().unwrap_or_default(),
        image["bytes"],
        image["sha256"].as_str().unwrap_or_default()
    )
}
