//! Reviewing uncommitted work screen by screen: how each screen looked at the
//! last commit, next to how it looks now.
//!
//! The before side is the whole project as of that commit, with its own
//! tokens, components and images, so a screen whose own file did not change
//! still shows up when a token or component changed how it looks. Nothing
//! here writes to the project or the repo.
//!
//! The older version can also be one kept in memory, such as from just before
//! an agent's edit. [`Review::glance`] describes that for someone watching.

use crate::breakpoints::{screen_in_state, system_breakpoints};
use crate::diff::{FieldChange, LayerChange, LayerState, ScreenDiff, all_layers, compare_with};
use crate::git::{Change, ChangeState, Checkout, FileKind, GitError, Repo, Status, is_json_file};
use crate::library::{LIBRARY_DIRS, library_files, library_path};
use crate::model::{Area, Modes, Node, NodeType, Screen, Severity};
use crate::modes;
use crate::project::{MANIFEST_FILE, Project, ProjectError};
use crate::resolve::{ResolvedScreen, TextMeasurer, View, resolve_view};
use serde::Serialize;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::Path;

mod glance;
pub use glance::{Glance, GlanceCounts, GlanceLayer, GlanceLayout, Mark};

/// The project as of the last commit.
pub struct Committed {
    /// The commit's full hash, or `None` before the first commit.
    pub commit: Option<String>,
    /// `None` when the commit does not have the project.
    project: Option<Result<Project, String>>,
    checkout: Option<Checkout>,
    /// Images looked for so far. They are written when a screen first needs
    /// them, since a project can hold many.
    images: RefCell<HashSet<String>>,
}

impl Committed {
    /// Reads the project from the last commit. Keep the result until
    /// [`Repo::head`] says there is another one.
    pub fn load(repo: &Repo) -> Result<Committed, GitError> {
        Committed::at(repo, repo.head()?)
    }

    /// Reads the project from any commit, by its full hash.
    pub fn at(repo: &Repo, commit: Option<String>) -> Result<Committed, GitError> {
        let mut committed = Committed {
            commit,
            project: None,
            checkout: None,
            images: RefCell::default(),
        };
        let Some(commit) = &committed.commit else {
            return Ok(committed);
        };
        let checkout = Checkout::new(repo, commit)?;
        let mut paths = vec![MANIFEST_FILE.to_owned()];
        checkout.write(&checkout.list(&paths)?)?;
        let manifest = checkout.root().join(MANIFEST_FILE);
        paths = ["tokens", "components", "screens", "explorations", "strings"]
            .map(String::from)
            .into();
        // Token files can be anywhere the manifest says.
        if let Ok(text) = std::fs::read_to_string(manifest)
            && let Ok(doc) = serde_json::from_str::<serde_json::Value>(&text)
            && let Some(listed) = doc["tokens"].as_array()
        {
            paths.extend(listed.iter().filter_map(|t| t.as_str().map(str::to_owned)));
        }
        let library = library_path(&checkout.root());
        if let Some(library) = &library {
            paths.extend(LIBRARY_DIRS.map(|d| format!("{library}/{d}")));
        }
        let mut files = checkout.list(&paths)?;
        files.retain(|f| is_json_file(f));
        checkout.write(&files)?;
        if let Some(library) = &library {
            stand_in(&checkout, repo.root(), library);
        }
        // A resolver file can name more, anywhere in the project.
        let mut more = Vec::new();
        for file in files.iter().filter_map(|f| checkout.in_project(f)) {
            if file.ends_with(modes::RESOLVER_SUFFIX)
                && let Ok(text) = std::fs::read_to_string(checkout.root().join(file))
                && let Ok(doc) = serde_json::from_str(&text)
            {
                let dir = std::path::Path::new(file).parent().unwrap_or("".as_ref());
                more.extend(modes::referenced_files(&doc).iter().map(|f| {
                    let path = modes::tidy(&dir.join(f));
                    path.to_string_lossy().replace('\\', "/")
                }));
            }
        }
        let mut more = checkout.list(&more)?;
        more.retain(|f| !files.contains(f));
        checkout.write(&more)?;
        committed.project = match Project::open(checkout.root()) {
            Ok(p) => Some(Ok(p.detached())),
            Err(ProjectError::NoManifest(_)) => None,
            Err(ProjectError::Invalid { message, .. }) => {
                Some(Err(format!("{MANIFEST_FILE}: {message}")))
            }
            Err(e) => Some(Err(e.to_string())),
        };
        committed.checkout = Some(checkout);
        Ok(committed)
    }

