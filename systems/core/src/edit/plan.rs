//! Preview and commit edits to a standalone library. All paths inside a
//! snapshot are relative to tokens/, including references in the resolver.

use super::{problem, put, validate_name};
use crate::modes::{ModeSystem, Modes, RESOLVER_SUFFIX, aliases, load_with, referenced_files};
use crate::paths::tidy;
use crate::tokens::{KINDS, TokenSet, token_ref};
use serde_json::{Value as Json, json};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// File names are direct children of tokens/. Values are DTCG values.
/// For a mode override, target the file that defines that context.
pub enum Change<'a> {
    Create {
        file: &'a str,
        path: &'a str,
        kind: &'a str,
        value: Json,
    },
    Set {
        file: &'a str,
        path: &'a str,
        value: Json,
    },
    /// Change an override in a file dedicated to this mode.
    SetMode {
        file: &'a str,
        collection: &'a str,
        mode: &'a str,
        path: &'a str,
        value: Json,
    },
    Import {
        file: &'a str,
        document: Json,
        overwrite: bool,
    },
}

pub(crate) type Snapshot = BTreeMap<PathBuf, Vec<u8>>;
type Documents = BTreeMap<PathBuf, Json>;

/// An immutable preview. Applying consumes the plan and checks for other edits.
#[derive(Debug)]
pub struct Plan {
    root: PathBuf,
    before: Snapshot,
    writes: Snapshot,
}

pub(crate) fn snapshot(root: &Path) -> io::Result<Snapshot> {
    match fs::symlink_metadata(root.join("screens.json")) {
        Ok(_) => return Err(io::Error::other("use Screens to edit a Screens project")),
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    let dir = root.join("tokens");
    if !fs::symlink_metadata(&dir)?.is_dir() {
        return Err(io::Error::other("expected a local tokens directory"));
    }
    let mut files = Snapshot::new();
    for entry in fs::read_dir(&dir)? {
        let entry = entry?;
        let name = entry.file_name();
        let text = name.to_string_lossy();
        if !text.ends_with(".tokens.json") && !text.ends_with(RESOLVER_SUFFIX) {
            continue;
        }
        if !entry.file_type()?.is_file() {
            return Err(io::Error::other(format!("{text} must be a regular file")));
        }
        files.insert(name.into(), fs::read(entry.path())?);
    }
    Ok(files)
}

fn edit(docs: &mut Documents, change: Change<'_>) -> Result<PathBuf, String> {
    let file = match &change {
        Change::Create { file, .. }
        | Change::Set { file, .. }
        | Change::SetMode { file, .. }
        | Change::Import { file, .. } => *file,
    };
    if !file.ends_with(".tokens.json") || file.contains(['/', '\\', ':', '\0']) {
        return Err(format!("expected a .tokens.json file name, got `{file}`"));
    }
    let file = PathBuf::from(file);
    if let Change::Import {
        document,
        overwrite,
        ..
    } = change
    {
        if docs.contains_key(&file) && !overwrite {
            return Err(format!(
                "{} already exists; review before overwriting",
                file.display()
            ));
        }
        let mut tokens = TokenSet::default();
        tokens
            .add_document(&document, &file)
            .map_err(|e| e.to_string())?;
        if tokens.tokens.is_empty() {
            return Err(format!("{} contains no tokens", file.display()));
        }
        docs.insert(file.clone(), document);
        return Ok(file);
    }
    let (path, kind, value) = match change {
        Change::Create {
            path, kind, value, ..
        } => (path, Some(kind), value),
        Change::Set { path, value, .. } => (path, None, value),
        Change::SetMode {
            collection,
            mode,
            path,
            value,
            ..
        } => {
            let kind = mode_target(docs, &file, collection, mode, path)?;
            let doc = docs.get_mut(&file).ok_or("missing mode source")?;
            if let Some(node) = path
                .split('.')
                .try_fold(&*doc, |group, part| group.get(part))
                && node.get("$value").is_none()
            {
                return Err(format!("`{path}` is a group"));
            }
            put(doc, path, &file, Some(&kind), value)?;
            let after = resolve(docs, &BTreeSet::new())?;
            if !after
                .value_in(path, collection, mode)
                .is_some_and(|t| t.file == file)
            {
                return Err(format!("another source overrides `{path}` in `{mode}`"));
            }
            return Ok(file);
        }
        Change::Import { .. } => unreachable!(),
    };
    validate_name(path)?;
    let doc = docs.entry(file.clone()).or_insert_with(|| json!({}));
    let existing = path
        .split('.')
        .try_fold(&*doc, |group, part| group.get(part));
    match kind {
        Some(_) if existing.is_some() => return Err(format!("`{path}` already exists")),
        Some(k) if !KINDS.contains(&k) => return Err(format!("unknown type `{k}`")),
        None if existing.and_then(|t| t.get("$value")).is_none() => {
            return Err(format!("no token `{path}` in {}", file.display()));
        }
        _ => {}
    }
    put(doc, path, &file, kind, value)?;
    Ok(file)
}

/// A mode-specific edit must not change the base or another context.
fn mode_target(
    docs: &Documents,
    file: &Path,
    collection: &str,
    mode: &str,
    path: &str,
) -> Result<String, String> {
    validate_name(path)?;
    let system = resolve(docs, &BTreeSet::new())?;
    let resolver = docs
        .iter()
        .find(|(p, _)| p.to_string_lossy().ends_with(RESOLVER_SUFFIX))
        .map(|(_, doc)| doc)
        .ok_or("a mode edit needs a resolver")?;
    let count = |doc: &Json| {
        referenced_files(doc)
            .into_iter()
            .filter(|name| tidy(Path::new(name)) == file)
            .count()
    };
    let sources = &resolver["modifiers"][collection]["contexts"][mode];
    if !system
        .collection(collection)
        .is_some_and(|c| c.modes.iter().any(|m| m == mode))
        || count(sources) != 1
        || count(resolver) != 1
        || !sources.as_array().is_some_and(|list| {
            list.iter().any(|source| {
                source["$ref"]
                    .as_str()
                    .is_some_and(|name| tidy(Path::new(name)) == file)
            })
        })
    {
        return Err(format!(
            "{} must be a dedicated source for {collection}={mode}",
            file.display()
        ));
    }
    if let Some(token) = system.value_in(path, collection, mode)
        && token.file != file
    {
        return Err(format!("`{path}` is set by a different source in `{mode}`"));
    }
    let tokens = system.tokens(&Modes::from([(collection.into(), mode.into())]));
    tokens
        .kind_of(path)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("`{path}` has no type"))
}

