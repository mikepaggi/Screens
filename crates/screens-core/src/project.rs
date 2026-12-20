//! Loading and saving a project folder:
//!
//! ```text
//! my-app.screens/
//!   screens.json            manifest
//!   tokens/*.tokens.json    DTCG tokens
//!   components/*.json       one component per file
//!   screens/*.json          one screen per file
//!   templates/*.json        screen documents that new screens start from
//!   assets/                 images and fonts, referenced by relative path
//! ```

use crate::diagnostic::Diagnostic;
use crate::model::{Component, FORMAT_VERSION, Manifest, Screen};
use crate::tokens::TokenSet;
use serde::Serialize;
use serde::de::DeserializeOwned;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub const MANIFEST_FILE: &str = "screens.json";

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

#[derive(Clone, Debug)]
pub struct Project {
    pub root: PathBuf,
    pub manifest: Manifest,
    pub tokens: TokenSet,
    pub components: BTreeMap<String, Loaded<Component>>,
    pub screens: BTreeMap<String, Loaded<Screen>>,
    /// Screen documents to start new screens from (`templates/*.json`).
    pub templates: BTreeMap<String, Loaded<Screen>>,
    /// Problems found while reading files that did not stop the load.
    pub load_diagnostics: Vec<Diagnostic>,
    /// Edits stay in memory and are never written, for previews.
    detached: bool,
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

        let token_files: Vec<PathBuf> = if manifest.tokens.is_empty() {
            list_files(&root.join("tokens"), ".tokens.json")?
        } else {
            manifest.tokens.iter().map(|t| root.join(t)).collect()
        };
        let mut tokens = TokenSet::default();
        for file in &token_files {
            if let Err(e) = tokens.load_file(file) {
                diags
                    .push(Diagnostic::error("token-file", e.to_string()).in_file(rel(&root, file)));
            }
        }

        let components =
            load_docs::<Component>(&root, "components", &mut diags, |c| (&c.id, &c.format))?;
        let screens = load_docs::<Screen>(&root, "screens", &mut diags, |s| (&s.id, &s.format))?;
        let templates =
            load_docs::<Screen>(&root, "templates", &mut diags, |s| (&s.id, &s.format))?;

        Ok(Project {
            root,
            manifest,
            tokens,
            components,
            screens,
            templates,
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

    /// Writes `screens.json` in canonical form. A detached project writes
    /// nothing and returns the path it would have written.
    /// Screen ids in display order: those listed in `screens.json`'s
    /// `screens` first, then the rest by file name.
    pub fn screen_order(&self) -> Vec<String> {
        let mut order: Vec<String> = self
            .manifest
            .screens
            .iter()
            .filter(|id| self.screens.contains_key(*id))
            .cloned()
            .collect();
        order.dedup();
        let mut rest: Vec<&Loaded<Screen>> = self
            .screens
            .values()
            .filter(|s| !order.contains(&s.doc.id))
            .collect();
        rest.sort_by(|a, b| a.path.cmp(&b.path));
        order.extend(rest.into_iter().map(|s| s.doc.id.clone()));
        order
    }

    /// The screens in display order (see `screen_order`).
    pub fn ordered_screens(&self) -> Vec<&Loaded<Screen>> {
        self.screen_order()
            .iter()
            .filter_map(|id| self.screens.get(id))
            .collect()
    }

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
        if self.detached {
            return Ok(());
        }
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(path, to_canonical_json(doc))?;
        Ok(())
    }

    /// Writes a screen to `screens/<id>.json` in canonical form. A detached
    /// project writes nothing and returns the path it would have written.
    pub fn save_screen(&self, screen: &Screen) -> Result<PathBuf, ProjectError> {
        let dir = self.root.join("screens");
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

fn rel(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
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
            diags.push(
                Diagnostic::error(
                    "duplicate-id",
                    format!("id `{id}` is also used by {}", prev.path),
                )
                .in_file(&path),
            );
            continue;
        }
        let id = id.clone();
        out.insert(id, Loaded { path, doc });
    }
    Ok(out)
}
