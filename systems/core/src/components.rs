//! Component contracts, inspection and updates. Screens supplies its own typed root node.
mod compatibility;
mod usage;
pub use compatibility::{Change, Comparison};
pub use usage::{Usage, UsageIssue, UsageReport};
mod contract;
mod export;
mod image;
mod inspect;
mod update;
pub use contract::*;
pub use export::*;
pub use image::ImageInfo;
pub use inspect::{Inspection, inspect};
pub use update::{Content, Edit, FieldChange, FileChange, Report, UpdatePlan, Use};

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

/// Source documents by path relative to the library.
type Files = BTreeMap<PathBuf, Vec<u8>>;

/// Read components directly from a library. No manifest or token set required.
/// This checks the envelope and identity, not layout or project references.
pub fn read(root: &Path) -> Result<BTreeMap<String, Definition>> {
    parse(&read_files(root)?)
}

fn read_files(root: &Path) -> Result<Files> {
    let dir = root.join("components");
    ensure!(
        fs::symlink_metadata(&dir)
            .with_context(|| dir.display().to_string())?
            .is_dir(),
        "expected a local components directory"
    );
    let mut files = Files::new();
    for entry in fs::read_dir(&dir)? {
        let entry = entry?;
        if entry.path().extension().is_some_and(|ext| ext == "json") {
            ensure!(
                entry.file_type()?.is_file(),
                "{} must be a regular file",
                entry.path().display()
            );
            let file = Path::new("components").join(entry.file_name());
            let bytes = fs::read(entry.path()).with_context(|| file.display().to_string())?;
            files.insert(file, bytes);
        }
    }
    Ok(files)
}

fn parse(files: &Files) -> Result<BTreeMap<String, Definition>> {
    let mut definitions = BTreeMap::<String, Definition>::new();
    for (file, bytes) in files {
        let path = file.display();
        let component: Component =
            serde_json::from_slice(bytes).with_context(|| path.to_string())?;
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
        definitions.insert(
            component.id.clone(),
            Definition {
                file: file.clone(),
                component,
            },
        );
    }
    Ok(definitions)
}
