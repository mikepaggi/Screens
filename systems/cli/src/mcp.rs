//! Bind a stdio connection to one library. Every call reloads it through Cli::run.
use super::{BASE, Cli, Command, Components, DARK, Tokens, imports, updates};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

pub fn run(root: &Path, preview: bool) -> Result<(), String> {
    let instructions = if preview {
        "Standalone Systems library. All writes are previews, even with check=false."
    } else {
        "Standalone Systems library. Inspect modes and tokens first. Use check=true to preview writes. Imports and component updates replace whole files."
    };
    systems_mcp_stdio::run(|msg| {
        systems_mcp_stdio::handle(
            msg,
            json!({"name":"systems","title":"Systems","version":env!("CARGO_PKG_VERSION")}),
            instructions,
            tools,
            |params| call(root, preview, params),
        )
    })
}

fn tools() -> Vec<Value> {
    let string = json!({"type":"string","minLength":1});
    let strings = json!({"type":"array","items":string,"minItems":1});
    let value =
        json!({"description":"CSS color, dimension in pixels, {alias} or typed DTCG JSON value"});
    let read = |name: &str, description: &str, properties: Value| {
        json!({
            "name":name,"description":description,"annotations":{"readOnlyHint":true},
            "inputSchema":{"type":"object","properties":properties,"additionalProperties":false}
        })
    };
    let write = |name: &str, description: &str, mut properties: Value, required: &[&str]| {
        properties["check"] = json!({"type":"boolean","description":"Preview changes without writing. Defaults to false."});
        json!({"name":name,"description":description,
            "inputSchema":{"type":"object","properties":properties,"required":required,"additionalProperties":false}})
    };
    let comparison = |name: &str, description: &str, field: &str, optional: &str| {
        let mut tool = read(name, description, json!({(field):string,(optional):string}));
        tool["inputSchema"]["required"] = json!([field]);
        tool
    };
    vec![
        comparison(
            "systems_diff_contracts",
            "Compare a baseline contract file with an optional candidate file or the current library. All files are library-relative.",
            "baseline",
            "candidate",
        ),
        comparison(
            "systems_check_usage",
            "Check a library-relative usage JSON file against an optional contract file or the current library. Reports redact prop values.",
            "usage",
            "contract",
        ),
        read(
            "systems_components",
            "List component IDs, names and source files.",
            json!({}),
        ),
        read(
            "systems_inspect_components",
            "Inspect all definitions or select an id. Diagnostics and fonts cover the whole library.",
            json!({"id":string}),
        ),
        read(
            "systems_contract",
            "Export the public component contract. Set schema=true for the format schema.",
            json!({"schema":{"type":"boolean"}}),
        ),
        read(
            "systems_validate",
            "Validate types and aliases across modes.",
            json!({}),
        ),
        read(
            "systems_modes",
            "List collections, modes and defaults.",
            json!({}),
        ),
        read(
            "systems_tokens",
            "List resolved tokens. Pass modes as collection=mode strings.",
            json!({"modes":strings}),
        ),
        write(
            "systems_apply_components",
            "Add or replace component definitions and local images. definitions lists library-relative JSON files, kept in a separate folder such as drafts/. images lists assets/NAME=SOURCE strings with library-relative sources. Preview with check=true and review the changes, contract and warnings. Then pass its plan ID to apply exactly that, with overwrite=true if it replaces files.",
            json!({"definitions":strings,"images":strings,"overwrite":{"type":"boolean"},"plan":string}),
            &[],
        ),
        write(
            "systems_build",
            "Generate CSS or JSON under dist/. Optional config names a library-root JSON file and target selects one output. Use check to preview exact contents.",
            json!({"config":string,"target":string}),
            &[],
        ),
        write(
            "systems_init",
            "Initialize the configured library with light and dark modes.",
            json!({}),
            &[],
        ),
        write(
            "systems_create_token",
            "Create a token. Optional file names a source under tokens/.",
            json!({"path":string,"value":value,"type":string,"file":string}),
            &["path", "value"],
        ),
        write(
            "systems_set_token",
            "Update a base token, preserving its type.",
            json!({"path":string,"value":value}),
            &["path", "value"],
        ),
        write(
            "systems_set_token_mode",
            "Override a token in a dedicated source. Use collection=mode, e.g. theme=dark.",
            json!({"path":string,"value":value,"mode":string,"file":string}),
            &["path", "mode", "value"],
        ),
        write(
            "systems_import_tokens",
            "Import CSS or JSON files relative to the library. Optional dark inputs are JSON. Replaces whole documents under tokens/. Preview before allowing overwrite.",
            json!({"files":strings,"dark":strings,"file":string,"dark_file":string,"overwrite":{"type":"boolean"}}),
            &["files"],
        ),
    ]
}

