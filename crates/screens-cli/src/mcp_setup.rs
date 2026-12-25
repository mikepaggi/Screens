//! `screens mcp setup`: prints how to connect an agent. With `--write` it can
//! also add Screens to the agent's config file, once the person approves.

use anyhow::Result;
use screens_core::agents::config::{Action, Change, plan};
use screens_core::agents::{AgentSetup, Harness, HarnessInfo, Step, agent_setup};
use std::io::{IsTerminal, Write};
use std::path::Path;
use std::process::ExitCode;

#[derive(clap::Args)]
pub struct Setup {
    /// The agent to connect, such as `codex`. Leave it out to list them.
    agent: Option<String>,
    /// Print the setup a team can commit, with a path from the top of the repository.
    #[arg(long, requires = "agent")]
    team: bool,
    /// Add Screens to the agent's config file: show what would change, then ask.
    #[arg(long, requires = "agent")]
    write: bool,
    /// Approve the change without being asked, also when it replaces another
    /// entry for Screens.
    #[arg(long, requires = "write")]
    yes: bool,
}

pub fn run(options: &Setup, project: &Path, json: bool) -> Result<ExitCode> {
    let Some(agent) = &options.agent else {
        list(json);
        return Ok(ExitCode::SUCCESS);
    };
    let setup = agent_setup(Harness::parse(agent)?, project, options.team)?;
    if options.write {
        return write(&setup, options.yes, json);
    }
    if json {
        crate::print_json(&serde_json::to_value(&setup)?);
    } else {
        print(&setup);
    }
    Ok(ExitCode::SUCCESS)
}

fn print(setup: &AgentSetup) {
    println!("{} setup for {}", setup.name, setup.project);
    for step in &setup.steps {
        print_step(step);
    }
    println!();
    for note in &setup.notes {
        println!("{note}");
    }
    println!("Nothing was changed. What to expect: {}", setup.docs);
}

fn print_step(step: &Step) {
    let (intro, body) = match step {
        Step::Command { intro, command, .. } => (intro, command.clone()),
        Step::File { intro, config, .. } => {
            let text = serde_json::to_string_pretty(config);
            (intro, text.expect("serializable"))
        }
    };
    println!("\n{intro}\n\n{body}");
}

/// How an attempt to write ended.
enum Outcome {
    Written,
    Already,
    /// There was nobody to ask.
    NeedsApproval,
    Declined,
    Refused(String),
}

fn write(setup: &AgentSetup, yes: bool, json: bool) -> Result<ExitCode> {
    let planned = plan(setup, std::env::home_dir().as_deref());
    let change = planned.as_ref().ok();
    let outcome = match &planned {
        Err(e) => Outcome::Refused(e.to_string()),
        Ok(change) if change.action == Action::Keep => Outcome::Already,
        Ok(change) => {
            if !json {
                println!("{} setup for {}\n", setup.name, setup.project);
                describe(change);
            }
            match yes.then_some(true).or_else(|| ask(change, json)) {
                None => Outcome::NeedsApproval,
                Some(false) => Outcome::Declined,
                Some(true) => match change.write() {
                    Ok(()) => Outcome::Written,
                    Err(e) => Outcome::Refused(e.to_string()),
                },
            }
        }
    };
    if json {
        return report(setup, change, &outcome);
    }
    let file = change.map_or("", |c| c.file.as_str());
    match outcome {
        Outcome::Written => {
            println!("Done: Screens is now in {file}.");
            if setup.team {
                println!("Commit it to share it with your team.");
            }
            print_rest(setup);
        }
        Outcome::Already => {
            println!("Screens is already in {file} for this project. Nothing was changed.");
            print_rest(setup);
        }
        Outcome::Declined => {
            println!("Nothing was changed.");
            return Ok(ExitCode::FAILURE);
        }
        Outcome::NeedsApproval => {
            anyhow::bail!("nothing was changed, as there is no terminal to ask in. {APPROVE}")
        }
        Outcome::Refused(reason) => {
            print(setup);
            anyhow::bail!("{}", shown(&reason));
        }
    }
    Ok(ExitCode::SUCCESS)
}

const APPROVE: &str = "To approve this change, add `--yes`";

/// What is left to do and know once the config file is right.
fn print_rest(setup: &AgentSetup) {
    let commands = setup.steps.iter();
    commands
        .filter(|s| matches!(s, Step::Command { .. }))
        .for_each(print_step);
    println!();
    for note in setup.notes_once_written() {
        println!("{note}");
    }
    println!("What to expect: {}", setup.docs);
}

/// Says in words what would change, so it makes sense read aloud.
fn describe(change: &Change) {
    let file = &change.file;
    if change.link {
        let path = shown(&change.path.display().to_string());
        println!("{file} is a link. The file that would change is {path}.\n");
    }
    let lines = |lines: &[String]| {
        println!();
        for line in lines {
            println!("{}", shown(line));
        }
        println!();
    };
    let last = change.line + change.removed.len().max(1) - 1;
    let place = if last > change.line {
        format!("lines {} to {last}", change.line)
    } else {
        format!("line {}", change.line)
    };
    match change.action {
        Action::Create => println!("{file} doesn't exist yet. It would be made, with this in it:"),
        Action::Replace => {
            println!("{file} already has a different entry for Screens. It would be replaced.");
        }
        Action::Add | Action::Keep => println!("Screens would be added to {file}."),
    }
    if change.action != Action::Create {
        if change.removed.is_empty() {
            println!("At {place}, this would be added:");
        } else {
            println!("This is at {place} now:");
            lines(&change.removed);
            println!("It would become:");
        }
    }
    lines(&change.added);
}

/// A line of someone's file, with nothing in it that could make a terminal show
/// something else than what is there.
fn shown(line: &str) -> String {
    let hides = |c: char| {
        (c.is_control() && c != '\t')
            || matches!(c, '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}')
    };
    let mut out = String::new();
    for c in line.chars() {
        if hides(c) {
            out.extend(c.escape_unicode());
        } else {
            out.push(c);
        }
    }
    out
}

/// Whether the person approves, or nothing when there is nobody to ask.
fn ask(change: &Change, json: bool) -> Option<bool> {
    let input = std::io::stdin();
    if json || !input.is_terminal() || !std::io::stdout().is_terminal() {
        return None;
    }
    print!(
        "Change {}? Type y for yes. Anything else leaves it as it is: ",
        change.file
    );
    std::io::stdout().flush().ok()?;
    let mut answer = String::new();
    input.read_line(&mut answer).ok()?;
    println!();
    let answer = answer.trim().to_ascii_lowercase();
    Some(answer == "y" || answer == "yes")
}

fn report(setup: &AgentSetup, change: Option<&Change>, outcome: &Outcome) -> Result<ExitCode> {
    let (status, error) = match outcome {
        Outcome::Written => ("written", None),
        Outcome::Already => ("already", None),
        Outcome::NeedsApproval => (
            "needsApproval",
            Some(format!("nothing was changed. {APPROVE}")),
        ),
        Outcome::Declined => ("declined", None),
        Outcome::Refused(reason) => ("refused", Some(reason.clone())),
    };
    let mut reply = serde_json::to_value(setup)?;
    reply["write"] = serde_json::json!({ "status": status, "change": change });
    let failed = error.is_some();
    if let Some(error) = error {
        reply["error"] = error.into();
    }
    crate::print_json(&reply);
    Ok(if failed {
        ExitCode::from(2)
    } else {
        ExitCode::SUCCESS
    })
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
    println!("Add --write to change the agent's config file, after asking you.");
}
