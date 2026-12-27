//! Walks a folder looking for files the detectors read. It writes nothing and
//! runs nothing, `git` included: a repo's own git config can name programs to
//! run, and this may be a repo someone just downloaded.

use super::SetupError;
use super::detect::{
    APPS, FoundApp, FoundTokens, guess_tokens, is_token_folder, may_have_tokens, read_tokens,
    wants_tokens, whole_apps,
};
use super::lookalikes::{self, Kind, LooksLikeTokens};
use super::pages::{in_page_folder, may_be_page};
use super::themes::light_files;
use crate::project::MANIFEST_FILE;
use ignore::gitignore::{Gitignore, GitignoreBuilder};
use serde::Serialize;
use std::collections::VecDeque;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Dependencies and build output, which say nothing about the app itself.
/// Hidden folders are skipped too.
const SKIPPED_FOLDERS: &[&str] = &[
    "node_modules",
    "bower_components",
    "vendor",
    "third_party",
    "Pods",
    "Carthage",
    "DerivedData",
    "SourcePackages",
    "build",
    "dist",
    "out",
    "target",
    "coverage",
    "storybook-static",
    "venv",
    "__pycache__",
];

/// How much a scan reads before it stops.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// Levels of folders below the scanned one.
    pub depth: usize,
    /// Files and folders looked at.
    pub entries: usize,
    /// Size of one file, in bytes. Larger ones are skipped.
    pub file_bytes: u64,
    /// Bytes read from all files together.
    pub total_bytes: u64,
    /// Bytes read from JSON files that only might have tokens, by their names.
    pub guess_bytes: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            depth: 8,
            entries: 50_000,
            file_bytes: 4 << 20,
            total_bytes: 64 << 20,
            guess_bytes: 16 << 20,
        }
    }
}

/// What a scan found. Paths in it are relative to `root`, with forward slashes.
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Found {
    pub root: PathBuf,
    /// Those nearest the root first.
    pub apps: Vec<FoundApp>,
    pub tokens: Vec<FoundTokens>,
    /// Files whose names say they have an app's colors or sizes, in a form that
    /// can't be imported. They aren't read.
    pub looks_like_tokens: Vec<LooksLikeTokens>,
    /// Folders that already are Screens projects (`""` is the root). Nothing
    /// inside them is reported.
    pub projects: Vec<String>,
    /// Files and folders that would have been read but could not be.
    pub skipped: Vec<Skipped>,
    /// The scan stopped at one of its [`Limits`], so there may be more.
    pub truncated: bool,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Skipped {
    pub path: String,
    pub reason: String,
}

/// The Screens projects that belong with a folder, for someone who names the
/// app's folder and means its project. The folder itself comes first, then the
/// folders directly in it and in the place where new projects go
/// ([`super::default_parent`]), and only then the ones deeper inside. Later ones
/// aren't looked for once some are found, so examples or fixtures in a repo
/// don't count next to its own project.
pub fn projects_near(root: &Path) -> Vec<PathBuf> {
    let Ok(root) = std::path::absolute(root) else {
        return Vec::new();
    };
    let root = crate::modes::tidy(&root);
    let has_manifest = |dir: &Path| dir.join(MANIFEST_FILE).is_file();
    if has_manifest(&root) {
        return vec![root];
    }
    // By its name, one whose manifest is broken counts too, to be reported.
    let named = |dir: &Path| dir.extension().is_some_and(|e| e == "screens") && has_manifest(dir);
    let mut near: Vec<PathBuf> = [root.clone(), super::default_parent(&root)]
        .iter()
        .filter_map(|dir| std::fs::read_dir(dir).ok())
        .flatten()
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|dir| named(dir) || is_project(dir))
        .collect();
    near.sort();
    near.dedup();
    if near.is_empty()
        && let Ok(found) = scan(&root)
    {
        near = found.projects.iter().map(|p| root.join(p)).collect();
    }
    near
}

/// Looks for apps, tokens and Screens projects in a folder. Fails only when
/// the folder itself can't be read; anything odd inside it is reported in
/// [`Found::skipped`].
pub fn scan(root: &Path) -> Result<Found, SetupError> {
    scan_with(root, &Limits::default())
}

