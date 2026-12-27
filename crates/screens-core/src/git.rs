//! The project's git state, for reviewing, committing and discarding changes,
//! switching branches, and pushing and pulling, without leaving the app.
//!
//! This runs the person's own `git`, so their identity, credentials, hooks
//! and signing settings apply just as they do in a terminal. Everything is
//! limited to the project folder, which may be a subfolder of a larger repo:
//! paths in and out are relative to the project folder.

use crate::Manifest;
use crate::merge::{Choices, Clash, Merged, Versions, merge};
use crate::project::MANIFEST_FILE;
use crate::strings::STRINGS_SUFFIX;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Output, Stdio};

pub mod local;
mod process;
mod pulls;
mod synced;
pub use pulls::*;

/// The repo's state as seen from the project folder.
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    /// The current branch, or `None` when no branch is checked out.
    pub branch: Option<String>,
    /// The branch this one pushes to and pulls from, such as `origin/main`.
    /// `None` too when it is set but not on the remote (not pushed yet, or
    /// deleted there).
    pub upstream: Option<String>,
    /// Without an upstream, the remote a first push goes to, if there is one.
    pub remote: Option<String>,
    /// Commits not pushed yet, and commits on the upstream not pulled yet.
    pub ahead: u32,
    pub behind: u32,
    /// True before the repo's first commit.
    pub initial: bool,
    /// True while the project's `screens.json` isn't in the last commit, as in
    /// one just made. Discarding it would delete the project.
    pub new_project: bool,
    /// Changed files in the project folder, in path order.
    pub changes: Vec<Change>,
    /// Lines added and removed across every change.
    pub added: u32,
    pub removed: u32,
}

/// A branch the project can switch to.
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Branch {
    /// `main`, or `origin/main` for one that is only on a remote.
    pub name: String,
    /// True for the branch checked out now.
    pub current: bool,
    /// Only on a remote; switching to it makes a local branch that tracks it.
    pub remote: bool,
    /// Where else the branch is checked out (another git worktree). Git
    /// refuses to switch to it here.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub worktree: Option<String>,
}

/// One changed file.
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Change {
    /// Relative to the project folder.
    pub path: String,
    /// Where a renamed file was, relative to the project folder.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub old_path: Option<String>,
    pub state: ChangeState,
    /// What the file is in the project, from its folder.
    pub kind: FileKind,
    /// True when some of the change is staged already.
    pub staged: bool,
    /// Lines added and removed since the last commit; 0 for binary files.
    pub added: u32,
    pub removed: u32,
}

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ChangeState {
    Modified,
    /// New, whether staged yet or not.
    Added,
    Deleted,
    Renamed,
    /// Left mid-merge with conflicts to resolve.
    Conflicted,
}

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum FileKind {
    /// `screens.json`.
    Project,
    Screen,
    Component,
    Tokens,
    Template,
    Strings,
    Section,
    Other,
}

/// Whether a project file holds JSON, by its name. String files do too.
pub(crate) fn is_json_file(path: &str) -> bool {
    path.ends_with(".json") || path.ends_with(STRINGS_SUFFIX)
}

impl FileKind {
    pub fn of(path: &str) -> FileKind {
        if path == "screens.json" {
            return FileKind::Project;
        }
        match path.split('/').next().unwrap_or("") {
            "screens" | "explorations" => FileKind::Screen,
            "components" => FileKind::Component,
            "tokens" => FileKind::Tokens,
            "templates" => FileKind::Template,
            "strings" => FileKind::Strings,
            "sections" => FileKind::Section,
            _ => FileKind::Other,
        }
    }
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum GitError {
    #[error("this project is not in a git repository")]
    NotARepo,
    #[error("git is not installed, or could not be started: {0}")]
    NoGit(String),
    #[error("{0}")]
    Failed(String),
    #[error("`{0}` is not a path inside the project")]
    BadPath(String),
    #[error(
        "git needs your name and email to commit; in a terminal, run `git config --global user.name \"Your Name\"` and `git config --global user.email you@example.com`, then commit again"
    )]
    NoIdentity,
    #[error("this project has no local history that Screens made")]
    NoLocalHistory,
    #[error("there is no repository around this project that it can switch to")]
    NoSurrounding,
    #[error(
        "other folders use this project's history as git worktrees; remove them with `git worktree remove` first"
    )]
    HasWorktrees,
    #[error("there is no earlier history to put back")]
    NoBackup,
    #[error(
        "files outside this project are staged; commit those first, since this commit replaces a link to the project's old repository"
    )]
    StagedOutside,
    #[error(
        "this project has never been committed, so discarding would delete it; commit it first"
    )]
    NewProject,
    #[error("nothing to commit")]
    NothingToCommit,
    #[error("write a commit message first")]
    EmptyMessage,
    #[error("`{0}` can't be used as a branch name")]
    BadBranchName(String),
    #[error("there is no branch `{0}`")]
    NoBranch(String),
    #[error("this project is not on the branch `{0}`, or its screens.json there can't be read")]
    NoProject(String),
    /// Files with changes that switching would lose.
    #[error(
        "commit or discard your changes first; these files are different on `{branch}`: {}",
        files.join(", ")
    )]
    WouldOverwrite { branch: String, files: Vec<String> },
    #[error("no branch is checked out")]
    NoCurrentBranch,
    #[error("there is nothing to push yet; commit something first")]
    NothingToPush,
    #[error("this repository has no remote to push to; add one with `git remote add`")]
    NoRemote,
    #[error("`{0}` is not on a remote yet, so there is nothing to pull; push it first")]
    NoUpstream(String),
    #[error("the remote stopped answering; check your connection and try again")]
    NoAnswer,
    /// The remote has commits this branch doesn't.
    #[error("`{0}` has new commits on the remote; pull them first, then push")]
    PullFirst(String),
    /// Git's own refusal to guess, without its advice about config.
    #[error("`{branch}` pulls from `{upstream}`, which has another name; push it from a terminal")]
    OtherUpstream { branch: String, upstream: String },
    #[error("finish or abort the merge in progress first")]
    MergeInProgress,
    /// Both sides changed the same things, so a person has to pick. Nothing
    /// was pulled; see [`Repo::conflicts`].
    #[error(
        "nothing was pulled: your commits and `{upstream}` change the same parts of {}; choose which version to keep",
        files.join(", ")
    )]
    PullConflict {
        upstream: String,
        files: Vec<String>,
    },
    /// Conflicts in files the app can't resolve, such as ones outside the
    /// project folder. Nothing was pulled.
    #[error(
        "nothing was pulled: your commits and `{upstream}` change the same parts of {}; pull from a terminal to resolve it",
        files.join(", ")
    )]
    PullBlocked {
        upstream: String,
        files: Vec<String>,
    },
    /// The choices are for other commits than the ones there are now.
    #[error("there are new commits since you reviewed the conflicts; pull again")]
    ConflictsMoved,
    #[error("choose a version for every conflict first; some are left in {}", .0.join(", "))]
    Undecided(Vec<String>),
    #[error("GitHub's command line tool, `gh`, is not installed")]
    NoGh,
    #[error("`gh` is not signed in; run `gh auth login` in a terminal")]
    GhSignedOut,
    #[error("pull request #{0} has new commits since you opened it; look at them first")]
    PullMoved(u64),
}

/// What a push sent.
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Pushed {
    pub branch: String,
    /// Where it went, such as `origin/main`.
    pub upstream: String,
    /// Commits sent, or `None` for a branch's first push.
    pub commits: Option<u32>,
}

/// What a pull brought in.
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Pulled {
    pub upstream: String,
    pub commits: u32,
}

/// What a pull can't decide by itself, from [`Repo::conflicts`].
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Conflicts {
    pub upstream: String,
    /// The commits being merged, as full hashes.
    pub mine: String,
    pub theirs: String,
    /// Project files with something to pick, in path order. Files that could
    /// be merged are left out.
    pub files: Vec<FileConflict>,
    /// Files with conflicts that can't be resolved here.
    pub blocked: Vec<String>,
}

/// A project file both sides changed in ways that don't go together.
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FileConflict {
    /// Relative to the project folder.
    pub path: String,
    pub kind: FileKind,
    pub clashes: Vec<Clash>,
}

/// A person's picks for [`Conflicts`].
#[derive(Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Resolution {
    /// The commits the picks were made for.
    pub mine: String,
    pub theirs: String,
    /// By file path, then by [`Clash::key`].
    #[serde(default)]
    pub choices: BTreeMap<String, Choices>,
}

/// The commits a pull would bring in.
struct Incoming {
    upstream: String,
    /// The full ref name, such as `refs/remotes/origin/main`.
    source: String,
    mine: String,
    theirs: String,
    commits: u32,
}

/// A file's mode and contents in git.
#[derive(Clone, Debug)]
struct Blob {
    mode: String,
    hash: String,
}

/// One conflicted file, merged as far as the picks go.
struct MergedFile {
    /// Relative to the repo's top.
    in_repo: String,
    /// Relative to the project folder.
    path: String,
    mode: String,
    merged: Merged,
}

/// The project folder's repo.
pub struct Repo {
    /// The project folder.
    root: PathBuf,
    /// The repo's top folder.
    top: PathBuf,
    /// The project folder relative to the top, with a trailing `/`, or empty.
    prefix: String,
}

impl Repo {
    /// The repo holding `root`, or [`GitError::NotARepo`].
    pub fn open(root: &Path) -> Result<Repo, GitError> {
        let out = run(root, &["rev-parse", "--show-toplevel", "--show-prefix"])?;
        if !out.status.success() {
            return Err(GitError::NotARepo);
        }
        let text = String::from_utf8_lossy(&out.stdout);
        let mut lines = text.lines();
        let top = PathBuf::from(lines.next().unwrap_or_default());
        let prefix = lines.next().unwrap_or_default().to_owned();
        Ok(Repo {
            root: root.to_path_buf(),
            top,
            prefix,
        })
    }

    /// The project folder relative to the top, with a trailing `/`, or empty.
    pub(crate) fn prefix(&self) -> &str {
        &self.prefix
    }

    /// The project folder.
    pub(crate) fn root(&self) -> &Path {
        &self.root
    }

