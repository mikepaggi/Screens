//! CLI and MCP adapters for public contract checks.
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::{fs, path::Path};
use systems_core::components::{Contract, Usage, inspect};

pub(super) fn load(path: &Path) -> Result<Contract> {
    if path.is_dir() {
        ensure!(
            !path.join("screens.json").try_exists()?,
            "expected a standalone library"
        );
        return inspect(path)?.contract();
    }
    let bytes = fs::read(path).with_context(|| format!("reading {}", path.display()))?;
    serde_json::from_slice(&bytes).map_err(|e| {
        anyhow::anyhow!(
            "invalid v1 contract at line {}, column {}",
            e.line(),
            e.column()
        )
    })
}

pub fn compare(baseline: &Path, candidate: &Path) -> Result<Value> {
    let old = load(baseline).context("baseline")?;
    let new = load(candidate).context("candidate")?;
    Ok(json!(old.compare(&new)?))
}

pub fn check(usage: &Path, contract: &Path) -> Result<Value> {
    let bytes = fs::read(usage).context("reading usage file")?;
    // Serde's full message can include the supplied value.
    let records: Vec<Usage> = serde_json::from_slice(&bytes).map_err(|e| {
        anyhow::anyhow!(
            "invalid usage records at line {}, column {}",
            e.line(),
            e.column()
        )
    })?;
    Ok(json!(load(contract)?.check_usage(&records)?))
}

pub fn display(reply: &Value) -> bool {
    if let Some(issues) = reply["issues"].as_array() {
        println!(
            "Calls checked {} | Passed {} | Failed {} | Unverified {}",
            reply["total"], reply["passed"], reply["failed"], reply["unverified"]
        );
        for issue in issues {
            println!(
                "{}  {}.{}  {}  expected {}, received {}. {}",
                issue["source"].as_str().unwrap(),
                issue["component"].as_str().unwrap(),
                issue["field"].as_str().unwrap(),
                issue["code"].as_str().unwrap(),
                issue["expected"],
                issue["received"],
                issue["guidance"].as_str().unwrap()
            );
        }
        return true;
    }
    if let Some(changes) = reply["changes"]
        .as_array()
        .filter(|_| reply.get("valid").is_some())
    {
        println!("Contract changes found {}", changes.len());
        for change in changes {
            println!(
                "{}  {}  {}.{}  {} → {}  {}",
                change["severity"].as_str().unwrap(),
                change["target"].as_str().unwrap_or("all"),
                change["component"].as_str().unwrap(),
                change["field"].as_str().unwrap(),
                change["before"],
                change["after"],
                change["guidance"].as_str().unwrap()
            );
        }
        return true;
    }
    false
}