    /// The project, when the commit has one that can be read. Its `root` is a
    /// temporary folder holding the files read so far.
    pub fn project(&self) -> Option<&Project> {
        self.project.as_ref()?.as_ref().ok()
    }

    /// Why the commit's project can't be read.
    pub fn error(&self) -> Option<&str> {
        self.project.as_ref()?.as_ref().err().map(String::as_str)
    }

    /// Makes the images a screen draws available under the project's `root`.
    /// One git does not track (and does not call new) has no older version, so
    /// the file there is now stands in for it.
    fn fetch_images(&self, screen: &ResolvedScreen, now: &Project, changed: &HashSet<&str>) {
        let (Some(checkout), Some(project)) = (&self.checkout, self.project()) else {
            return;
        };
        for src in images(screen) {
            if !self.images.borrow_mut().insert(src.to_owned()) {
                continue;
            }
            // An image that can't be had is drawn as missing, as anywhere else.
            let found = checkout.list(&[src.to_owned()]).unwrap_or_default();
            let _ = checkout.write(&found);
            let to = project.root.join(src);
            let inside = src.split(['/', '\\']).all(|p| p != "..") && !src.starts_with('/');
            let usable = inside || (project.in_library(src) && checkout.holds(&to));
            if found.is_empty() && usable && !changed.contains(plain(src)) {
                if let Some(dir) = to.parent() {
                    let _ = std::fs::create_dir_all(dir);
                }
                let _ = std::fs::copy(now.root.join(src), to);
            }
        }
    }
}

/// Copies the library's design files as they are now into `checkout`, when the
/// commit doesn't have them: it is in another repo, or a submodule. Without
/// them every screen would look changed. What can't be copied is missing, as
/// it is anywhere else.
fn stand_in(checkout: &Checkout, now: &Path, library: &str) {
    let to = checkout.root().join(library);
    if !checkout.holds(&to) || LIBRARY_DIRS.iter().any(|d| to.join(d).is_dir()) {
        return;
    }
    let from = now.join(library);
    for file in library_files(&from) {
        let Ok(rest) = file.strip_prefix(&from) else {
            continue;
        };
        let copy = to.join(rest);
        if let Some(dir) = copy.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::copy(&file, copy);
    }
}

/// How a screen is different from the last commit.
#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ScreenState {
    Added,
    Deleted,
    Renamed,
    /// Its own file changed.
    Modified,
    /// Its own file did not change, but a token, component or image it uses
    /// did, and it looks different for it.
    Affected,
}

/// How many layers are different, at any breakpoint and in any mode.
#[derive(Serialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LayerCounts {
    pub added: usize,
    pub changed: usize,
    pub removed: usize,
}

/// One screen to review.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ScreenChange {
    /// The screen's file, relative to the project folder: where it is now, or
    /// where it was when it is deleted.
    pub path: String,
    /// Where a renamed file was.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub old_path: Option<String>,
    /// The screen's name, or its file's when the screen can't be read.
    pub name: String,
    pub state: ScreenState,
    pub layers: LayerCounts,
    /// False when the file changed but nothing in the design did, such as a
    /// comment or a token with another name and the same value.
    pub different: bool,
    /// Changed files, other than its own, that can change how it looks.
    pub causes: Vec<String>,
    /// Token modes, by collection, with changes that do not show in the modes
    /// the screen is set to, such as a new color for dark mode.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub modes: BTreeMap<String, Vec<String>>,
}

/// Whether a layout is in both versions, and if so whether it is the same.
#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum LayoutState {
    Added,
    Removed,
    Changed,
    Same,
}

/// Which look of a screen: at a breakpoint, in one of its states, or both.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Place<'a> {
    /// `None` for the base design.
    pub breakpoint: Option<&'a str>,
    /// `None` for the normal design.
    pub state: Option<&'a str>,
}

impl<'a> From<Option<&'a str>> for Place<'a> {
    /// The normal design at a breakpoint.
    fn from(breakpoint: Option<&'a str>) -> Self {
        Place {
            breakpoint,
            state: None,
        }
    }
}

/// One of a screen's layouts: its base design or a breakpoint, in its normal
/// design or a state.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Layout {
    /// `None` for the base design.
    pub breakpoint: Option<String>,
    pub min_width: Option<f64>,
    /// The state of the screen, or `None` for its normal design.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub screen_state: Option<String>,
    pub state: LayoutState,
}

/// One side of a comparison.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Version {
    pub width: f64,
    pub height: f64,
    /// Why this version can't be drawn. The size is then 0.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// Files this version needs that can't be read, so parts of the screen
    /// may be drawn as missing.
    pub unreadable: Vec<String>,
}