    pub fn status(&self) -> Result<Status, GitError> {
        let out = self.git(&[
            "status",
            "--porcelain=v2",
            "--branch",
            "-z",
            "--untracked-files=all",
            "--",
            ".",
        ])?;
        let text = String::from_utf8_lossy(&out);
        let mut status = Status {
            branch: None,
            upstream: None,
            remote: None,
            ahead: 0,
            behind: 0,
            initial: false,
            new_project: false,
            changes: Vec::new(),
            added: 0,
            removed: 0,
        };
        let mut on_remote = false;
        let mut entries = text.split('\0').filter(|e| !e.is_empty());
        while let Some(entry) = entries.next() {
            if let Some(header) = entry.strip_prefix("# ") {
                let (key, value) = header.split_once(' ').unwrap_or((header, ""));
                match key {
                    "branch.oid" => status.initial = value == "(initial)",
                    "branch.head" if value != "(detached)" => status.branch = Some(value.into()),
                    "branch.upstream" => status.upstream = Some(value.into()),
                    // Left out when the upstream is set but doesn't exist.
                    "branch.ab" => {
                        on_remote = true;
                        for part in value.split(' ') {
                            if let Some(n) = part.strip_prefix('+') {
                                status.ahead = n.parse().unwrap_or(0);
                            } else if let Some(n) = part.strip_prefix('-') {
                                status.behind = n.parse().unwrap_or(0);
                            }
                        }
                    }
                    _ => {}
                }
                continue;
            }
            // Ordinary, renamed, unmerged and untracked entries; the path is
            // last, after a fixed number of fields.
            let (fields, renamed) = match entry.as_bytes().first() {
                Some(b'1') => (8, false),
                Some(b'2') => (9, true),
                Some(b'u') => (10, false),
                Some(b'?') => (1, false),
                _ => continue,
            };
            let mut parts = entry.splitn(fields + 1, ' ');
            let kind = parts.next().unwrap_or("");
            let xy = if kind == "?" {
                "??"
            } else {
                parts.next().unwrap_or("..")
            };
            let path = parts.last().unwrap_or("");
            // A rename's old path is the next entry.
            let old = if renamed { entries.next() } else { None };
            let (x, y) = (
                xy.chars().next().unwrap_or('.'),
                xy.chars().nth(1).unwrap_or('.'),
            );
            let state = match (kind, x, y) {
                ("u", _, _) => ChangeState::Conflicted,
                ("?", _, _) => ChangeState::Added,
                ("2", _, _) => ChangeState::Renamed,
                (_, 'D', _) | (_, _, 'D') => ChangeState::Deleted,
                (_, 'A', _) => ChangeState::Added,
                _ => ChangeState::Modified,
            };
            let Some(path) = self.local(path) else {
                continue;
            };
            status.changes.push(Change {
                kind: FileKind::of(&path),
                old_path: old.and_then(|o| self.local(o)),
                path,
                state,
                staged: kind != "?" && x != '.',
                added: 0,
                removed: 0,
            });
        }
        if !on_remote {
            status.upstream = None;
            if let Some(branch) = &status.branch {
                status.remote = self.first_push_remote(branch)?;
            }
        }
        status.changes.sort_by(|a, b| a.path.cmp(&b.path));
        let manifest = |c: &Change| c.path == MANIFEST_FILE;
        status.new_project = status.changes.iter().any(manifest)
            && (status.initial || !self.in_head(MANIFEST_FILE)?);
        self.count_lines(&mut status)?;
        Ok(status)
    }

    /// Fills in each change's added and removed lines: from git for files
    /// the last commit has, and by counting lines for new ones.
    fn count_lines(&self, status: &mut Status) -> Result<(), GitError> {
        let mut counted: Vec<(String, u32, u32)> = Vec::new();
        if !status.initial && !status.changes.is_empty() {
            let out = self.git(&["diff", "--numstat", "-z", "-M", "HEAD", "--", "."])?;
            let text = String::from_utf8_lossy(&out);
            let mut entries = text.split('\0');
            while let Some(entry) = entries.next() {
                let mut fields = entry.splitn(3, '\t');
                let (Some(a), Some(r), Some(path)) = (fields.next(), fields.next(), fields.next())
                else {
                    continue;
                };
                // A rename's paths follow as two more entries, old then new.
                let path = if path.is_empty() {
                    entries.next();
                    entries.next().unwrap_or("")
                } else {
                    path
                };
                if let Some(path) = self.local(path) {
                    counted.push((path, a.parse().unwrap_or(0), r.parse().unwrap_or(0)));
                }
            }
        }
        for change in &mut status.changes {
            if let Some((_, a, r)) = counted.iter().find(|(p, _, _)| *p == change.path) {
                (change.added, change.removed) = (*a, *r);
            } else if change.state == ChangeState::Added {
                change.added = std::fs::read(self.root.join(&change.path))
                    .map(|b| line_count(&b))
                    .unwrap_or(0);
            }
            status.added += change.added;
            status.removed += change.removed;
        }
        Ok(())
    }

    /// Commits every change in the project folder, and nothing outside it,
    /// even what is staged there. Replies with the new commit's short hash.
    pub fn commit(&self, message: &str) -> Result<String, GitError> {
        if message.trim().is_empty() {
            return Err(GitError::EmptyMessage);
        }
        if self.status()?.changes.is_empty() {
            return Err(GitError::NothingToCommit);
        }
        // Without this git may make them up from the computer's name.
        for who in ["GIT_AUTHOR_IDENT", "GIT_COMMITTER_IDENT"] {
            let args = ["-c", "user.useConfigOnly=true", "var", who];
            if !run(&self.root, &args)?.status.success() {
                return Err(GitError::NoIdentity);
            }
        }
        self.git(&["add", "--all", "--", "."])?;
        // `--cleanup=strip` drops trailing blank lines and `#` lines, as git
        // does for a message typed in an editor.
        let mut args = vec!["commit", "--quiet", "--cleanup=strip", "-m", message];
        if self.was_pointer()? {
            // Git can't replace a pointer with files in a commit limited to
            // some paths, so nothing else may be staged.
            if self.staged_outside()? {
                return Err(GitError::StagedOutside);
            }
        } else {
            args.extend(["--", "."]);
        }
        self.git(&args)?;
        let hash = self.git(&["rev-parse", "--short", "HEAD"])?;
        Ok(String::from_utf8_lossy(&hash).trim().to_owned())
    }

    /// Whether the last commit has a pointer to another repository where the
    /// project is; see [`local::switch_to_surrounding`].
    fn was_pointer(&self) -> Result<bool, GitError> {
        let path = self.prefix.trim_end_matches('/');
        if path.is_empty() || self.head()?.is_none() {
            return Ok(false);
        }
        let out = run(&self.top, &["ls-tree", "HEAD", "--", path])?;
        Ok(out.stdout.starts_with(b"160000 "))
    }

    fn staged_outside(&self) -> Result<bool, GitError> {
        let out = run(&self.top, &["diff", "--cached", "--name-only", "-z"])?;
        let own = self.prefix.trim_end_matches('/');
        Ok(String::from_utf8_lossy(&out.stdout)
            .split('\0')
            .any(|p| !p.is_empty() && p != own && self.local(p).is_none()))
    }

    /// Puts files back as they are in the last commit: changes are thrown
    /// away, deleted files come back and new files are removed. `None`
    /// discards every change in the project folder. Only files with
    /// changes are touched. It never deletes the project itself, whose
    /// `screens.json` is a new file until the first commit with it.
    pub fn discard(&self, paths: Option<&[String]>) -> Result<Vec<String>, GitError> {
        if let Some(paths) = paths {
            for p in paths {
                check_path(p)?;
            }
        }
        let status = self.status()?;
        let picked: Vec<&Change> = status
            .changes
            .iter()
            .filter(|c| paths.is_none_or(|ps| ps.contains(&c.path)))
            .collect();
        if status.new_project && picked.iter().any(|c| c.path == MANIFEST_FILE) {
            return Err(GitError::NewProject);
        }
        let mut restore = Vec::new();
        let mut remove = Vec::new();
        for change in &picked {
            if let Some(old) = &change.old_path {
                restore.push(old.clone());
                remove.push(change.path.clone());
            } else if !status.initial && self.in_head(&change.path)? {
                restore.push(change.path.clone());
            } else {
                remove.push(change.path.clone());
            }
        }
        if !restore.is_empty() {
            let mut args = vec!["restore", "--source=HEAD", "--staged", "--worktree", "--"];
            args.extend(restore.iter().map(String::as_str));
            self.git(&args)?;
        }
        if !remove.is_empty() {
            let mut args = vec!["rm", "--cached", "--quiet", "--ignore-unmatch", "--"];
            args.extend(remove.iter().map(String::as_str));
            self.git(&args)?;
            for p in &remove {
                let file = self.root.join(p);
                if file.exists() {
                    std::fs::remove_file(&file).map_err(|e| GitError::Failed(e.to_string()))?;
                }
            }
        }
        Ok(picked.iter().map(|c| c.path.clone()).collect())
    }

    /// The branches the project can be on, most recently committed to first.
    /// A remote's branch is listed only while there is no local one of the
    /// same name. Nothing is fetched.
    pub fn branches(&self) -> Result<Vec<Branch>, GitError> {
        let out = self.git(&["symbolic-ref", "--quiet", "HEAD"]);
        let head = out.map_or_else(
            |_| String::new(), // A commit is checked out on its own.
            |b| String::from_utf8_lossy(&b).trim().to_owned(),
        );
        let out = self.git(&[
            "for-each-ref",
            "--sort=-committerdate",
            "--format=%(refname)%00%(symref)%00%(worktreepath)",
            "refs/heads",
            "refs/remotes",
        ])?;
        let text = String::from_utf8_lossy(&out);
        let mut branches = Vec::new();
        let mut remotes = Vec::new();
        for line in text.lines() {
            let mut fields = line.split('\0');
            let (refname, symref, worktree) = (
                fields.next().unwrap_or(""),
                fields.next().unwrap_or(""),
                fields.next().unwrap_or(""),
            );
            if let Some(name) = refname.strip_prefix("refs/heads/") {
                let current = refname == head;
                branches.push(Branch {
                    name: name.into(),
                    current,
                    remote: false,
                    worktree: (!current && !worktree.is_empty()).then(|| worktree.into()),
                });
            } else if let Some(name) = refname.strip_prefix("refs/remotes/")
                // `origin/HEAD` only points at another branch.
                && symref.is_empty()
            {
                remotes.push(Branch {
                    name: name.into(),
                    current: false,
                    remote: true,
                    worktree: None,
                });
            }
        }
        remotes.retain(|r| !branches.iter().any(|b| b.name == without_remote(&r.name)));
        branches.extend(remotes);
        Ok(branches)
    }

