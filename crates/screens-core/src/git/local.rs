//! History for a project that is not inside a git repository: one of its own,
//! which Screens creates. When such a project is moved into another
//! repository, a person picks which of the two it uses.
//!
//! It is a normal `.git` in the project folder, marked in its own config, so
//! repositories Screens didn't create are never changed here.

use super::{GitError, Repo, command, failed, run, synced};
use serde::{Deserialize, Serialize};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// In the config of a repository Screens created.
const MARK: &str = "screens.local";
/// What the person said about the repository around the project.
const CHOICE: &str = "screens.surrounding";
/// Set once the person has been told that a sync service has the project.
const TOLD: &str = "screens.toldsynced";
/// The `.git` folder inside a backup. Not called `.git`, so git never takes
/// the backup for a project.
const BACKUP_GIT: &str = "history.git";
const BACKUP_INFO: &str = "info.json";

/// Which repository a project uses.
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct History {
    /// The repository's top folder.
    pub root: PathBuf,
    /// True when Screens made it for this project alone and it has no remote.
    pub local: bool,
    /// The repository around a project that has its own local one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub surrounding: Option<Surrounding>,
    /// The local history the project had before it switched to this one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub backup: Option<Backup>,
    /// The sync service a local one is in, which can damage it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub synced: Option<Synced>,
}

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Synced {
    /// Such as `iCloud Drive`.
    pub service: String,
    /// Whether the person has been told; see [`remember_told`].
    pub told: bool,
}

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Surrounding {
    pub root: PathBuf,
    /// Its folder's name.
    pub name: String,
    /// What the person said when asked, or `None` when they haven't been.
    pub choice: Option<Choice>,
    /// What only the project's own history has.
    pub commits: u32,
    pub branches: u32,
    pub stashes: u32,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Choice {
    /// Keep the project's own history.
    Keep,
    /// Decide later.
    Later,
}

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Backup {
    pub folder: PathBuf,
    /// In Unix seconds.
    pub saved_at: u64,
}

/// Beside a backup, to find it again.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BackupInfo {
    project: PathBuf,
    saved_at: u64,
}

/// Gives a project outside any repository one of its own. True when it did.
/// Commits nothing.
pub fn prepare(root: &Path) -> Result<bool, GitError> {
    let root = canonical(root);
    // Whatever git thinks of it: it also refuses to open repositories that
    // belong to someone else.
    if root.ancestors().any(|d| exists(&d.join(".git"))) {
        return Ok(false);
    }
    // Every folder in these would become part of the repository.
    if root.parent().is_none() || home().is_some_and(|h| h == root) {
        return Ok(false);
    }
    // On a Mac without developer tools there is a `git` that only says so.
    let version = run(&root, &["--version"])?;
    if !version.status.success() {
        let GitError::Failed(why) = failed(&version) else {
            return Err(GitError::NoGit(String::new()));
        };
        return Err(GitError::NoGit(why));
    }
    // Inside a bare repository.
    if run(&root, &["rev-parse", "--git-dir"])?.status.success() {
        return Ok(false);
    }
    let named = run(&root, &["config", "--get", "init.defaultBranch"])?;
    let mut init = vec!["init", "--quiet"];
    if !named.status.success() {
        init.splice(0..0, ["-c", "init.defaultBranch=main"]);
    }
    git(&root, &init)?;
    git(&root, &["config", "--local", MARK, "true"])?;
    // macOS leaves these in folders people look at.
    let exclude = root.join(".git/info/exclude");
    let mut rules = std::fs::read_to_string(&exclude).unwrap_or_default();
    if !rules.lines().any(|l| l == ".DS_Store") {
        if !rules.is_empty() && !rules.ends_with('\n') {
            rules.push('\n');
        }
        rules.push_str(".DS_Store\n");
        std::fs::create_dir_all(root.join(".git/info")).map_err(io)?;
        std::fs::write(&exclude, rules).map_err(io)?;
    }
    Ok(true)
}

