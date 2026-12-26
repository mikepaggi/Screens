//! A design system in another folder that a project uses: its tokens,
//! components, images and fonts. It is read where it is and never written, so
//! one project can't change what others share.

use crate::diagnostic::Diagnostic;
use crate::model::{Component, LibraryRef, Manifest, Node, Severity, token_ref};
use crate::modes::tidy;
use crate::project::{ASSETS_DIR, Loaded, MANIFEST_FILE, Project, ProjectError, rel};
use crate::resolve::TextMeasurer;
use crate::tokens::TokenSet;
use crate::validate::validate_project_in_source;
use serde::Serialize;
use serde_json::Value as Json;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component as PathPart, Path, PathBuf};

/// The folders of a library that hold design files. The rest are ignored,
/// apart from [`ASSETS_DIR`].
pub const LIBRARY_DIRS: [&str; 2] = ["tokens", "components"];

/// The library a project uses.
#[derive(Clone, Debug, PartialEq)]
pub struct Library {
    /// The folder as `screens.json` gives it, relative to the project root,
    /// with forward slashes and none at the end.
    pub path: String,
    pub folder: PathBuf,
    /// The tokens the project gives a value of its own.
    pub overrides: BTreeSet<String>,
    /// The token collections are the library's, so the project has none.
    pub(crate) has_modes: bool,
}

/// The library folder that `path` names, or why it can't be one.
fn locate(root: &Path, path: &str) -> Result<Library, String> {
    let drive = path.as_bytes().get(1) == Some(&b':');
    if path.trim().is_empty() {
        return Err("a library needs a `path`".into());
    }
    if drive || path.starts_with(['/', '\\']) || Path::new(path).is_absolute() {
        return Err(format!(
            "the library path `{path}` must be relative to the project, as a full path only works on one computer"
        ));
    }
    let path = path.trim_end_matches('/');
    let folder = root.join(path);
    if tidy(&folder) == tidy(root) {
        return Err(format!("the library `{path}` is this project"));
    }
    Ok(Library {
        path: path.to_owned(),
        folder,
        overrides: BTreeSet::new(),
        has_modes: false,
    })
}

/// Where the library of the project in `root` should be, whether it is there
/// or not. Reads only `screens.json`.
pub fn library_folder(root: &Path) -> Option<PathBuf> {
    Some(root.join(library_path(root)?))
}

/// [`library_folder`], relative to the project root.
pub(crate) fn library_path(root: &Path) -> Option<String> {
    let text = std::fs::read_to_string(root.join(MANIFEST_FILE)).ok()?;
    let doc: Json = serde_json::from_str(&text).ok()?;
    let path = doc["libraries"].get(0)?["path"].as_str()?;
    Some(locate(root, path).ok()?.path)
}

/// The design files in a library's folder: the JSON in [`LIBRARY_DIRS`] and up
/// to two folders below, as far as a project's own are looked for.
pub fn library_files(folder: &Path) -> Vec<PathBuf> {
    let mut stack: Vec<(PathBuf, usize)> = LIBRARY_DIRS.map(|d| (folder.join(d), 0)).into();
    let mut files = Vec::new();
    while let Some((dir, depth)) = stack.pop() {
        for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let path = e.path();
            if e.file_name().to_string_lossy().starts_with('.') {
                continue;
            }
            if path.is_dir() {
                if depth < 2 {
                    stack.push((path, depth + 1));
                }
            } else if path.extension().is_some_and(|x| x == "json") {
                files.push(path);
            }
        }
    }
    files.sort();
    files
}

