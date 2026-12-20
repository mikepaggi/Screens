//! The starter project written by `screens init`.

use anyhow::{Result, bail};
use std::path::Path;

const FILES: &[(&str, &str)] = &[
    (
        "screens.json",
        include_str!("../../../examples/starter.screens/screens.json"),
    ),
    (
        "tokens/base.tokens.json",
        include_str!("../../../examples/starter.screens/tokens/base.tokens.json"),
    ),
    (
        "tokens/starter.resolver.json",
        include_str!("../../../examples/starter.screens/tokens/starter.resolver.json"),
    ),
    (
        "tokens/color-mode/dark.tokens.json",
        include_str!("../../../examples/starter.screens/tokens/color-mode/dark.tokens.json"),
    ),
    (
        "tokens/density/compact.tokens.json",
        include_str!("../../../examples/starter.screens/tokens/density/compact.tokens.json"),
    ),
    (
        "components/button.json",
        include_str!("../../../examples/starter.screens/components/button.json"),
    ),
    (
        "components/list-row.json",
        include_str!("../../../examples/starter.screens/components/list-row.json"),
    ),
    (
        "components/nav-bar.json",
        include_str!("../../../examples/starter.screens/components/nav-bar.json"),
    ),
    (
        "screens/home.json",
        include_str!("../../../examples/starter.screens/screens/home.json"),
    ),
    (
        "screens/settings.json",
        include_str!("../../../examples/starter.screens/screens/settings.json"),
    ),
    (
        "screens/whats-new.json",
        include_str!("../../../examples/starter.screens/screens/whats-new.json"),
    ),
    (
        "templates/form.json",
        include_str!("../../../examples/starter.screens/templates/form.json"),
    ),
    (
        "templates/list.json",
        include_str!("../../../examples/starter.screens/templates/list.json"),
    ),
];

pub fn write(dir: &Path, name: &str) -> Result<()> {
    if dir.join("screens.json").exists() {
        bail!("{} already has a screens.json", dir.display());
    }
    for (rel, contents) in FILES {
        let path = dir.join(rel);
        std::fs::create_dir_all(path.parent().unwrap())?;
        let name = serde_json::to_string(name)?;
        std::fs::write(
            &path,
            contents.replacen("\"name\": \"Starter\"", &format!("\"name\": {name}"), 1),
        )?;
    }
    Ok(())
}