/// Which repository the project in `root` uses. `backups` is the folder
/// [`switch_to_surrounding`] keeps histories in.
pub fn history(root: &Path, backups: Option<&Path>) -> Result<History, GitError> {
    let top = Repo::open(root)?.top;
    let root = canonical(root);
    let config = Config::read(&root)?;
    let surrounding = match &config {
        Some(c) if c.local => surrounding(&root, c.choice)?,
        _ => None,
    };
    let backup = match exists(&root.join(".git")) {
        true => None,
        false => backups.and_then(|dir| find_backup(dir, &root)),
    };
    let synced = match &config {
        Some(c) if c.local => synced::service(&root).map(|service| Synced {
            service,
            told: c.told,
        }),
        _ => None,
    };
    Ok(History {
        root: top,
        local: config.is_some_and(|c| c.local),
        surrounding,
        backup,
        synced,
    })
}

/// Remembers what the person said about the repository around the project.
pub fn remember(root: &Path, choice: Choice) -> Result<(), GitError> {
    let value = match choice {
        Choice::Keep => "keep",
        Choice::Later => "later",
    };
    set(root, CHOICE, value)
}

/// Remembers that the person knows a sync service has the project.
pub fn remember_told(root: &Path) -> Result<(), GitError> {
    set(root, TOLD, "true")
}

fn set(root: &Path, key: &str, value: &str) -> Result<(), GitError> {
    let root = canonical(root);
    if !Config::read(&root)?.is_some_and(|c| c.local) {
        return Err(GitError::NoLocalHistory);
    }
    git(&root, &["config", "--local", key, value]).map(drop)
}

/// Has the project use the repository around it. Its own history is moved to
/// a new folder in `backups`; the project's files are not touched. Either
/// works completely or leaves everything as it was.
pub fn switch_to_surrounding(root: &Path, backups: &Path) -> Result<Backup, GitError> {
    let root = canonical(root);
    let around = history(&root, None)?
        .surrounding
        .ok_or(GitError::NoSurrounding)?;
    if Repo::open(&root)?.merging()? {
        return Err(GitError::MergeInProgress);
    }
    let own = root.join(".git");
    // Their folders point into this one.
    let worktrees = own.join("worktrees");
    if std::fs::read_dir(worktrees).is_ok_and(|mut d| d.next().is_some()) {
        return Err(GitError::HasWorktrees);
    }

    std::fs::create_dir_all(backups).map_err(io)?;
    // For when the backups are in a repository too, such as a home folder's.
    std::fs::write(backups.join(".gitignore"), "*\n").map_err(io)?;
    let name = root.file_name().unwrap_or_default().to_string_lossy();
    let folder = tempfile::Builder::new()
        .prefix(&format!("{name}-"))
        .tempdir_in(backups)
        .map_err(io)?;
    let saved_at = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let info = BackupInfo {
        project: root.clone(),
        saved_at,
    };
    let info = serde_json::to_vec_pretty(&info).expect("plain data");
    std::fs::write(folder.path().join(BACKUP_INFO), info).map_err(io)?;
    let kept = folder.path().join(BACKUP_GIT);
    move_folder(&own, &kept)?;
    // From here on it holds the only copy.
    let folder = folder.keep();

    let switched = forget_pointer(&root, &around.root).and_then(|()| {
        let top = Repo::open(&root)?.top;
        match canonical(&top) == canonical(&around.root) {
            true => Ok(()),
            false => Err(GitError::NoSurrounding),
        }
    });
    if let Err(e) = switched {
        move_folder(&kept, &own)?;
        let _ = std::fs::remove_dir_all(&folder);
        return Err(e);
    }
    Ok(Backup { folder, saved_at })
}

/// Puts the history [`switch_to_surrounding`] moved away back in the project.
pub fn restore(root: &Path, backups: &Path) -> Result<(), GitError> {
    let root = canonical(root);
    let own = root.join(".git");
    if exists(&own) {
        return Err(GitError::NoBackup);
    }
    let backup = find_backup(backups, &root).ok_or(GitError::NoBackup)?;
    move_folder(&backup.folder.join(BACKUP_GIT), &own)?;
    let _ = std::fs::remove_dir_all(&backup.folder);
    remember(&root, Choice::Keep)
}