// Enforce the advertised schema before interpreting any flags or selecting a command.
fn validate(schema: &Value, args: &Value) -> Result<()> {
    let fields = args.as_object().context("expected an arguments object")?;
    for key in schema["required"].as_array().into_iter().flatten() {
        ensure!(fields.contains_key(key.as_str().unwrap()), "missing {key}");
    }
    for (key, value) in fields {
        let field = schema["properties"]
            .get(key)
            .with_context(|| format!("unknown argument {key}"))?;
        let string = |v: &Value| v.as_str().is_some_and(|s| !s.is_empty());
        let valid = match field["type"].as_str() {
            Some("boolean") => value.is_boolean(),
            Some("string") => string(value),
            Some("array") => value
                .as_array()
                .is_some_and(|a| !a.is_empty() && a.iter().all(string)),
            None => true, // A token value can be any JSON type. Core checks the token type.
            _ => false,
        };
        ensure!(valid, "invalid argument {key}");
    }
    Ok(())
}

fn call(root: &Path, preview: bool, params: &Value) -> Result<Value, (i32, String)> {
    let tool = tools()
        .into_iter()
        .find(|t| t["name"] == params["name"])
        .ok_or_else(|| (-32602, "Unknown Systems tool".into()))?;
    let empty = json!({});
    let args = params.get("arguments").unwrap_or(&empty);
    validate(&tool["inputSchema"], args).map_err(|e| (-32602, e.to_string()))?;
    let check = preview || args["check"] == true;
    let result = command(root, tool["name"].as_str().unwrap(), args).and_then(|command| {
        Cli {
            library: root.into(),
            check,
            json: true,
            command,
        }
        .run()
    });
    Ok(match result {
        Ok(reply) => {
            json!({"isError":reply["valid"]==false,"content":[{"type":"text","text":reply.to_string()}],"structuredContent":reply})
        }
        Err(e) => json!({"isError":true,"content":[{"type":"text","text":format!("{e:#}")}]}),
    })
}

fn command(root: &Path, name: &str, args: &Value) -> Result<Command> {
    let optional = |key: &str| args[key].as_str().map(str::to_owned);
    let strings = |key: &str| {
        args[key]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    let path = || args["path"].as_str().unwrap();
    let token = || -> Result<String> {
        ensure!(!path().contains('='), "unexpected '=' in token path");
        Ok(format!("{}={}", path(), args["value"]))
    };
    let file = optional("file");
    let input = |field: &str| -> Result<Option<PathBuf>> {
        optional(field)
            .map(|s| source(&root.canonicalize()?, &s))
            .transpose()
    };
    Ok(match name {
        "systems_diff_contracts" => Command::Components(Components::Diff {
            baseline: input("baseline")?.context("missing baseline")?,
            candidate: input("candidate")?,
        }),
        "systems_check_usage" => Command::Components(Components::Check {
            usage: input("usage")?.context("missing usage")?,
            contract: input("contract")?,
        }),
        "systems_components" => Command::Components(Components::List),
        "systems_inspect_components" => {
            Command::Components(Components::Inspect { id: optional("id") })
        }
        "systems_contract" => Command::Components(Components::Contract {
            schema: args["schema"] == true,
        }),
        "systems_apply_components" => {
            let root = root.canonicalize()?;
            let definitions = strings("definitions")
                .iter()
                .map(|name| source(&root, name))
                .collect::<Result<Vec<_>>>()?;
            let images = strings("images")
                .iter()
                .map(|arg| {
                    let (file, from) = updates::image(arg)?;
                    let from = from.to_str().context("invalid image source")?;
                    Ok((file, source(&root, from)?))
                })
                .collect::<Result<Vec<_>>>()?;
            Command::Components(Components::Apply(updates::Args {
                definitions,
                images,
                overwrite: args["overwrite"] == true,
                plan: optional("plan"),
            }))
        }
        "systems_build" => Command::Build {
            config: optional("config"),
            target: optional("target"),
        },
        "systems_init" => Command::Init { directory: None },
        "systems_validate" => Command::Validate,
        "systems_modes" => Command::Modes,
        "systems_tokens" => Command::Tokens(Tokens::List {
            modes: strings("modes"),
        }),
        "systems_create_token" => Command::Tokens(Tokens::Create {
            token: token()?,
            kind: optional("type"),
            file,
        }),
        "systems_set_token" => Command::Tokens(Tokens::Set { token: token()? }),
        "systems_set_token_mode" => Command::Tokens(Tokens::SetMode {
            path: path().into(),
            mode: optional("mode").unwrap(),
            value: args["value"].to_string(),
            file,
        }),
        "systems_import_tokens" => {
            let root = root.canonicalize()?;
            let sources = |key: &str| {
                strings(key)
                    .into_iter()
                    .map(|name| source(&root, &name))
                    .collect::<Result<Vec<_>>>()
            };
            Command::Tokens(Tokens::Import(imports::Args {
                files: sources("files")?,
                dark: sources("dark")?,
                file: file.unwrap_or_else(|| BASE.into()),
                dark_file: optional("dark_file").unwrap_or_else(|| DARK.into()),
                overwrite: args["overwrite"] == true,
            }))
        }
        _ => anyhow::bail!("unsupported tool"),
    })
}

fn source(root: &Path, name: &str) -> Result<PathBuf> {
    let path = Path::new(name);
    ensure!(path.is_relative(), "expected a library-relative input");
    let file = root.join(path).canonicalize()?;
    ensure!(
        file.starts_with(root) && file.is_file(),
        "expected a file inside the library"
    );
    Ok(file)
}