pub(crate) fn resolve(docs: &Documents, changed: &BTreeSet<PathBuf>) -> Result<ModeSystem, String> {
    let mut resolvers = docs
        .keys()
        .filter(|f| f.to_string_lossy().ends_with(RESOLVER_SUFFIX));
    if let Some(file) = resolvers.next() {
        if resolvers.next().is_some() {
            return Err("a library can only have one resolver".into());
        }
        let loaded = load_with(file, "breakpoint", docs.clone().into_iter().collect(), true)
            .map_err(|e| e.join("\n"))?;
        if let Some(unused) = changed.difference(&loaded.files).next() {
            return Err(format!(
                "{} is not listed in the resolver",
                unused.display()
            ));
        }
        return Ok(loaded.system);
    }
    let mut tokens = TokenSet::default();
    for (file, doc) in docs {
        tokens.add_document(doc, file).map_err(|e| e.to_string())?;
    }
    let mut system = ModeSystem::default();
    system.put_over(tokens);
    Ok(system)
}

pub(crate) fn combinations(system: &ModeSystem) -> Result<Vec<Modes>, String> {
    let mut choices = vec![Modes::new()];
    for c in &system.collections {
        // Do not silently skip cross-collection interactions in large libraries.
        if choices.len().saturating_mul(c.modes.len()) > 256 {
            return Err("edit preview supports up to 256 mode combinations".into());
        }
        let mut next = Vec::new();
        for choice in choices {
            for mode in &c.modes {
                let mut selected = choice.clone();
                selected.insert(c.name.clone(), mode.clone());
                next.push(selected);
            }
        }
        choices = next;
    }
    Ok(choices)
}

/// Check token values, aliases and types across all supported mode combinations.
pub fn validate(system: &ModeSystem) -> Result<(), String> {
    let choices = combinations(system)?;
    let mut kinds = BTreeMap::new();
    for choice in choices {
        let tokens = system.tokens(&choice);
        for (path, token) in &tokens.tokens {
            let error = |why: String| format!("`{path}` in {choice:?}: {why}");
            if token.value.is_null() {
                return Err(error("missing value".into()));
            }
            if let Some(why) = problem(&tokens, path) {
                return Err(error(why));
            }
            for target in aliases(&token.value) {
                tokens.resolve(target).map_err(|e| error(e.to_string()))?;
            }
            let kind = tokens.kind_of(path).map_err(|e| error(e.to_string()))?;
            if let Some(target) = token.value.as_str().and_then(token_ref)
                && let Some(theirs) = tokens.kind_of(target).map_err(|e| error(e.to_string()))?
                && kind.as_ref().is_some_and(|k| *k != theirs)
            {
                return Err(error(format!("`{target}` is a {theirs}")));
            }
            if let Some(kind) = kind
                && kinds.entry(path.clone()).or_insert_with(|| kind.clone()) != &kind
            {
                return Err(error("type changes between modes".into()));
            }
        }
    }
    Ok(())
}