    /// Switches the whole repo to a branch from [`Repo::branches`], and
    /// replies with the local branch's name. Uncommitted changes come along;
    /// when that would lose some of them, nothing changes and the reply is
    /// [`GitError::WouldOverwrite`].
    pub fn switch(&self, name: &str) -> Result<String, GitError> {
        let branch = self
            .branches()?
            .into_iter()
            .find(|b| b.name == name)
            .ok_or_else(|| GitError::NoBranch(name.into()))?;
        // Switching to a branch without the project would take its folder
        // away from under the app. An uncommitted project comes along.
        if self.in_head(MANIFEST_FILE)? {
            let kind = if branch.remote { "remotes" } else { "heads" };
            let spec = format!("refs/{kind}/{name}:./{MANIFEST_FILE}");
            if !self.has_manifest(&spec) {
                return Err(GitError::NoProject(name.into()));
            }
        }
        let local = if branch.remote {
            without_remote(name)
        } else {
            name
        };
        let out = if branch.remote {
            let args = ["switch", "--quiet", "--create", local, "--track", name];
            run(&self.root, &args)?
        } else {
            run(&self.root, &["switch", "--quiet", "--no-guess", local])?
        };
        if out.status.success() {
            return Ok(local.to_owned());
        }
        Err(self.refused(&out, name))
    }

    /// Makes a branch from the current commit and switches to it. No files
    /// change, so uncommitted changes come along.
    pub fn create_branch(&self, name: &str) -> Result<(), GitError> {
        let name = name.trim();
        // `--branch` expands shorthands such as `@{-1}`, which are not names.
        let out = run(&self.root, &["check-ref-format", "--branch", name])?;
        if !out.status.success() || String::from_utf8_lossy(&out.stdout).trim() != name {
            return Err(GitError::BadBranchName(name.into()));
        }
        self.git(&["switch", "--quiet", "--create", name])?;
        Ok(())
    }

    /// Sends the current branch's commits to its upstream. A branch with no
    /// upstream is made on the remote, and tracks it from then on. Never
    /// forces. Uses the network, so it can take a while.
    pub fn push(&self) -> Result<Pushed, GitError> {
        let status = self.status()?;
        let branch = status.branch.ok_or(GitError::NoCurrentBranch)?;
        if status.initial {
            return Err(GitError::NothingToPush);
        }
        let out = if status.upstream.is_some() {
            // `simple` pushes this branch only, whatever `push.default` is,
            // and still honors a separate push remote (a fork).
            let args = ["-c", "push.default=simple", "push", "--porcelain"];
            run_network(&self.root, &args)?
        } else {
            let remote = status.remote.ok_or(GitError::NoRemote)?;
            let spec = format!("refs/heads/{branch}:refs/heads/{branch}");
            let args = ["push", "--porcelain", "--set-upstream", &remote, &spec];
            run_network(&self.root, &args)?
        };
        if !out.status.success() {
            let report = String::from_utf8_lossy(&out.stdout);
            let error = String::from_utf8_lossy(&out.stderr);
            if report.contains("(fetch first)") || report.contains("(non-fast-forward)") {
                return Err(GitError::PullFirst(branch));
            }
            return Err(match status.upstream {
                Some(upstream) if error.contains("the name of your current branch") => {
                    GitError::OtherUpstream { branch, upstream }
                }
                _ => failed(&out),
            });
        }
        let commits = status.upstream.is_some().then_some(status.ahead);
        let upstream = self.status()?.upstream.unwrap_or_else(|| branch.clone());
        Ok(Pushed {
            branch,
            upstream,
            commits,
        })
    }

    /// Gets new commits from the current branch's remote, without changing
    /// any files, and replies with the branch. The first half of a pull; it
    /// uses the network, so it can take a while.
    pub fn fetch(&self) -> Result<String, GitError> {
        let status = self.status()?;
        let branch = status.branch.ok_or(GitError::NoCurrentBranch)?;
        if status.upstream.is_none() {
            return Err(GitError::NoUpstream(branch));
        }
        self.git_network(&["fetch", "--quiet"])?;
        Ok(branch)
    }

    /// Brings in the upstream commits [`Repo::fetch`] got: the second half of
    /// a pull, with no network. Merges, or rebases where git is set up to.
    /// Uncommitted changes stay. It either works completely or changes
    /// nothing: a conflict is taken back rather than left in the files, which
    /// would stop the app reading them. Where git sees a conflict but the two
    /// sides changed different layers, fields or tokens, they are merged.
    pub fn pull_fetched(&self) -> Result<Pulled, GitError> {
        let status = self.status()?;
        let incoming = self.incoming(&status)?;
        let upstream = incoming.upstream.clone();
        if incoming.commits == 0 {
            let commits = 0;
            return Ok(Pulled { upstream, commits });
        }

        let mut args = vec!["pull", "--quiet", "--no-edit"];
        // Git asks people with no preference to choose. Merge for them.
        let branch = status.branch.unwrap_or_default();
        let key = format!("branch.{branch}.rebase");
        if !self.is_set(&key)? && !self.is_set("pull.rebase")? {
            args.push("--no-rebase");
        }
        args.extend([".", &incoming.source]);
        let out = run(&self.root, &args)?;
        if !out.status.success() {
            let unmerged = self.git(&["diff", "--name-only", "--diff-filter=U", "-z"])?;
            let files = self.locals(&unmerged);
            if self.merging()? {
                self.git(&["merge", "--abort"])?;
            } else if self.status()?.branch.is_none() {
                // A rebase works on no branch until it is done.
                self.git(&["rebase", "--abort"])?;
            }
            return if files.is_empty() {
                Err(self.refused(&out, &upstream))
            } else {
                self.merge_by_parts(&incoming, files)
            };
        }
        // Git merges lines, not JSON, so a merge with no conflicts can still
        // leave a file that doesn't parse.
        if status.ahead > 0 {
            let mine = &incoming.mine;
            let changed = self.git(&["diff", "--name-only", "-z", mine, "HEAD", "--", "."])?;
            let mut files = self.locals(&changed);
            files.retain(|f| {
                is_json_file(f) && std::fs::read(self.root.join(f)).is_ok_and(|b| !is_json(&b))
            });
            if !files.is_empty() {
                self.git(&["reset", "--quiet", "--keep", mine])?;
                return self.merge_by_parts(&incoming, files);
            }
        }
        Ok(Pulled {
            upstream,
            commits: status.behind,
        })
    }

    /// Finishes a pull that git could not, when both sides' changes to
    /// `files` turn out to go together. Otherwise says why not.
    fn merge_by_parts(&self, incoming: &Incoming, files: Vec<String>) -> Result<Pulled, GitError> {
        let upstream = incoming.upstream.clone();
        // A git too old to merge without the working tree can't help.
        let Ok((tree, merged, blocked)) = self.attempt(incoming, &BTreeMap::new()) else {
            return Err(GitError::PullBlocked { upstream, files });
        };
        if !blocked.is_empty() {
            let files = blocked;
            return Err(GitError::PullBlocked { upstream, files });
        }
        let clashing = merged.iter().filter(|f| !f.merged.clashes.is_empty());
        let files: Vec<String> = clashing.map(|f| f.path.clone()).collect();
        if !files.is_empty() {
            return Err(GitError::PullConflict { upstream, files });
        }
        self.finish(incoming, &tree, &merged)
    }

    /// What a pull of the commits fetched needs a person to pick, after
    /// [`Repo::pull_fetched`] says there are conflicts. Reads only.
    pub fn conflicts(&self) -> Result<Conflicts, GitError> {
        let incoming = self.incoming(&self.status()?)?;
        let (_, merged, blocked) = self.attempt(&incoming, &BTreeMap::new())?;
        Ok(Conflicts {
            files: merged
                .into_iter()
                .filter(|f| !f.merged.clashes.is_empty())
                .map(|f| FileConflict {
                    kind: FileKind::of(&f.path),
                    path: f.path,
                    clashes: f.merged.clashes,
                })
                .collect(),
            upstream: incoming.upstream,
            mine: incoming.mine,
            theirs: incoming.theirs,
            blocked,
        })
    }

    /// Pulls the commits fetched, with a person's picks for the conflicts.
    /// Makes a merge commit, also where git is set up to rebase: a rebase
    /// would ask again for every commit. Works completely or changes nothing,
    /// and never writes conflict markers to the project.
    pub fn pull_resolved(&self, resolution: &Resolution) -> Result<Pulled, GitError> {
        let incoming = self.incoming(&self.status()?)?;
        if (&incoming.mine, &incoming.theirs) != (&resolution.mine, &resolution.theirs) {
            return Err(GitError::ConflictsMoved);
        }
        let (tree, merged, blocked) = self.attempt(&incoming, &resolution.choices)?;
        if !blocked.is_empty() {
            return Err(GitError::PullBlocked {
                upstream: incoming.upstream,
                files: blocked,
            });
        }
        let undecided = merged.iter().filter(|f| {
            let choices = resolution.choices.get(&f.path);
            let decided = |c: &Clash| choices.is_some_and(|all| all.contains_key(&c.key));
            !f.merged.clashes.iter().all(decided)
        });
        let undecided: Vec<String> = undecided.map(|f| f.path.clone()).collect();
        if !undecided.is_empty() {
            return Err(GitError::Undecided(undecided));
        }
        self.finish(&incoming, &tree, &merged)
    }

    /// The commits to pull into the current branch, from what is fetched.
    fn incoming(&self, status: &Status) -> Result<Incoming, GitError> {
        let branch = status.branch.clone().ok_or(GitError::NoCurrentBranch)?;
        let upstream = status
            .upstream
            .clone()
            .ok_or(GitError::NoUpstream(branch))?;
        let text = |args: &[&str]| -> Result<String, GitError> {
            let out = self.git(args)?;
            Ok(String::from_utf8_lossy(&out).trim().to_owned())
        };
        let source = text(&["rev-parse", "--symbolic-full-name", "@{upstream}"])?;
        if status.behind > 0 {
            if self.merging()? {
                return Err(GitError::MergeInProgress);
            }
            if self.in_head(MANIFEST_FILE)?
                && !self.has_manifest(&format!("{source}:./{MANIFEST_FILE}"))
            {
                return Err(GitError::NoProject(upstream));
            }
        }
        Ok(Incoming {
            mine: text(&["rev-parse", "HEAD"])?,
            theirs: text(&["rev-parse", &source])?,
            commits: status.behind,
            upstream,
            source,
        })
    }

    fn is_set(&self, key: &str) -> Result<bool, GitError> {
        Ok(run(&self.root, &["config", "--get", key])?.status.success())
    }

