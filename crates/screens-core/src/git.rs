//! The project's git state, for reviewing, committing and discarding changes
//! without leaving the app.
//!
//! This runs the person's own `git`, so their identity, credentials, hooks
//! and signing settings apply just as they do in a terminal. Everything is
//! limited to the project folder, which may be a subfolder of a larger repo:
//! paths in and out are relative to the project folder.

use serde::Serialize;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Output};

/// The repo's state as seen from the project folder.
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    /// The current branch, or `None` when no branch is checked out.
    pub branch: Option<String>,
    /// The branch this one pushes to and pulls from, such as `origin/main`.
    pub upstream: Option<String>,
    /// Commits not pushed yet, and commits on the upstream not pulled yet.
    pub ahead: u32,
    pub behind: u32,
    /// True before the repo's first commit.
    pub initial: bool,
    /// Changed files in the project folder, in path order.
    pub changes: Vec<Change>,
    /// Lines added and removed across every change.
    pub added: u32,
    pub removed: u32,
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
    Other,
}

impl FileKind {
    pub fn of(path: &str) -> FileKind {
        if path == "screens.json" {
            return FileKind::Project;
        }
        match path.split('/').next().unwrap_or("") {
            "screens" => FileKind::Screen,
            "components" => FileKind::Component,
            "tokens" => FileKind::Tokens,
            "templates" => FileKind::Template,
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
    #[error("nothing to commit")]
    NothingToCommit,
    #[error("write a commit message first")]
    EmptyMessage,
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
            ahead: 0,
            behind: 0,
            initial: false,
            changes: Vec::new(),
            added: 0,
            removed: 0,
        };
        let mut entries = text.split('\0').filter(|e| !e.is_empty());
        while let Some(entry) = entries.next() {
            if let Some(header) = entry.strip_prefix("# ") {
                let (key, value) = header.split_once(' ').unwrap_or((header, ""));
                match key {
                    "branch.oid" => status.initial = value == "(initial)",
                    "branch.head" if value != "(detached)" => status.branch = Some(value.into()),
                    "branch.upstream" => status.upstream = Some(value.into()),
                    "branch.ab" => {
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
        status.changes.sort_by(|a, b| a.path.cmp(&b.path));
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
        self.git(&["add", "--all", "--", "."])?;
        // `--cleanup=strip` drops trailing blank lines and `#` lines, as git
        // does for a message typed in an editor.
        self.git(&[
            "commit",
            "--quiet",
            "--cleanup=strip",
            "-m",
            message,
            "--",
            ".",
        ])?;
        let hash = self.git(&["rev-parse", "--short", "HEAD"])?;
        Ok(String::from_utf8_lossy(&hash).trim().to_owned())
    }

    /// Puts files back as they are in the last commit: changes are thrown
    /// away, deleted files come back and new files are removed. `None`
    /// discards every change in the project folder. Only files with
    /// changes are touched.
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

    fn in_head(&self, path: &str) -> Result<bool, GitError> {
        let spec = format!("HEAD:./{path}");
        Ok(run(&self.root, &["cat-file", "-e", &spec])?
            .status
            .success())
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

    pub fn top(&self) -> &Path {
        &self.top
    }
}

fn run(dir: &Path, args: &[&str]) -> Result<Output, GitError> {
    Command::new("git")
        .arg("-C")
        .arg(dir)
        // Paths from the app are file names, never patterns.
        .arg("--literal-pathspecs")
        .args(args)
        // Never wait on a password prompt nobody can see, and don't take
        // locks a status check doesn't need, so agents using git at the
        // same time aren't blocked.
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_OPTIONAL_LOCKS", "0")
        .output()
        .map_err(|e| GitError::NoGit(e.to_string()))
}

fn failed(out: &Output) -> GitError {
    let err = String::from_utf8_lossy(&out.stderr);
    let msg = err
        .lines()
        .map(|l| {
            l.trim_start_matches("fatal: ")
                .trim_start_matches("error: ")
        })
        .filter(|l| !l.trim().is_empty() && !l.starts_with("hint:"))
        .collect::<Vec<_>>()
        .join("\n");
    GitError::Failed(if msg.is_empty() {
        String::from_utf8_lossy(&out.stdout).trim().to_owned()
    } else {
        msg
    })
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
mod tests {
    use super::*;
    use std::fs;

    fn sh(dir: &Path, args: &[&str]) {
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
        fs::write(root.join("screens.json"), "{}\n").unwrap();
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
        assert!(repo.diff("screens.json").unwrap().contains("+{}"));
        repo.commit("First").unwrap();
        assert!(!repo.status().unwrap().initial);
    }
}
