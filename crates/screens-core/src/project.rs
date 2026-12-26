//! Loading and saving a project folder:
//!
//! ```text
//! my-app.screens/
//!   screens.json            manifest
//!   tokens/*.tokens.json    DTCG tokens
//!   tokens/*.resolver.json  DTCG resolver, for token collections and modes
//!   components/*.json       one component per file
//!   screens/*.json          one screen per file
//!   explorations/*.json     screens being explored, not part of production
//!   sections/*.json         groups of screens on the canvas, with notes
//!   templates/*.json        screen documents that new screens start from
//!   strings/*.arb           strings that layers refer to, one file per language
//!   assets/                 images and fonts, referenced by relative path
//! ```

use crate::breakpoints::{DEFAULT_GROUP, plain_group};
use crate::diagnostic::Diagnostic;
use crate::library::{self, Library};
use crate::model::{Area, Component, FORMAT_VERSION, Manifest, Screen, Section};
use crate::modes::{self, ModeSystem, RESOLVER_SUFFIX};
use crate::strings::{self, STRINGS_DIR, STRINGS_SUFFIX, Strings};
use crate::tokens::TokenSet;
use serde::Serialize;
use serde::de::DeserializeOwned;
use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub const MANIFEST_FILE: &str = "screens.json";
pub const SECTIONS_DIR: &str = "sections";
pub const ASSETS_DIR: &str = "assets";

/// Folders whose files are part of the design, beside [`MANIFEST_FILE`]. With
/// [`ASSETS_DIR`], every folder a project can have.
pub const DESIGN_DIRS: &[&str] = &[
    "tokens",
    "components",
    "screens",
    "explorations",
    SECTIONS_DIR,
    "templates",
    STRINGS_DIR,
];

#[derive(Debug, thiserror::Error)]
pub enum ProjectError {
    #[error("no {MANIFEST_FILE} in {0}; run `screens init` to create a project")]
    NoManifest(PathBuf),
    #[error("{path}: {message}")]
    Invalid { path: PathBuf, message: String },
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

#[derive(Clone, Debug)]
pub struct Loaded<T> {
    /// Path relative to the project root, with forward slashes.
    pub path: String,
    pub doc: T,
}

impl Loaded<Screen> {
    pub fn area(&self) -> Area {
        Area::of(&self.path).unwrap_or(Area::Production)
    }
}

#[derive(Clone, Debug)]
pub struct Project {
    pub root: PathBuf,
    pub manifest: Manifest,
    /// The tokens in the default modes. Use [`Project::tokens_in`] for others.
    pub tokens: Arc<TokenSet>,
    /// The token collections and their modes, if there are any.
    pub modes: ModeSystem,
    /// The design system in another folder that it uses, if `screens.json`
    /// names one. See [`Project::library_missing`].
    pub library: Option<Library>,
    pub(crate) library_missing: bool,
    /// Its own and its library's: see [`Project::in_library`].
    pub components: BTreeMap<String, Loaded<Component>>,
    /// Every screen, those being explored included: see [`Loaded::area`].
    pub screens: BTreeMap<String, Loaded<Screen>>,
    /// Groups of screens. See [`Project::section_of`] for which one a screen
    /// is in, and [`Project::ordered_sections`] for their order.
    pub sections: BTreeMap<String, Loaded<Section>>,
    /// Screen documents to start new screens from (`templates/*.json`).
    pub templates: BTreeMap<String, Loaded<Screen>>,
    /// The strings that layers refer to, in every language.
    pub strings: Strings,
    /// Problems found while reading files that did not stop the load.
    pub load_diagnostics: Vec<Diagnostic>,
    /// Edits stay in memory and are never written, for previews.
    pub(crate) detached: bool,
}

impl Project {
    pub fn open(root: impl AsRef<Path>) -> Result<Project, ProjectError> {
        let root = root.as_ref().to_path_buf();
        let manifest_path = root.join(MANIFEST_FILE);
        if !manifest_path.is_file() {
            return Err(ProjectError::NoManifest(root));
        }
        let manifest: Manifest =
            read_json(&manifest_path).map_err(|message| ProjectError::Invalid {
                path: manifest_path.clone(),
                message,
            })?;
        Project::read(root, manifest)
    }