    /// Merges without touching the working tree: git first, then each
    /// conflicted project file by its parts. Returns git's merged tree, where
    /// conflicted files have markers; those files merged; and the files with
    /// conflicts that can't be resolved here.
    fn attempt(
        &self,
        incoming: &Incoming,
        choices: &BTreeMap<String, Choices>,
    ) -> Result<(String, Vec<MergedFile>, Vec<String>), GitError> {
        let Incoming { mine, theirs, .. } = incoming;
        let args = ["merge-tree", "--write-tree", "--no-messages", "-z"];
        let out = run(&self.top, &[&args[..], &[mine, theirs]].concat())?;
        if !matches!(out.status.code(), Some(0 | 1)) {
            return Err(failed(&out));
        }
        let text = String::from_utf8_lossy(&out.stdout);
        let mut parts = text.split('\0').filter(|p| !p.is_empty());
        let tree = parts.next().unwrap_or_default().to_owned();
        // The versions (base, mine, theirs) of each file, by path in the repo.
        let mut conflicted: BTreeMap<String, [Option<Blob>; 3]> = BTreeMap::new();
        for part in parts {
            // `<mode> <hash> <stage>\t<path>`
            let Some((about, path)) = part.split_once('\t') else {
                continue;
            };
            if let [mode, hash, stage] = about.split(' ').collect::<Vec<_>>()[..]
                && let Some(i @ 1..=3) = stage.parse::<usize>().ok()
            {
                let versions = conflicted.entry(path.to_owned()).or_default();
                versions[i - 1] = Some(Blob {
                    mode: mode.into(),
                    hash: hash.into(),
                });
            }
        }
        self.add_broken_json(incoming, &tree, &mut conflicted)?;

        let (mut merged, mut blocked) = (Vec::new(), Vec::new());
        for (in_repo, versions) in &conflicted {
            let [base, mine, theirs] = versions;
            // A file, kept by one side at least. Other kinds of conflict are
            // two files with one name, or one file with two.
            let mode = mine.as_ref().or(theirs.as_ref()).map(|b| b.mode.clone());
            let files = versions.iter().flatten().all(|b| b.mode.starts_with("100"));
            let whole = versions.iter().flatten().count() >= 2;
            let (Some(path), Some(mode), true) = (self.local(in_repo), mode, files && whole) else {
                blocked.push(self.local(in_repo).unwrap_or_else(|| in_repo.clone()));
                continue;
            };
            let read = |blob: &Option<Blob>| {
                let args = |b: &Blob| self.git(&["cat-file", "blob", &b.hash]);
                blob.as_ref().map(args).transpose()
            };
            let (base, mine, theirs) = (read(base)?, read(mine)?, read(theirs)?);
            let versions = Versions {
                base: base.as_deref(),
                mine: mine.as_deref(),
                theirs: theirs.as_deref(),
            };
            let none = Choices::new();
            let merged_file = merge(&path, versions, choices.get(&path).unwrap_or(&none));
            merged.push(MergedFile {
                in_repo: in_repo.clone(),
                path,
                mode,
                merged: merged_file,
            });
        }
        Ok((tree, merged, blocked))
    }

    /// Git merges lines, not JSON, so files it sees no conflict in can be
    /// broken. Adds those to `conflicted`.
    fn add_broken_json(
        &self,
        incoming: &Incoming,
        tree: &str,
        conflicted: &mut BTreeMap<String, [Option<Blob>; 3]>,
    ) -> Result<(), GitError> {
        let Incoming { mine, theirs, .. } = incoming;
        let changed = |from: &str| -> Result<Vec<String>, GitError> {
            let args = ["diff", "--name-only", "--no-renames", "-z", from, tree];
            let out = run(&self.top, &args)?;
            let text = String::from_utf8_lossy(&out.stdout).into_owned();
            Ok(text.split('\0').map(str::to_owned).collect())
        };
        let from_theirs = changed(theirs)?;
        let mut base = None;
        for path in changed(mine)? {
            if !is_json_file(&path)
                || self.local(&path).is_none()
                || !from_theirs.contains(&path)
                || conflicted.contains_key(&path)
            {
                continue;
            }
            let args = ["cat-file", "blob", &format!("{tree}:{path}")];
            if self.git(&args).is_ok_and(|b| !is_json(&b)) {
                if base.is_none() {
                    let out = self.git(&["merge-base", mine, theirs])?;
                    base = Some(String::from_utf8_lossy(&out).trim().to_owned());
                }
                let base = base.as_deref().unwrap_or_default();
                let mut versions = [None, None, None];
                for (version, commit) in versions.iter_mut().zip([base, mine, theirs]) {
                    *version = self.blob(commit, &path)?;
                }
                conflicted.insert(path, versions);
            }
        }
        Ok(())
    }

    /// The file at `path` in the repo, in a commit.
    fn blob(&self, commit: &str, path: &str) -> Result<Option<Blob>, GitError> {
        let out = run(&self.top, &["ls-tree", "-z", commit, "--", path])?;
        let text = String::from_utf8_lossy(&out.stdout);
        // `<mode> blob <hash>\t<path>`
        let about = text.split('\t').next().unwrap_or_default();
        Ok(match about.split(' ').collect::<Vec<_>>()[..] {
            [mode, "blob", hash] => Some(Blob {
                mode: mode.into(),
                hash: hash.into(),
            }),
            _ => None,
        })
    }

    /// Commits a merge, git's `tree` with `files` in place of its own, and
    /// moves the branch to it. The files change only at
    /// the end, in one step git refuses when it would lose uncommitted work.
    fn finish(
        &self,
        incoming: &Incoming,
        tree: &str,
        files: &[MergedFile],
    ) -> Result<Pulled, GitError> {
        let text = |b: Vec<u8>| String::from_utf8_lossy(&b).trim().to_owned();
        let index = Checkout::new(self, tree)?;
        for file in files {
            let info = match &file.merged.contents {
                Some(contents) => {
                    let args = ["hash-object", "-w", "--stdin"];
                    let hash = text(index.git(&args, Some(contents))?);
                    format!("{} {hash}\t{}\0", file.mode, file.in_repo)
                }
                // Mode 0 takes the file out; the hash can be any.
                None => format!("0 {}\t{}\0", "0".repeat(tree.len()), file.in_repo),
            };
            let args = ["update-index", "-z", "--index-info"];
            index.git(&args, Some(info.as_bytes()))?;
        }
        let tree = text(index.git(&["write-tree"], None)?);

        let Incoming { mine, theirs, .. } = incoming;
        let kind = match incoming.source.starts_with("refs/remotes/") {
            true => "remote-tracking branch",
            false => "branch",
        };
        let message = format!("Merge {kind} '{}'", incoming.upstream);
        let mut args = vec!["commit-tree", "-p", mine, "-p", theirs, "-m", &message];
        // Unlike a plain commit, this one signs only when told to.
        let sign = run(
            &self.root,
            &["config", "--type=bool", "--get", "commit.gpgsign"],
        )?;
        if sign.stdout.starts_with(b"true") {
            args.push("-S");
        }
        args.push(&tree);
        let commit = text(self.git(&args)?);
        let out = run(&self.root, &["merge", "--quiet", "--ff-only", &commit])?;
        if !out.status.success() {
            return Err(self.refused(&out, &incoming.upstream));
        }
        Ok(Pulled {
            upstream: incoming.upstream.clone(),
            commits: incoming.commits,
        })
    }

    /// The change to one file as a unified diff against the last commit.
    pub fn diff(&self, path: &str) -> Result<String, GitError> {
        check_path(path)?;
        let status = self.status()?;
        let change = status.changes.iter().find(|c| c.path == path);
        let tracked = !status.initial && self.in_head(path)?;
        let out = match change {
            None => Vec::new(),
            // A new file: everything in it is added.
            Some(_) if !tracked && self.root.join(path).exists() => {
                let out = run(
                    &self.root,
                    &["diff", "--no-color", "--no-index", "--", "/dev/null", path],
                )?;
                // `--no-index` exits with 1 when the files differ.
                if out.status.code().is_some_and(|c| c > 1) {
                    return Err(failed(&out));
                }
                out.stdout
            }
            Some(c) => {
                let mut args = vec!["diff", "--no-color", "-M", "HEAD", "--", path];
                if let Some(old) = &c.old_path {
                    args.push(old);
                }
                self.git(&args)?
            }
        };
        Ok(String::from_utf8_lossy(&out).into_owned())
    }

    /// The last commit's full hash, or `None` before the first commit.
    pub fn head(&self) -> Result<Option<String>, GitError> {
        let out = run(&self.root, &["rev-parse", "--quiet", "--verify", "HEAD"])?;
        let hash = String::from_utf8_lossy(&out.stdout).trim().to_owned();
        Ok((out.status.success() && !hash.is_empty()).then_some(hash))
    }

    /// The project files that are different in two commits. Renames are a
    /// deleted file and an added one, and lines are not counted.
    pub fn changes_between(&self, old: &str, new: &str) -> Result<Vec<Change>, GitError> {
        let args = ["diff", "--name-status", "--no-renames", "-z", old, new];
        let out = self.git(&[&args[..], &["--", "."]].concat())?;
        let text = String::from_utf8_lossy(&out);
        let mut parts = text.split('\0');
        let mut changes = Vec::new();
        while let (Some(state), Some(path)) = (parts.next(), parts.next()) {
            let path = self.local(path).unwrap_or_else(|| path.to_owned());
            changes.push(Change {
                kind: FileKind::of(&path),
                path,
                old_path: None,
                state: match state {
                    "A" => ChangeState::Added,
                    "D" => ChangeState::Deleted,
                    _ => ChangeState::Modified,
                },
                staged: false,
                added: 0,
                removed: 0,
            });
        }
        Ok(changes)
    }

    /// Renames between two folders of JSON files, old name then new, found
    /// the way git finds them in a commit. Git's own status only reports
    /// renames that are staged, which an app or agent rarely does.
    pub fn renames(&self, old: &Path, new: &Path) -> Result<Vec<(String, String)>, GitError> {
        let (old, new) = (old.to_string_lossy(), new.to_string_lossy());
        let args = [
            "diff",
            "--no-index",
            "--name-status",
            "-M",
            "-z",
            "--diff-filter=R",
        ];
        let out = run(&self.root, &[&args[..], &["--", &*old, &*new]].concat())?;
        // `--no-index` exits with 1 when the files differ.
        if out.status.code().is_none_or(|c| c > 1) {
            return Err(failed(&out));
        }
        let text = String::from_utf8_lossy(&out.stdout);
        let mut fields = text.split('\0');
        let name = |path: Option<&str>| path?.rsplit('/').next().map(str::to_owned);
        let mut renames = Vec::new();
        while fields.next().is_some_and(|status| status.starts_with('R')) {
            if let (Some(old), Some(new)) = (name(fields.next()), name(fields.next())) {
                renames.push((old, new));
            }
        }
        Ok(renames)
    }

