//! Importing an existing design system's tokens into a project.
//! DTCG JSON (Figma variables, Tokens Studio, Style Dictionary exports) is used
//! as-is; CSS custom properties are converted. Scopes the source states in its
//! own way (Figma variable scopes, Tailwind's theme namespaces) are written as
//! Screens scopes, so the file says what they are for instead of its names.

use crate::modes::{RESOLVER_SUFFIX, tidy};
use crate::project::{Project, rel, to_canonical_json};
use crate::tokens::TokenSet;
use serde_json::{Value as Json, json};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

mod changes;
mod project_dark;
mod source;
use changes::Replaced;
pub use changes::{Changes, TokenChange};
use project_dark::project_dark;
pub(crate) use source::record;
pub(crate) use systems_core::import::{
    ConversionError, DarkValues, GUIDE, convert, convert_together, dark_values, drop_missing,
    is_css, looks_like_tokens, paths, strip_css_comments,
};
pub use systems_core::import::{
    Converted, Source, css_to_dtcg, dtcg_color, dtcg_space_color, figma_scopes, tailwind_scopes,
};
use systems_core::import::{NO_CHANGE, convert_parts, keep_same, token_set};

impl From<ConversionError> for ImportError {
    fn from(error: ConversionError) -> Self {
        Self::Invalid(error.0)
    }
}

#[derive(Debug)]
pub struct ImportReport {
    pub written: PathBuf,
    pub tokens: usize,
    /// Declarations that could not be converted and tokens that could not be
    /// used, with the reason.
    pub skipped: Vec<String>,
    /// The resolver file the tokens were added to, when the project has token
    /// collections and did not use the file yet.
    pub listed_in: Option<PathBuf>,
    /// The values for a dark theme, when the file has them.
    pub dark: Option<DarkMode>,
    /// The tokens whose value in dark mode stays the project's own, as the files
    /// don't say what it is in a dark theme.
    pub keeps_dark: Vec<String>,
    /// What it does to the tokens that were there, when it replaces a file.
    pub changes: Option<Changes>,
}

/// What to do with a file that is there already.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Replace {
    /// Write nothing, and only say what would change.
    Check,
    /// Replace it, unless that loses changes made since it was imported.
    #[default]
    Safely,
    /// Replace it in any case.
    Always,
}

#[derive(Debug, thiserror::Error)]
pub enum ImportError {
    #[error("{0}")]
    Invalid(String),
    /// Importing would lose changes that aren't in the source.
    #[error("{}", .0.refusal())]
    LosesEdits(Box<Changes>),
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

/// Imports files as `tokens/<name>.tokens.json`. One file gives its own name
/// when there is none. The tokens of several are saved together.
pub fn import_tokens(
    files: &[PathBuf],
    name: Option<&str>,
    project_root: &Path,
    replace: Replace,
) -> Result<ImportReport, ImportError> {
    let sources = read_sources(files, &[])?;
    let name = saved_name(&sources, name)?;
    import_sources(&name, &sources, project_root, replace)
}

/// Reads the files to import. Those of a `dark` theme give the values of a mode.
pub fn read_sources(files: &[PathBuf], dark: &[PathBuf]) -> Result<Vec<Source>, ImportError> {
    let read = |file: &PathBuf, dark: bool| {
        let text = std::fs::read_to_string(file)
            .map_err(|e| ImportError::Invalid(format!("{}: {e}", file.display())))?;
        let name = file.file_name().and_then(|n| n.to_str());
        Ok(Source {
            name: name.unwrap_or("imported").to_owned(),
            text,
            path: Some(file.clone()),
            dark,
        })
    };
    let light = files.iter().map(|f| read(f, false));
    light.chain(dark.iter().map(|f| read(f, true))).collect()
}

/// What the tokens of some files are saved as: `name`, or that of the only file.
pub fn saved_name(sources: &[Source], name: Option<&str>) -> Result<String, ImportError> {
    let invalid = |e: &str| Err(ImportError::Invalid(e.into()));
    match (name, sources) {
        (_, []) => invalid("no file to import"),
        (None, [file]) => Ok(stem(&file.name).to_owned()),
        (None, _) => invalid("several files need a name to be saved under"),
        (Some(name), _) => {
            let name = stem(name);
            let plain = |c: char| c.is_ascii_alphanumeric() || "-_".contains(c);
            match !name.is_empty() && name.chars().all(plain) {
                true => Ok(name.to_owned()),
                false => invalid("a name can have letters, digits, `-` and `_`"),
            }
        }
    }
}

/// The files that importing one called `name` can write.
pub fn imported_files(project: &Project, name: &str) -> Vec<PathBuf> {
    let base = imported_file(name, &project.root);
    let dark = DarkPlace::find(project, stem(name));
    let resolver = project.modes.file.as_ref().map(|f| project.root.join(f));
    let mut files = vec![base];
    files.extend(resolver.or(dark.as_ref().ok().map(|d| d.resolver.clone())));
    files.extend(dark.ok().map(|d| d.file));
    files
}

/// The file that dark values saved under `stem` go in, whether or not it is there.
pub(crate) fn dark_file(project: &Project, stem: &str) -> Result<PathBuf, &'static str> {
    DarkPlace::find(project, stem).map(|place| place.file)
}

