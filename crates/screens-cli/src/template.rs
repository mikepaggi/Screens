//! Writes the starter project for `screens init`. The project itself is in the
//! core, which the guided setup shares.

use anyhow::{Result, bail};
use screens_core::setup::starter;
use std::path::Path;

pub fn write(dir: &Path, name: &str) -> Result<()> {
    if dir.join("screens.json").exists() {
        bail!("{} already has a screens.json", dir.display());
    }
    for (rel, contents) in starter::files(name) {
        let path = dir.join(rel);
        std::fs::create_dir_all(path.parent().unwrap())?;
        std::fs::write(&path, contents)?;
    }
    Ok(())
}