    fn in_head(&self, path: &str) -> Result<bool, GitError> {
        let spec = format!("HEAD:./{path}");
        Ok(run(&self.root, &["cat-file", "-e", &spec])?
            .status
            .success())
    }

    /// Whether `spec` (`<commit>:./screens.json`) is a manifest the app can read.
    fn has_manifest(&self, spec: &str) -> bool {
        self.git(&["show", spec])
            .is_ok_and(|b| serde_json::from_slice::<Manifest>(&b).is_ok())
    }

    fn merging(&self) -> Result<bool, GitError> {
        let args = ["rev-parse", "--quiet", "--verify", "MERGE_HEAD"];
        Ok(run(&self.root, &args)?.status.success())
    }

    /// Where to push a branch that has no upstream: what git is set up to
    /// use, else `origin`, else the only remote.
    fn first_push_remote(&self, branch: &str) -> Result<Option<String>, GitError> {
        // Exits with 1 when nothing matches.
        let pattern = r"^(remote\..*\.url|remote\.pushdefault|branch\..*\.pushremote)$";
        let out = run(&self.root, &["config", "-z", "--get-regexp", pattern])?;
        let text = String::from_utf8_lossy(&out.stdout);
        let own = format!("branch.{branch}.pushremote");
        let (mut chosen, mut default) = (None, None);
        let mut remotes: Vec<&str> = Vec::new();
        for (key, value) in text.split('\0').filter_map(|e| e.split_once('\n')) {
            if key == own {
                chosen = Some(value);
            } else if key == "remote.pushdefault" {
                default = Some(value);
            } else if let Some(name) = key
                .strip_prefix("remote.")
                .and_then(|k| k.strip_suffix(".url"))
                && !remotes.contains(&name)
            {
                remotes.push(name);
            }
        }
        let fallback = match remotes[..] {
            [only] => Some(only),
            _ => remotes.iter().copied().find(|r| *r == "origin"),
        };
        Ok(chosen.or(default).or(fallback).map(str::to_owned))
    }

    /// Why git would not switch to or pull `branch`: the files with changes
    /// it would lose, else its own message.
    fn refused(&self, out: &Output, branch: &str) -> GitError {
        // Git indents the files it would overwrite with a tab.
        let files: Vec<String> = String::from_utf8_lossy(&out.stderr)
            .lines()
            .filter_map(|l| l.strip_prefix('\t'))
            .map(|f| self.local(f).unwrap_or_else(|| f.to_owned()))
            .collect();
        if files.is_empty() {
            return failed(out);
        }
        GitError::WouldOverwrite {
            branch: branch.into(),
            files,
        }
    }

    /// NUL-separated paths from git, relative to the project folder where
    /// they are inside it.
    fn locals(&self, paths: &[u8]) -> Vec<String> {
        String::from_utf8_lossy(paths)
            .split('\0')
            .filter(|p| !p.is_empty())
            .map(|p| self.local(p).unwrap_or_else(|| p.to_owned()))
            .collect()
    }

    /// A repo-relative path from git, relative to the project folder.
    fn local(&self, path: &str) -> Option<String> {
        path.strip_prefix(&self.prefix).map(str::to_owned)
    }

    /// Runs git in the project folder and replies with its output, or its
    /// error message when it fails.
    fn git(&self, args: &[&str]) -> Result<Vec<u8>, GitError> {
        let out = run(&self.root, args)?;
        if out.status.success() {
            Ok(out.stdout)
        } else {
            Err(failed(&out))
        }
    }

    /// [`Repo::git`] for a command that uses the network.
    fn git_network(&self, args: &[&str]) -> Result<Vec<u8>, GitError> {
        let out = run_network(&self.root, args)?;
        if out.status.success() {
            Ok(out.stdout)
        } else {
            Err(failed(&out))
        }
    }

    pub fn top(&self) -> &Path {
        &self.top
    }
}

/// Files of one commit, written to a temporary folder that goes away with
/// this value. The repo's working tree and index are not touched: git keeps
/// track of these files in an index of their own, beside them.
pub struct Checkout {
    dir: tempfile::TempDir,
    top: PathBuf,
    /// The project folder relative to the repo's top, as in [`Repo`].
    prefix: String,
    commit: String,
}

impl Checkout {
    pub fn new(repo: &Repo, commit: &str) -> Result<Checkout, GitError> {
        let dir = tempfile::tempdir().map_err(|e| GitError::Failed(e.to_string()))?;
        let checkout = Checkout {
            dir,
            top: repo.top.clone(),
            prefix: repo.prefix.clone(),
            commit: commit.into(),
        };
        checkout.git(&["read-tree", commit], None)?;
        Ok(checkout)
    }

    /// The project folder as of the commit. It holds only what was asked for
    /// with [`Checkout::write`], and may not exist.
    pub fn root(&self) -> PathBuf {
        self.files().join(&self.prefix)
    }

    /// The commit's files at `paths`, files or folders relative to the
    /// project folder. Paths it doesn't have are left out.
    pub fn list(&self, paths: &[String]) -> Result<Vec<String>, GitError> {
        let paths: Vec<String> = paths.iter().filter_map(|p| self.in_repo(p)).collect();
        if paths.is_empty() {
            return Ok(Vec::new());
        }
        let mut args = vec!["ls-tree", "-r", "-z", "--name-only", "--full-tree"];
        args.extend([self.commit.as_str(), "--"]);
        args.extend(paths.iter().map(String::as_str));
        let out = self.git(&args, None)?;
        Ok(String::from_utf8_lossy(&out)
            .split('\0')
            .filter(|p| !p.is_empty())
            .map(str::to_owned)
            .collect())
    }

    /// A file that [`Checkout::list`] named, relative to the project folder.
    pub(crate) fn in_project<'a>(&self, file: &'a str) -> Option<&'a str> {
        let prefix = self.prefix.trim_end_matches('/');
        if prefix.is_empty() {
            return Some(file);
        }
        file.strip_prefix(prefix)?.strip_prefix('/')
    }

    /// Writes files that [`Checkout::list`] named, converted as git would
    /// for the working tree (line endings, LFS).
    pub fn write(&self, files: &[String]) -> Result<(), GitError> {
        if files.is_empty() {
            return Ok(());
        }
        let prefix = format!("--prefix={}/", self.files().display());
        let args = ["checkout-index", "--quiet", "--force", "-z", "--stdin"];
        let names = files.join("\0");
        self.git(&[&args[..], &[&prefix]].concat(), Some(names.as_bytes()))?;
        Ok(())
    }

    /// Some levels down, so that a path that leaves the repo with `../`, such
    /// as a library's, still ends in the temporary folder.
    fn files(&self) -> PathBuf {
        self.dir.path().join("a/a/a/a/a/a/a/a/files")
    }

    /// Whether a path is in the temporary folder, so that it can be written.
    pub(crate) fn holds(&self, path: &Path) -> bool {
        crate::modes::tidy(path).starts_with(crate::modes::tidy(self.dir.path()))
    }

    /// A path from the project folder, relative to the repo's top. `None`
    /// when it leaves the repo.
    fn in_repo(&self, path: &str) -> Option<String> {
        let mut parts: Vec<&str> = self.prefix.split('/').filter(|p| !p.is_empty()).collect();
        for part in Path::new(path).components() {
            match part {
                Component::Normal(p) => parts.push(p.to_str()?),
                Component::CurDir => {}
                Component::ParentDir => {
                    parts.pop()?;
                }
                _ => return None,
            }
        }
        (!parts.is_empty()).then(|| parts.join("/"))
    }

    fn git(&self, args: &[&str], input: Option<&[u8]>) -> Result<Vec<u8>, GitError> {
        let mut command = command(&self.top);
        command
            .env("GIT_INDEX_FILE", self.dir.path().join("index"))
            // Writing an index can run a hook, and these settings would have
            // git keep parts of it in the repo, or watch the working tree.
            .args(["-c", "core.hooksPath=/dev/null"])
            .args(["-c", "core.splitIndex=false"])
            .args(["-c", "core.fsmonitor=false"])
            .args(args);
        if let Some(input) = input {
            // From a file, not a pipe, so neither side can wait on the other.
            let io = |e: std::io::Error| GitError::Failed(e.to_string());
            let path = self.dir.path().join("input");
            std::fs::write(&path, input).map_err(io)?;
            command.stdin(std::fs::File::open(&path).map_err(io)?);
        }
        let out = process::local(&mut command).map_err(|e| GitError::NoGit(e.to_string()))?;
        if out.status.success() {
            Ok(out.stdout)
        } else {
            Err(failed(&out))
        }
    }
}

fn run(dir: &Path, args: &[&str]) -> Result<Output, GitError> {
    process::local(command(dir).args(args)).map_err(|e| GitError::NoGit(e.to_string()))
}

/// How long a remote may say nothing before git gives up, in seconds. While a
/// server works on a slow request, git has it send something every five.
const SILENCE: u32 = 120;

/// Runs a git command that uses the network. Unlike [`run`], it gives up on a
/// remote that stops answering, and is stopped when the app quits. There is no
/// limit on how long it takes, or on how long a person takes to sign in.
fn run_network(dir: &Path, args: &[&str]) -> Result<Output, GitError> {
    let mut command = network_command(dir, args)?;
    process::network(&mut command).map_err(|e| GitError::NoGit(e.to_string()))
}

fn network_command(dir: &Path, args: &[&str]) -> Result<Command, GitError> {
    let mut command = command(dir);
    command.args(args);
    // These would win over the person's own settings, so only without any.
    let keys = r"^(core\.sshcommand|http\.(.*\.)?lowspeed(limit|time))$";
    let config = run(dir, &["config", "--name-only", "--get-regexp", keys])?;
    let config = String::from_utf8_lossy(&config.stdout).to_lowercase();
    let is_set = |name: &str| std::env::var_os(name).is_some();
    let http = ["GIT_HTTP_LOW_SPEED_LIMIT", "GIT_HTTP_LOW_SPEED_TIME"];
    // Not for a push, where git can be quiet itself while it packs commits.
    if !args.contains(&"push") && !config.contains("lowspeed") && !http.into_iter().any(is_set) {
        command.env(http[0], "1").env(http[1], SILENCE.to_string());
    }
    let ssh = ["GIT_SSH_COMMAND", "GIT_SSH"];
    if !config.contains("sshcommand") && !ssh.into_iter().any(is_set) {
        // Asks the server for a sign of life, which it answers while it works.
        let every = SILENCE / 4;
        let alive = format!("-o ServerAliveInterval={every} -o ServerAliveCountMax=4");
        command.env(ssh[0], format!("ssh -o ConnectTimeout={SILENCE} {alive}"));
    }
    Ok(command)
}