/// A screen before and after, at one breakpoint and in one state.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Comparison {
    pub screen: ScreenChange,
    /// Every layout either version has, narrowest first, then those of each
    /// designed state.
    pub layouts: Vec<Layout>,
    /// The layout compared, or `None` for the base design.
    pub breakpoint: Option<String>,
    /// The state compared, or `None` for the normal design.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub screen_state: Option<String>,
    /// The mode of every token collection, for layers that do not set one.
    #[serde(skip_serializing_if = "Modes::is_empty")]
    pub modes: Modes,
    /// `None` when there is no such version: a new screen or breakpoint has
    /// no before, a deleted one no after.
    pub before: Option<Version>,
    pub after: Option<Version>,
    /// See [`ScreenDiff`]. Both empty when either version can't be drawn.
    pub fields: Vec<FieldChange>,
    pub layers: Vec<LayerChange>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Which {
    Before,
    After,
}

#[derive(Debug, thiserror::Error, PartialEq)]
pub enum ReviewError {
    #[error("`{0}` is not a screen, now or in the last commit")]
    NoScreen(String),
    #[error("`{0}` has no such version, breakpoint or state")]
    NoVersion(String),
    #[error("{0}")]
    Unreadable(String),
}

/// A screen file in one version of the project.
#[derive(Clone, Debug)]
struct File {
    path: String,
    /// The screen's id, or why the file can't be read.
    screen: Result<String, String>,
}

/// The same screen in both versions.
#[derive(Clone, Debug)]
struct Pair {
    before: Option<File>,
    after: Option<File>,
}

impl Pair {
    fn path(&self) -> &str {
        let file = self.after.as_ref().or(self.before.as_ref());
        file.map_or("", |f| f.path.as_str())
    }

    fn has(&self, path: &str) -> bool {
        [&self.before, &self.after]
            .into_iter()
            .flatten()
            .any(|f| f.path == path)
    }
}

/// One layout of one version of a screen.
enum Drawn {
    /// This version does not have the screen, or the layout.
    Absent,
    Unreadable(String),
    Screen(Box<ResolvedScreen>),
}

/// The older version of the project.
#[derive(Clone, Copy)]
enum Before<'a> {
    Commit(&'a Committed),
    /// One kept in memory, whose images are the ones there are now.
    Kept(&'a Project),
}

impl<'a> Before<'a> {
    /// The project, when there is one that can be read.
    fn project(self) -> Option<&'a Project> {
        match self {
            Before::Commit(c) => c.project(),
            Before::Kept(p) => Some(p),
        }
    }

    /// Why the project can't be read.
    fn error(self) -> Option<&'a str> {
        match self {
            Before::Commit(c) => c.error(),
            Before::Kept(_) => None,
        }
    }
}

/// Called with each comparison a summary is made of: the breakpoint, the
/// token mode when it isn't one the screen is set to, what is different, and
/// both versions.
type Visit<'v> = dyn FnMut(Place, Option<(&str, &str)>, &ScreenDiff, &Drawn, &Drawn) + 'v;

/// Compares the project with how it was at the last commit, or at any earlier
/// time it was kept from.
pub struct Review<'a> {
    before: Before<'a>,
    after: &'a Project,
    /// The commit `after` is from, when it isn't the project as it is now.
    after_commit: Option<&'a Committed>,
    /// Has the images git doesn't track.
    files: &'a Project,
    measurer: &'a dyn TextMeasurer,
    changes: &'a [Change],
    changed: HashSet<&'a str>,
    pairs: Vec<Pair>,
    /// Token modes to draw the screens in instead of their own.
    preview: Modes,
}

