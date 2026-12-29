//! The Systems CLI. Rendering and project management belong to Screens.
use anyhow::{Context, Result, anyhow, bail, ensure};
use clap::{Parser, Subcommand};
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    process::ExitCode,
};
use systems_core::edit::{Change, Plan, validate};
use systems_core::modes::{ModeSystem, Modes, open_library};
use systems_core::tokens::{TokenSet, token_ref};

mod compatibility;
mod imports;
mod mcp;
mod updates;

const BASE: &str = "base.tokens.json";
const DARK: &str = "dark.tokens.json";

#[derive(Parser)]
#[command(name = "systems", version, about = "Manage a design system library")]
struct Cli {
    /// Library folder containing tokens/ or components/.
    #[arg(short = 'C', long, global = true, default_value = ".")]
    library: PathBuf,
    /// Emit one JSON reply.
    #[arg(long, global = true)]
    json: bool,
    /// Preview a write without changing files.
    #[arg(long, global = true)]
    check: bool,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Read, compare or update component definitions and their images.
    #[command(subcommand)]
    Components(Components),
    /// Generate consumer prop declarations from a library or exported contract.
    Generate {
        #[arg(value_parser = ["typescript", "swift"])]
        language: String,
        /// Read a v1 JSON export relative to the library.
        #[arg(long)]
        contract: Option<PathBuf>,
        /// Fail if the output is missing or stale. Never write.
        #[arg(long)]
        verify: bool,
    },
    /// Generate configured CSS and JSON outputs under dist/.
    Build {
        /// JSON file in the library root (default systems.build.json).
        #[arg(long)]
        config: Option<String>,
        /// Only emit this named target.
        #[arg(long)]
        target: Option<String>,
    },
    /// Serve this library over MCP on stdio.
    Mcp,
    /// Create a library with a light base and a dark override file.
    Init { directory: Option<PathBuf> },
    /// Check all mode combinations, token types and aliases.
    Validate,
    /// Show collections, choices and defaults.
    Modes,
    /// List, edit or import tokens.
    #[command(subcommand)]
    Tokens(Tokens),
}

#[derive(Subcommand)]
enum Components {
    /// Add or replace definitions and local images. Use --check to preview.
    Apply(updates::Args),
    /// Compare two contract files or library folders. Candidate defaults to -C.
    Diff {
        baseline: PathBuf,
        candidate: Option<PathBuf>,
    },
    /// Check application records against a contract file or library (default -C).
    Check {
        usage: PathBuf,
        #[arg(long)]
        contract: Option<PathBuf>,
    },
    /// List library component IDs and names.
    List,
    /// Inspect one or all definitions with library-wide findings.
    Inspect { id: Option<String> },
    /// Export a versioned contract or its JSON schema.
    Contract {
        #[arg(long)]
        schema: bool,
    },
}

impl Components {
    fn run(&self, root: &Path, check: bool) -> Result<Value> {
        use systems_core::components::{Contract, inspect};
        match self {
            Self::Apply(args) => args.run(root, check),
            Self::Diff {
                baseline,
                candidate,
            } => compatibility::compare(baseline, candidate.as_deref().unwrap_or(root)),
            Self::Check { usage, contract } => {
                compatibility::check(usage, contract.as_deref().unwrap_or(root))
            }
            Self::Contract { schema: true } => Ok(Contract::schema()),
            Self::Contract { schema: false } => {
                Ok(serde_json::to_value(inspect(root)?.contract()?)?)
            }
            Self::List => {
                let report = inspect(root)?;
                let components:Vec<_>=report.components.iter().map(|(id,entry)|json!({"id":id,"name":entry.definition.name,"file":entry.file})).collect();
                Ok(json!({"components":components}))
            }
            Self::Inspect { id } => {
                let mut report = inspect(root)?;
                if let Some(id) = id {
                    ensure!(report.components.contains_key(id), "unknown component {id}");
                    report.components.retain(|key, _| key == id);
                }
                Ok(serde_json::to_value(report)?)
            }
        }
    }
}