/// The file with the tokens of one called `name`, replacing what is there.
pub fn imported_file(name: &str, project_root: &Path) -> PathBuf {
    let file = format!("{}.tokens.json", stem(name));
    project_root.join("tokens").join(file)
}

/// Like [`import_tokens`], for the text of a file called `name`.
pub fn import_text(
    name: &str,
    text: &str,
    project_root: &Path,
) -> Result<ImportReport, ImportError> {
    let source = Source {
        name: name.to_owned(),
        text: text.to_owned(),
        path: None,
        dark: false,
    };
    import_sources(stem(name), &[source], project_root, Replace::default())
}

/// Imports the text of files, saved as `name`. Also writes the project's
/// resolver file, when that has to list the new one or gets the dark values.
pub fn import_sources(
    name: &str,
    sources: &[Source],
    project_root: &Path,
    replace: Replace,
) -> Result<ImportReport, ImportError> {
    let (dark_files, light_files): (Vec<Source>, Vec<Source>) =
        sources.iter().cloned().partition(|s| s.dark);
    let mut converted = convert_parts(&light_files, &dark_files)?;
    if is_css(&sources[0].name) {
        drop_missing(&mut [&mut converted], &kept_paths(project_root, name)?);
    }
    let has_dark = project_dark(project_root, name)?;
    keep_same(&mut converted, &has_dark)?;
    if converted.dark.is_none() && !dark_files.is_empty() {
        converted.skipped.push(NO_CHANGE.into());
    }
    let Converted {
        mut doc,
        mut dark,
        dark_from,
        mut skipped,
        ..
    } = converted;
    let mut set = TokenSet::default();
    let count = set
        .add_document(&doc, Path::new(name))
        .map_err(|e| ImportError::Invalid(e.to_string()))?;
    let dark_paths: BTreeSet<String> = match &dark {
        Some(dark) => token_set(dark, name)?.tokens.into_keys().collect(),
        None => BTreeSet::new(),
    };
    let written = imported_file(name, project_root);
    let changes = match written.is_file() {
        true => Some(changes_to(project_root, name, &written, &doc, &dark)?),
        false => None,
    };
    let write = replace != Replace::Check;
    if replace == Replace::Safely
        && let Some(changes) = changes.as_ref().filter(|c| c.loses_edits())
    {
        return Err(ImportError::LosesEdits(Box::new(changes.clone())));
    }
    record(&mut doc, &light_files, project_root);
    if let Some(dark) = &mut dark {
        // CSS has both themes in the same files.
        let from = match dark_files.is_empty() {
            true => &light_files,
            false => &dark_files,
        };
        record(dark, from, project_root);
    }
    let mut listed_in = None;
    if write {
        std::fs::create_dir_all(project_root.join("tokens"))?;
        std::fs::write(&written, to_canonical_json(&doc))?;
        listed_in = list_in_resolver(project_root, &written)?;
    }
    let dark = match dark {
        Some(doc) => match add_dark(project_root, stem(name), &doc, dark_from, write)? {
            Ok(mode) => {
                listed_in = listed_in.or(mode.changed_resolver.then(|| mode.resolver.clone()));
                Some(mode)
            }
            Err(reason) => {
                skipped.push(reason);
                None
            }
        },
        None => {
            if write {
                clear_dark(project_root, stem(name))?;
            }
            None
        }
    };
    let replaced = |path: &String| dark.is_some() && dark_paths.contains(path);
    let keeps_dark = has_dark
        .into_iter()
        .filter(|path| set.get(path).is_some() && !replaced(path))
        .collect();
    Ok(ImportReport {
        written,
        tokens: count,
        skipped,
        listed_in,
        dark,
        keeps_dark,
        changes,
    })
}

