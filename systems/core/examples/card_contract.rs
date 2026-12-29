//! A consumer's CI check. Read design-side props from stdin without a Screens project.
use anyhow::{Result, ensure};
use serde_json::{Map, Value};
use std::{io, path::Path};
use systems_core::components;

fn main() -> Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../examples/cards");
    let library = components::read(&root)?;
    let card = &library
        .get("card")
        .ok_or_else(|| anyhow::anyhow!("missing card component"))?
        .component;
    let props: Map<String, Value> = serde_json::from_reader(io::stdin().lock())?;
    let issues = card.check_props(Some(&props));
    for issue in &issues {
        eprintln!("card: {}: {}", issue.code, issue.message);
    }
    ensure!(issues.is_empty(), "card props do not match the library");
    println!("{}", Value::Object(card.given_props(Some(&props))));
    Ok(())
}