    /// The same design system with one screen and nothing else on it.
    pub(crate) fn with_only_screen(&self, screen: Loaded<Screen>) -> Project {
        Project {
            root: self.root.clone(),
            manifest: self.manifest.clone(),
            tokens: self.tokens.clone(),
            modes: self.modes.clone(),
            library: self.library.clone(),
            library_missing: self.library_missing,
            components: self.components.clone(),
            screens: BTreeMap::from([(screen.doc.id.clone(), screen)]),
            sections: BTreeMap::new(),
            templates: BTreeMap::new(),
            strings: self.strings.clone(),
            load_diagnostics: Vec::new(),
            detached: true,
        }
    }

    /// The project in `root` as it is with another `screens.json`.
    pub(crate) fn read(root: PathBuf, manifest: Manifest) -> Result<Project, ProjectError> {
        let mut diags = Vec::new();
        if manifest.format != FORMAT_VERSION {
            diags.push(
                Diagnostic::error(
                    "format-version",
                    format!(
                        "expected format `{FORMAT_VERSION}`, found `{}`",
                        manifest.format
                    ),
                )
                .in_file(MANIFEST_FILE),
            );
        }

        let (mut library, library_missing) = library::find(&root, &manifest, &mut diags);
        let used = library.as_mut().filter(|_| !library_missing);
        let (tokens, modes) = load_tokens(&root, &manifest, used, &mut diags)?;

        let mut components =
            load_docs::<Component>(&root, "components", &mut diags, |c| (&c.id, &c.format))?;
        if let Some(library) = library.as_ref().filter(|_| !library_missing) {
            let dir = format!("{}/components", library.path);
            let mut theirs =
                load_docs::<Component>(&root, &dir, &mut diags, |c| (&c.id, &c.format))?;
            library.adopt_components(&mut theirs);
            for (id, loaded) in theirs {
                match components.entry(id) {
                    Entry::Vacant(e) => {
                        e.insert(loaded);
                    }
                    // Said of the project's file, as that is the one to change.
                    Entry::Occupied(e) => {
                        diags.push(duplicate_id(e.key(), &loaded.path, &e.get().path));
                    }
                }
            }
        }
        // Production first, so it keeps an id that both folders use.
        let mut screens = BTreeMap::new();
        for area in Area::ALL {
            let found = load_docs::<Screen>(&root, area.dir(), &mut diags, |s| (&s.id, &s.format))?;
            for (id, loaded) in found {
                match screens.entry(id) {
                    Entry::Vacant(e) => {
                        e.insert(loaded);
                    }
                    Entry::Occupied(e) => {
                        let first: &Loaded<Screen> = e.get();
                        diags.push(duplicate_id(e.key(), &first.path, &loaded.path));
                    }
                }
            }
        }
        let sections =
            load_docs::<Section>(&root, SECTIONS_DIR, &mut diags, |s| (&s.id, &s.format))?;
        let templates =
            load_docs::<Screen>(&root, "templates", &mut diags, |s| (&s.id, &s.format))?;
        let strings = strings::load(
            &root,
            list_files(&root.join(STRINGS_DIR), STRINGS_SUFFIX)?,
            manifest.source_locale.as_deref(),
            &mut diags,
        );

        Ok(Project {
            root,
            manifest,
            tokens,
            modes,
            library,
            library_missing,
            components,
            screens,
            sections,
            templates,
            strings,
            load_diagnostics: diags,
            detached: false,
        })
    }

    pub fn screen(&self, id: &str) -> Option<&Loaded<Screen>> {
        self.screens.get(id)
    }

    /// A copy whose edits stay in memory, so an app can show a change while
    /// a person is still making it and write it once when they are done.
    pub fn detached(&self) -> Project {
        Project {
            detached: true,
            ..self.clone()
        }
    }

    /// The ids of the production screens in display order: those listed in
    /// `screens.json`'s `screens` first, then the rest by file name. An id
    /// listed twice keeps its first place.
    pub fn screen_order(&self) -> Vec<String> {
        let mut seen = BTreeSet::new();
        let mut order: Vec<String> = self
            .manifest
            .screens
            .iter()
            .filter(|id| self.is_production(id) && seen.insert(*id))
            .cloned()
            .collect();
        let mut rest: Vec<&Loaded<Screen>> = self
            .screens
            .values()
            .filter(|s| s.area() == Area::Production && !order.contains(&s.doc.id))
            .collect();
        rest.sort_by(|a, b| a.path.cmp(&b.path));
        order.extend(rest.into_iter().map(|s| s.doc.id.clone()));
        order
    }

    /// Whether there is a production screen with this id.
    pub fn is_production(&self, id: &str) -> bool {
        self.screen(id)
            .is_some_and(|s| s.area() == Area::Production)
    }

