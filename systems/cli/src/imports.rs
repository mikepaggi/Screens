//! Source conversion and destination selection for standalone libraries.
use super::{BASE, DARK, finish};
use anyhow::{Context, Result, ensure};
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
};
use systems_core::edit::{Change, Plan};
use systems_core::import::{Source, convert_sources};
use systems_core::modes::{ModeSystem, referenced_files};
use systems_core::paths::tidy;

#[derive(clap::Args)]
pub struct Args {
    /// CSS files or JSON files to combine.
    #[arg(required = true)]
    pub(super) files: Vec<PathBuf>,
    /// Separate dark JSON source. Repeat for multiple files.
    #[arg(long)]
    pub(super) dark: Vec<PathBuf>,
    /// Base destination name in tokens/.
    #[arg(long,default_value=BASE)]
    pub(super) file: String,
    /// Dark destination name in tokens/.
    #[arg(long,default_value=DARK)]
    pub(super) dark_file: String,
    /// Allow replacing nonempty destination documents.
    #[arg(long)]
    pub(super) overwrite: bool,
}

impl Args {
    pub fn run(&self, root: &Path, system: &ModeSystem, check: bool) -> Result<Value> {
        let mut sources = Vec::new();
        for (files, dark) in [(&self.files, false), (&self.dark, true)] {
            for file in files {
                let name = file
                    .file_name()
                    .and_then(|s| s.to_str())
                    .context("invalid source file name")?;
                let text = fs::read_to_string(file)
                    .with_context(|| format!("reading {}", file.display()))?;
                sources.push(Source {
                    name: name.into(),
                    text,
                    path: Some(file.clone()),
                    dark,
                });
            }
        }
        let base = system.default_tokens();
        let known = system
            .every_token(&base)
            .filter(|t| !t.file.ends_with(&self.file) && !t.file.ends_with(&self.dark_file))
            .map(|t| t.path.clone())
            .collect();
        let result = convert_sources(&sources, &known)?;
        if let Some(resolver) = &system.file {
            let doc: Value = serde_json::from_slice(&fs::read(root.join(resolver))?)?;
            ensure!(
                references(&doc["sets"], &self.file) > 0,
                "choose a base set source with --file"
            );
            if result.dark.is_some() {
                let dedicated = system.collections.iter().any(|c| {
                    c.modes.iter().any(|mode| {
                        mode.eq_ignore_ascii_case("dark")
                            && *mode != c.default
                            && references(
                                &doc["modifiers"][&c.name]["contexts"][mode],
                                &self.dark_file,
                            ) > 0
                    })
                });
                ensure!(
                    dedicated && references(&doc, &self.dark_file) == 1,
                    "choose a dedicated dark context source with --dark-file"
                );
            }
        } else {
            ensure!(
                result.dark.is_none(),
                "dark values need a resolver. Use systems init in a new folder or add a resolver first"
            );
        }
        let mut changes = vec![Change::Import {
            file: &self.file,
            document: result.doc,
            overwrite: true,
        }];
        if let Some(dark) = result.dark {
            ensure!(
                self.file != self.dark_file,
                "base and dark destinations must differ"
            );
            changes.push(Change::Import {
                file: &self.dark_file,
                document: dark,
                overwrite: true,
            });
        }
        let plan = Plan::prepare(root, changes).map_err(anyhow::Error::msg)?;
        let mut warnings = result.skipped;
        for (file, before, _) in plan.changes() {
            let Some(bytes) = before else { continue };
            let old: Value = serde_json::from_slice(bytes)?;
            if old.as_object().is_some_and(|o| o.is_empty()) {
                continue;
            }
            let warning = format!("import replaces all of tokens/{}", file.display());
            ensure!(
                check || self.overwrite,
                "{warning}. Preview with --check and use --overwrite to replace it"
            );
            warnings.push(warning);
        }
        finish(plan, check, warnings)
    }
}

fn references(doc: &Value, file: &str) -> usize {
    referenced_files(doc)
        .iter()
        .filter(|name| tidy(Path::new(name)) == Path::new(file))
        .count()
}