/// The tokens the project still has when an import called `name` replaces its
/// own files.
fn kept_paths(root: &Path, name: &str) -> Result<BTreeSet<String>, ImportError> {
    let project = Project::open(root).map_err(|e| ImportError::Invalid(e.to_string()))?;
    let replaced: Vec<PathBuf> = imported_files(&project, name)
        .iter()
        .map(|f| tidy(f))
        .collect();
    let kept = project
        .every_token()
        .filter(|t| !replaced.contains(&tidy(&t.file)));
    Ok(kept.map(|t| t.path.clone()).collect())
}

/// What saving `doc`, and `dark` as a mode, changes in the files there are.
fn changes_to(
    root: &Path,
    name: &str,
    base: &Path,
    doc: &Json,
    dark: &Option<Json>,
) -> Result<Changes, ImportError> {
    let project = Project::open(root).map_err(|e| ImportError::Invalid(e.to_string()))?;
    let mut files = vec![Replaced {
        file: base,
        mode: None,
        doc,
    }];
    let place = DarkPlace::find(&project, stem(name)).ok();
    let none = json!({});
    if let Some(place) = &place {
        files.push(Replaced {
            file: &place.file,
            mode: Some(&place.mode),
            doc: dark.as_ref().unwrap_or(&none),
        });
    }
    Ok(Changes::of(&project, &files))
}

/// The dark values of an import, as a mode.
#[derive(Debug)]
pub struct DarkMode {
    pub written: PathBuf,
    pub tokens: usize,
    pub collection: String,
    pub mode: String,
    /// Which selectors and the like they are from.
    pub from: Vec<String>,
    pub resolver: PathBuf,
    changed_resolver: bool,
}

/// Where a project keeps the dark values of an import.
struct DarkPlace {
    file: PathBuf,
    /// Not there yet when the project has none.
    resolver: PathBuf,
    collection: String,
    mode: String,
    /// The project has no collection for light and dark yet.
    new: bool,
}

impl DarkPlace {
    /// The project's collection with a light and a dark mode, or a new one. The
    /// error says why there can't be one.
    fn find(project: &Project, stem: &str) -> Result<DarkPlace, &'static str> {
        let dir = project.root.join("tokens");
        let resolver = match &project.modes.file {
            Some(file) => project.root.join(file),
            None if project.library.is_some() => {
                return Err("a project with a library gets its modes from there");
            }
            None if !project.manifest.tokens.is_empty() => {
                return Err("`screens.json` lists the token files, and no resolver file");
            }
            None if has_resolver(&dir) => return Err("the resolver file has errors"),
            None => dir.join("tokens.resolver.json"),
        };
        if !project.is_own(&resolver) {
            return Err("the resolver file is the library's, which is read-only");
        }
        let collections = &project.modes.collections;
        let there = dark_mode(project);
        let new = there.is_none();
        let (collection, mode) = match there {
            Some(found) => found,
            None => {
                let free = |name: &&str| collections.iter().all(|c| c.name != **name);
                let name = ["color-mode", "light-dark"].into_iter().find(free);
                let name = name.ok_or("its collections have no light and dark modes")?;
                (name.to_owned(), "dark".to_owned())
            }
        };
        let plain = |c: char| c.is_ascii_alphanumeric() || "-_".contains(c);
        let folder = match !collection.is_empty() && collection.chars().all(plain) {
            true => &collection,
            false => "color-mode",
        };
        Ok(DarkPlace {
            file: dir.join(folder).join(format!("{stem}-dark.tokens.json")),
            resolver,
            collection,
            mode,
            new,
        })
    }
}

