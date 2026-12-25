//! `screens mcp setup`: prints how to connect an agent. It writes nothing.

use anyhow::Result;
use screens_core::agents::{Harness, HarnessInfo, Step, agent_setup};
use std::path::Path;
use std::process::ExitCode;

#[derive(clap::Args)]
pub struct Setup {
    /// The agent to connect, such as `codex`. Leave it out to list them.
    agent: Option<String>,
    /// Print the setup a team can commit, with a path from the top of the repository.
    #[arg(long, requires = "agent")]
    team: bool,
}

pub fn run(options: &Setup, project: &Path, json: bool) -> Result<ExitCode> {
    let Some(agent) = &options.agent else {
        list(json);
        return Ok(ExitCode::SUCCESS);
    };
    let setup = agent_setup(Harness::parse(agent)?, project, options.team)?;
    if json {
        crate::print_json(&serde_json::to_value(&setup)?);
        return Ok(ExitCode::SUCCESS);
    }
    println!("{} setup for {}", setup.name, setup.project);
    for step in &setup.steps {
        let (intro, body) = match step {
            Step::Command { intro, command, .. } => (intro, command.clone()),
            Step::File { intro, config, .. } => (intro, serde_json::to_string_pretty(config)?),
        };
        println!("\n{intro}\n\n{body}");
    }
    println!();
    for note in &setup.notes {
        println!("{note}");
    }
    println!("Nothing was changed. What to expect: {}", setup.docs);
    Ok(ExitCode::SUCCESS)
}

fn list(json: bool) {
    let known: Vec<HarnessInfo> = Harness::ALL.into_iter().map(Harness::info).collect();
    if json {
        crate::print_json(&serde_json::json!({ "agents": known }));
        return;
    }
    println!("Agents with a setup:\n");
    for agent in &known {
        let team = if agent.team { ", also for a team" } else { "" };
        println!("{}: {}{team}", agent.id, agent.name);
    }
    println!("\nPrint one with: screens mcp setup <agent> -C <project>");
    println!("Where it says so, add --team for a setup your team can commit.");
}
