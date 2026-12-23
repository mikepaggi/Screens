//! Writes the starter project for `screens init`. The project itself is in the
//! core, which the guided setup shares.

use anyhow::Result;
use screens_core::setup::{SetupError, in_the_way, starter};
use std::path::Path;

/// Writes nothing if `dir` already has any part of a project: files in it would
/// be replaced, or become part of the new one.
pub fn write(dir: &Path, name: &str) -> Result<()> {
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