/// The project's collection with a light and a dark mode, and that dark mode.
pub(crate) fn dark_mode(project: &Project) -> Option<(String, String)> {
    let named = |modes: &[String], name: &str| {
        let mut modes = modes.iter();
        modes.find(|m| m.eq_ignore_ascii_case(name)).cloned()
    };
    project.modes.settable().find_map(|c| {
        named(&c.modes, "light")?;
        Some((c.name.clone(), named(&c.modes, "dark")?))
    })
}

fn has_resolver(dir: &Path) -> bool {
    let files = std::fs::read_dir(dir).into_iter().flatten().flatten();
    let mut names = files.map(|f| f.file_name().to_string_lossy().into_owned());
    names.any(|n| n.ends_with(RESOLVER_SUFFIX))
}

/// Saves the dark values of the import called `stem` as a mode, in the
/// project's collection for light and dark. It gets one, and a resolver file,
/// when it has none. The inner error says why they were left out. Only tells
/// what it would do unless it is to `write`.
pub(crate) fn add_dark(
    root: &Path,
    stem: &str,
    dark: &Json,
    from: Vec<String>,
    write: bool,
) -> Result<Result<DarkMode, String>, ImportError> {
    let invalid = |e: String| ImportError::Invalid(e);
    let mut set = TokenSet::default();
    let tokens = set
        .add_document(dark, Path::new(stem))
        .map_err(|e| invalid(e.to_string()))?;
    let left_out = |why: &str| format!("dark values of {tokens} tokens: {why}");
    let project = Project::open(root).map_err(|e| invalid(e.to_string()))?;
    let place = match DarkPlace::find(&project, stem) {
        Ok(place) => place,
        Err(why) => return Ok(Err(left_out(why))),
    };
    let resolver = rel(root, &place.resolver);
    let mut doc: Json = match std::fs::read_to_string(&place.resolver) {
        Ok(text) => serde_json::from_str(&text).map_err(|e| invalid(format!("{resolver}: {e}")))?,
        Err(_) => {
            let sources = project.modes.sources.iter();
            let sources: Vec<Json> = sources
                .map(|s| json!({ "$ref": reference(&resolver, s) }))
                .collect();
            json!({
                "version": "2025.10",
                "sets": { "base": { "sources": sources } },
                "modifiers": {},
                "resolutionOrder": [{ "$ref": "#/sets/base" }]
            })
        }
    };
    let before = doc.clone();
    let source = json!({ "$ref": reference(&resolver, &rel(root, &place.file)) });
    if place.new {
        let Some(order) = doc["resolutionOrder"].as_array_mut() else {
            return Ok(Err(left_out("the resolver file has no `resolutionOrder`")));
        };
        // Before the others, so that what they change stays as it is.
        let first = order.iter().position(|e| {
            let to = e["$ref"].as_str().unwrap_or_default();
            to.starts_with("#/modifiers/") || e["type"] == "modifier"
        });
        let entry = json!({ "$ref": format!("#/modifiers/{}", place.collection) });
        order.insert(first.unwrap_or(order.len()), entry);
        if doc.get("modifiers").is_none() {
            doc["modifiers"] = json!({});
        }
        doc["modifiers"][&place.collection] = json!({
            "description": "Light or dark appearance",
            "contexts": { "light": [], "dark": [source] },
            "default": "light"
        });
    } else {
        let sources = doc
            .get_mut("modifiers")
            .and_then(|m| m.get_mut(&place.collection))
            .and_then(|c| c.get_mut("contexts"))
            .and_then(|c| c.get_mut(&place.mode))
            .and_then(Json::as_array_mut);
        let Some(sources) = sources else {
            return Ok(Err(left_out(
                "the collection is written inside `resolutionOrder`; add them there by hand",
            )));
        };
        if !sources.contains(&source) {
            sources.push(source);
        }
    }
    if write {
        if let Some(folder) = place.file.parent() {
            std::fs::create_dir_all(folder)?;
        }
        std::fs::write(&place.file, to_canonical_json(dark))?;
    }
    let changed_resolver = write && (doc != before || !place.resolver.exists());
    if changed_resolver {
        std::fs::write(&place.resolver, to_canonical_json(&doc))?;
    }
    Ok(Ok(DarkMode {
        written: place.file,
        tokens,
        collection: place.collection,
        mode: place.mode,
        from,
        resolver: place.resolver,
        changed_resolver,
    }))
}