/// What a project's own `.git` says about itself.
struct Config {
    local: bool,
    choice: Option<Choice>,
    told: bool,
}

impl Config {
    /// `None` unless `root` has a `.git` folder. Submodules and worktrees have
    /// a file instead.
    fn read(root: &Path) -> Result<Option<Config>, GitError> {
        let own = root.join(".git").symlink_metadata();
        if !own.is_ok_and(|m| m.is_dir()) {
            return Ok(None);
        }
        // Exits with 1 when nothing matches.
        let pattern = r"^(screens\..*|remote\..*\.url)$";
        let out = run(root, &["config", "--local", "-z", "--get-regexp", pattern])?;
        let text = String::from_utf8_lossy(&out.stdout);
        let (mut marked, mut remote, mut choice, mut told) = (false, false, None, false);
        for (key, value) in text.split('\0').filter_map(|e| e.split_once('\n')) {
            match (key, value) {
                (MARK, v) => marked = v == "true",
                (TOLD, v) => told = v == "true",
                (CHOICE, "keep") => choice = Some(Choice::Keep),
                (CHOICE, "later") => choice = Some(Choice::Later),
                (k, _) if k.starts_with("remote.") => remote = true,
                _ => {}
            }
        }
        Ok(Some(Config {
            local: marked && !remote,
            choice,
            told,
        }))
    }
}

/// The repository around a project with its own, if the project could use it.
fn surrounding(root: &Path, choice: Option<Choice>) -> Result<Option<Surrounding>, GitError> {
    let Some((parent, name)) = root.parent().zip(root.file_name()) else {
        return Ok(None);
    };
    let Ok(outer) = Repo::open(parent) else {
        return Ok(None);
    };
    let top = canonical(&outer.top);
    // Another project's local history is not a place for this one.
    if Config::read(&top)?.is_some_and(|c| c.local) {
        return Ok(None);
    }
    // Nothing in an ignored folder can be committed there.
    let mut ignored = command(parent);
    ignored
        // `check-ignore` refuses to run with it on.
        .arg("--no-literal-pathspecs")
        .args(["check-ignore", "--quiet", "--"])
        .arg(Path::new(".").join(name));
    let ignored =
        super::process::local(&mut ignored).map_err(|e| GitError::NoGit(e.to_string()))?;
    if ignored.status.success() {
        return Ok(None);
    }
    if is_submodule(root, &top)? {
        return Ok(None);
    }
    let count = |args: &[&str]| -> Result<u32, GitError> {
        let out = git(root, args)?;
        Ok(String::from_utf8_lossy(&out).lines().count() as u32)
    };
    Ok(Some(Surrounding {
        name: top
            .file_name()
            .map_or_else(|| top.display().to_string(), |n| n.to_string_lossy().into()),
        root: outer.top,
        choice,
        commits: count(&["rev-list", "--branches", "--tags"])?,
        branches: count(&["for-each-ref", "--format=x", "refs/heads"])?,
        stashes: count(&["stash", "list"])?,
    }))
}

/// `root` relative to the repository at `top`, as git writes it.
fn path_in(root: &Path, top: &Path) -> Option<String> {
    let path = root.strip_prefix(canonical(top)).ok()?;
    Some(path.to_string_lossy().replace('\\', "/"))
}

fn is_submodule(root: &Path, top: &Path) -> Result<bool, GitError> {
    let file = top.join(".gitmodules");
    if !file.exists() {
        return Ok(false);
    }
    let pattern = r"^submodule\..*\.path$";
    let args = ["config", "--file", ".gitmodules", "-z", "--get-regexp"];
    let out = run(top, &[&args[..], &[pattern]].concat())?;
    let path = path_in(root, top);
    Ok(String::from_utf8_lossy(&out.stdout)
        .split('\0')
        .filter_map(|e| e.split_once('\n'))
        .any(|(_, p)| Some(p) == path.as_deref()))
}