impl<'a> Review<'a> {
    /// `status` is the repo's, read along with `after`.
    pub fn new(
        repo: &Repo,
        before: &'a Committed,
        after: &'a Project,
        status: &'a Status,
        measurer: &'a dyn TextMeasurer,
    ) -> Result<Review<'a>, GitError> {
        let before = Before::Commit(before);
        let mut review = Review::unpaired(before, after, &status.changes, measurer);
        review.pairs = review.pair(Some(repo))?;
        Ok(review)
    }

    /// Compares two versions of the project without git. `changes` are the
    /// files that are different.
    pub fn between(
        before: &'a Project,
        after: &'a Project,
        changes: &'a [Change],
        measurer: &'a dyn TextMeasurer,
    ) -> Review<'a> {
        let mut review = Review::unpaired(Before::Kept(before), after, changes, measurer);
        // Only asking git can fail.
        review.pairs = review.pair(None).unwrap_or_default();
        review
    }

    /// Compares two commits, such as both sides of a merge, or a pull request. `now` is the
    /// project as it is. `None` when `after` has no project that can be read.
    pub fn commits(
        repo: &Repo,
        before: &'a Committed,
        after: &'a Committed,
        now: &'a Project,
        changes: &'a [Change],
        measurer: &'a dyn TextMeasurer,
    ) -> Result<Option<Review<'a>>, GitError> {
        let Some(project) = after.project() else {
            return Ok(None);
        };
        let mut review = Review::unpaired(Before::Commit(before), project, changes, measurer);
        review.after_commit = Some(after);
        review.files = now;
        review.pairs = review.pair(Some(repo))?;
        Ok(Some(review))
    }

    fn unpaired(
        before: Before<'a>,
        after: &'a Project,
        changes: &'a [Change],
        measurer: &'a dyn TextMeasurer,
    ) -> Review<'a> {
        let changed = changes
            .iter()
            .flat_map(|c| [Some(c.path.as_str()), c.old_path.as_deref()])
            .flatten()
            .collect();
        Review {
            before,
            after,
            after_commit: None,
            files: after,
            measurer,
            changes,
            changed,
            pairs: Vec::new(),
            preview: Modes::new(),
        }
    }

    /// Draws both versions in other token modes, as a preview on the canvas
    /// does. A version without one of them keeps its own.
    pub fn in_modes(mut self, modes: &Modes) -> Self {
        self.preview = modes.clone();
        self
    }

    /// Every screen whose file changed or that looks different, in the
    /// project's screen order, then deleted ones.
    pub fn screens(&self) -> Vec<ScreenChange> {
        self.candidates()
            .map(|p| self.summary(p).0)
            .filter(|s| s.different || s.state != ScreenState::Affected)
            .collect()
    }

    /// The screens that could look different, in the order of `screens`.
    fn candidates(&self) -> impl Iterator<Item = &Pair> {
        // With only screen files changed, the rest can't look different. A
        // section only groups them.
        let shared = self.changes.iter().any(|c| {
            !matches!(
                c.kind,
                FileKind::Screen | FileKind::Template | FileKind::Section
            )
        }) || [self.before.project(), Some(self.after)]
            .into_iter()
            .flatten()
            // Git is asked about the project folder only.
            .any(|p| {
                if p.library.is_some() {
                    return true;
                }
                let files = p.manifest.tokens.iter().chain(&p.modes.sources);
                files.into_iter().any(|t| t.contains(".."))
            });
        self.pairs
            .iter()
            .filter(move |p| shared || self.own_file_changed(p))
    }

    /// The screen with its file at `path`, now or at the last commit.
    pub fn compare<'p>(
        &self,
        path: &str,
        place: impl Into<Place<'p>>,
    ) -> Result<Comparison, ReviewError> {
        let place = place.into();
        let pair = self.find(path)?;
        let (screen, layouts) = self.summary(pair);
        if !layouts.iter().any(|l| {
            l.breakpoint.as_deref() == place.breakpoint && l.screen_state.as_deref() == place.state
        }) {
            return Err(ReviewError::NoVersion(path.into()));
        }
        let (before, after) = self.draw(pair, place, &self.preview);
        let diff = self.diff(pair, place, &before, &after);
        Ok(Comparison {
            screen,
            layouts,
            breakpoint: place.breakpoint.map(str::to_owned),
            screen_state: place.state.map(str::to_owned),
            modes: match (&before, &after) {
                (_, Drawn::Screen(s)) | (Drawn::Screen(s), _) => s.modes.clone(),
                _ => Modes::new(),
            },
            before: version(&before, self.before.project()),
            after: version(&after, Some(self.after)),
            fields: diff.fields,
            layers: diff.layers,
        })
    }

    /// One side of [`Review::compare`], to draw, with the folder its image
    /// paths are relative to.
    pub fn version<'p>(
        &self,
        path: &str,
        place: impl Into<Place<'p>>,
        which: Which,
    ) -> Result<(ResolvedScreen, &std::path::Path), ReviewError> {
        let (before, after) = self.draw(self.find(path)?, place.into(), &self.preview);
        let (drawn, project) = match which {
            Which::Before => (before, self.before.project()),
            Which::After => (after, Some(self.after)),
        };
        match (drawn, project) {
            (Drawn::Screen(s), Some(p)) => Ok((*s, &p.root)),
            (Drawn::Unreadable(e), _) => Err(ReviewError::Unreadable(e)),
            _ => Err(ReviewError::NoVersion(path.into())),
        }
    }

    fn find(&self, path: &str) -> Result<&Pair, ReviewError> {
        // A file now at the path wins over one that was there before.
        let now = |p: &&Pair| p.path() == path;
        self.pairs
            .iter()
            .find(now)
            .or_else(|| self.pairs.iter().find(|p| p.has(path)))
            .ok_or_else(|| ReviewError::NoScreen(path.into()))
    }

    /// Finds each screen's file in both versions: by git's renames, then
    /// path, then screen id, then by how alike the files are.
    fn pair(&self, repo: Option<&Repo>) -> Result<Vec<Pair>, GitError> {
        let mut before = match (self.before.project(), self.before.error()) {
            (Some(p), _) => files(p),
            (None, None) => Vec::new(),
            // With no project to read, only a changed file is known to have
            // been there.
            (None, Some(e)) => self
                .changes
                .iter()
                .filter(|c| c.kind == FileKind::Screen && c.state != ChangeState::Added)
                .map(|c| File {
                    path: c.old_path.as_ref().unwrap_or(&c.path).clone(),
                    screen: Err(e.to_owned()),
                })
                .collect(),
        };
        let mut pairs: Vec<Pair> = files(self.after)
            .into_iter()
            .map(|f| Pair {
                before: None,
                after: Some(f),
            })
            .collect();
        link(&mut pairs, &mut before, |b, a| {
            self.changes
                .iter()
                .any(|c| c.path == a.path && c.old_path.as_ref() == Some(&b.path))
        });
        link(&mut pairs, &mut before, |b, a| b.path == a.path);
        link(&mut pairs, &mut before, |b, a| {
            b.screen.is_ok() && b.screen == a.screen
        });
        if let Some(old) = self.before.project()
            && let Some(repo) = repo
            && !before.is_empty()
            && pairs.iter().any(|p| p.before.is_none())
        {
            for area in Area::ALL {
                let dir = |p: &Project| p.root.join(area.dir());
                let (old, new) = (dir(old), dir(self.after));
                if !old.is_dir() || !new.is_dir() {
                    continue;
                }
                let renames = repo.renames(&old, &new)?;
                let is = |f: &File, name: &str| f.path == format!("{}/{name}", area.dir());
                link(&mut pairs, &mut before, |b, a| {
                    renames.iter().any(|(o, n)| is(b, o) && is(a, n))
                });
            }
        }
        pairs.extend(before.into_iter().map(|f| Pair {
            before: Some(f),
            after: None,
        }));
        Ok(pairs)
    }

    fn own_file_changed(&self, pair: &Pair) -> bool {
        self.changed.iter().any(|c| pair.has(c))
    }

    fn summary(&self, pair: &Pair) -> (ScreenChange, Vec<Layout>) {
        self.summary_with(pair, &mut |_, _, _, _, _| {})
    }

    fn summary_with(&self, pair: &Pair, visit: &mut Visit) -> (ScreenChange, Vec<Layout>) {
        let mut layouts = Vec::new();
        let mut seen: BTreeMap<String, LayerState> = BTreeMap::new();
        let mut causes = BTreeSet::new();
        let mut unreadable = false;
        let mut modes: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let breakpoints = self.breakpoints(pair);
        let states = std::iter::once(None).chain(self.states(pair).into_iter().map(Some));
        let looks = states.flat_map(|state| breakpoints.iter().map(move |b| (b, state)));
        for ((breakpoint, min_width), state_name) in looks {
            let bp = Place {
                breakpoint: breakpoint.as_deref(),
                state: state_name,
            };
            let (before, after) = self.draw(pair, bp, &Modes::new());
            let mut diff = self.diff(pair, bp, &before, &after);
            visit(bp, None, &diff, &before, &after);
            if let (Drawn::Screen(b), Drawn::Screen(a)) = (&before, &after) {
                let as_set = diff.clone();
                for (collection, mode) in self.other_modes(b, a) {
                    let preview = Modes::from([(collection.clone(), mode.clone())]);
                    let (b, a) = self.draw(pair, bp, &preview);
                    let other = self.diff(pair, bp, &b, &a);
                    visit(bp, Some((&collection, &mode)), &other, &b, &a);
                    if add_new(&as_set, &mut diff, other) {
                        let seen = modes.entry(collection).or_default();
                        if !seen.contains(&mode) {
                            seen.push(mode);
                        }
                        // An image can be one only this mode shows.
                        for drawn in [&b, &a] {
                            if let Drawn::Screen(s) = drawn {
                                self.add_causes(s, &mut causes);
                            }
                        }
                    }
                }
            }
            let state = match (&before, &after) {
                (Drawn::Absent, _) => LayoutState::Added,
                (_, Drawn::Absent) => LayoutState::Removed,
                (Drawn::Screen(_), Drawn::Screen(_)) if diff.is_empty() => LayoutState::Same,
                _ => LayoutState::Changed,
            };
            unreadable |= [&before, &after]
                .iter()
                .any(|d| matches!(d, Drawn::Unreadable(_)));
            for drawn in [&before, &after] {
                if let Drawn::Screen(s) = drawn {
                    self.add_causes(s, &mut causes);
                }
            }
            for layer in diff.layers {
                seen.entry(layer.id).or_insert(layer.state);
            }
            layouts.push(Layout {
                breakpoint: breakpoint.clone(),
                min_width: *min_width,
                screen_state: state_name.map(str::to_owned),
                state,
            });
        }
        let count = |state| seen.values().filter(|s| **s == state).count();
        let state = match (&pair.before, &pair.after) {
            (None, _) => ScreenState::Added,
            (_, None) => ScreenState::Deleted,
            (Some(b), Some(a)) if b.path != a.path => ScreenState::Renamed,
            _ if self.own_file_changed(pair) => ScreenState::Modified,
            _ => ScreenState::Affected,
        };
        let old_path = pair.before.as_ref().map(|f| f.path.clone());
        let change = ScreenChange {
            path: pair.path().to_owned(),
            old_path: old_path.filter(|p| p != pair.path()),
            name: self.name(pair),
            state,
            layers: LayerCounts {
                added: count(LayerState::Added),
                changed: count(LayerState::Changed),
                removed: count(LayerState::Removed),
            },
            different: unreadable || layouts.iter().any(|l| l.state != LayoutState::Same),
            causes: causes.into_iter().collect(),
            modes,
        };
        (change, layouts)
    }

    fn name(&self, pair: &Pair) -> String {
        let name = |file: &Option<File>, project: Option<&Project>| {
            let id = file.as_ref()?.screen.as_ref().ok()?;
            Some(project?.screen(id)?.doc.name.clone())
        };
        name(&pair.after, Some(self.after))
            .or_else(|| name(&pair.before, self.before.project()))
            .unwrap_or_else(|| {
                let file = pair.path().rsplit('/').next().unwrap_or_default();
                file.trim_end_matches(".json").to_owned()
            })
    }

    /// The base design, then every breakpoint either version uses, narrowest
    /// first.
    fn breakpoints(&self, pair: &Pair) -> Vec<(Option<String>, Option<f64>)> {
        let mut used: Vec<(Option<String>, Option<f64>)> = Vec::new();
        let sides = [
            (&pair.after, Some(self.after)),
            (&pair.before, self.before.project()),
        ];
        for (file, project) in sides {
            let Some((screen, project)) = document(file, project) else {
                continue;
            };
            let (system, _) = system_breakpoints(project);
            for name in screen.breakpoints.keys() {
                if !used.iter().any(|(n, _)| n.as_ref() == Some(name)) {
                    let min = system.iter().find(|b| b.name == *name).map(|b| b.min_width);
                    used.push((Some(name.clone()), min));
                }
            }
        }
        let width = |b: &(Option<String>, Option<f64>)| b.1.unwrap_or(f64::INFINITY);
        used.sort_by(|a, b| width(a).total_cmp(&width(b)));
        used.insert(0, (None, None));
        used
    }

    /// The states either version has a look for. One shown by another screen is
    /// reviewed there.
    fn states<'s>(&'s self, pair: &Pair) -> BTreeSet<&'s str> {
        [
            document(&pair.before, self.before.project()),
            document(&pair.after, Some(self.after)),
        ]
        .into_iter()
        .flatten()
        .flat_map(|(screen, _)| &screen.states)
        .filter(|(_, state)| !state.overrides.is_empty())
        .map(|(name, _)| name.as_str())
        .collect()
    }

    /// The modes to look for changes in beside the ones the screen is in: each
    /// collection's others, one at a time, as validation does. A mode only
    /// one version has is new, not a change to how the screen looked, and a
    /// screen that sets a mode is never shown in another.
    fn other_modes(
        &self,
        before: &ResolvedScreen,
        after: &ResolvedScreen,
    ) -> Vec<(String, String)> {
        let Some(old) = self.before.project() else {
            return Vec::new();
        };
        let all = self.after.modes.variations().into_iter();
        all.filter(|(c, mode)| {
            after.modes.get(&c.name).is_some_and(|m| m != mode)
                && old.modes.problem(&c.name, mode).is_none()
                && !before.own_modes.contains_key(&c.name)
                && !after.own_modes.contains_key(&c.name)
        })
        .map(|(c, mode)| (c.name.clone(), mode.to_owned()))
        .collect()
    }

    fn draw(&self, pair: &Pair, place: Place, modes: &Modes) -> (Drawn, Drawn) {
        let before = self.draw_side(&pair.before, self.before.project(), place, modes);
        if let (Drawn::Screen(s), Before::Commit(committed)) = (&before, self.before) {
            committed.fetch_images(s, self.files, &self.changed);
        }
        let after = self.draw_side(&pair.after, Some(self.after), place, modes);
        if let (Drawn::Screen(s), Some(committed)) = (&after, self.after_commit) {
            committed.fetch_images(s, self.files, &self.changed);
        }
        (before, after)
    }

    fn draw_side(
        &self,
        file: &Option<File>,
        project: Option<&Project>,
        place: Place,
        modes: &Modes,
    ) -> Drawn {
        let id = match file.as_ref().map(|f| &f.screen) {
            None => return Drawn::Absent,
            Some(Err(e)) => return Drawn::Unreadable(e.clone()),
            Some(Ok(id)) => id,
        };
        let Some((screen, project)) = document(file, project) else {
            return Drawn::Absent;
        };
        let undrawn = |s: &str| screen.states.get(s).is_none_or(|s| s.overrides.is_empty());
        if place
            .breakpoint
            .is_some_and(|b| !screen.breakpoints.contains_key(b))
            || place.state.is_some_and(undrawn)
        {
            return Drawn::Absent;
        }
        let view = View {
            breakpoint: place.breakpoint,
            state: place.state,
            modes: modes.clone(),
            ..View::default()
        };
        match resolve_view(project, id, &view, self.measurer) {
            Ok((resolved, _)) => Drawn::Screen(Box::new(resolved)),
            Err(e) => Drawn::Unreadable(e.to_string()),
        }
    }

    fn diff(&self, pair: &Pair, place: Place, before: &Drawn, after: &Drawn) -> ScreenDiff {
        let mut diff = match (before, after) {
            (Drawn::Screen(b), Drawn::Screen(a)) => {
                compare_with(b, a, &|src| self.changed.contains(plain(src)))
            }
            (Drawn::Absent, Drawn::Screen(a)) => return all_layers(a, LayerState::Added),
            (Drawn::Screen(b), Drawn::Absent) => return all_layers(b, LayerState::Removed),
            _ => return ScreenDiff::default(),
        };
        // A layer that is not drawn in one version may be hidden there
        // instead of gone.
        let sides = [
            (LayerState::Added, &pair.before, self.before.project()),
            (LayerState::Removed, &pair.after, Some(self.after)),
        ];
        for (state, file, project) in sides {
            if !diff.layers.iter().any(|l| l.state == state) {
                continue;
            }
            let Some((screen, project)) = document(file, project) else {
                continue;
            };
            let Ok((at, _)) = screen_in_state(project, &screen.id, place.breakpoint, place.state)
            else {
                continue;
            };
            for layer in diff.layers.iter_mut().filter(|l| l.state == state) {
                layer.hidden = has_node(&at.screen.children, &layer.id);
            }
        }
        diff
    }

    /// Changed files that can change how a screen looks, beside its own.
    fn add_causes(&self, screen: &ResolvedScreen, causes: &mut BTreeSet<String>) {
        let manifests = [self.before.project(), Some(self.after)].map(|p| p.map(|p| &p.manifest));
        let mut add = |path: &str| {
            if self.changed.contains(path) {
                // A renamed file goes by its name now.
                let now = self
                    .changes
                    .iter()
                    .find(|c| c.old_path.as_deref() == Some(path));
                causes.insert(now.map_or(path, |c| &c.path).to_owned());
            }
        };
        for change in self.changes {
            let listed = manifests
                .iter()
                .flatten()
                .any(|m| m.tokens.contains(&change.path))
                || [self.before.project(), Some(self.after)]
                    .into_iter()
                    .flatten()
                    .any(|p| p.modes.sources.contains(&change.path));
            let source = [self.before.project(), Some(self.after)]
                .into_iter()
                .flatten()
                .filter_map(|p| p.strings.source())
                .any(|f| f.path == change.path);
            if listed
                || source
                || (change.kind == FileKind::Tokens && change.path.ends_with(".json"))
            {
                add(&change.path);
            }
        }
        if let [Some(b), Some(a)] = manifests
            && (&b.tokens, &b.breakpoints, &b.source_locale)
                != (&a.tokens, &a.breakpoints, &a.source_locale)
        {
            add(MANIFEST_FILE);
        }
        for (node, _) in screen.walk() {
            if let Some(id) = &node.component {
                for project in [self.before.project(), Some(self.after)]
                    .into_iter()
                    .flatten()
                {
                    if let Some(c) = project.components.get(id) {
                        add(&c.path);
                    }
                }
                // One that can't be read has only its file name to go by.
                add(&format!("components/{id}.json"));
            }
        }
        for src in images(screen) {
            add(plain(src));
        }
    }
}