fn command(dir: &Path) -> Command {
    let mut command = Command::new("git");
    command
        .arg("-C")
        .arg(dir)
        // Paths from the app are file names, never patterns.
        .arg("--literal-pathspecs")
        // Never wait on a password prompt nobody can see, and don't take
        // locks a status check doesn't need, so agents using git at the
        // same time aren't blocked.
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_OPTIONAL_LOCKS", "0")
        .stdin(Stdio::null());
    command
}

/// `feature/x` for `origin/feature/x`.
fn without_remote(name: &str) -> &str {
    name.split_once('/').map_or(name, |(_, n)| n)
}

fn failed(out: &Output) -> GitError {
    let err = String::from_utf8_lossy(&out.stderr);
    // What curl and ssh say when [`SILENCE`] has passed.
    let silent = |l: &str| {
        l.contains("Operation too slow")
            || l.contains("timed out during banner exchange")
            || (l.starts_with("Timeout, server ") && l.contains("not responding"))
    };
    if err.lines().any(silent) {
        return GitError::NoAnswer;
    }
    let msg = err
        .lines()
        .map(|l| {
            // `remote:` lines are the server's reason for refusing a push.
            l.trim_start_matches("remote: ")
                .trim_start_matches("fatal: ")
                .trim_start_matches("error: ")
        })
        .filter(|l| !matches!(l.trim(), "" | "remote:") && !l.starts_with("hint:"))
        .collect::<Vec<_>>()
        .join("\n");
    GitError::Failed(if msg.is_empty() {
        String::from_utf8_lossy(&out.stdout).trim().to_owned()
    } else {
        msg
    })
}

fn is_json(bytes: &[u8]) -> bool {
    serde_json::from_slice::<serde_json::Value>(bytes).is_ok()
}

/// Lines in a text file, as git counts them; 0 for binary files.
fn line_count(bytes: &[u8]) -> u32 {
    if bytes.contains(&0) {
        return 0;
    }
    let newlines = bytes.iter().filter(|&&b| b == b'\n').count();
    let unterminated = !bytes.is_empty() && !bytes.ends_with(b"\n");
    (newlines + usize::from(unterminated)) as u32
}