    /// The screens being explored, by file name. They have no place in the
    /// screen order.
    pub fn explorations(&self) -> Vec<&Loaded<Screen>> {
        let mut found: Vec<_> = self
            .screens
            .values()
            .filter(|s| s.area() == Area::Exploration)
            .collect();
        found.sort_by(|a, b| a.path.cmp(&b.path));
        found
    }

    /// The ids of the explorations of a production screen.
    pub fn explorations_of(&self, id: &str) -> Vec<&str> {
        self.explorations()
            .into_iter()
            .filter(|s| s.doc.explores.as_deref() == Some(id))
            .map(|s| s.doc.id.as_str())
            .collect()
    }

    /// The production screens in display order (see `screen_order`).
    pub fn ordered_screens(&self) -> Vec<&Loaded<Screen>> {
        self.screen_order()
            .iter()
            .filter_map(|id| self.screens.get(id))
            .collect()
    }

    /// Writes `screens.json` in canonical form. A detached project writes
    /// nothing and returns the path it would have written.
    pub fn save_manifest(&self) -> Result<PathBuf, ProjectError> {
        let path = self.root.join(MANIFEST_FILE);
        if !self.detached {
            std::fs::write(&path, to_canonical_json(&self.manifest))?;
        }
        Ok(path)
    }

    /// Writes a component to `components/<id>.json` in canonical form. A
    /// detached project writes nothing and returns the path it would have
    /// written.
    pub fn save_component(&self, component: &Component) -> Result<PathBuf, ProjectError> {
        let dir = self.root.join("components");
        let path = dir.join(format!("{}.json", component.id));
        if self.detached {
            return Ok(path);
        }
        std::fs::create_dir_all(&dir)?;
        std::fs::write(&path, to_canonical_json(component))?;
        Ok(path)
    }

    /// Writes a DTCG token file (an absolute path inside the project) in
    /// canonical form, keeping its key order. A detached project writes nothing.
    pub fn save_token_file(
        &self,
        path: &Path,
        doc: &serde_json::Value,
    ) -> Result<(), ProjectError> {
        self.check_own(path)?;
        if self.detached {
            return Ok(());
        }
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(path, to_canonical_json(doc))?;
        Ok(())
    }

    /// Refuses to write a file that other projects can share.
    fn check_own(&self, path: &Path) -> Result<(), ProjectError> {
        if self.is_own(path) {
            return Ok(());
        }
        Err(ProjectError::Invalid {
            path: path.to_path_buf(),
            message: "this file is not the project's own, so it is read-only".into(),
        })
    }

    /// Writes a file's text at a path relative to the project. A detached
    /// project writes nothing.
    pub(crate) fn save_text(&self, path: &str, text: &str) -> Result<(), ProjectError> {
        let path = self.root.join(path);
        self.check_own(&path)?;
        if self.detached {
            return Ok(());
        }
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(path, text)?;
        Ok(())
    }

    /// Removes a file at a path relative to the project. A detached project
    /// removes nothing.
    pub(crate) fn remove_file(&self, path: &str) -> Result<(), ProjectError> {
        if !self.detached {
            std::fs::remove_file(self.root.join(path))?;
        }
        Ok(())
    }