/// [`scan`] with limits of your own.
pub fn scan_with(root: &Path, limits: &Limits) -> Result<Found, SetupError> {
    let mut scan = Scan::new(root, limits, false)?;
    let root = scan.found.root.clone();
    let files = scan.walk(&root);
    // Apps first, so that a repo with a lot of CSS still has its apps read.
    scan.read_apps(&files);
    for rel in files.iter().filter(|f| wants_tokens(f)) {
        match scan.read(rel).and_then(|text| read_tokens(rel, &text)) {
            Ok(tokens) => scan.found.tokens.extend(tokens),
            Err(reason) => scan.skip(rel, reason),
        }
    }
    // Last, and with a limit of their own. Those that turn out to be something else
    // are nobody's concern, so they aren't reported.
    let mut left = limits.guess_bytes;
    for rel in &files {
        if !may_have_tokens(rel, scan.in_tokens) {
            continue;
        }
        if left == 0 {
            scan.found.truncated = true;
            break;
        }
        let Ok(text) = read_text(&root.join(rel), limits.file_bytes) else {
            continue;
        };
        left = left.saturating_sub(text.len() as u64);
        scan.found.tokens.extend(guess_tokens(rel, &text));
    }
    let tokens = &mut scan.found.tokens;
    let names: Vec<_> = tokens.iter().map(|t| (t.file.clone(), &t.paths)).collect();
    let light = light_files(&names);
    for (i, light) in light.into_iter().enumerate() {
        tokens[i].dark_for = light.map(|l| tokens[l].file.clone());
    }
    Ok(scan.found)
}

/// The apps in a folder, and the files that could be their pages. Tokens and
/// other projects aren't looked for.
pub(super) fn page_files(root: &Path, limits: &Limits) -> Result<(Found, Vec<String>), SetupError> {
    let mut scan = Scan::new(root, limits, true)?;
    let root = scan.found.root.clone();
    let files = scan.walk(&root);
    scan.read_apps(&files);
    Ok((scan.found, files))
}

/// Whether a folder is one for tokens, or in one, by the names around it. That of
/// a whole repository says nothing about each of its files.
fn in_token_folder(root: &Path) -> bool {
    root.ancestors()
        .take(3)
        .take_while(|dir| !dir.join(".git").exists())
        .filter_map(Path::file_name)
        .any(|name| is_token_folder(&name.to_string_lossy()))
}

/// The `.gitignore` files that apply in a folder, its own first.
struct Rules {
    own: Gitignore,
    outer: Option<Arc<Rules>>,
}

impl Rules {
    /// The rules of a folder, which are its parent's when it adds none.
    fn read(dir: &Path, outer: Option<Arc<Rules>>) -> Option<Arc<Rules>> {
        let file = dir.join(".gitignore");
        // Not through a link, and never a pipe or device, which could block.
        if !file.symlink_metadata().is_ok_and(|m| m.is_file()) {
            return outer;
        }
        let Ok(text) = read_text(&file, 1 << 20) else {
            return outer;
        };
        let mut builder = GitignoreBuilder::new(dir);
        for line in text.lines() {
            // git skips lines it can't read as well.
            let _ = builder.add_line(None, line);
        }
        match builder.build() {
            Ok(own) => Some(Arc::new(Rules { own, outer })),
            Err(_) => outer,
        }
    }

    /// The rules from above `root`, when it is inside a git repo.
    fn above(root: &Path) -> Option<Arc<Rules>> {
        let repo = root.ancestors().find(|d| d.join(".git").exists())?;
        let mut between: Vec<&Path> = root
            .ancestors()
            .skip(1)
            .take_while(|d| d.starts_with(repo))
            .collect();
        between.reverse();
        between
            .into_iter()
            .fold(None, |outer, dir| Rules::read(dir, outer))
    }

    fn ignores(mut rules: Option<&Arc<Rules>>, path: &Path, is_dir: bool) -> bool {
        while let Some(r) = rules {
            let m = r.own.matched(path, is_dir);
            if !m.is_none() {
                return m.is_ignore();
            }
            rules = r.outer.as_ref();
        }
        false
    }
}

struct Scan<'a> {
    limits: &'a Limits,
    bytes_left: u64,
    /// The scanned folder is one for tokens, or in one.
    in_tokens: bool,
    /// Look for the pages of apps, in place of tokens.
    pages: bool,
    found: Found,
}

impl<'a> Scan<'a> {
    fn new(root: &Path, limits: &'a Limits, pages: bool) -> Result<Self, SetupError> {
        let root = crate::modes::tidy(&std::path::absolute(root).map_err(SetupError::at(root))?);
        if !root.is_dir() {
            return Err(SetupError::NotAFolder(root));
        }
        std::fs::read_dir(&root).map_err(SetupError::at(&root))?;
        Ok(Scan {
            limits,
            bytes_left: limits.total_bytes,
            in_tokens: in_token_folder(&root),
            pages,
            found: Found {
                root,
                apps: Vec::new(),
                tokens: Vec::new(),
                looks_like_tokens: Vec::new(),
                projects: Vec::new(),
                skipped: Vec::new(),
                truncated: false,
            },
        })
    }

