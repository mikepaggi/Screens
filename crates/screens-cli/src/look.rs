//! `screens look`: how a component looks in each of its states.

use crate::{Cli, change, json_or_text, print_json};
use anyhow::{Result, bail};
use clap::{Args, Subcommand};
use serde_json::{Value, json};
use std::process::ExitCode;

/// A component in one of its states.
#[derive(Args)]
pub struct Look {
    component: String,
    /// Such as `hover`, or `invalid+focus` for both at once.
    state: String,
}

#[derive(Args)]
pub struct Variant {
    /// Only this variant, such as `variant=secondary`. Default: every variant.
    #[arg(long, value_name = "PROP=VALUE")]
    variant: Option<String>,
}

#[derive(Subcommand)]
pub enum LookCommand {
    /// List the component's layers and what the state changes on each.
    Show {
        #[command(flatten)]
        look: Look,
        #[command(flatten)]
        variant: Variant,
    },
    /// Set one field of a layer in the state, adding the state if there is
    /// none. Refused when it would add errors, such as failing contrast.
    Set {
        #[command(flatten)]
        look: Look,
        /// The layer's id, from `look show`.
        node: String,
        /// Such as `fill`, `outline.color`, `style.color` or `visible`.
        field: String,
        /// JSON, such as `false` or `0.5`; anything else is taken as text.
        /// `null` takes the field away in this state.
        #[arg(allow_hyphen_values = true, required_unless_present = "reset")]
        value: Option<String>,
        #[command(flatten)]
        variant: Variant,
        /// Drop the change, so the field is as it is without the state.
        #[arg(long, conflicts_with = "value")]
        reset: bool,
        /// Keep the change even if it adds errors.
        #[arg(long)]
        force: bool,
    },
    /// Say what causes a state and what a screen reader announces, adding the
    /// state if there is none. Empty text removes either.
    #[command(group = clap::ArgGroup::new("says").required(true).multiple(true))]
    Describe {
        #[command(flatten)]
        look: Look,
        /// What causes it, in a sentence. A state that isn't a suggested one
        /// needs it.
        #[arg(long, group = "says")]
        when: Option<String>,
        /// What a screen reader announces as it appears.
        #[arg(long, group = "says")]
        announce: Option<String>,
        /// Keep the change even if it adds errors.
        #[arg(long)]
        force: bool,
    },
    /// Remove a state and everything it changes.
    Remove {
        #[command(flatten)]
        look: Look,
        /// Remove it even if that adds errors.
        #[arg(long)]
        force: bool,
    },
}

fn request(cmd: &str, look: &Look) -> Value {
    json!({ "cmd": cmd, "component": look.component, "name": look.state })
}

fn add_variant(request: &mut Value, given: &Variant) -> Result<()> {
    if let Some(variant) = &given.variant {
        let Some((prop, option)) = variant.split_once('=') else {
            bail!(
                "`--variant {variant}` should be `--variant prop=value`, such as `variant=secondary`"
            );
        };
        request["prop"] = prop.trim().into();
        request["option"] = option.trim().into();
    }
    Ok(())
}

pub fn run(cli: &Cli, command: &LookCommand) -> Result<ExitCode> {
    let request = match command {
        LookCommand::Show { look, variant } => {
            let mut request = request("component_look", look);
            add_variant(&mut request, variant)?;
            return show(cli, look, &request);
        }
        LookCommand::Set {
            look,
            node,
            field,
            value,
            variant,
            reset: _,
            force,
        } => {
            let mut request = request("set_component_look", look);
            add_variant(&mut request, variant)?;
            request["node"] = json!(node);
            request["field"] = json!(field);
            request["force"] = json!(force);
            // Left out, it goes back to what it is without the state.
            if let Some(value) = value {
                request["value"] = json_or_text(value);
            }
            request
        }
        LookCommand::Describe {
            look,
            when,
            announce,
            force,
        } => {
            let mut request = request("set_component_state", look);
            for (field, text) in [("when", when), ("announce", announce)] {
                if let Some(text) = text {
                    let text = Some(text).filter(|t| !t.trim().is_empty());
                    request[field] = json!(text);
                }
            }
            request["force"] = json!(force);
            request
        }
        LookCommand::Remove { look, force } => {
            let mut request = request("remove_component_state", look);
            request["force"] = json!(force);
            request
        }
    };
    change(cli, request)
}

fn show(cli: &Cli, look: &Look, request: &Value) -> Result<ExitCode> {
    let mut session = screens_ffi::Session::open(&cli.project).map_err(anyhow::Error::msg)?;
    let reply = session.handle(request);
    if reply["ok"] != true {
        bail!("{}", reply["error"].as_str().unwrap_or("failed"));
    }
    if cli.json {
        print_json(&reply);
        return Ok(ExitCode::SUCCESS);
    }
    let text = |v: &Value| v.as_str().map(str::to_owned);
    let name = text(&reply["name"]).unwrap_or_default();
    if reply["exists"] == true {
        println!("{} in the state {name}", look.component);
    } else {
        println!("{} has no look for {name} yet", look.component);
    }
    for (title, field) in [("When", "when"), ("Announces", "announce")] {
        if let Some(said) = text(&reply[field]) {
            println!("{title}: {said}");
        }
    }
    for layer in reply["layers"].as_array().into_iter().flatten() {
        let indent = "  ".repeat(layer["depth"].as_u64().unwrap_or_default() as usize);
        let id = text(&layer["id"]).unwrap_or_default();
        println!(
            "{indent}{id} ({})",
            text(&layer["kind"]).unwrap_or_default()
        );
        for field in layer["changed"].as_array().into_iter().flatten() {
            let field = text(field).unwrap_or_default();
            let mut at = &layer["shown"];
            for key in screens_core::model::field_keys(&field) {
                at = &at[key];
            }
            let value = text(at).unwrap_or_else(|| match at {
                Value::Null => "none".into(),
                other => other.to_string(),
            });
            println!("{indent}  {field}: {value}");
        }
    }
    Ok(ExitCode::SUCCESS)
}