    /// Writes a screen to `<id>.json` in its area's folder, in canonical form.
    /// A detached project writes nothing and returns the path it would have
    /// written.
    pub fn save_screen(&self, screen: &Screen, area: Area) -> Result<PathBuf, ProjectError> {
        let dir = self.root.join(area.dir());
        let path = dir.join(format!("{}.json", screen.id));
        if self.detached {
            return Ok(path);
        }
        std::fs::create_dir_all(&dir)?;
        std::fs::write(&path, to_canonical_json(screen))?;
        Ok(path)
    }
}

/// Canonical text form of every Screens file: 2-space indent, fixed key order,
/// trailing newline. Writing the same document twice gives identical bytes.
pub fn to_canonical_json<T: Serialize>(value: &T) -> String {
    let mut s = serde_json::to_string_pretty(value).expect("documents always serialize");
    s.push('\n');
    s
}

fn read_json<T: DeserializeOwned>(path: &Path) -> Result<T, String> {
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    serde_json::from_str(&text).map_err(|e| e.to_string())
}

/// Reads the project's tokens, over those of its library.
fn load_tokens(
    root: &Path,
    manifest: &Manifest,
    library: Option<&mut Library>,
    diags: &mut Vec<Diagnostic>,
) -> Result<(Arc<TokenSet>, ModeSystem), std::io::Error> {
    let (mut own, mut system) = load_own_tokens(root, manifest, diags)?;
    let Some(library) = library else {
        return Ok((own, system));
    };
    let group = manifest.breakpoints.as_deref();
    let (mut under, mut theirs) = load_library_tokens(root, library, group, diags)?;
    let mine: BTreeSet<&String> = system.every_token(&own).map(|t| &t.path).collect();
    library.overrides = theirs
        .every_token(&under)
        .filter(|t| mine.contains(&t.path))
        .map(|t| t.path.clone())
        .collect();
    let mut sources = std::mem::take(&mut theirs.sources);
    sources.append(&mut system.sources);
    if let (Some(file), Some(_)) = (&system.file, &theirs.file) {
        diags.push(
            Diagnostic::error(
                "library",
                format!(
                    "the project and its library `{}` each have a resolver file, and only one can. The library's modes are left out",
                    library.path
                ),
            )
            .in_file(file),
        );
        under = theirs.default_tokens();
    }
    if system.file.is_some() {
        system.put_under(Arc::unwrap_or_clone(under));
        own = system.default_tokens();
    } else if theirs.file.is_some() {
        theirs.put_over(Arc::unwrap_or_clone(own));
        own = theirs.default_tokens();
        library.has_modes = true;
        system = theirs;
    } else {
        Arc::make_mut(&mut under).overlay(&own);
        own = under;
    }
    system.sources = sources;
    Ok((own, system))
}

/// The tokens in a library's `tokens/`: its resolver file's, with the modes,
/// or those of every token file.
fn load_library_tokens(
    root: &Path,
    library: &Library,
    group: Option<&str>,
    diags: &mut Vec<Diagnostic>,
) -> Result<(Arc<TokenSet>, ModeSystem), std::io::Error> {
    let dir = library.folder.join("tokens");
    let resolvers = list_files(&dir, RESOLVER_SUFFIX)?;
    if let Some(resolver) = resolvers.first() {
        let file = rel(root, resolver);
        if let Some(other) = resolvers.get(1) {
            let message = format!(
                "a library has one resolver file, but there is also {}",
                rel(root, other)
            );
            diags.push(Diagnostic::error("resolver", message).in_file(&file));
        }
        let group = plain_group(group.unwrap_or(DEFAULT_GROUP));
        match modes::load(resolver, group) {
            Ok(loaded) => {
                let mut system = loaded.system;
                system.each_set(|set| library.adopt_tokens(set));
                system.file = Some(file);
                system.sources = loaded.files.iter().map(|f| rel(root, f)).collect();
                return Ok((system.default_tokens(), system));
            }
            Err(problems) => {
                let error = |m| Diagnostic::error("resolver", m).in_file(&file);
                diags.extend(problems.into_iter().map(error));
            }
        }
    }
    let files = list_files(&dir, ".tokens.json")?;
    let (mut tokens, system) = load_flat(root, &files, diags);
    library.adopt_tokens(&mut tokens);
    Ok((Arc::new(tokens), system))
}

/// Reads one token file after the other.
fn load_flat(
    root: &Path,
    files: &[PathBuf],
    diags: &mut Vec<Diagnostic>,
) -> (TokenSet, ModeSystem) {
    let mut tokens = TokenSet::default();
    for file in files {
        if let Err(e) = tokens.load_file(file) {
            diags.push(Diagnostic::error("token-file", e.to_string()).in_file(rel(root, file)));
        }
    }
    let mut system = ModeSystem::default();
    system.sources = files.iter().map(|f| rel(root, f)).collect();
    (tokens, system)
}

/// Reads the tokens through the resolver file when there is one, and
/// otherwise one token file after the other.
fn load_own_tokens(
    root: &Path,
    manifest: &Manifest,
    diags: &mut Vec<Diagnostic>,
) -> Result<(Arc<TokenSet>, ModeSystem), std::io::Error> {
    let flat = list_files(&root.join("tokens"), ".tokens.json")?;
    let listed: Vec<PathBuf> = manifest.tokens.iter().map(|t| root.join(t)).collect();
    let is_resolver = |p: &PathBuf| p.to_string_lossy().ends_with(RESOLVER_SUFFIX);
    let resolvers: Vec<PathBuf> = if listed.is_empty() {
        list_files(&root.join("tokens"), RESOLVER_SUFFIX)?
    } else {
        listed.iter().filter(|p| is_resolver(p)).cloned().collect()
    };
    if let Some(resolver) = resolvers.first() {
        let file = rel(root, resolver);
        let mut error = |message: String| {
            diags.push(Diagnostic::error("resolver", message).in_file(&file));
        };
        if listed.len() > 1 {
            error(format!(
                "`tokens` in {MANIFEST_FILE} must list only this file, which names the others"
            ));
        } else if resolvers.len() > 1 {
            error(format!(
                "a project has one resolver file, but there is also {}",
                rel(root, &resolvers[1])
            ));
        }
        let group = manifest.breakpoints.as_deref();
        let group = plain_group(group.unwrap_or(DEFAULT_GROUP));
        match modes::load(resolver, group) {
            Ok(loaded) => {
                for unused in loaded.unused {
                    diags.push(Diagnostic::warning("resolver", unused).in_file(&file));
                }
                let mut system = loaded.system;
                system.file = Some(file.clone());
                let from = modes::tidy(root);
                system.sources = loaded.files.iter().map(|f| rel(&from, f)).collect();
                for unused in flat
                    .iter()
                    .filter(|f| !loaded.files.contains(&modes::tidy(f)))
                {
                    diags.push(
                        Diagnostic::warning(
                            "token-unlisted",
                            format!("{file} does not use this file, so its tokens do not exist"),
                        )
                        .in_file(rel(root, unused)),
                    );
                }
                return Ok((system.default_tokens(), system));
            }
            Err(problems) => problems.into_iter().for_each(error),
        }
    }
    let files = if listed.is_empty() {
        flat
    } else {
        listed.into_iter().filter(|p| !is_resolver(p)).collect()
    };
    let (tokens, system) = load_flat(root, &files, diags);
    Ok((Arc::new(tokens), system))
}

fn list_files(dir: &Path, suffix: &str) -> Result<Vec<PathBuf>, std::io::Error> {
    if !dir.is_dir() {
        return Ok(Vec::new());
    }
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.is_file()
                && p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.ends_with(suffix))
        })
        .collect();
    files.sort();
    Ok(files)
}