#[derive(Subcommand)]
enum Tokens {
    /// Show resolved token values, optionally in selected modes.
    List {
        #[arg(short = 'm', long = "mode", value_name = "COLLECTION=MODE")]
        modes: Vec<String>,
    },
    /// Create a token from a CSS color, dimension, alias or typed JSON value.
    Create {
        #[arg(value_name = "PATH=VALUE")]
        token: String,
        #[arg(long = "type")]
        kind: Option<String>,
        /// Destination name under tokens/.
        #[arg(long)]
        file: Option<String>,
    },
    /// Update a token in its base file.
    Set {
        #[arg(value_name = "PATH=VALUE")]
        token: String,
    },
    /// Add or change an override in a dedicated mode source.
    SetMode {
        path: String,
        #[arg(value_name = "COLLECTION=MODE")]
        mode: String,
        value: String,
        #[arg(long)]
        file: Option<String>,
    },
    /// Convert CSS or JSON sources into DTCG files.
    Import(imports::Args),
}

fn main() -> ExitCode {
    let cli = match Cli::try_parse() {
        Ok(cli) => cli,
        Err(e) if e.use_stderr() && std::env::args_os().any(|a| a == "--json") => {
            println!("{}", json!({"error":e.to_string()}));
            return ExitCode::from(2);
        }
        Err(e) => e.exit(),
    };
    if matches!(cli.command, Command::Mcp) {
        return match mcp::run(&cli.library, cli.check) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("MCP: {error}");
                ExitCode::FAILURE
            }
        };
    }
    match cli.run() {
        Ok(reply) => {
            if cli.json {
                println!("{reply}");
            } else {
                display(&reply);
            }
            if reply["valid"] == false {
                ExitCode::FAILURE
            } else {
                ExitCode::SUCCESS
            }
        }
        Err(e) => {
            if cli.json {
                println!("{}", json!({"error":format!("{e:#}")}));
            } else {
                eprintln!("error: {e:#}");
            }
            if matches!(
                cli.command,
                Command::Generate { .. }
                    | Command::Components(Components::Check { .. } | Components::Diff { .. })
            ) {
                ExitCode::from(2)
            } else {
                ExitCode::FAILURE
            }
        }
    }
}

fn display(reply: &Value) {
    if compatibility::display(reply) || updates::display(reply) {
        return;
    }
    if reply.get("components").is_some() || reply.get("$schema").is_some() {
        println!("{reply:#}");
        return;
    }
    if let Some(outputs) = reply["outputs"].as_array() {
        for output in outputs {
            let file = output["file"].as_str().unwrap();
            if reply["check"] == true {
                println!(
                    "{} {}",
                    if output["changed"] == true {
                        "Would write"
                    } else {
                        "Unchanged"
                    },
                    file
                );
                print!("{}", output["content"].as_str().unwrap());
            } else {
                println!(
                    "{} {}",
                    if output["changed"] == true {
                        "Wrote"
                    } else {
                        "Unchanged"
                    },
                    file
                );
            }
        }
    } else if let Some(tokens) = reply["tokens"].as_array() {
        if tokens.is_empty() {
            println!("No tokens.");
        }
        for t in tokens {
            println!(
                "{}  {}  {}",
                t["path"].as_str().unwrap(),
                t["type"].as_str().unwrap_or("untyped"),
                t["value"]
            );
        }
    } else if let Some(collections) = reply["collections"].as_array() {
        if collections.is_empty() {
            println!("No mode collections.");
        }
        for c in collections {
            println!(
                "{}  {} (default {})",
                c["name"].as_str().unwrap(),
                c["modes"],
                c["default"].as_str().unwrap()
            );
        }
    } else if let Some(changes) = reply["changes"].as_array() {
        if changes.is_empty() {
            println!("No changes.");
        }
        for change in changes {
            let file = change["file"].as_str().unwrap();
            if reply["check"] == true {
                println!("Would write {file}\n{:#}", change["after"]);
            } else {
                println!("Wrote {file}");
            }
        }
    } else {
        println!("Library is valid.");
    }
    for warning in reply["warnings"].as_array().into_iter().flatten() {
        eprintln!("warning: {}", warning.as_str().unwrap());
    }
}

