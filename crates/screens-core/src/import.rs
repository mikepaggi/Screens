//! Importing an existing design system's tokens into a project.
//! DTCG JSON (Figma variables, Tokens Studio, Style Dictionary exports) is used
//! as-is; CSS custom properties are converted. Scopes the source states in its
//! own way (Figma variable scopes, Tailwind's theme namespaces) are written as
//! Screens scopes, so the file says what they are for instead of its names.

use crate::color::Color;
use crate::colorspace::{ColorSpace, SpaceColor};
use crate::modes::{RESOLVER_SUFFIX, aliases, tidy};
use crate::project::{Project, rel, to_canonical_json};
use crate::tokens::{ROOT, SCOPES, SCOPES_KEY, TokenSet};
use serde_json::{Map, Value as Json, json};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

mod changes;
mod css;
mod dark_files;
mod missing;
mod older;
mod project_dark;
mod source;
use changes::Replaced;
pub use changes::{Changes, TokenChange};
use css::css_files_to_dtcg;
pub(crate) use css::strip_css_comments;
pub use css::{Converted, css_to_dtcg};
use dark_files::NO_CHANGE;
pub(crate) use dark_files::{DarkValues, dark_values};
pub(crate) use missing::{drop_missing, paths};
pub(crate) use older::looks_like_tokens;
use project_dark::{keep_same, project_dark};
pub(crate) use source::record;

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