impl Plan {
    /// Validate the entire batch in memory, including aliases between files.
    pub fn prepare<'a>(
        root: &Path,
        changes: impl IntoIterator<Item = Change<'a>>,
    ) -> Result<Self, String> {
        let root = root.canonicalize().map_err(|e| e.to_string())?;
        let before = snapshot(&root).map_err(|e| e.to_string())?;
        let mut docs = Documents::new();
        for (file, bytes) in &before {
            let doc =
                serde_json::from_slice(bytes).map_err(|e| format!("{}: {e}", file.display()))?;
            docs.insert(file.clone(), doc);
        }
        let mut changed = BTreeSet::new();
        for change in changes {
            changed.insert(edit(&mut docs, change)?);
        }
        validate(&resolve(&docs, &changed)?)?;
        let mut writes = Snapshot::new();
        for file in changed {
            let mut bytes = serde_json::to_vec_pretty(&docs[&file]).map_err(|e| e.to_string())?;
            bytes.push(b'\n');
            if before.get(&file) != Some(&bytes) {
                writes.insert(file, bytes);
            }
        }
        Ok(Self {
            root,
            before,
            writes,
        })
    }

    /// Relative file name, previous bytes if present, and proposed bytes.
    pub fn changes(&self) -> impl Iterator<Item = (&Path, Option<&[u8]>, &[u8])> {
        self.writes.iter().map(|(file, bytes)| {
            (
                file.as_path(),
                self.before.get(file).map(Vec::as_slice),
                bytes.as_slice(),
            )
        })
    }

    pub fn apply(self) -> io::Result<()> {
        self.commit(write)
    }

    fn commit(self, save: impl Fn(&Path, &[u8], bool) -> io::Result<()>) -> io::Result<()> {
        if snapshot(&self.root)? != self.before {
            return Err(io::Error::other(
                "library changed since preview; prepare the edit again",
            ));
        }
        save_files(&self.root.join("tokens"), &self.before, &self.writes, save)
    }
}

/// Replace a batch and attempt to restore the original files on failure.
pub(crate) fn save_files(
    dir: &Path,
    before: &Snapshot,
    writes: &Snapshot,
    save: impl Fn(&Path, &[u8], bool) -> io::Result<()>,
) -> io::Result<()> {
    let mut saved = Vec::new();
    for (file, bytes) in writes {
        if let Err(e) = save(&dir.join(file), bytes, before.contains_key(file)) {
            let mut errors = vec![format!("{}: {e}", file.display())];
            for prior in saved.into_iter().rev() {
                let path = dir.join(prior);
                let restore = match before.get(prior) {
                    Some(old) => write(&path, old, true),
                    None => fs::remove_file(&path),
                };
                if let Err(e) = restore {
                    errors.push(format!("could not restore {}: {e}", path.display()));
                }
            }
            return Err(io::Error::other(errors.join("\n")));
        }
        saved.push(file);
    }
    Ok(())
}

pub(crate) fn write(path: &Path, bytes: &[u8], replace: bool) -> io::Result<()> {
    let mut options = tempfile::Builder::new();
    // Temporary files are private by default. Give new files the usual access.
    #[cfg(unix)]
    options.permissions(std::os::unix::fs::PermissionsExt::from_mode(0o666));
    let mut temp = options.tempfile_in(path.parent().expect("file has a parent"))?;
    temp.write_all(bytes)?;
    if replace {
        temp.as_file()
            .set_permissions(fs::metadata(path)?.permissions())?;
        temp.persist(path)?;
    } else {
        temp.persist_noclobber(path)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failure_restores_original_bytes_and_removes_new_files() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("tokens");
        fs::create_dir(&dir).unwrap();
        let original = r#"{"a":{"$type":"number","$value":1}}"#;
        fs::write(dir.join("a.tokens.json"), original).unwrap();
        let changes =
            ["a.tokens.json", "b.tokens.json", "c.tokens.json"].map(|file| Change::Import {
                file,
                document: json!({file.split('.').next().unwrap():{"$type":"number","$value":2}}),
                overwrite: true,
            });
        let plan = Plan::prepare(root.path(), changes).unwrap();
        let result = plan.commit(|path, bytes, replace| {
            if path.ends_with("c.tokens.json") {
                assert!(dir.join("b.tokens.json").exists());
                return Err(io::Error::other("simulated failure"));
            }
            write(path, bytes, replace)
        });
        assert!(
            result
                .unwrap_err()
                .to_string()
                .contains("simulated failure")
        );
        assert_eq!(
            fs::read_to_string(dir.join("a.tokens.json")).unwrap(),
            original
        );
        assert_eq!(fs::read_dir(dir).unwrap().count(), 1);
    }
}