/// The library in use, and whether one is named that can't be used, so that
/// what comes from it can't be checked.
pub(crate) fn find(
    root: &Path,
    manifest: &Manifest,
    diags: &mut Vec<Diagnostic>,
) -> (Option<Library>, bool) {
    let Some(first) = manifest.libraries.first() else {
        return (None, false);
    };
    let mut error = |code: &str, message: String| {
        diags.push(Diagnostic::error(code, message).in_file(MANIFEST_FILE));
    };
    if manifest.libraries.len() > 1 {
        error(
            "library",
            format!(
                "a project can use one library for now, so only `{}` is used",
                first.path
            ),
        );
    }
    let library = match locate(root, &first.path) {
        Ok(library) => library,
        Err(message) => {
            error("library", message);
            return (None, true);
        }
    };
    let missing = if !library.folder.is_dir() {
        "there is no folder"
    } else if !library.has_design() {
        // Such as a git submodule that has not been fetched.
        "there is no `tokens` or `components` folder in"
    } else {
        return (Some(library), false);
    };
    error(
        "library-missing",
        format!(
            "{missing} `{}`, the project's library. Components and screens are not checked until it is there",
            library.path
        ),
    );
    (Some(library), true)
}

/// Whether `path` is in `folder`, both tidy. A relative folder can be empty,
/// which `../a` starts with but is not in.
fn is_under(folder: &Path, path: &Path) -> bool {
    path.is_absolute() == folder.is_absolute()
        && path
            .strip_prefix(folder)
            .is_ok_and(|rest| rest.components().next() != Some(PathPart::ParentDir))
}

/// Whether a path in a library's own files names a file beside them.
fn is_own_file(src: &str) -> bool {
    let elsewhere = src.starts_with(['/', '\\']) || src.contains(':');
    !src.trim().is_empty() && token_ref(src).is_none() && !elsewhere
}

impl Library {
    fn has_design(&self) -> bool {
        LIBRARY_DIRS.iter().any(|d| self.folder.join(d).is_dir())
    }

    /// A path from the library's folder as one from the project's.
    fn seen_from_project(&self, src: &str) -> String {
        format!("{}/{src}", self.path)
    }

    fn adopt(&self, src: &mut String) {
        if is_own_file(src) {
            *src = self.seen_from_project(src);
        }
    }

    fn adopt_json(&self, value: Option<&mut Json>) {
        if let Some(Json::String(src)) = value {
            self.adopt(src);
        }
    }

    /// Makes the images in `file` tokens relative to the project.
    pub(crate) fn adopt_tokens(&self, tokens: &mut TokenSet) {
        for token in tokens.tokens.values_mut() {
            if token.kind.as_deref() == Some("file") {
                self.adopt_json(Some(&mut token.value));
            }
        }
    }

    /// Makes the images in the library's components relative to the project,
    /// those a prop names included.
    pub(crate) fn adopt_components(&self, components: &mut BTreeMap<String, Loaded<Component>>) {
        let props = image_props(components);
        for (id, loaded) in components {
            let doc = &mut loaded.doc;
            for prop in props.get(id).into_iter().flatten() {
                let default = doc.props.get_mut(prop).and_then(|p| p.default.as_mut());
                self.adopt_json(default);
            }
            let mut instances = BTreeMap::new();
            find_instances(&doc.root, &mut instances);
            let states = doc.states.values_mut();
            let (looks, variants): (Vec<_>, Vec<_>) =
                states.map(|s| (&mut s.overrides, &mut s.variants)).unzip();
            let variants = variants.into_iter().chain([&mut doc.variants]);
            let values = variants.flat_map(|v| v.values_mut().flat_map(BTreeMap::values_mut));
            for (node, fields) in values.chain(looks).flatten() {
                self.adopt_json(fields.get_mut("src"));
                let names = instances.get(node).and_then(|c| props.get(c));
                if let Some(Json::Object(given)) = fields.get_mut("props") {
                    for name in names.into_iter().flatten() {
                        self.adopt_json(given.get_mut(name));
                    }
                }
            }
            self.adopt_node(&mut doc.root, &props);
        }
    }