/// `path` from the project folder, going up with `../` when it is outside.
pub fn rel(root: &Path, path: &Path) -> String {
    let inside = path.strip_prefix(root).map(Path::to_path_buf);
    inside
        .unwrap_or_else(|_| from_outside(root, path).unwrap_or_else(|| path.to_path_buf()))
        .to_string_lossy()
        .replace('\\', "/")
}

fn from_outside(root: &Path, path: &Path) -> Option<PathBuf> {
    let (root, path) = (modes::tidy(root), modes::tidy(path));
    let same = root.components().zip(path.components());
    let same = same.take_while(|(a, b)| a == b).count();
    // Nothing in common, such as another drive, can't be reached this way.
    if root.is_absolute() != path.is_absolute() || (same == 0 && root.is_absolute()) {
        return None;
    }
    let mut out = PathBuf::new();
    for part in root.components().skip(same) {
        if part == std::path::Component::ParentDir {
            return None;
        }
        out.push("..");
    }
    out.extend(path.components().skip(same));
    Some(out)
}

fn duplicate_id(id: &str, first: &str, path: &str) -> Diagnostic {
    Diagnostic::error("duplicate-id", format!("id `{id}` is also used by {first}")).in_file(path)
}

fn load_docs<T: DeserializeOwned>(
    root: &Path,
    dir: &str,
    diags: &mut Vec<Diagnostic>,
    key: impl Fn(&T) -> (&String, &String),
) -> Result<BTreeMap<String, Loaded<T>>, std::io::Error> {
    let mut out = BTreeMap::new();
    for file in list_files(&root.join(dir), ".json")? {
        let path = rel(root, &file);
        let doc: T = match read_json(&file) {
            Ok(doc) => doc,
            Err(e) => {
                diags.push(Diagnostic::error("parse", e).in_file(&path));
                continue;
            }
        };
        let (id, format) = key(&doc);
        if format != FORMAT_VERSION {
            diags.push(
                Diagnostic::error(
                    "format-version",
                    format!("expected format `{FORMAT_VERSION}`, found `{format}`"),
                )
                .in_file(&path),
            );
        }
        let stem = file
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or_default();
        if stem != id {
            diags.push(
                Diagnostic::warning(
                    "file-name",
                    format!("id `{id}` should match the file name `{stem}.json`"),
                )
                .in_file(&path),
            );
        }
        if let Some(prev) = out.get(id.as_str()) {
            let prev: &Loaded<T> = prev;
            diags.push(duplicate_id(id, &prev.path, &path));
            continue;
        }
        let id = id.clone();
        out.insert(id, Loaded { path, doc });
    }
    Ok(out)
}