/// A project's screen files in screen order, then its explorations, then the
/// ones it can't read.
fn files(project: &Project) -> Vec<File> {
    let mut files: Vec<File> = project
        .ordered_screens()
        .into_iter()
        .chain(project.explorations())
        .map(|s| File {
            path: s.path.clone(),
            screen: Ok(s.doc.id.clone()),
        })
        .collect();
    for d in &project.load_diagnostics {
        if let Some(path) = &d.file
            && Area::of(path).is_some()
            && matches!(d.code.as_str(), "parse" | "duplicate-id")
        {
            files.push(File {
                path: path.clone(),
                screen: Err(d.message.clone()),
            });
        }
    }
    files
}

fn document<'p>(
    file: &Option<File>,
    project: Option<&'p Project>,
) -> Option<(&'p Screen, &'p Project)> {
    let id = file.as_ref()?.screen.as_ref().ok()?;
    Some((&project?.screen(id)?.doc, project?))
}

fn version(drawn: &Drawn, project: Option<&Project>) -> Option<Version> {
    // Screens, templates and sections can't affect another screen.
    let unreadable = project
        .map(|p| p.load_diagnostics.iter())
        .into_iter()
        .flatten()
        .filter(|d| d.severity == Severity::Error)
        .filter(|d| matches!(d.code.as_str(), "parse" | "token-file" | "resolver"))
        .filter_map(|d| d.file.clone())
        .filter(|f| {
            Area::of(f).is_none() && !f.starts_with("templates/") && !f.starts_with("sections/")
        })
        .collect();
    match drawn {
        Drawn::Absent => None,
        Drawn::Unreadable(error) => Some(Version {
            width: 0.0,
            height: 0.0,
            error: Some(error.clone()),
            unreadable: Vec::new(),
        }),
        Drawn::Screen(s) => Some(Version {
            width: s.width,
            height: s.height,
            error: None,
            unreadable,
        }),
    }
}