/// Paths must stay inside the project folder.
fn check_path(path: &str) -> Result<(), GitError> {
    let p = Path::new(path);
    if path.is_empty() || !p.components().all(|c| matches!(c, Component::Normal(_))) {
        return Err(GitError::BadPath(path.into()));
    }
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::fs;

    pub(super) fn sh(dir: &Path, args: &[&str]) {
        let out = run(dir, args).unwrap();
        assert!(out.status.success(), "{:?}", failed(&out));
    }

    /// A repo whose project lives in `design/`, with one commit.
    fn repo() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let top = dir.path();
        sh(top, &["init", "--quiet", "--initial-branch=main"]);
        sh(top, &["config", "user.name", "Test"]);
        sh(top, &["config", "user.email", "test@example.com"]);
        sh(top, &["config", "commit.gpgsign", "false"]);
        let root = top.join("design");
        fs::create_dir_all(root.join("screens")).unwrap();
        let manifest = "{\"format\":\"screens/0\",\"name\":\"Test\"}\n";
        fs::write(root.join("screens.json"), manifest).unwrap();
        fs::write(root.join("screens/home.json"), "{\"a\":1}\n").unwrap();
        fs::write(root.join("screens/old.json"), "{\"old\":true}\n").unwrap();
        fs::write(top.join("README.md"), "hi\n").unwrap();
        sh(top, &["add", "."]);
        sh(top, &["commit", "--quiet", "-m", "start"]);
        (dir, root)
    }

    #[test]
    fn not_a_repo() {
        let dir = tempfile::tempdir().unwrap();
        assert!(matches!(Repo::open(dir.path()), Err(GitError::NotARepo)));
    }

    #[test]
    fn status_lists_project_changes_only() {
        let (dir, root) = repo();
        fs::write(root.join("screens/home.json"), "{\"a\":2}\n").unwrap();
        fs::write(root.join("screens/new.json"), "{}\n").unwrap();
        fs::remove_file(root.join("screens.json")).unwrap();
        fs::write(dir.path().join("README.md"), "changed\n").unwrap();
        let repo = Repo::open(&root).unwrap();
        let s = repo.status().unwrap();
        assert_eq!(s.branch.as_deref(), Some("main"));
        assert!(!s.initial);
        let got: Vec<_> = s
            .changes
            .iter()
            .map(|c| (c.path.as_str(), c.state, c.kind))
            .collect();
        assert_eq!(
            got,
            [
                ("screens.json", ChangeState::Deleted, FileKind::Project),
                ("screens/home.json", ChangeState::Modified, FileKind::Screen),
                ("screens/new.json", ChangeState::Added, FileKind::Screen),
            ]
        );
    }

    #[test]
    fn renames_keep_the_old_path() {
        let (_dir, root) = repo();
        sh(&root, &["mv", "screens/old.json", "screens/renamed.json"]);
        let s = Repo::open(&root).unwrap().status().unwrap();
        assert_eq!(s.changes.len(), 1);
        let c = &s.changes[0];
        assert_eq!(c.state, ChangeState::Renamed);
        assert_eq!(c.path, "screens/renamed.json");
        assert_eq!(c.old_path.as_deref(), Some("screens/old.json"));
        assert!(c.staged);
        assert_eq!((c.added, c.removed), (0, 0));
    }

    #[test]
    fn commit_takes_project_changes_and_leaves_the_rest() {
        let (dir, root) = repo();
        fs::write(root.join("screens/home.json"), "{\"a\":2}\n").unwrap();
        fs::write(root.join("screens/new.json"), "{}\n").unwrap();
        fs::write(dir.path().join("README.md"), "changed\n").unwrap();
        sh(dir.path(), &["add", "README.md"]);
        let repo = Repo::open(&root).unwrap();
        assert_eq!(repo.commit("  \n"), Err(GitError::EmptyMessage));
        let hash = repo.commit("Update home\n\nMore detail").unwrap();
        assert!(!hash.is_empty());
        assert!(repo.status().unwrap().changes.is_empty());
        assert_eq!(repo.commit("again"), Err(GitError::NothingToCommit));
        // The README outside the project is still staged, not committed.
        let out = run(dir.path(), &["status", "--porcelain"]).unwrap();
        assert_eq!(String::from_utf8_lossy(&out.stdout), "M  README.md\n");
        let log = run(&root, &["log", "-1", "--format=%B"]).unwrap();
        assert_eq!(
            String::from_utf8_lossy(&log.stdout).trim(),
            "Update home\n\nMore detail"
        );
        let s = repo.status().unwrap();
        assert_eq!(s.ahead, 0);
    }

    #[test]
    fn discard_one_file_or_everything() {
        let (_dir, root) = repo();
        fs::write(root.join("screens/home.json"), "{\"a\":2}\n").unwrap();
        fs::write(root.join("screens/new.json"), "{}\n").unwrap();
        fs::remove_file(root.join("screens.json")).unwrap();
        let repo = Repo::open(&root).unwrap();

        let done = repo.discard(Some(&["screens/home.json".into()])).unwrap();
        assert_eq!(done, ["screens/home.json"]);
        assert_eq!(
            fs::read_to_string(root.join("screens/home.json")).unwrap(),
            "{\"a\":1}\n"
        );
        assert_eq!(repo.status().unwrap().changes.len(), 2);

        assert!(matches!(
            repo.discard(Some(&["../README.md".into()])),
            Err(GitError::BadPath(_))
        ));

        repo.discard(None).unwrap();
        assert!(repo.status().unwrap().changes.is_empty());
        assert!(root.join("screens.json").exists());
        assert!(!root.join("screens/new.json").exists());
    }

    #[test]
    fn discard_a_rename_puts_the_file_back() {
        let (_dir, root) = repo();
        sh(&root, &["mv", "screens/old.json", "screens/renamed.json"]);
        let repo = Repo::open(&root).unwrap();
        repo.discard(Some(&["screens/renamed.json".into()]))
            .unwrap();
        assert!(root.join("screens/old.json").exists());
        assert!(!root.join("screens/renamed.json").exists());
        assert!(repo.status().unwrap().changes.is_empty());
    }

    #[test]
    fn diffs_against_the_last_commit() {
        let (_dir, root) = repo();
        fs::write(root.join("screens/home.json"), "{\"a\":2}\n").unwrap();
        fs::write(root.join("screens/new.json"), "{\"b\":1}\n").unwrap();
        let repo = Repo::open(&root).unwrap();
        let d = repo.diff("screens/home.json").unwrap();
        assert!(d.contains("-{\"a\":1}") && d.contains("+{\"a\":2}"), "{d}");
        let d = repo.diff("screens/new.json").unwrap();
        assert!(d.contains("+{\"b\":1}"), "{d}");
        assert_eq!(repo.diff("screens.json").unwrap(), "");
    }

    #[test]
    fn create_and_switch_branches() {
        let (_dir, root) = repo();
        let repo = Repo::open(&root).unwrap();
        let home = root.join("screens/home.json");
        let names = |repo: &Repo| -> Vec<(String, bool)> {
            let all = repo.branches().unwrap().into_iter();
            let mut all: Vec<_> = all.map(|b| (b.name, b.current)).collect();
            all.sort();
            all
        };
        assert_eq!(names(&repo), [("main".into(), true)]);

        // Uncommitted changes come along to a new branch.
        fs::write(&home, "{\"a\":2}\n").unwrap();
        repo.create_branch("agent/home").unwrap();
        assert_eq!(
            names(&repo),
            [("agent/home".into(), true), ("main".into(), false)]
        );
        assert_eq!(repo.status().unwrap().changes.len(), 1);
        repo.commit("Change home").unwrap();

        assert_eq!(repo.switch("main").unwrap(), "main");
        assert_eq!(fs::read_to_string(&home).unwrap(), "{\"a\":1}\n");

        // A change that is the same file on both branches comes along.
        fs::write(root.join("screens/old.json"), "{}\n").unwrap();
        repo.switch("agent/home").unwrap();
        assert_eq!(repo.status().unwrap().changes[0].path, "screens/old.json");
        repo.switch("main").unwrap();

        // One that would be lost stops the switch, and is kept.
        fs::write(&home, "{\"a\":3}\n").unwrap();
        assert_eq!(
            repo.switch("agent/home"),
            Err(GitError::WouldOverwrite {
                branch: "agent/home".into(),
                files: vec!["screens/home.json".into()],
            })
        );
        assert_eq!(repo.status().unwrap().branch.as_deref(), Some("main"));
        assert_eq!(fs::read_to_string(&home).unwrap(), "{\"a\":3}\n");
    }

    #[test]
    fn refuses_bad_branch_names() {
        let (_dir, root) = repo();
        let repo = Repo::open(&root).unwrap();
        repo.create_branch("other").unwrap();
        for name in ["", "two words", "-f", "a..b", "@{-1}", "HEAD"] {
            assert_eq!(
                repo.create_branch(name),
                Err(GitError::BadBranchName(name.into()))
            );
        }
        assert!(matches!(
            repo.create_branch("main"),
            Err(GitError::Failed(_))
        ));
        assert_eq!(
            repo.switch("missing"),
            Err(GitError::NoBranch("missing".into()))
        );
        assert_eq!(
            repo.switch("--detach"),
            Err(GitError::NoBranch("--detach".into()))
        );
    }

    #[test]
    fn refuses_a_branch_without_the_project() {
        let (dir, root) = repo();
        sh(dir.path(), &["switch", "--quiet", "--create", "bare"]);
        sh(dir.path(), &["rm", "--quiet", "-r", "design"]);
        sh(dir.path(), &["commit", "--quiet", "-m", "gone"]);
        sh(dir.path(), &["switch", "--quiet", "main"]);
        let repo = Repo::open(&root).unwrap();
        assert_eq!(repo.switch("bare"), Err(GitError::NoProject("bare".into())));
        assert!(root.join("screens.json").exists());
    }

    #[test]
    fn remote_branches_and_worktrees() {
        let (dir, root) = repo();
        sh(dir.path(), &["branch", "feature/x"]);
        sh(dir.path(), &["branch", "busy"]);
        let copies = tempfile::tempdir().unwrap();
        let clone = copies.path().join("clone");
        let clone_arg = clone.to_str().unwrap();
        let top = dir.path().to_str().unwrap();
        sh(dir.path(), &["clone", "--quiet", top, clone_arg]);

        let repo = Repo::open(&clone.join("design")).unwrap();
        let all = repo.branches().unwrap();
        // `origin/main` has a local branch, and `origin/HEAD` is not one.
        let mut remote: Vec<_> = all.iter().filter(|b| b.remote).map(|b| &*b.name).collect();
        remote.sort_unstable();
        assert_eq!(remote, ["origin/busy", "origin/feature/x"]);
        assert_eq!(repo.switch("origin/feature/x").unwrap(), "feature/x");
        let s = repo.status().unwrap();
        assert_eq!(s.branch.as_deref(), Some("feature/x"));
        assert_eq!(s.upstream.as_deref(), Some("origin/feature/x"));

        let tree = copies.path().join("tree");
        sh(
            dir.path(),
            &["worktree", "add", "--quiet", tree.to_str().unwrap(), "busy"],
        );
        let repo = Repo::open(&root).unwrap();
        let all = repo.branches().unwrap();
        let busy = all.iter().find(|b| b.name == "busy").unwrap();
        assert!(busy.worktree.as_deref().unwrap().ends_with("tree"));
        let main = all.iter().find(|b| b.name == "main").unwrap();
        assert!(main.current && main.worktree.is_none());
        assert!(matches!(repo.switch("busy"), Err(GitError::Failed(_))));
    }

    /// Two clones of one bare remote, each with the project in `design/`.
    pub(super) fn clones() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let (first, _) = repo();
        let dir = tempfile::tempdir().unwrap();
        let path = |name: &str| dir.path().join(name).to_str().unwrap().to_owned();
        let from = first.path().to_str().unwrap();
        let hub = path("hub");
        sh(dir.path(), &["clone", "--quiet", "--bare", from, &hub]);
        for name in ["a", "b"] {
            let to = path(name);
            sh(dir.path(), &["clone", "--quiet", &hub, &to]);
            for (key, value) in [
                ("user.name", "Test"),
                ("user.email", "test@example.com"),
                ("commit.gpgsign", "false"),
            ] {
                sh(Path::new(&to), &["config", key, value]);
            }
        }
        let (a, b) = (dir.path().join("a/design"), dir.path().join("b/design"));
        (dir, a, b)
    }

    fn pull(repo: &Repo) -> Result<Pulled, GitError> {
        repo.fetch()?;
        repo.pull_fetched()
    }

    #[test]
    fn gives_up_on_a_silent_remote_unless_set_otherwise() {
        let (_dir, root) = repo();
        let limits = |args: &[&str]| {
            let command = network_command(&root, args).unwrap();
            let set = |name: &str| command.get_envs().any(|(k, _)| k == name);
            (set("GIT_HTTP_LOW_SPEED_TIME"), set("GIT_SSH_COMMAND"))
        };
        let outside = ["GIT_SSH_COMMAND", "GIT_SSH", "GIT_HTTP_LOW_SPEED_TIME"];
        if outside.iter().all(|name| std::env::var_os(name).is_none()) {
            assert_eq!(limits(&["fetch"]), (true, true));
            assert_eq!(limits(&["push"]), (false, true));
        }
        let url = "http.https://example.com/.lowSpeedTime";
        sh(&root, &["config", url, "600"]);
        sh(&root, &["config", "core.sshCommand", "ssh -v"]);
        assert_eq!(limits(&["fetch"]), (false, false));
    }

    #[test]
    fn push_and_pull() {
        let (_dir, a_root, b_root) = clones();
        let (a, b) = (Repo::open(&a_root).unwrap(), Repo::open(&b_root).unwrap());
        fs::write(a_root.join("screens/home.json"), "{\"a\":2}\n").unwrap();
        a.commit("Change home").unwrap();
        assert_eq!(a.status().unwrap().ahead, 1);
        let pushed = a.push().unwrap();
        assert_eq!(
            (&*pushed.upstream, pushed.commits),
            ("origin/main", Some(1))
        );
        assert_eq!(a.status().unwrap().ahead, 0);

        // Uncommitted changes to other files stay.
        fs::write(b_root.join("screens/old.json"), "{}\n").unwrap();
        let pulled = pull(&b).unwrap();
        assert_eq!((&*pulled.upstream, pulled.commits), ("origin/main", 1));
        let home = || fs::read_to_string(b_root.join("screens/home.json")).unwrap();
        assert_eq!(home(), "{\"a\":2}\n");
        assert_eq!(b.status().unwrap().changes.len(), 1);
        assert_eq!(pull(&b).unwrap().commits, 0);

        // Ones the pull would lose stop it, and are kept.
        fs::write(a_root.join("screens/home.json"), "{\"a\":3}\n").unwrap();
        a.commit("Change home again").unwrap();
        a.push().unwrap();
        fs::write(b_root.join("screens/home.json"), "{\"mine\":1}\n").unwrap();
        assert_eq!(
            pull(&b),
            Err(GitError::WouldOverwrite {
                branch: "origin/main".into(),
                files: vec!["screens/home.json".into()],
            })
        );
        assert_eq!(home(), "{\"mine\":1}\n");
    }

    #[test]
    fn pull_merges_or_rebases_or_changes_nothing() {
        for rebase in [false, true] {
            let (_dir, a_root, b_root) = clones();
            let (a, b) = (Repo::open(&a_root).unwrap(), Repo::open(&b_root).unwrap());
            if rebase {
                sh(&b_root, &["config", "pull.rebase", "true"]);
            }
            fs::write(a_root.join("screens/home.json"), "{\"a\":2}\n").unwrap();
            a.commit("Theirs").unwrap();
            a.push().unwrap();
            fs::write(b_root.join("screens/old.json"), "{}\n").unwrap();
            b.commit("Mine").unwrap();
            assert_eq!(b.push(), Err(GitError::PullFirst("main".into())));
            assert_eq!(pull(&b).unwrap().commits, 1);
            let s = b.status().unwrap();
            // A merge adds a commit of its own.
            assert_eq!((s.ahead, s.behind), (if rebase { 1 } else { 2 }, 0));
            b.push().unwrap();
            pull(&a).unwrap();

            // The same line on both sides: taken back, with nothing left over.
            fs::write(a_root.join("screens/home.json"), "{\"a\":3}\n").unwrap();
            a.commit("Theirs").unwrap();
            a.push().unwrap();
            fs::write(b_root.join("screens/home.json"), "{\"a\":4}\n").unwrap();
            b.commit("Mine").unwrap();
            assert_eq!(
                pull(&b),
                Err(GitError::PullConflict {
                    upstream: "origin/main".into(),
                    files: vec!["screens/home.json".into()],
                })
            );
            let s = b.status().unwrap();
            assert_eq!(s.branch.as_deref(), Some("main"));
            assert_eq!((s.ahead, s.behind, s.changes.len()), (1, 1, 0));
            let home = fs::read_to_string(b_root.join("screens/home.json")).unwrap();
            assert_eq!(home, "{\"a\":4}\n");
        }
    }

    #[test]
    fn pull_takes_back_a_merge_that_is_not_json() {
        let (_dir, a_root, b_root) = clones();
        let (a, b) = (Repo::open(&a_root).unwrap(), Repo::open(&b_root).unwrap());
        let write = |root: &Path, first: &str, comma: &str, second: &str| {
            // Blank lines keep the edits apart, so git sees no conflict.
            let text = format!("[\n{first}\n\n\n\n{comma}\n\n\n\n{second}\n\n\n\n,\n3]\n");
            fs::write(root.join("screens/list.json"), text).unwrap();
        };
        write(&a_root, "1", ",", "2");
        a.commit("List").unwrap();
        a.push().unwrap();
        pull(&b).unwrap();
        // Each side drops one item and the same comma: `[2,3]` and `[1,3]`
        // merge into `[,3]`.
        write(&a_root, "", "", "2");
        a.commit("Drop 1").unwrap();
        a.push().unwrap();
        write(&b_root, "1", "", "");
        b.commit("Drop 2").unwrap();
        fs::write(b_root.join("screens/old.json"), "{}\n").unwrap();
        let r = pull(&b);
        assert!(matches!(r, Err(GitError::PullConflict { .. })), "{r:?}");
        let s = b.status().unwrap();
        assert_eq!((s.ahead, s.behind, s.changes.len()), (1, 1, 1));
    }

    fn screen(title: &str, body: &str) -> String {
        let text = |id: &str, t: &str| serde_json::json!({ "id": id, "type": "text", "text": t });
        let doc = serde_json::json!({
            "format": "screens/0", "id": "home", "name": "Home", "width": 400, "height": 800,
            "children": [text("title", title), text("body", body)],
        });
        doc.to_string() + "\n"
    }

    /// A path, and its contents at first, on my side and on theirs.
    type Sides<'a> = (&'a str, &'a str, &'a str, &'a str);

    /// Clones where each side committed its own version of some files.
    fn diverged(files: &[Sides]) -> (tempfile::TempDir, PathBuf, Repo) {
        let (dir, a_root, b_root) = clones();
        let (a, b) = (Repo::open(&a_root).unwrap(), Repo::open(&b_root).unwrap());
        let write = |root: &Path, pick: fn(&Sides) -> String| {
            for file in files {
                let path = root.join(file.0);
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(path, pick(file)).unwrap();
            }
        };
        write(&a_root, |f| f.1.into());
        sh(&a_root, &["add", "--all"]);
        sh(&a_root, &["commit", "--quiet", "-m", "Base"]);
        a.push().unwrap();
        pull(&b).unwrap();
        write(&a_root, |f| f.3.into());
        sh(&a_root, &["commit", "--quiet", "-am", "Theirs"]);
        a.push().unwrap();
        write(&b_root, |f| f.2.into());
        sh(&b_root, &["commit", "--quiet", "-am", "Mine"]);
        (dir, b_root, b)
    }

    #[test]
    fn pull_merges_layers_git_calls_a_conflict() {
        let (base, mine, theirs) = (screen("A", "B"), screen("Mine", "B"), screen("A", "Theirs"));
        let (_dir, root, b) = diverged(&[("screens/home.json", &base, &mine, &theirs)]);
        assert_eq!(pull(&b).unwrap().commits, 1);
        let home = fs::read_to_string(root.join("screens/home.json")).unwrap();
        assert!(home.contains("Mine") && home.contains("Theirs"), "{home}");
        assert!(home.starts_with("{\n  \"format\""), "canonical: {home}");
        let s = b.status().unwrap();
        assert_eq!((s.ahead, s.behind, s.changes.len()), (2, 0, 0));
        b.push().unwrap();
    }

    #[test]
    fn pull_keeps_the_screens_both_added_to_a_section() {
        let section = |screens: &str| {
            format!(
                "{{\n  \"format\": \"screens/0\",\n  \"id\": \"flow\",\n  \"name\": \"Flow\",\n  \"screens\": [\n{screens}    \"z\"\n  ]\n}}\n"
            )
        };
        let (base, mine, theirs) = (
            section(""),
            section("    \"b\",\n"),
            section("    \"a\",\n"),
        );
        let (_dir, root, b) = diverged(&[("sections/flow.json", &base, &mine, &theirs)]);
        assert_eq!(pull(&b).unwrap().commits, 1);
        let merged = fs::read_to_string(root.join("sections/flow.json")).unwrap();
        assert_eq!(merged, section("    \"a\",\n    \"b\",\n"));
        fs::write(root.join("sections/flow.json"), base).unwrap();
        assert_eq!(b.status().unwrap().changes[0].kind, FileKind::Section);
    }

    #[test]
    fn conflicts_are_resolved_by_picking() {
        use crate::merge::Side;
        let all = |t: &str| screen(t, "B");
        let (base, mine, theirs) = (all("A"), all("Mine"), all("Theirs"));
        let (_dir, root, b) = diverged(&[
            ("screens/home.json", &base, &mine, &theirs),
            ("notes.md", "a\n", "mine\n", "theirs\n"),
        ]);
        // Rebasing would ask once for every commit, so it merges here too.
        sh(&root, &["config", "pull.rebase", "true"]);
        assert!(matches!(pull(&b), Err(GitError::PullConflict { .. })));
        // Uncommitted work elsewhere stays.
        fs::write(root.join("screens/old.json"), "{}\n").unwrap();
        let before = b.head().unwrap();

        let conflicts = b.conflicts().unwrap();
        let paths: Vec<_> = conflicts.files.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(paths, ["notes.md", "screens/home.json"]);
        assert_eq!(conflicts.blocked, [""; 0]);
        let clash = &conflicts.files[1].clashes[0];
        assert_eq!(
            (&*clash.key, &*clash.fields[0].field),
            ("layer:title", "text")
        );

        let mut resolution = Resolution {
            mine: conflicts.mine.clone(),
            theirs: conflicts.theirs.clone(),
            choices: BTreeMap::from([(
                "screens/home.json".into(),
                Choices::from([("layer:title".into(), Side::Theirs)]),
            )]),
        };
        assert_eq!(
            b.pull_resolved(&resolution),
            Err(GitError::Undecided(vec!["notes.md".into()]))
        );
        let notes = Choices::from([("file".into(), Side::Mine)]);
        resolution.choices.insert("notes.md".into(), notes);
        let moved = Resolution {
            theirs: conflicts.mine,
            ..resolution.clone()
        };
        assert_eq!(b.pull_resolved(&moved), Err(GitError::ConflictsMoved));

        // An uncommitted change it would lose stops it, and nothing changes.
        fs::write(root.join("screens/home.json"), all("Later")).unwrap();
        let r = b.pull_resolved(&resolution);
        assert!(matches!(r, Err(GitError::WouldOverwrite { .. })), "{r:?}");
        assert_eq!(b.head().unwrap(), before);
        fs::write(root.join("screens/home.json"), &mine).unwrap();

        assert_eq!(b.pull_resolved(&resolution).unwrap().commits, 1);
        let home = fs::read_to_string(root.join("screens/home.json")).unwrap();
        assert!(home.contains("Theirs") && !home.contains("<<<<"), "{home}");
        assert_eq!(fs::read_to_string(root.join("notes.md")).unwrap(), "mine\n");
        let s = b.status().unwrap();
        assert_eq!((s.ahead, s.behind, s.changes.len()), (2, 0, 1));
        let subject = b.git(&["log", "-1", "--format=%s"]).unwrap();
        let subject = String::from_utf8(subject).unwrap();
        assert_eq!(subject, "Merge remote-tracking branch 'origin/main'\n");
        b.push().unwrap();
    }

    #[test]
    fn picking_a_deleted_file() {
        use crate::merge::Side;
        for side in [Side::Mine, Side::Theirs] {
            let (base, theirs) = (screen("A", "B"), screen("Theirs", "B"));
            let (_dir, a_root, b_root) = clones();
            let (a, b) = (Repo::open(&a_root).unwrap(), Repo::open(&b_root).unwrap());
            fs::write(a_root.join("screens/home.json"), &base).unwrap();
            a.commit("Base").unwrap();
            a.push().unwrap();
            pull(&b).unwrap();
            fs::write(a_root.join("screens/home.json"), &theirs).unwrap();
            a.commit("Theirs").unwrap();
            a.push().unwrap();
            let home = b_root.join("screens/home.json");
            fs::remove_file(&home).unwrap();
            b.commit("Mine").unwrap();
            assert!(matches!(pull(&b), Err(GitError::PullConflict { .. })));
            let c = b.conflicts().unwrap();
            let picked = Choices::from([(c.files[0].clashes[0].key.clone(), side)]);
            b.pull_resolved(&Resolution {
                mine: c.mine,
                theirs: c.theirs,
                choices: BTreeMap::from([(c.files[0].path.clone(), picked)]),
            })
            .unwrap();
            let left = fs::read_to_string(&home).ok();
            assert_eq!(left, (side == Side::Theirs).then_some(theirs));
            assert_eq!(b.status().unwrap().changes, []);
        }
    }

    #[test]
    fn conflicts_outside_the_project_are_left_alone() {
        let (base, mine, theirs) = (screen("A", "B"), screen("M", "B"), screen("T", "B"));
        let (_dir, root, b) = diverged(&[
            ("screens/home.json", &base, &mine, &theirs),
            ("../README.md", "a\n", "mine\n", "theirs\n"),
        ]);
        assert_eq!(
            pull(&b),
            Err(GitError::PullBlocked {
                upstream: "origin/main".into(),
                files: vec!["README.md".into()],
            })
        );
        let c = b.conflicts().unwrap();
        assert_eq!(c.blocked, ["README.md"]);
        assert_eq!(b.status().unwrap().changes, []);
        assert_eq!(
            fs::read_to_string(root.join("screens/home.json")).unwrap(),
            mine
        );
    }

    #[test]
    fn first_push_makes_the_branch_on_the_remote() {
        let (dir, a_root, _) = clones();
        let a = Repo::open(&a_root).unwrap();
        a.create_branch("agent/home").unwrap();
        let s = a.status().unwrap();
        assert_eq!((s.upstream, s.remote.as_deref()), (None, Some("origin")));
        assert_eq!(a.fetch(), Err(GitError::NoUpstream("agent/home".into())));
        let pushed = a.push().unwrap();
        assert_eq!(
            (&*pushed.upstream, pushed.commits),
            ("origin/agent/home", None)
        );
        let s = a.status().unwrap();
        assert_eq!(s.upstream.as_deref(), Some("origin/agent/home"));
        assert_eq!(s.remote, None);

        // Deleted on the remote: it can be pushed again.
        sh(&dir.path().join("hub"), &["branch", "-D", "agent/home"]);
        sh(&a_root, &["fetch", "--quiet", "--prune"]);
        assert_eq!(a.status().unwrap().upstream, None);
        a.push().unwrap();

        // A branch made to follow another is not pushed into it.
        sh(
            &a_root,
            &["switch", "-q", "-c", "x", "--track", "origin/main"],
        );
        assert!(matches!(a.push(), Err(GitError::OtherUpstream { .. })));
        sh(&a_root, &["switch", "-q", "--detach"]);
        assert_eq!(a.push(), Err(GitError::NoCurrentBranch));

        let (_dir, root) = repo();
        let repo = Repo::open(&root).unwrap();
        assert_eq!(repo.status().unwrap().remote, None);
        assert_eq!(repo.push(), Err(GitError::NoRemote));
    }

    #[test]
    fn before_the_first_commit() {
        let dir = tempfile::tempdir().unwrap();
        sh(dir.path(), &["init", "--quiet"]);
        sh(dir.path(), &["config", "user.name", "Test"]);
        sh(dir.path(), &["config", "user.email", "test@example.com"]);
        sh(dir.path(), &["config", "commit.gpgsign", "false"]);
        fs::write(dir.path().join("screens.json"), "{}\n").unwrap();
        let repo = Repo::open(dir.path()).unwrap();
        let s = repo.status().unwrap();
        assert!(s.initial);
        assert_eq!(s.changes[0].state, ChangeState::Added);
        assert_eq!((s.added, s.removed), (1, 0));
        assert_eq!(repo.branches().unwrap(), []);
        repo.create_branch("design").unwrap();
        assert_eq!(repo.status().unwrap().branch.as_deref(), Some("design"));
        assert!(repo.diff("screens.json").unwrap().contains("+{}"));
        repo.commit("First").unwrap();
        assert!(!repo.status().unwrap().initial);
    }
}
