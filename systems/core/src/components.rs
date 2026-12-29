//! Read-only component contracts. Screens supplies its own typed root node.
mod compatibility;
mod usage;
pub use compatibility::{Change, Comparison};
pub use usage::{Usage, UsageIssue, UsageReport};
mod contract;
mod export;
mod inspect;
pub use contract::*;
pub use export::*;
pub use inspect::{Inspection, inspect};

use anyhow::{Context, Result, ensure};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

#[derive(Debug)]
pub struct Definition {
    /// Source path relative to the library.
    pub file: PathBuf,
    pub component: Component,
}

/// Current shared document version.
pub const FORMAT_VERSION: &str = "screens/0";

/// Read components directly from a library. No manifest or token set required.
/// This checks the envelope and identity, not layout or project references.
pub fn read(root: &Path) -> Result<BTreeMap<String, Definition>> {
    let dir = root.join("components");
    ensure!(
        fs::symlink_metadata(&dir)
            .with_context(|| dir.display().to_string())?
            .is_dir(),
        "expected a local components directory"
    );
    let mut files = Vec::new();
    for entry in fs::read_dir(&dir)? {
        let entry = entry?;
        if entry.path().extension().is_some_and(|ext| ext == "json") {
            ensure!(
                entry.file_type()?.is_file(),
                "{} must be a regular file",
                entry.path().display()
            );
            files.push(Path::new("components").join(entry.file_name()));
        }
    }
    files.sort();
    let mut definitions = BTreeMap::<String, Definition>::new();
    for file in files {
        let path = file.display();
        let bytes = fs::read(root.join(&file)).with_context(|| path.to_string())?;
        let component: Component =
            serde_json::from_slice(&bytes).with_context(|| path.to_string())?;
        ensure!(
            component.format == FORMAT_VERSION,
            "{path}: unsupported format {}",
            component.format
        );
        ensure!(
            !component.id.trim().is_empty(),
            "{path}: empty component id"
        );
        for field in ["id", "type"] {
            ensure!(
                component
                    .root
                    .get(field)
                    .and_then(|v| v.as_str())
                    .is_some_and(|v| !v.is_empty()),
                "{path}: expected root.{field}"
            );
        }
        for (name, def) in &component.props {
            ensure!(
                def.kind != PropType::Enum || !def.options.is_empty(),
                "{path}: enum prop `{name}` needs options"
            );
            if let Some(default) = &def.default {
                ensure!(
                    def.accepts(default),
                    "{path}: invalid default for prop `{name}`: {default}"
                );
            }
        }
        if let Some(first) = definitions.get(&component.id) {
            anyhow::bail!(
                "{path}: duplicate component id {} also in {}",
                component.id,
                first.file.display()
            );
        }
        definitions.insert(component.id.clone(), Definition { file, component });
    }
    Ok(definitions)
}