/// Adds the changes in `other` to `diff`, and says whether there were any
/// that `as_set` does not have.
fn add_new(as_set: &ScreenDiff, diff: &mut ScreenDiff, other: ScreenDiff) -> bool {
    fn add(fields: &mut Vec<FieldChange>, new: Vec<FieldChange>) {
        for f in new {
            if !fields.iter().any(|k| k.field == f.field) {
                fields.push(f);
            }
        }
    }
    let known = |fields: &[FieldChange], f: &FieldChange| fields.iter().any(|k| k.field == f.field);
    let found = other.fields.iter().any(|f| !known(&as_set.fields, f))
        || other.layers.iter().any(
            |layer| match as_set.layers.iter().find(|l| l.id == layer.id) {
                None => true,
                Some(l) => {
                    l.state == LayerState::Changed
                        && layer.fields.iter().any(|f| !known(&l.fields, f))
                }
            },
        );
    add(&mut diff.fields, other.fields);
    for layer in other.layers {
        match diff.layers.iter_mut().find(|l| l.id == layer.id) {
            None => diff.layers.push(layer),
            Some(l) if l.state == LayerState::Changed => add(&mut l.fields, layer.fields),
            Some(_) => {}
        }
    }
    found
}

fn images(screen: &ResolvedScreen) -> Vec<&str> {
    screen
        .walk()
        .into_iter()
        .filter(|(n, _)| n.kind == NodeType::Image)
        .filter_map(|(n, _)| n.src.as_deref())
        .collect()
}

fn has_node(nodes: &[Node], id: &str) -> bool {
    nodes
        .iter()
        .any(|n| n.id == id || has_node(&n.children, id))
}

/// Gives each screen without a before side the first file that `same` says
/// is its older version, taking it out of `before`.
fn link(pairs: &mut [Pair], before: &mut Vec<File>, same: impl Fn(&File, &File) -> bool) {
    for pair in pairs.iter_mut().filter(|p| p.before.is_none()) {
        if let Some(after) = &pair.after
            && let Some(i) = before.iter().position(|b| same(b, after))
        {
            pair.before = Some(before.remove(i));
        }
    }
}

/// An image path as git writes it.
fn plain(src: &str) -> &str {
    src.strip_prefix("./").unwrap_or(src)
}
