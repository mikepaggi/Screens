//! Plan every output before committing changes to a standalone library's dist/.
use crate::edit::{
    plan::{self, Snapshot},
    validate,
};
use crate::modes::{ModeSystem, Modes, RESOLVER_SUFFIX};
use crate::tokens::TokenSet;
use anyhow::{Context, Error, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io,
    path::{Path, PathBuf},
};

pub mod declarations;
mod render;

const DEFAULT: &str = "systems.build.json";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Config {
    version: u32,
    resolver: Option<String>,
    files: Option<Vec<String>>,
    targets: Vec<Target>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Target {
    name: String,
    format: Format,
    file: String,
    #[serde(default)]
    modes: Modes,
    #[serde(default)]
    include: Vec<String>,
    #[serde(default)]
    prefix: String,
    naming: Option<Naming>,
    #[serde(default)]
    aliases: Aliases,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Format {
    Css,
    Json,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Naming {
    Path,
    Kebab,
    Snake,
}

#[derive(Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Aliases {
    #[default]
    Resolve,
    Preserve,
}

fn config(root: &Path, name: Option<&str>) -> Result<Config> {
    let file = name.unwrap_or(DEFAULT);
    ensure!(
        file.ends_with(".json") && !file.contains(['/', '\\', ':']),
        "expected a JSON config filename in the library root"
    );
    let path = root.join(file);
    match fs::symlink_metadata(&path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound && name.is_none() => {
            Ok(serde_json::from_value(serde_json::json!({
                "version":1,"targets":[{"name":"default","format":"json","file":"dist/tokens.json"}]
            }))?)
        }
        metadata => {
            ensure!(
                metadata
                    .with_context(|| format!("opening {file}"))?
                    .is_file(),
                "{file} must be a regular file"
            );
            Ok(serde_json::from_slice(&fs::read(path)?)
                .with_context(|| format!("reading {file}"))?)
        }
    }
}

fn source<'a>(name: &'a str, suffix: &str, inputs: &Snapshot) -> Result<&'a Path> {
    let file = name
        .strip_prefix("tokens/")
        .context("expected a path under tokens/")?;
    ensure!(
        file.ends_with(suffix)
            && !file.contains(['/', '\\', ':'])
            && inputs.contains_key(Path::new(file)),
        "expected an existing tokens/*{suffix} source, got {name}"
    );
    Ok(Path::new(file))
}

fn load(cfg: &Config, inputs: &Snapshot) -> Result<ModeSystem> {
    if let Some(files) = &cfg.files {
        ensure!(
            cfg.resolver.is_none() && !files.is_empty(),
            "choose a resolver or a nonempty files list"
        );
        let mut tokens = TokenSet::default();
        for name in files {
            let file = source(name, ".tokens.json", inputs)?;
            let doc = serde_json::from_slice(&inputs[file]).with_context(|| name.clone())?;
            tokens.add_document(&doc, file)?;
        }
        let mut system = ModeSystem::default();
        system.put_over(tokens);
        return Ok(system);
    }
    let resolver = cfg
        .resolver
        .as_deref()
        .map(|s| source(s, RESOLVER_SUFFIX, inputs))
        .transpose()?;
    let mut docs = BTreeMap::new();
    for (file, bytes) in inputs {
        if file.to_string_lossy().ends_with(RESOLVER_SUFFIX) && resolver.is_some_and(|r| r != file)
        {
            continue;
        }
        docs.insert(
            file.clone(),
            serde_json::from_slice(bytes).with_context(|| file.display().to_string())?,
        );
    }
    plan::resolve(&docs, &BTreeSet::new()).map_err(Error::msg)
}

fn identifier(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}

fn destination(target: &Target) -> Result<()> {
    let extension = match target.format {
        Format::Css => ".css",
        Format::Json => ".json",
    };
    let stem = target
        .file
        .strip_prefix("dist/")
        .and_then(|s| s.strip_suffix(extension));
    ensure!(
        stem.is_some_and(|s| s.split('/').all(identifier)),
        "expected dist/ followed by simple directory and file names ending in {extension}, got {}",
        target.file
    );
    Ok(())
}

// Check every existing parent, including dangling links, before creating anything.
fn existing(root: &Path, file: &Path) -> Result<Option<Vec<u8>>> {
    let mut path = root.to_owned();
    for part in file {
        path.push(part);
        let meta = match fs::symlink_metadata(&path) {
            Ok(meta) => meta,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e.into()),
        };
        if path == root.join(file) {
            ensure!(
                meta.is_file(),
                "expected regular output file {}",
                path.display()
            );
            return Ok(Some(fs::read(path)?));
        }
        ensure!(meta.is_dir(), "expected local directory {}", path.display());
    }
    unreachable!("destination has at least two components")
}

/// Exact UTF-8 output including its trailing newline, even for unchanged files.
#[derive(Debug, Serialize, PartialEq)]
pub struct Output {
    pub target: String,
    pub file: String,
    pub content: String,
    pub changed: bool,
}

/// Build all targets or one named target. Preview never creates directories.
/// Validate the complete configuration before writing any selected output.
pub fn build(
    root: &Path,
    config_name: Option<&str>,
    target: Option<&str>,
    check: bool,
) -> Result<Vec<Output>> {
    let root = root.canonicalize()?;
    let inputs = plan::snapshot(&root)?;
    let cfg = config(&root, config_name)?;
    ensure!(cfg.version == 1, "expected build configuration version 1");
    ensure!(!cfg.targets.is_empty(), "expected at least one target");
    let system = load(&cfg, &inputs)?;
    validate(&system).map_err(Error::msg)?;
    let mut names = BTreeSet::new();
    let mut paths = BTreeSet::new();
    let mut outputs = Vec::new();
    let mut before = Snapshot::new();
    let mut writes = Snapshot::new();
    for spec in cfg.targets {
        ensure!(
            identifier(&spec.name) && names.insert(spec.name.clone()),
            "invalid or duplicate target {}",
            spec.name
        );
        destination(&spec)?;
        ensure!(
            paths.insert(spec.file.to_ascii_lowercase()),
            "conflicting output {}",
            spec.file
        );
        let modes = system.named(&spec.modes).map_err(Error::msg)?;
        ensure!(modes.len() == spec.modes.len(), "duplicate mode collection");
        let content = spec
            .render(&system.tokens(&modes))
            .with_context(|| format!("target {}", spec.name))?;
        let path = PathBuf::from(&spec.file);
        let old = existing(&root, &path)?;
        if target.is_some_and(|t| t != spec.name) {
            continue;
        }
        let changed = old.as_deref() != Some(content.as_bytes());
        if changed {
            if let Some(bytes) = old {
                before.insert(path.clone(), bytes);
            }
            writes.insert(path, content.as_bytes().to_vec());
        }
        outputs.push(Output {
            target: spec.name,
            file: spec.file,
            content,
            changed,
        });
    }
    if outputs.is_empty() {
        bail!("unknown target {}", target.unwrap_or_default())
    }
    if !check && !writes.is_empty() {
        for path in writes.keys() {
            fs::create_dir_all(root.join(path).parent().unwrap())?;
        }
        plan::save_files(&root, &before, &writes, plan::write)?;
    }
    Ok(outputs)
}