    fn adopt_node(&self, node: &mut Node, props: &ImageProps) {
        if let Some(src) = &mut node.src {
            self.adopt(src);
        }
        let names = node.component.as_ref().and_then(|c| props.get(c));
        if let Some(given) = &mut node.props {
            for name in names.into_iter().flatten() {
                self.adopt_json(given.get_mut(name));
            }
        }
        for child in &mut node.children {
            self.adopt_node(child, props);
        }
    }
}

/// What attaching or detaching a library would do, to show before
/// [`set_library`] does it.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LibraryPlan {
    /// The library to attach, relative to the project root. Null to detach.
    pub path: Option<String>,
    /// The one in use now, which goes away.
    pub replaces: Option<String>,
    /// How many tokens the project gains or, when detaching, loses.
    pub tokens: usize,
    /// The components it gains or loses, by id.
    pub components: Vec<String>,
    /// The token collections it gains or loses.
    pub collections: Vec<String>,
    /// The library's tokens that the project gives a value of its own.
    pub overrides: BTreeSet<String>,
    /// The errors the project would have that it doesn't have now.
    pub problems: Vec<Diagnostic>,
}

#[derive(Debug, thiserror::Error)]
pub enum LibraryError {
    #[error("{0}")]
    Invalid(String),
    #[error(transparent)]
    Project(#[from] ProjectError),
}

/// What `path` is from the project root. It can be a full path, or start at
/// the project.
fn path_from_project(root: &Path, path: &str) -> Result<String, LibraryError> {
    let invalid = LibraryError::Invalid;
    if path.trim().is_empty() {
        return Err(invalid("a library needs a `path`".into()));
    }
    // Joining a full path gives that path.
    let folder = root.join(path);
    let found = folder.canonicalize().ok().filter(|f| f.is_dir());
    let found = found.ok_or_else(|| invalid(format!("there is no folder `{path}`")))?;
    let root = root.canonicalize().map_err(ProjectError::from)?;
    if found == root {
        return Err(invalid(format!("`{path}` is this project")));
    }
    let path = rel(&root, &found);
    let library = locate(&root, &path).map_err(invalid)?;
    if !library.has_design() {
        return Err(invalid(format!(
            "there is no `tokens` or `components` folder in `{path}`, so it is not a design system"
        )));
    }
    Ok(path)
}

/// The project with another library, or none, before anything is written.
fn with_library(project: &Project, path: Option<&str>) -> Result<Project, LibraryError> {
    let invalid = |m: String| Err(LibraryError::Invalid(m));
    let now = project.manifest.libraries.first().map(|l| l.path.as_str());
    let libraries = match path {
        None if now.is_none() => return invalid("the project has no library to detach".into()),
        None => Vec::new(),
        Some(path) => {
            let path = path_from_project(&project.root, path)?;
            if now.is_some_and(|n| n.trim_end_matches('/') == path) {
                return invalid(format!("the project uses the library `{path}` already"));
            }
            vec![LibraryRef { path }]
        }
    };
    let manifest = Manifest {
        libraries,
        ..project.manifest.clone()
    };
    let mut after = Project::read(project.root.clone(), manifest)?;
    after.detached = project.detached;
    Ok(after)
}

/// What [`set_library`] would do. Writes nothing.
pub fn plan_library(
    project: &Project,
    path: Option<&str>,
    measurer: &dyn TextMeasurer,
) -> Result<LibraryPlan, LibraryError> {
    let after = with_library(project, path)?;
    let named = |p: &Project| p.manifest.libraries.first().map(|l| l.path.clone());
    let errors = |p: &Project| {
        let mut found = validate_project_in_source(p, measurer);
        found.retain(|d| d.severity == Severity::Error);
        found
    };
    let before = errors(project);
    let mut problems = errors(&after);
    problems.retain(|d| !before.contains(d));

    // The one that has the library in question.
    let with = if path.is_some() { &after } else { project };
    let library = with.library.as_ref().filter(|_| !with.library_missing());
    let overrides = library.map(|l| l.overrides.clone()).unwrap_or_default();
    let theirs = with
        .every_token()
        .filter(|t| with.in_library(&rel(&with.root, &t.file)));
    let mut tokens: BTreeSet<&String> = theirs.map(|t| &t.path).collect();
    tokens.extend(&overrides);
    let components = with.components.iter();
    let components = components.filter(|(_, c)| with.in_library(&c.path));
    let modes = library.filter(|l| l.has_modes);
    Ok(LibraryPlan {
        path: path.and_then(|_| named(&after)),
        replaces: named(project),
        tokens: tokens.len(),
        components: components.map(|(id, _)| id.clone()).collect(),
        collections: modes
            .into_iter()
            .flat_map(|_| with.modes.collections.iter().map(|c| c.name.clone()))
            .collect(),
        overrides,
        problems,
    })
}

/// Has the project use the library at `path`, or none. `path` can be a full
/// one: `screens.json` gets it relative to the project. Writes only that file.
pub fn set_library(project: &mut Project, path: Option<&str>) -> Result<(), LibraryError> {
    let after = with_library(project, path)?;
    after.save_manifest()?;
    *project = after;
    Ok(())
}

/// The component of each instance in a layer, by the instance's id.
fn find_instances(node: &Node, out: &mut BTreeMap<String, String>) {
    if let Some(component) = &node.component {
        out.insert(node.id.clone(), component.clone());
    }
    for child in &node.children {
        find_instances(child, out);
    }
}

/// The props that name an image, by component.
type ImageProps = BTreeMap<String, BTreeSet<String>>;

fn image_props(components: &BTreeMap<String, Loaded<Component>>) -> ImageProps {
    fn prop(value: &str) -> Option<&str> {
        token_ref(value)?.strip_prefix("props.")
    }
    fn go(node: &Node, known: &ImageProps, out: &mut BTreeSet<String>) {
        out.extend(node.src.as_deref().and_then(prop).map(str::to_owned));
        if let (Some(id), Some(given)) = (&node.component, &node.props) {
            let passed = known.get(id).into_iter().flatten();
            let passed = passed.filter_map(|name| prop(given.get(name)?.as_str()?));
            out.extend(passed.map(str::to_owned));
        }
        for child in &node.children {
            go(child, known, out);
        }
    }
    let mut known = ImageProps::new();
    // A prop can be passed on to another component, so until nothing is new.
    loop {
        let mut next = known.clone();
        for (id, loaded) in components {
            go(
                &loaded.doc.root,
                &known,
                next.entry(id.clone()).or_default(),
            );
        }
        if next == known {
            return known;
        }
        known = next;
    }
}

impl Project {
    /// Whether a file is the project's own, so that it can be written. One
    /// outside the project folder or in its library is only read.
    pub fn is_own(&self, path: &Path) -> bool {
        let root = tidy(&self.root);
        // The library can be in the project, or the project in the library.
        let theirs = self.library.as_ref().is_some_and(|l| {
            let folder = tidy(&l.folder);
            is_under(&root, &folder) && is_under(&folder, &tidy(path))
        });
        is_under(&root, &tidy(path)) && !theirs
    }

    /// Whether a file, relative to the project root, is its library's.
    pub fn in_library(&self, path: &str) -> bool {
        self.library.is_some() && self.is_in_library(&self.root.join(path))
    }

    /// [`Project::in_library`], for a path that is not relative to the root.
    pub fn is_in_library(&self, path: &Path) -> bool {
        self.library.as_ref().is_some_and(|l| {
            let mut dirs = LIBRARY_DIRS.iter().chain([&ASSETS_DIR]);
            let path = tidy(path);
            dirs.any(|d| path.starts_with(tidy(&l.folder.join(d))))
        })
    }

    /// Whether the project names a library that can't be used.
    pub fn library_missing(&self) -> bool {
        self.library_missing
    }
}