/// Empties the dark values of an earlier import, when this one has none.
fn clear_dark(root: &Path, stem: &str) -> Result<(), ImportError> {
    let project = Project::open(root).map_err(|e| ImportError::Invalid(e.to_string()))?;
    if let Ok(place) = DarkPlace::find(&project, stem)
        && place.file.is_file()
    {
        std::fs::write(&place.file, to_canonical_json(&json!({})))?;
    }
    Ok(())
}

/// How the resolver file at `resolver` names a file. Both are paths in the
/// project; the resolver's folder may be any of its own.
fn reference(resolver: &str, file: &str) -> String {
    let up = "../".repeat(resolver.matches('/').count());
    match resolver.rsplit_once('/') {
        Some((dir, _)) => file
            .strip_prefix(&format!("{dir}/"))
            .map_or(format!("{up}{file}"), str::to_owned),
        None => file.to_owned(),
    }
}

/// The name an imported file's tokens are saved under, without its extension.
pub(crate) fn stem(name: &str) -> &str {
    name.trim_end_matches(".json")
        .trim_end_matches(".tokens")
        .trim_end_matches(".css")
}

/// With token collections, only files the resolver names load. Adds `file` to
/// its set of shared tokens: the last one before any collection, so that modes
/// still apply on top. Without such a set nothing changes, and validation
/// warns that the file is not used.
fn list_in_resolver(root: &Path, file: &Path) -> Result<Option<PathBuf>, ImportError> {
    let project = Project::open(root).map_err(|e| ImportError::Invalid(e.to_string()))?;
    let file = rel(root, file);
    let Some(resolver) = &project.modes.file else {
        return Ok(None);
    };
    if !project
        .load_diagnostics
        .iter()
        .any(|d| d.code == "token-unlisted" && d.file.as_ref() == Some(&file))
    {
        return Ok(None);
    }
    let path = root.join(resolver);
    // Validation says that the file is not used.
    if !project.is_own(&path) {
        return Ok(None);
    }
    let mut doc: Json = serde_json::from_str(&std::fs::read_to_string(&path)?)
        .map_err(|e| ImportError::Invalid(format!("{resolver}: {e}")))?;
    let set = doc["resolutionOrder"]
        .as_array()
        .into_iter()
        .flatten()
        .map_while(|entry| entry["$ref"].as_str()?.strip_prefix("#/sets/"))
        .last()
        .map(|name| format!("/sets/{name}/sources"));
    let Some(sources) = set
        .and_then(|s| doc.pointer_mut(&s))
        .and_then(Json::as_array_mut)
    else {
        return Ok(None);
    };
    sources.push(json!({ "$ref": reference(resolver, &file) }));
    std::fs::write(&path, to_canonical_json(&doc))?;
    Ok(Some(path))
}