/// Adding the project to the surrounding repository while it had its own
/// `.git` left a pointer to a commit there. Git ignores the files under one.
fn forget_pointer(root: &Path, top: &Path) -> Result<(), GitError> {
    let Some(path) = path_in(root, top) else {
        return Ok(());
    };
    let entry = git(top, &["ls-files", "--stage", "--", &path])?;
    if entry.starts_with(b"160000 ") {
        git(top, &["update-index", "--force-remove", "--", &path])?;
    }
    Ok(())
}

/// The latest backup of the project in `root`.
fn find_backup(backups: &Path, root: &Path) -> Option<Backup> {
    std::fs::read_dir(backups)
        .ok()?
        .flatten()
        .filter_map(|entry| {
            let folder = entry.path();
            let info = std::fs::read(folder.join(BACKUP_INFO)).ok()?;
            let info: BackupInfo = serde_json::from_slice(&info).ok()?;
            let found = info.project == root && folder.join(BACKUP_GIT).is_dir();
            found.then_some(Backup {
                folder,
                saved_at: info.saved_at,
            })
        })
        .max_by_key(|b| b.saved_at)
}

/// Moves a folder, also to another disk. `from` is only removed once all of
/// it is in `to`.
fn move_folder(from: &Path, to: &Path) -> Result<(), GitError> {
    match std::fs::rename(from, to) {
        Err(e) if e.kind() == ErrorKind::CrossesDevices => {}
        other => return other.map_err(io),
    }
    if let Err(e) = copy_folder(from, to) {
        let _ = std::fs::remove_dir_all(to);
        return Err(io(e));
    }
    std::fs::remove_dir_all(from).map_err(io)
}

fn copy_folder(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let (source, target) = (entry.path(), to.join(entry.file_name()));
        match entry.file_type()?.is_dir() {
            true => copy_folder(&source, &target)?,
            // A linked hook becomes a copy of it.
            false => match std::fs::copy(&source, &target) {
                Err(e) if e.kind() == ErrorKind::NotFound => {}
                other => drop(other?),
            },
        }
    }
    Ok(())
}

fn exists(path: &Path) -> bool {
    path.symlink_metadata().is_ok()
}

/// The person's home folder.
pub(super) fn home() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"))?;
    Some(canonical(Path::new(&home)))
}