impl Cli {
    fn run(&self) -> Result<Value> {
        if let Command::Components(command @ (Components::Diff { .. } | Components::Check { .. })) =
            &self.command
        {
            return command.run(&self.library, self.check);
        }
        if let Command::Init { directory } = &self.command {
            let root = directory
                .as_ref()
                .map_or_else(|| self.library.clone(), |d| self.library.join(d));
            return init(&root, self.check);
        }
        ensure!(
            !self.library.join("screens.json").try_exists()?,
            "use the screens CLI for a Screens project"
        );
        let root = self.library.canonicalize().with_context(|| {
            format!(
                "opening {}. Run systems init to create a library",
                self.library.display()
            )
        })?;
        if let Command::Components(command) = &self.command {
            return command.run(&root, self.check);
        }
        if let Command::Generate {
            language,
            contract,
            verify,
        } = &self.command
        {
            let source = match contract {
                Some(file) => {
                    let file = root.join(file).canonicalize()?;
                    ensure!(
                        file.extension().is_some_and(|ext| ext == "json"),
                        "expected a .json contract"
                    );
                    file
                }
                None => root.clone(),
            };
            let check = self.check || *verify;
            let output = systems_core::build::declarations::generate(
                &root,
                &compatibility::load(&source)?,
                language,
                check,
            )?;
            return Ok(
                json!({"valid": !verify || !output.changed, "check":check,"outputs":[output]}),
            );
        }
        if let Command::Build { config, target } = &self.command {
            let outputs = systems_core::build::build(
                &root,
                config.as_deref(),
                target.as_deref(),
                self.check,
            )?;
            return Ok(json!({"check":self.check,"outputs":outputs}));
        }
        let loaded = open_library(&root, "breakpoint").map_err(|e| anyhow!(e.join("\n")))?;
        let system = &loaded.system;
        match &self.command {
            Command::Components(_)
            | Command::Init { .. }
            | Command::Generate { .. }
            | Command::Build { .. }
            | Command::Mcp => unreachable!(),
            Command::Validate => {
                validate(system).map_err(anyhow::Error::msg)?;
                Ok(json!({"valid":true,"warnings":loaded.unused}))
            }
            Command::Modes => {
                Ok(json!({"collections":system.collections,"warnings":loaded.unused}))
            }
            Command::Tokens(Tokens::List { modes }) => {
                let mut selected = Modes::new();
                for arg in modes {
                    let (name, mode) = pair(arg)?;
                    let choice = system
                        .named(&Modes::from([(name.into(), mode.into())]))
                        .map_err(anyhow::Error::msg)?;
                    for (key, value) in choice {
                        ensure!(
                            selected.insert(key, value).is_none(),
                            "select a collection only once"
                        );
                    }
                }
                let set = system.tokens(&selected);
                let mut rows = Vec::new();
                for path in set.tokens.keys() {
                    let (_, value) = set.resolve(path)?;
                    rows.push(json!({"path":path,"type":set.kind_of(path)?,"value":value}));
                }
                Ok(json!({"tokens":rows,"warnings":loaded.unused}))
            }
            Command::Tokens(Tokens::Import(args)) => args.run(&root, system, self.check),
            Command::Tokens(command) => {
                let plan = edit(&root, system, command)?;
                finish(plan, self.check, vec![])
            }
        }
    }
}

fn init(root: &Path, check: bool) -> Result<Value> {
    ensure!(
        !root.join("screens.json").try_exists()?,
        "cannot initialize a Screens project"
    );
    let dir = root.join("tokens");
    ensure!(!dir.try_exists()?, "{} already exists", dir.display());
    let resolver = json!({
        "version":"2025.10",
        "sets":{"base":{"sources":[{"$ref":BASE}]}},
        "modifiers":{"theme":{"default":"light","contexts":{"light":[],"dark":[{"$ref":DARK}]}}},
        "resolutionOrder":[{"$ref":"#/sets/base"},{"$ref":"#/modifiers/theme"}]
    });
    let files = [
        (BASE, json!({})),
        (DARK, json!({})),
        ("theme.resolver.json", resolver),
    ];
    if !check {
        fs::create_dir_all(root)?;
        let staging = tempfile::tempdir_in(root)?;
        for (name, doc) in &files {
            fs::write(staging.path().join(name), format!("{doc:#}\n"))?;
        }
        fs::rename(staging.path(), &dir)?;
    }
    let changes: Vec<_> = files
        .iter()
        .map(|(name, doc)| json!({"file":dir.join(name),"after":doc}))
        .collect();
    Ok(json!({"check":check,"changes":changes}))
}

