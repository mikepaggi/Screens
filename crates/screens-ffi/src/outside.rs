//! Outside changes as one group for a person to look at.
//!
//! An agent often writes many times in a row, and the app sees each write as
//! its own undo step. Shown one by one they would be noise, so they gather in
//! a group: every outside change since the person last looked. An edit in the
//! app, an undo, or closing the group ends it, and the next outside change
//! starts another. The group is compared as a whole, from before its first
//! change to after its last, so a layer changed twice counts once.

use screens_core::git::{Change, ChangeState, FileKind};
use screens_core::model::Modes;
use screens_core::project::Project;
use screens_core::resolve::TextMeasurer;
use screens_core::review::{Glance, Mark, Review};
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

type Bytes = Option<Vec<u8>>;

pub(crate) struct Outside {
    /// The id of its first undo step.
    pub id: u64,
    /// Its undo steps, oldest first.
    pub steps: Vec<u64>,
    /// The person has seen it, so a new change starts another group.
    pub closed: bool,
    /// The project before the first change, until it has been compared and no
    /// more changes can join.
    before: Option<Project>,
    /// How the last change left the project, when the app's own edits have
    /// changed it since and the comparison wasn't finished.
    after: Option<Project>,
    /// Every file written, by path, as it was before and is after.
    files: BTreeMap<String, (Bytes, Bytes)>,
    progress: Option<Progress>,
}

/// A comparison under way or done.
struct Progress {
    changes: Vec<Change>,
    /// The files of the screens still to compare, last one first.
    left: Vec<String>,
    found: Vec<Glance>,
}

impl Outside {
    pub fn new<'f>(
        before: Project,
        step: u64,
        files: impl Iterator<Item = (String, &'f Bytes, &'f Bytes)>,
    ) -> Outside {
        let mut group = Outside {
            id: step,
            steps: Vec::new(),
            closed: false,
            before: Some(before),
            after: None,
            files: BTreeMap::new(),
            progress: None,
        };
        group.add(step, files);
        group
    }

    /// Adds another change, so what was compared so far is out of date.
    pub fn add<'f>(
        &mut self,
        step: u64,
        files: impl Iterator<Item = (String, &'f Bytes, &'f Bytes)>,
    ) {
        self.steps.push(step);
        for (path, before, after) in files {
            let file = self.files.entry(path);
            file.or_insert_with(|| (before.clone(), None)).1 = after.clone();
        }
        self.restart();
    }

    /// Forgets what was compared, as the project was read again.
    pub fn restart(&mut self) {
        self.after = None;
        self.progress = None;
    }

    /// The files that are different after all the changes together.
    pub fn files(&self) -> Vec<&str> {
        let changed = self.files.iter().filter(|(_, (b, a))| b != a);
        changed.map(|(path, _)| path.as_str()).collect()
    }

    pub fn is_empty(&self) -> bool {
        self.files().is_empty()
    }

    pub fn done(&self) -> bool {
        self.progress.as_ref().is_some_and(|p| p.left.is_empty())
    }

    /// Keeps a copy of the project if the comparison still needs it, before
    /// the app changes it.
    pub fn freeze(&mut self, project: &Project) {
        if !self.done() && self.after.is_none() {
            self.after = Some(project.clone());
        }
    }

    pub fn close(&mut self) {
        self.closed = true;
        self.tidy();
    }

    /// Lets go of the copies of the project once nothing needs them.
    fn tidy(&mut self) {
        if self.done() {
            self.after = None;
            if self.closed {
                self.before = None;
            }
        }
    }

    /// Compares screens until all are done or `budget` runs out, and always
    /// at least one.
    pub fn compare(
        &mut self,
        now: &Project,
        measurer: &dyn TextMeasurer,
        budget: Option<Duration>,
    ) {
        if self.done() {
            return;
        }
        let Some(before) = &self.before else { return };
        let after = self.after.as_ref().unwrap_or(now);
        let start = Instant::now();
        let mut progress = self.progress.take().unwrap_or_else(|| {
            let changes = changes(&self.files);
            let review = Review::between(before, after, &changes, measurer);
            let mut left = review.candidate_paths();
            left.reverse();
            Progress {
                changes,
                left,
                found: Vec::new(),
            }
        });
        let review = Review::between(before, after, &progress.changes, measurer);
        while let Some(path) = progress.left.pop() {
            progress.found.extend(review.glance(&path));
            if budget.is_some_and(|b| start.elapsed() >= b) {
                break;
            }
        }
        self.progress = Some(progress);
        self.tidy();
    }

    /// The screens found so far.
    pub fn screens(&self) -> &[Glance] {
        self.progress.as_ref().map_or(&[], |p| &p.found)
    }

    pub fn marks(&self, screen: &str, breakpoint: Option<&str>, modes: &Modes) -> Vec<Mark> {
        self.screens()
            .iter()
            .find(|g| g.id.as_deref() == Some(screen))
            .map(|g| g.marks(breakpoint, modes))
            .unwrap_or_default()
    }
}

/// The files as git would list them.
fn changes(files: &BTreeMap<String, (Bytes, Bytes)>) -> Vec<Change> {
    files
        .iter()
        .filter(|(_, (before, after))| before != after)
        .map(|(path, (before, after))| Change {
            path: path.clone(),
            old_path: None,
            state: match (before, after) {
                (None, _) => ChangeState::Added,
                (_, None) => ChangeState::Deleted,
                _ => ChangeState::Modified,
            },
            kind: FileKind::of(path),
            staged: false,
            added: 0,
            removed: 0,
        })
        .collect()
}