/// A file to import.
#[derive(Clone, Debug)]
pub struct Source {
    pub name: String,
    pub text: String,
    /// Where it is, unless someone gave only its text.
    pub path: Option<PathBuf>,
    /// Its values are those of the dark theme.
    pub dark: bool,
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
    let mut converted = match (&light_files[..], &dark_files[..]) {
        ([], _) => {
            return Err(ImportError::Invalid(
                "a dark theme needs the light files too, to change their values".into(),
            ));
        }
        ([one], []) => convert(&one.name, &one.text)?,
        (several, []) => convert_together(several)?,
        (light, dark) => dark_files::convert_themes(light, dark)?,
    };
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

pub(crate) fn is_css(name: &str) -> bool {
    name.ends_with(".css")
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

/// The tokens in a file's text as a DTCG document, and what in it could not be
/// converted or used, with the reason. `name` tells CSS from DTCG JSON.
pub(crate) fn convert(name: &str, text: &str) -> Result<Converted, ImportError> {
    if is_css(name) {
        return Ok(convert_css(&[text]));
    }
    let (doc, gone) = read_json(name, text)?;
    finish(doc, gone, name, "")
}

fn convert_css(files: &[&str]) -> Converted {
    let mut css = css_files_to_dtcg(files);
    if files.iter().any(|text| text.contains("@theme")) {
        tailwind_scopes(&mut css.doc);
    }
    css
}

/// A JSON file's tokens as DTCG, and those that could not be converted, with
/// the reason.
fn read_json(name: &str, text: &str) -> Result<(Json, Vec<(String, String)>), ImportError> {
    let doc: Json =
        serde_json::from_str(text).map_err(|e| ImportError::Invalid(format!("{name}: {e}")))?;
    if has_key(&doc, "$value") {
        return Ok((doc, Vec::new()));
    }
    let (converted, gone) = older::to_dtcg(&doc);
    if converted == json!({}) && gone.is_empty() {
        return Err(ImportError::Invalid(format!(
            "{name}: this is not token JSON: nothing in it has a `$value`, or a `value` as in Style Dictionary's older format. See {GUIDE}"
        )));
    }
    Ok((converted, gone))
}

/// `theme` is for the reasons, such as ` (dark)`.
fn finish(
    mut doc: Json,
    gone: Vec<(String, String)>,
    name: &str,
    theme: &str,
) -> Result<Converted, ImportError> {
    figma_scopes(&mut doc);
    let why = drop_unusable(&mut doc, gone, name)?;
    let skipped = why
        .iter()
        .map(|(path, reason)| format!("{path}{theme}: {reason}"));
    Ok(Converted {
        doc,
        skipped: skipped.collect(),
        gone: why.into_keys().collect(),
        ..Converted::default()
    })
}

/// Like [`convert`], for the files of one design system. Where two have the
/// same token, the first one counts.
pub(crate) fn convert_together(sources: &[Source]) -> Result<Converted, ImportError> {
    if sources.iter().all(|s| is_css(&s.name)) {
        let files: Vec<&str> = sources.iter().map(|s| s.text.as_str()).collect();
        return Ok(convert_css(&files));
    }
    let (doc, gone, twice) = merged(sources)?;
    let mut converted = finish(doc, gone, "these files", "")?;
    converted.skipped.extend(twice);
    Ok(converted)
}

/// The tokens of JSON files in one document, those that could not be converted,
/// and what more than one file has.
#[allow(clippy::type_complexity)]
fn merged(sources: &[Source]) -> Result<(Json, Vec<(String, String)>, Vec<String>), ImportError> {
    let mut all = Map::new();
    let (mut gone, mut twice) = (Vec::new(), Vec::new());
    let mut clashed = Vec::new();
    for (i, Source { name, text, .. }) in sources.iter().enumerate() {
        if is_css(name) {
            return Err(ImportError::Invalid(format!(
                "{name}: CSS and JSON files can't be imported together"
            )));
        }
        let (mut doc, not_converted) = read_json(name, text)?;
        types_on_tokens(&mut doc, None);
        gone.extend(not_converted);
        if let Json::Object(doc) = doc {
            let before = twice.len();
            merge(&mut all, doc, "", name, &mut twice);
            if twice.len() > before {
                clashed.push(i);
            }
        }
    }
    if let Some(advice) = dark_files::advice(sources, &clashed) {
        twice.insert(0, advice);
    }
    Ok((Json::Object(all), gone, twice))
}

fn token_set(doc: &Json, name: &str) -> Result<TokenSet, ImportError> {
    let mut set = TokenSet::default();
    set.add_document(doc, Path::new(name))
        .map_err(|e| ImportError::Invalid(e.to_string()))?;
    Ok(set)
}

/// Moves a group's `$type` to its tokens, as another file can have the same
/// group with other types.
fn types_on_tokens(v: &mut Json, inherited: Option<&Json>) {
    let Json::Object(obj) = v else { return };
    if obj.contains_key("$value") {
        if let Some(kind) = inherited {
            obj.entry("$type").or_insert_with(|| kind.clone());
        }
        return;
    }
    let own = obj.shift_remove("$type");
    let kind = own.as_ref().or(inherited);
    for (_, child) in obj
        .iter_mut()
        .filter(|(k, _)| !k.starts_with('$') || *k == ROOT)
    {
        types_on_tokens(child, kind);
    }
}

fn merge(
    into: &mut Map<String, Json>,
    from: Map<String, Json>,
    prefix: &str,
    file: &str,
    skipped: &mut Vec<String>,
) {
    let is_token = |v: &Json| v.get("$value").is_some();
    for (key, new) in from {
        let path = format!("{prefix}{key}");
        match into.get_mut(&key) {
            None => {
                into.insert(key, new);
            }
            Some(there) if *there == new => {}
            Some(_) if key.starts_with('$') && key != ROOT => {}
            Some(Json::Object(there)) if !there.contains_key("$value") && !is_token(&new) => {
                if let Json::Object(new) = new {
                    merge(there, new, &format!("{path}."), file, skipped);
                }
            }
            Some(there) => skipped.push(match is_token(there) == is_token(&new) {
                true => format!("{path}: {file} has another value; the first file's is used"),
                false => format!("{path}: is both a token and a group; {file}'s is left out"),
            }),
        }
    }
}

/// What to do about a design system that has no file Screens can import.
pub(crate) const GUIDE: &str =
    "https://github.com/mikepaggi/Screens/blob/main/docs/importing-tokens.md";

/// Whether an object in a document, outside of lists, has a key.
fn has_key(doc: &Json, key: &str) -> bool {
    doc.as_object()
        .is_some_and(|o| o.contains_key(key) || o.values().any(|v| has_key(v, key)))
}

/// Takes out the tokens whose value Screens can't read, and those that refer to
/// one or to one that is `gone` already, and says why. Fails when none are left.
fn drop_unusable(
    doc: &mut Json,
    gone: Vec<(String, String)>,
    name: &str,
) -> Result<BTreeMap<String, String>, ImportError> {
    let set = token_set(doc, name)?;
    let mut why: BTreeMap<String, String> = set
        .tokens
        .keys()
        .filter_map(|path| Some((path.clone(), set.unusable(path)?)))
        .collect();
    for (path, reason) in gone {
        if !set.tokens.contains_key(&path) {
            why.insert(path, reason);
        }
    }
    // Until no token refers to one that is gone.
    loop {
        let more: Vec<_> = set
            .tokens
            .values()
            .filter(|t| !why.contains_key(&t.path))
            .filter_map(|t| {
                let gone = aliases(&t.value)
                    .into_iter()
                    .find(|a| why.contains_key(*a))?;
                Some((
                    t.path.clone(),
                    format!("refers to `{gone}`, which was skipped"),
                ))
            })
            .collect();
        if more.is_empty() {
            break;
        }
        why.extend(more);
    }
    if let Some((first, reason)) = why.first_key_value()
        && set.tokens.keys().all(|path| why.contains_key(path))
    {
        return Err(ImportError::Invalid(format!(
            "{name}: none of its tokens can be used. The first is {first}: {reason}. See {GUIDE}"
        )));
    }
    for path in why.keys() {
        take_out(doc, path);
    }
    Ok(why)
}

/// Removes a token from a document.
fn take_out(doc: &mut Json, path: &str) {
    let (group, last) = path.rsplit_once('.').unwrap_or(("", path));
    let group = group
        .split('.')
        .filter(|g| !g.is_empty())
        .try_fold(doc, |v, name| v.get_mut(name));
    if let Some(Json::Object(group)) = group {
        group.shift_remove(last);
    }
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

/// Adds Screens scopes to every token that has Figma variable scopes and no
/// Screens scopes yet. Figma's own data stays, as DTCG requires. Exports put
/// it under `com.figma.scopes` or `com.figma` → `scopes`.
pub fn figma_scopes(doc: &mut Json) {
    let Json::Object(obj) = doc else { return };
    if obj.contains_key("$value") {
        let ext = obj.get("$extensions");
        if ext.and_then(|e| e.get(SCOPES_KEY)).is_some() {
            return;
        }
        let figma = ext
            .and_then(|e| {
                e.get("com.figma.scopes")
                    .or_else(|| e.get("com.figma")?.get("scopes"))
            })
            .and_then(Json::as_array);
        let Some(figma) = figma else { return };
        let figma: Vec<&str> = figma.iter().filter_map(Json::as_str).collect();
        if figma.contains(&"ALL_SCOPES") {
            return;
        }
        let ours: Vec<&str> = SCOPES
            .iter()
            .filter(|s| s.figma.iter().any(|f| figma.contains(f)))
            .map(|s| s.name)
            .collect();
        if let Some(Json::Object(ext)) = obj.get_mut("$extensions") {
            ext.insert(SCOPES_KEY.into(), json!(ours));
        }
        return;
    }
    for (key, child) in obj.iter_mut() {
        if !key.starts_with('$') || key == ROOT {
            figma_scopes(child);
        }
    }
}

/// Tailwind v4 theme namespaces, and the scopes their tokens are for.
/// Colors (`--color-*`) suit every color field, so they need none.
const TAILWIND: &[(&str, &[&str])] = &[
    ("spacing", &["gap", "padding", "size"]),
    ("radius", &["radius"]),
    ("container", &["size"]),
    ("text", &["fontSize"]),
    ("leading", &["lineHeight"]),
    ("breakpoint", &[]),
];

/// Scopes a Tailwind `@theme`'s groups by namespace. A group whose tokens
/// don't all have the namespace's type is left alone: `--text-*` could be
/// colors in a theme of someone's own.
pub fn tailwind_scopes(doc: &mut Json) {
    fn kinds(v: &Json, out: &mut Vec<String>) {
        match v.get("$value") {
            Some(_) => out.push(
                v.get("$type")
                    .and_then(Json::as_str)
                    .unwrap_or("")
                    .to_owned(),
            ),
            None => v
                .as_object()
                .into_iter()
                .flatten()
                .for_each(|(_, c)| kinds(c, out)),
        }
    }
    /// `--text-xl--line-height` and the like sit among the font sizes, and are
    /// numbers for other fields.
    fn scope_numbers(group: &mut Map<String, Json>, path: &[&str]) {
        for (key, child) in group.iter_mut() {
            let path = [path, &[key.as_str()]].concat();
            match child {
                Json::Object(token) if token.get("$type").is_some_and(|t| t == "number") => {
                    let scopes: &[&str] = match path.ends_with(&["line", "height"]) {
                        true => &["lineHeight"],
                        false => &[],
                    };
                    token.insert("$extensions".into(), json!({ SCOPES_KEY: scopes }));
                }
                Json::Object(group) => scope_numbers(group, &path),
                _ => {}
            }
        }
    }
    let Json::Object(root) = doc else { return };
    for (namespace, scopes) in TAILWIND {
        let Some(Json::Object(group)) = root.get_mut(*namespace) else {
            continue;
        };
        let expected: Vec<&str> = SCOPES
            .iter()
            .filter(|s| scopes.contains(&s.name))
            .map(|s| s.kind)
            .chain((*namespace == "breakpoint").then_some("dimension"))
            .chain((*namespace == "text").then_some("number"))
            .collect();
        let mut found = Vec::new();
        kinds(&Json::Object(group.clone()), &mut found);
        if found.iter().any(|k| !expected.contains(&k.as_str())) {
            continue;
        }
        if *namespace == "text" {
            scope_numbers(group, &[]);
        }
        group.insert("$extensions".into(), json!({ SCOPES_KEY: scopes }));
    }
}

/// A DTCG color value in the space it was written in, with the sRGB `hex`
/// fallback the spec allows (gamut-mapped when the color is wider than sRGB).
pub fn dtcg_space_color(c: &SpaceColor) -> Json {
    if c.space == ColorSpace::Srgb {
        return dtcg_color(c.to_color());
    }
    let r = |v: f64| (v * 100000.0).round() / 100000.0;
    let hex = Color {
        a: 1.0,
        ..c.to_color()
    }
    .to_hex();
    let mut obj =
        json!({ "colorSpace": c.space.id(), "components": c.components.map(r), "hex": hex });
    if c.alpha < 1.0 {
        obj["alpha"] = json!(r(c.alpha));
    }
    obj
}

pub fn dtcg_color(c: Color) -> Json {
    let r4 = |v: f32| (v as f64 * 10000.0).round() / 10000.0;
    let mut obj = json!({ "colorSpace": "srgb", "components": [r4(c.r), r4(c.g), r4(c.b)], "hex": Color { a: 1.0, ..c }.to_hex() });
    if c.a < 1.0 {
        obj["alpha"] = json!(r4(c.a));
    }
    obj
}

#[cfg(test)]
mod tests {
    use super::*;

    fn css_to_dtcg(css: &str) -> (Json, Vec<String>) {
        let css = super::css_to_dtcg(css);
        (css.doc, css.skipped)
    }

    fn convert(name: &str, text: &str) -> Result<(Json, Vec<String>), ImportError> {
        super::convert(name, text).map(|c| (c.doc, c.skipped))
    }

    #[test]
    fn converts_css_custom_properties() {
        let (doc, skipped) = css_to_dtcg(
            ":root {\n  /* brand */\n  --color-brand: #0055ff;\n  --color-text: var(--color-brand);\n  --space-md: 16px;\n  --shadow: 0 1px 2px black;\n}",
        );
        let mut set = TokenSet::default();
        set.add_document(&doc, Path::new("x.css")).unwrap();
        assert_eq!(set.color("color.text").unwrap().to_hex(), "#0055ff");
        assert_eq!(set.dimension("space.md").unwrap(), 16.0);
        assert_eq!(skipped.len(), 1, "{skipped:?}");
    }

    #[test]
    fn only_a_whole_reference_is_an_alias() {
        let (doc, skipped) = css_to_dtcg(
            ":root { --a: 1px; --link: var( --a ); --border: var(--a) solid var(--a); --fallback: var(--a, 2px); }",
        );
        assert_eq!(doc["link"]["$value"], "{a}");
        assert!(doc.get("border").is_none() && doc.get("fallback").is_none());
        assert_eq!(
            skipped,
            [
                "--border: var(--a) solid var(--a) (unsupported value)",
                "--fallback: var(--a, 2px) (unsupported value)",
            ]
        );
    }

    #[test]
    fn minified_css_keeps_the_ends_of_blocks() {
        let (doc, skipped) =
            css_to_dtcg(".x{--a:1px}:root{--b:#111;--c:2px}@media print{:root{--d:3px}}.y{--e:4px");
        assert!(skipped.is_empty(), "{skipped:?}");
        for (name, px) in [("a", 1.0), ("c", 2.0), ("d", 3.0), ("e", 4.0)] {
            assert_eq!(doc[name]["$value"]["value"], px, "{name}");
        }
        assert_eq!(doc["b"]["$value"]["hex"], "#111111");
    }

    #[test]
    fn only_definitions_are_read_from_css() {
        let (doc, skipped) = css_to_dtcg(
            "@property --p { syntax: '<length>'; inherits: false; }\n.block--big:hover { color: var(--used,#1d70b8); margin: 0 }\n.a\\{b { --real: 1px }",
        );
        assert!(skipped.is_empty(), "{skipped:?}");
        assert_eq!(
            doc.as_object().unwrap().keys().collect::<Vec<_>>(),
            ["real"]
        );
    }

    #[test]
    fn a_name_that_others_start_with_is_kept() {
        // In either order, and for aliases before and after.
        let (doc, skipped) = css_to_dtcg(
            ":root { --link: var(--color-text); --color-text: #111; --color-text-muted: #444; --color-bg-deep-er: #222; --color-bg: #fff; --page: var(--color-bg); --color-bg: #000; }",
        );
        assert_eq!(skipped, ["--color-bg: #000 (defined twice)"]);
        let mut set = TokenSet::default();
        set.add_document(&doc, Path::new("x.css")).unwrap();
        for (path, hex) in [
            ("color.text.$root", "#111111"),
            ("color.text.muted", "#444444"),
            ("color.bg.$root", "#ffffff"),
            ("color.bg.deep.er", "#222222"),
            ("link", "#111111"),
            ("page", "#ffffff"),
        ] {
            assert_eq!(set.color(path).unwrap().to_hex(), hex, "{path}");
        }
    }

    #[test]
    fn tailwind_text_sizes_keep_their_scope_beside_line_heights() {
        let (doc, skipped) = convert(
            "tw.css",
            "@theme { --text-5xl: 3rem; --text-5xl--line-height: 1; --text-5xl--font-weight: 600; --radius: 4px; --radius-md: 6px; }",
        )
        .unwrap();
        assert!(skipped.is_empty(), "{skipped:?}");
        let mut set = TokenSet::default();
        set.add_document(&doc, Path::new("tw.css")).unwrap();
        assert_eq!(set.fields_for("text.5xl.$root"), ["style.fontSize"]);
        assert_eq!(set.fields_for("text.5xl.line.height"), ["style.lineHeight"]);
        assert!(set.fields_for("text.5xl.font.weight").is_empty());
        assert_eq!(set.fields_for("radius.$root"), ["radius"]);
    }

    #[test]
    fn a_name_tokens_cannot_have_skips_only_itself() {
        let (doc, skipped) =
            css_to_dtcg(":root { --space-0\\.5: 2px; --space-1: 4px; --gap: var(--space-0\\.5); }");
        assert_eq!(
            skipped,
            [
                "--space-0\\.5: 2px (unsupported name)",
                "--gap: var(--space-0\\.5) (unsupported value)"
            ]
        );
        let mut set = TokenSet::default();
        set.add_document(&doc, Path::new("x.css")).unwrap();
        assert_eq!(set.dimension("space.1").unwrap(), 4.0);
    }

    #[test]
    fn css_strings_and_urls_do_not_end_a_value() {
        let (doc, skipped) = css_to_dtcg(
            ":root{--icon:url(data:image/png;base64,AA==);--quote:\"};{\";--after:1px}",
        );
        assert_eq!(
            doc.as_object().unwrap().keys().collect::<Vec<_>>(),
            ["after"]
        );
        assert_eq!(
            skipped,
            [
                "--icon: url(data:image/png;base64,AA==) (unsupported value)",
                "--quote: \"};{\" (unsupported value)",
            ]
        );
    }

    fn import(doc: Json) -> Result<(Json, Vec<String>), String> {
        convert("ds.json", &doc.to_string()).map_err(|e| e.to_string())
    }

    #[test]
    fn json_that_is_not_dtcg_says_what_to_do() {
        for other in [
            json!({ "color-ink": "#111" }),
            json!({ "Button": { "global": ["colorText"] } }),
            json!({ "props": [{ "name": "blue", "value": "#00f" }] }),
            json!([]),
        ] {
            let e = import(other).unwrap_err();
            assert!(
                e.contains("not token JSON") && e.contains("importing-tokens.md"),
                "{e}"
            );
        }
    }

    #[test]
    fn tokens_that_cannot_be_used_are_skipped_with_a_reason() {
        let (doc, skipped) = import(json!({
            "color": {
                "ink": { "$value": { "light": "#111", "dark": "#eee" } },
                "text": { "$type": "color", "$value": "{color.ink}" },
                "link": { "$value": "{color.text}" },
                "bad": { "$type": "color", "$value": "blurple" },
                "page": { "$type": "color", "$value": "#fff" }
            },
            "shadow": {
                "$type": "shadow",
                "md": { "$value": { "color": "#000", "offsetX": "0px", "offsetY": "1px", "blur": "2px", "spread": "0px" } },
                "modes": { "$value": { "light": "none", "dark": "none" } }
            },
            "ease": { "$type": "cubicBezier", "$value": [0, 0, 1, 1] },
            "fast": { "$type": "duration", "$value": "zippy" },
            "enter": { "$type": "transition", "$value": { "duration": "{fast}", "timingFunction": "{ease}" } },
            "own": { "$type": "acme-thing", "$value": { "a": 1 } },
            "font": { "$value": "Inter, sans-serif" },
            "body": { "$type": "typography", "$value": { "fontSize": "{size.elsewhere}" } }
        }))
        .unwrap();
        let modes = "has a value for each of light, dark, and a token has one; put each mode's in a file of its own";
        assert_eq!(
            skipped,
            [
                "color.bad: `blurple` is not a CSS color".to_owned(),
                format!("color.ink: {modes}"),
                "color.link: refers to `color.text`, which was skipped".into(),
                "color.text: refers to `color.ink`, which was skipped".into(),
                "enter: refers to `fast`, which was skipped".into(),
                "fast: `zippy` is not a duration".into(),
                format!("shadow.modes: {modes}"),
            ]
        );
        let mut set = TokenSet::default();
        set.add_document(&doc, Path::new("x")).unwrap();
        assert_eq!(
            set.tokens.keys().collect::<Vec<_>>(),
            ["body", "color.page", "ease", "font", "own", "shadow.md"]
        );
    }

    #[test]
    fn a_file_with_no_token_to_use_is_refused() {
        let e =
            import(json!({ "a": { "$value": { "light": "#111", "dark": "#eee" } } })).unwrap_err();
        assert!(
            e.contains("none of its tokens") && e.contains("light, dark"),
            "{e}"
        );
    }

    #[test]
    fn modern_css_colors_keep_their_space() {
        // Tailwind v4 writes its palette in OKLCH.
        let (doc, skipped) = css_to_dtcg(
            "@theme { --color-red-500: oklch(63.7% 0.237 25.331); --color-p3: color(display-p3 1 0 0 / 50%); --color-rgb: rgb(0 85 255); }",
        );
        assert!(skipped.is_empty(), "{skipped:?}");
        let red = &doc["color"]["red"]["500"]["$value"];
        assert_eq!(red["colorSpace"], "oklch");
        assert_eq!(red["components"], json!([0.637, 0.237, 25.331]));
        assert_eq!(red["hex"], "#fb2c36");
        let p3 = &doc["color"]["p3"]["$value"];
        assert_eq!(p3["colorSpace"], "display-p3");
        assert_eq!(p3["alpha"], 0.5);
        assert_eq!(doc["color"]["rgb"]["$value"]["hex"], "#0055ff");
        let mut set = TokenSet::default();
        set.add_document(&doc, Path::new("tw.css")).unwrap();
        assert!(
            !set.space_color("color.p3")
                .unwrap()
                .in_gamut(ColorSpace::Srgb)
        );
    }

    #[test]
    fn figma_scopes_become_screens_scopes() {
        let mut doc = json!({
            "radius": { "$type": "dimension", "md": { "$value": { "value": 8, "unit": "px" },
                "$extensions": { "com.figma.scopes": ["CORNER_RADIUS"] } } },
            "gap": { "$type": "dimension", "md": { "$value": { "value": 8, "unit": "px" },
                "$extensions": { "com.figma": { "scopes": ["GAP"], "variableId": "v1" } } } },
            "any": { "$type": "color", "$value": "#000000",
                "$extensions": { "com.figma.scopes": ["ALL_SCOPES"] } },
            "hidden": { "$type": "color", "$value": "#000000",
                "$extensions": { "com.figma.scopes": [] } },
            "own": { "$type": "color", "$value": "#000000",
                "$extensions": { "com.figma.scopes": ["TEXT_FILL"], SCOPES_KEY: ["fill"] } }
        });
        figma_scopes(&mut doc);
        let mut set = TokenSet::default();
        set.add_document(&doc, Path::new("figma.tokens.json"))
            .unwrap();
        let scopes = |p: &str| set.get(p).unwrap().scopes.clone();
        assert_eq!(scopes("radius.md"), Some(vec!["radius".into()]));
        assert_eq!(scopes("gap.md"), Some(vec!["gap".into(), "padding".into()]));
        assert_eq!(scopes("any"), None);
        assert_eq!(scopes("hidden"), Some(vec![]));
        assert_eq!(scopes("own"), Some(vec!["fill".into()]));
        // Figma's own data is kept.
        assert_eq!(
            doc["gap"]["md"]["$extensions"]["com.figma"]["variableId"],
            "v1"
        );
    }

    #[test]
    fn tailwind_namespaces_become_scopes() {
        let (mut doc, _) = css_to_dtcg(
            "@theme { --radius-md: 0.375rem; --spacing-4: 1rem; --color-red-500: #f00; --text-brand: #00f; }",
        );
        tailwind_scopes(&mut doc);
        let mut set = TokenSet::default();
        set.add_document(&doc, Path::new("tw.css")).unwrap();
        assert_eq!(set.fields_for("radius.md"), ["radius"]);
        assert_eq!(
            set.fields_for("spacing.4"),
            ["layout.gap", "layout.padding", "width", "height"]
        );
        assert_eq!(set.get("color.red.500").unwrap().scopes, None);
        // Colors under `text` aren't font sizes.
        assert_eq!(set.get("text.brand").unwrap().scopes, None);
    }

    #[test]
    fn tailwind_breakpoints_become_breakpoint_tokens() {
        let (doc, _) = css_to_dtcg("@theme { --breakpoint-md: 48rem; --breakpoint-lg: 1024px; }");
        let mut set = TokenSet::default();
        set.add_document(&doc, Path::new("tw.css")).unwrap();
        assert_eq!(set.dimension("breakpoint.md").unwrap(), 768.0);
        assert_eq!(set.dimension("breakpoint.lg").unwrap(), 1024.0);
    }
}