fn pair(input: &str) -> Result<(&str, &str)> {
    input
        .split_once('=')
        .filter(|(k, v)| !k.is_empty() && !v.is_empty())
        .context("expected NAME=VALUE")
}

fn value(raw: &str, kind: Option<&str>, tokens: &TokenSet) -> Result<(String, Value)> {
    let parsed: Value = serde_json::from_str(raw).unwrap_or_else(|_| json!(raw));
    if let Some(target) = parsed.as_str().and_then(token_ref) {
        let actual = tokens
            .kind_of(target)?
            .context("alias target has no type")?;
        ensure!(
            kind.is_none_or(|k| k == actual),
            "alias target is a {actual}"
        );
        return Ok((actual, parsed));
    }
    let kind = kind.unwrap_or(if systems_core::tokens::parse_dimension(&parsed).is_ok() {
        "dimension"
    } else {
        "color"
    });
    let v = match kind {
        "dimension" if parsed.is_number() => json!({"value":parsed,"unit":"px"}),
        "color" if parsed.is_string() => systems_core::import::dtcg_space_color(
            &systems_core::tokens::parse_space_color(&parsed).map_err(anyhow::Error::msg)?,
        ),
        _ => parsed,
    };
    Ok((kind.into(), v))
}

fn edit(root: &Path, system: &ModeSystem, command: &Tokens) -> Result<Plan> {
    let tokens = system.default_tokens();
    let plan = |change| Plan::prepare(root, [change]).map_err(anyhow::Error::msg);
    match command {
        Tokens::Create { token, kind, file } => {
            let (path, raw) = pair(token)?;
            ensure!(
                !system.every_token(&tokens).any(|t| t.path == path),
                "token {path} already exists"
            );
            let (kind, value) = value(raw, kind.as_deref(), &tokens)?;
            let file = file.as_deref().unwrap_or(BASE);
            plan(Change::Create {
                file,
                path,
                kind: &kind,
                value,
            })
        }
        Tokens::Set { token } => {
            let (path, raw) = pair(token)?;
            let base = system
                .set_tokens()
                .filter(|t| t.path == path)
                .last()
                .with_context(|| format!("no base token {path}"))?;
            let file = base
                .file
                .strip_prefix(root.join("tokens"))
                .context("token is outside tokens/")?
                .to_str()
                .context("invalid token file name")?;
            let (_, value) = value(raw, tokens.kind_of(path)?.as_deref(), &tokens)?;
            plan(Change::Set { file, path, value })
        }
        Tokens::SetMode {
            path,
            mode,
            value: raw,
            file,
        } => {
            let (collection, mode) = pair(mode)?;
            let named = system
                .named(&Modes::from([(collection.into(), mode.into())]))
                .map_err(anyhow::Error::msg)?;
            let (collection, mode) = named.iter().next().unwrap();
            let selected = system.tokens(&named);
            let (_, value) = value(raw, selected.kind_of(path)?.as_deref(), &selected)?;
            let existing = system
                .value_in(path, collection, mode)
                .and_then(|t| t.file.file_name())
                .and_then(|f| f.to_str());
            let file = file.as_deref().or(existing).unwrap_or(DARK);
            plan(Change::SetMode {
                file,
                collection,
                mode,
                path,
                value,
            })
        }
        _ => bail!("expected a token edit"),
    }
}

fn finish(plan: Plan, check: bool, warnings: Vec<String>) -> Result<Value> {
    let mut changes = Vec::new();
    for (file, before, after) in plan.changes() {
        let mut change = json!({"file":Path::new("tokens").join(file)});
        if check {
            change["before"] = before
                .map(serde_json::from_slice)
                .transpose()?
                .unwrap_or(Value::Null);
            change["after"] = serde_json::from_slice(after)?;
        }
        changes.push(change);
    }
    if !check {
        plan.apply()?;
    }
    Ok(json!({"check":check,"changes":changes,"warnings":warnings}))
}