pub(super) fn canonical(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

fn io(e: std::io::Error) -> GitError {
    GitError::Failed(e.to_string())
}

fn git(dir: &Path, args: &[&str]) -> Result<Vec<u8>, GitError> {
    let out = run(dir, args)?;
    match out.status.success() {
        true => Ok(out.stdout),
        false => Err(failed(&out)),
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::sh;
    use super::*;
    use std::fs;

    /// A project with local history and one commit, in a temporary folder.
    fn local() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let root = canonical(dir.path()).join("shop.screens");
        fs::create_dir_all(root.join("screens")).unwrap();
        fs::write(root.join("screens.json"), "{}\n").unwrap();
        fs::write(root.join("screens/home.json"), "{}\n").unwrap();
        assert!(prepare(&root).unwrap());
        identify(&root);
        (dir, root)
    }

    fn identify(root: &Path) {
        sh(root, &["config", "user.name", "Test"]);
        sh(root, &["config", "user.email", "test@example.com"]);
        sh(root, &["config", "commit.gpgsign", "false"]);
    }

    /// The same project, committed and then moved into a code repository.
    fn moved() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let (dir, root) = local();
        Repo::open(&root).unwrap().commit("Start").unwrap();
        let code = canonical(dir.path()).join("code");
        fs::create_dir_all(code.join("design")).unwrap();
        sh(&code, &["init", "--quiet", "--initial-branch=main"]);
        identify(&code);
        fs::write(code.join("app.ts"), "1\n").unwrap();
        sh(&code, &["add", "app.ts"]);
        sh(&code, &["commit", "--quiet", "-m", "Code"]);
        let new = code.join("design/shop.screens");
        fs::rename(&root, &new).unwrap();
        (dir, code, new)
    }

    fn paths(repo: &Repo) -> Vec<String> {
        let changes = repo.status().unwrap().changes;
        changes.into_iter().map(|c| c.path).collect()
    }

    #[test]
    fn gives_a_project_its_own_history() {
        let (_dir, root) = local();
        fs::write(root.join(".DS_Store"), "x").unwrap();
        let found = history(&root, None).unwrap();
        assert!(found.local);
        assert_eq!(canonical(&found.root), root);
        assert_eq!(found.surrounding, None);
        let repo = Repo::open(&root).unwrap();
        assert!(repo.status().unwrap().initial, "commits nothing");
        assert_eq!(paths(&repo), ["screens.json", "screens/home.json"]);
        assert!(!prepare(&root).unwrap(), "only once");
        repo.commit("Start").unwrap();

        // With a remote it is the person's own.
        sh(&root, &["remote", "add", "origin", "https://example.com/x"]);
        assert!(!history(&root, None).unwrap().local);
    }

    #[test]
    fn says_when_a_service_syncs_it() {
        let (dir, root) = local();
        assert_eq!(history(&root, None).unwrap().synced, None);
        fs::create_dir(dir.path().join(".dropbox.cache")).unwrap();
        let synced = |told| {
            let service = "Dropbox".to_owned();
            Some(Synced { service, told })
        };
        assert_eq!(history(&root, None).unwrap().synced, synced(false));
        remember_told(&root).unwrap();
        assert_eq!(history(&root, None).unwrap().synced, synced(true));
        // With a remote it is the person's own.
        sh(&root, &["remote", "add", "origin", "https://example.com/x"]);
        assert_eq!(history(&root, None).unwrap().synced, None);
    }

    #[test]
    fn never_makes_one_inside_another() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("app/design");
        fs::create_dir_all(&root).unwrap();
        // Not one git can read, but still someone's.
        fs::write(dir.path().join(".git"), "gitdir: gone\n").unwrap();
        assert!(!prepare(&root).unwrap());
        fs::remove_file(dir.path().join(".git")).unwrap();
        sh(dir.path(), &["init", "--quiet"]);
        assert!(!prepare(&root).unwrap());
        assert!(!prepare(dir.path()).unwrap());
        assert!(!exists(&root.join(".git")));
        assert!(!history(&root, None).unwrap().local);

        let bare = tempfile::tempdir().unwrap();
        sh(bare.path(), &["init", "--quiet", "--bare"]);
        assert!(!prepare(&bare.path().join("hooks")).unwrap());
    }

    #[test]
    fn switches_and_puts_back() {
        let (dir, code, root) = moved();
        let backups = dir.path().join("backups");
        fs::write(root.join("screens/home.json"), "{ }\n").unwrap();
        let around = history(&root, Some(&backups)).unwrap().surrounding.unwrap();
        assert_eq!((around.name.as_str(), around.choice), ("code", None));
        assert_eq!((around.commits, around.branches, around.stashes), (1, 1, 0));
        remember(&root, Choice::Later).unwrap();
        let around = history(&root, None).unwrap().surrounding.unwrap();
        assert_eq!(around.choice, Some(Choice::Later));

        let backup = switch_to_surrounding(&root, &backups).unwrap();
        let now = history(&root, Some(&backups)).unwrap();
        assert!(!now.local);
        assert_eq!(canonical(&now.root), code);
        assert_eq!(now.backup, Some(backup.clone()));
        let edited = fs::read_to_string(root.join("screens/home.json")).unwrap();
        assert_eq!(edited, "{ }\n");
        let repo = Repo::open(&root).unwrap();
        assert_eq!(paths(&repo), ["screens.json", "screens/home.json"]);
        assert!(!prepare(&root).unwrap());

        restore(&root, &backups).unwrap();
        let back = history(&root, Some(&backups)).unwrap();
        assert!(back.local);
        assert_eq!(back.surrounding.unwrap().choice, Some(Choice::Keep));
        assert!(!backup.folder.exists());
        assert_eq!(paths(&Repo::open(&root).unwrap()), ["screens/home.json"]);
        assert_eq!(restore(&root, &backups), Err(GitError::NoBackup));
    }

    /// The pointer `git add` leaves for a folder with a `.git` of its own
    /// would hide the project's files.
    #[test]
    fn switches_after_it_was_added_as_a_pointer() {
        for committed in [false, true] {
            let (dir, code, root) = moved();
            sh(&code, &["add", "design/shop.screens"]);
            if committed {
                sh(&code, &["commit", "--quiet", "-m", "Pointer"]);
            }
            switch_to_surrounding(&root, &dir.path().join("backups")).unwrap();
            let repo = Repo::open(&root).unwrap();
            let changed = paths(&repo);
            assert!(changed.contains(&"screens.json".into()), "{changed:?}");
            if committed {
                fs::write(code.join("app.ts"), "2\n").unwrap();
                sh(&code, &["add", "app.ts"]);
                assert_eq!(repo.commit("Add"), Err(GitError::StagedOutside));
                sh(&code, &["reset", "--quiet", "--", "app.ts"]);
                sh(&code, &["checkout", "--quiet", "--", "app.ts"]);
            }
            repo.commit("Add the design").unwrap();
            let files = git(&code, &["ls-tree", "-r", "--name-only", "HEAD"]).unwrap();
            assert_eq!(
                String::from_utf8_lossy(&files),
                "app.ts\ndesign/shop.screens/screens.json\ndesign/shop.screens/screens/home.json\n"
            );
            assert_eq!(paths(&repo), [""; 0]);
        }
    }

    #[test]
    fn leaves_other_repositories_alone() {
        let offered = |root: &Path| history(root, None).unwrap().surrounding.is_some();
        // One the person made.
        let (dir, code, root) = moved();
        assert!(offered(&root));
        sh(&root, &["config", "--unset", MARK]);
        assert!(!offered(&root));
        let refused = switch_to_surrounding(&root, &dir.path().join("backups"));
        assert_eq!(refused, Err(GitError::NoSurrounding));
        assert_eq!(remember(&root, Choice::Keep), Err(GitError::NoLocalHistory));
        sh(&root, &["config", MARK, "true"]);
        // One with a remote.
        sh(&root, &["remote", "add", "origin", "https://example.com/x"]);
        assert!(!offered(&root));
        sh(&root, &["remote", "remove", "origin"]);
        assert!(offered(&root));
        // A submodule.
        let modules = "[submodule \"d\"]\n\tpath = design/shop.screens\n\turl = x\n";
        fs::write(code.join(".gitmodules"), modules).unwrap();
        assert!(!offered(&root));
        fs::remove_file(code.join(".gitmodules")).unwrap();
        // A folder the surrounding repository ignores.
        fs::write(code.join(".gitignore"), "design/\n").unwrap();
        assert!(!offered(&root));
        fs::remove_file(code.join(".gitignore")).unwrap();
        // Another project's local history.
        sh(&code, &["config", MARK, "true"]);
        assert!(!offered(&root));
    }

    #[test]
    fn refuses_to_switch_with_worktrees() {
        let (dir, _code, root) = moved();
        let other = dir.path().join("other");
        let path = other.to_str().unwrap();
        sh(&root, &["worktree", "add", "--quiet", "-b", "b", path]);
        let refused = switch_to_surrounding(&root, &dir.path().join("backups"));
        assert_eq!(refused, Err(GitError::HasWorktrees));
        assert!(history(&root, None).unwrap().local);
    }

    #[test]
    fn copies_a_whole_folder() {
        let (dir, root) = local();
        Repo::open(&root).unwrap().commit("Start").unwrap();
        let copy = dir.path().join("copy");
        copy_folder(&root.join(".git"), &copy).unwrap();
        let args = ["--git-dir", copy.to_str().unwrap(), "log", "--format=%s"];
        assert_eq!(git(dir.path(), &args).unwrap(), b"Start\n");
    }

    #[test]
    fn committing_without_a_name_says_what_to_do() {
        let (_dir, root) = local();
        sh(&root, &["config", "user.name", ""]);
        sh(&root, &["config", "user.email", ""]);
        let repo = Repo::open(&root).unwrap();
        // Unless the environment has them, as CI may.
        if std::env::var_os("GIT_AUTHOR_NAME").is_none() {
            assert_eq!(repo.commit("Start"), Err(GitError::NoIdentity));
            assert!(repo.status().unwrap().initial);
        }
    }
}