    fn read_apps(&mut self, files: &[String]) {
        for rel in files {
            for detector in APPS.iter().filter(|d| (d.wants)(rel)) {
                let app = self.read(rel).and_then(|text| (detector.read)(rel, &text));
                match app {
                    Ok(app) => self.found.apps.extend(app),
                    Err(reason) => self.skip(rel, reason),
                }
            }
        }
        self.found.apps = whole_apps(std::mem::take(&mut self.found.apps));
    }

    fn skip(&mut self, path: &str, reason: String) {
        self.found.skipped.push(Skipped {
            path: path.to_owned(),
            reason,
        });
    }

    /// The files a detector wants, one level of folders after the other, so a
    /// limit cuts off the deepest ones.
    fn walk(&mut self, root: &Path) -> Vec<String> {
        let mut files = Vec::new();
        let mut seen = 0;
        let mut queue = VecDeque::from([(root.to_owned(), String::new(), 0, Rules::above(root))]);
        while let Some((dir, prefix, depth, outer)) = queue.pop_front() {
            // An app can have its project at its top.
            if is_project(&dir) && !(self.pages && depth == 0) {
                self.found.projects.push(prefix);
                continue;
            }
            let entries = match std::fs::read_dir(&dir) {
                Ok(entries) => entries,
                Err(e) => {
                    self.skip(&prefix, e.to_string());
                    continue;
                }
            };
            let mut names = Vec::new();
            for entry in entries.flatten() {
                if seen == self.limits.entries {
                    self.found.truncated = true;
                    break;
                }
                seen += 1;
                // This is the entry itself, not what a link points to.
                let Ok(kind) = entry.file_type() else {
                    continue;
                };
                let name = entry.file_name().to_string_lossy().into_owned();
                // Links, pipes and devices are neither.
                if kind.is_dir() || kind.is_file() {
                    names.push((name, entry.path(), kind.is_dir()));
                }
            }
            names.sort();
            let rules = Rules::read(&dir, outer);
            for (name, path, is_dir) in names {
                let rel = if prefix.is_empty() {
                    name.clone()
                } else {
                    format!("{prefix}/{name}")
                };
                let color_set = lookalikes::color_set(&rel).filter(|_| is_dir && !self.pages);
                let looks = lookalikes::looks_like(&rel).filter(|_| !is_dir && !self.pages);
                let wanted = if is_dir {
                    // A page can be called `build`, but none is in a dependency.
                    let page = self.pages && name != "node_modules" && in_page_folder(&prefix);
                    !name.starts_with('.') && (page || !SKIPPED_FOLDERS.contains(&name.as_str()))
                } else if self.pages {
                    may_be_page(&rel) || APPS.iter().any(|d| (d.wants)(&rel))
                } else {
                    wants_tokens(&rel)
                        || may_have_tokens(&rel, self.in_tokens)
                        || APPS.iter().any(|d| (d.wants)(&rel))
                };
                if !(wanted || looks.is_some()) || Rules::ignores(rules.as_ref(), &path, is_dir) {
                    continue;
                }
                let found = &mut self.found.looks_like_tokens;
                if let Some(catalog) = color_set {
                    lookalikes::add(found, Kind::XcodeColorSets, catalog);
                    continue;
                }
                if let Some(kind) = looks {
                    lookalikes::add(found, kind, &rel);
                }
                if !wanted {
                    continue;
                }
                if !is_dir {
                    files.push(rel);
                } else if depth < self.limits.depth {
                    queue.push_back((path, rel, depth + 1, rules.clone()));
                } else {
                    self.found.truncated = true;
                }
            }
        }
        files
    }

    fn read(&mut self, rel: &str) -> Result<String, String> {
        if self.bytes_left == 0 {
            self.found.truncated = true;
            return Err("not read: the scan reached its size limit".into());
        }
        let text = read_text(&self.found.root.join(rel), self.limits.file_bytes)?;
        self.bytes_left = self.bytes_left.saturating_sub(text.len() as u64);
        Ok(text)
    }
}

/// A file's text, up to a size. Bytes that aren't UTF-8 are replaced, so an odd
/// character in a comment doesn't hide the rest.
pub(super) fn read_text(path: &Path, max: u64) -> Result<String, String> {
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut bytes = Vec::new();
    file.take(max + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > max {
        return Err(format!("not read: larger than {} KB", max / 1024));
    }
    let text = String::from_utf8_lossy(&bytes);
    Ok(text.strip_prefix('\u{feff}').unwrap_or(&text).to_owned())
}

/// Other tools could use the same file name, so the format has to match.
fn is_project(dir: &Path) -> bool {
    let manifest = dir.join(MANIFEST_FILE);
    manifest.symlink_metadata().is_ok_and(|m| m.is_file())
        && read_text(&manifest, 1 << 20)
            .ok()
            .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
            .is_some_and(|m| {
                m["format"]
                    .as_str()
                    .is_some_and(|f| f.starts_with("screens/"))
            })
}
