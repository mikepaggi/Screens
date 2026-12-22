//! Pull requests on GitHub: opening one, reading what it changes, reviewing
//! and merging it.
//!
//! This runs the person's own `gh`, GitHub's command line tool, so there is
//! no sign-in or token to keep here. Without it, or on another host, the
//! reply has a web page to open instead. Everything uses the network.

use super::{Change, GitError, Repo, failed, process, run};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::PathBuf;
use std::process::{Command, Stdio};

/// Why there are no pull requests to show.
#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Unavailable {
    /// `gh` is not installed.
    NoGh,
    SignedOut,
    /// The repo's remotes are not on GitHub.
    NotGithub,
    NoRemote,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum MergeMethod {
    Merge,
    Squash,
    Rebase,
}

/// The repo's open pull requests, and what can be done with them.
#[derive(Serialize, Clone, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PullRequests {
    /// Set when nothing below but `web` could be read.
    pub unavailable: Option<Unavailable>,
    /// A page to open a pull request on, or the repo's own page.
    pub web: Option<String>,
    /// Most recently opened first, at most 50.
    pub open: Vec<PullRequest>,
    /// The branch new pull requests go to.
    pub default_branch: Option<String>,
    /// How the repo lets pull requests be merged, the usual way first.
    pub methods: Vec<MergeMethod>,
    /// Whether the person may merge.
    pub can_merge: bool,
}

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Decision {
    Approved,
    ChangesRequested,
    ReviewRequired,
}

/// How many of a pull request's checks are where.
#[derive(Serialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Checks {
    pub passing: u32,
    pub failing: u32,
    pub pending: u32,
}

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PullRequest {
    pub number: u64,
    pub title: String,
    pub body: String,
    pub url: String,
    pub author: String,
    /// Whether the person opened it. GitHub doesn't let them approve it.
    pub mine: bool,
    pub branch: String,
    pub base: String,
    /// From the branch checked out now.
    pub current: bool,
    /// From another copy of the repo.
    pub fork: bool,
    pub draft: bool,
    pub decision: Option<Decision>,
    pub checks: Checks,
    /// It conflicts with its base branch. `None` while GitHub works it out.
    pub conflicts: Option<bool>,
    /// The branch's last commit. A review or merge names the one it is for.
    pub head: String,
}

/// A pull request with its commits fetched, ready to compare.
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FetchedPull {
    pub pull: PullRequest,
    /// Where its branch left the base branch, and its last commit.
    pub before: String,
    pub after: String,
}

/// A pull request to open.
#[derive(Deserialize, Clone, Debug)]
pub struct NewPull {
    pub title: String,
    #[serde(default)]
    pub body: String,
    pub base: String,
    #[serde(default)]
    pub draft: bool,
}

#[derive(Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Verdict {
    Approve,
    Comment,
    RequestChanges,
}

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum MergeResult {
    Merged,
    /// GitHub will merge it later, such as from a merge queue.
    Queued,
}

const FIELDS: &str = "number,title,body,url,author,headRefName,baseRefName,headRefOid,\
isCrossRepository,isDraft,reviewDecision,mergeable,statusCheckRollup";

/// The project's repo on GitHub, through `gh`.
pub struct Pulls<'a> {
    repo: &'a Repo,
    /// `None` when it is not installed.
    gh: Option<PathBuf>,
}

impl<'a> Pulls<'a> {
    pub fn new(repo: &'a Repo) -> Self {
        let gh = folders().map(|dir| dir.join(GH)).find(|p| p.is_file());
        Pulls { repo, gh }
    }

    /// The open pull requests. Not having any way to read them is no error:
    /// see [`PullRequests::unavailable`].
    pub fn list(&self) -> Result<PullRequests, GitError> {
        let status = self.repo.status()?;
        let branch = status.branch.as_deref();
        let Some(remote) = self.remote(None)? else {
            return Ok(PullRequests {
                unavailable: Some(Unavailable::NoRemote),
                ..PullRequests::default()
            });
        };
        let web = web_page(&remote.url, branch);
        let without = |why| {
            Ok(PullRequests {
                unavailable: Some(why),
                web: web.clone(),
                ..PullRequests::default()
            })
        };
        if self.gh.is_none() {
            let github = web.as_deref().is_some_and(is_github);
            return without(match github {
                true => Unavailable::NoGh,
                false => Unavailable::NotGithub,
            });
        }
        let repo_fields = "defaultBranchRef,viewerDefaultMergeMethod,viewerPermission,\
mergeCommitAllowed,squashMergeAllowed,rebaseMergeAllowed";
        // Each takes a moment, and none needs another's answer.
        let (list, about, me) = std::thread::scope(|s| {
            let about = s.spawn(|| self.json(&["repo", "view", "--json", repo_fields]));
            let me = s.spawn(|| self.login());
            let args = ["pr", "list", "--state=open", "--limit=50", "--json", FIELDS];
            let list = self.json(&args);
            let gone = || Err(GitError::Failed("gh stopped".into()));
            let about = about.join().unwrap_or_else(|_| gone());
            (list, about, me.join().ok().flatten())
        });
        let list = match list {
            Err(GitError::GhSignedOut) => return without(Unavailable::SignedOut),
            Err(GitError::Failed(e)) if e.contains("none of the git remotes") => {
                return without(Unavailable::NotGithub);
            }
            list => list?,
        };
        let about = about?;
        let text = |key: &str| about[key].as_str().unwrap_or_default();
        let usual = text("viewerDefaultMergeMethod");
        let mut methods = Vec::new();
        for (allowed, name, method) in [
            ("squashMergeAllowed", "SQUASH", MergeMethod::Squash),
            ("mergeCommitAllowed", "MERGE", MergeMethod::Merge),
            ("rebaseMergeAllowed", "REBASE", MergeMethod::Rebase),
        ] {
            if about[allowed] == true {
                let at = if name == usual { 0 } else { methods.len() };
                methods.insert(at, method);
            }
        }
        let all = list.as_array().into_iter().flatten();
        Ok(PullRequests {
            unavailable: None,
            open: all
                .map(|p| pull_request(p, branch, me.as_deref()))
                .collect(),
            default_branch: about["defaultBranchRef"]["name"]
                .as_str()
                .map(str::to_owned),
            can_merge: matches!(text("viewerPermission"), "ADMIN" | "MAINTAIN" | "WRITE"),
            methods,
            web,
        })
    }

    /// Reads a pull request again and gets its commits, without touching the
    /// files, branches or `FETCH_HEAD`.
    pub fn fetch(&self, number: u64) -> Result<FetchedPull, GitError> {
        let pull = self.view(number)?;
        let remote = self.remote(Some(&pull.url))?.ok_or(GitError::NoRemote)?;
        let refs = [
            format!("refs/pull/{number}/head"),
            format!("refs/heads/{}", pull.base),
        ];
        let base = self
            .repo
            .git_network(&["ls-remote", &remote.name, &refs[1]])?;
        let base = String::from_utf8_lossy(&base);
        let base = base.split_whitespace().next().unwrap_or_default();
        if base.is_empty() {
            return Err(GitError::NoBranch(pull.base));
        }
        let args = ["fetch", "--quiet", "--no-tags", "--no-write-fetch-head"];
        let args = [&args[..], &[&remote.name, &refs[0], &refs[1]]].concat();
        self.repo.git_network(&args)?;
        let before = self.repo.git(&["merge-base", base, &pull.head])?;
        Ok(FetchedPull {
            before: String::from_utf8_lossy(&before).trim().to_owned(),
            after: pull.head.clone(),
            pull,
        })
    }

    /// Pushes the current branch and opens a pull request from it. Replies
    /// with its page.
    pub fn create(&self, new: &NewPull) -> Result<String, GitError> {
        let title = new.title.trim();
        if title.is_empty() {
            return Err(GitError::Failed("write a title first".into()));
        }
        let branch = self
            .repo
            .status()?
            .branch
            .ok_or(GitError::NoCurrentBranch)?;
        if branch == new.base {
            return Err(GitError::Failed(format!(
                "a pull request needs a branch of its own; `{branch}` is the one it would go to"
            )));
        }
        // Before anything is pushed for nothing.
        if self.gh.is_none() {
            return Err(GitError::NoGh);
        }
        self.repo.push()?;
        // One argument each, so no text can be taken for an option.
        let mut args = vec![
            "pr".to_owned(),
            "create".into(),
            format!("--title={title}"),
            format!("--body={}", new.body.trim()),
            format!("--base={}", new.base),
        ];
        if new.draft {
            args.push("--draft".into());
        }
        let out = self.run(&args.iter().map(String::as_str).collect::<Vec<_>>())?;
        let out = String::from_utf8_lossy(&out);
        let url = out.lines().map(str::trim).rfind(|l| l.starts_with("http"));
        Ok(url.unwrap_or_default().to_owned())
    }

    /// Submits a review of the commit `head`.
    pub fn review(
        &self,
        number: u64,
        head: &str,
        verdict: Verdict,
        body: &str,
    ) -> Result<(), GitError> {
        let body = body.trim();
        if body.is_empty() && verdict != Verdict::Approve {
            return Err(GitError::Failed("write a comment first".into()));
        }
        if self.view(number)?.head != head {
            return Err(GitError::PullMoved(number));
        }
        let verdict = match verdict {
            Verdict::Approve => "--approve",
            Verdict::Comment => "--comment",
            Verdict::RequestChanges => "--request-changes",
        };
        let body = format!("--body={body}");
        let number = number.to_string();
        self.run(&["pr", "review", &number, verdict, &body])?;
        Ok(())
    }

    /// Merges a pull request whose last commit is still `head`. The branch is
    /// kept, and GitHub's rules for the repo are never bypassed.
    pub fn merge(
        &self,
        number: u64,
        head: &str,
        method: MergeMethod,
    ) -> Result<MergeResult, GitError> {
        if self.view(number)?.head != head {
            return Err(GitError::PullMoved(number));
        }
        let method = match method {
            MergeMethod::Merge => "--merge",
            MergeMethod::Squash => "--squash",
            MergeMethod::Rebase => "--rebase",
        };
        let id = number.to_string();
        let only = format!("--match-head-commit={head}");
        self.run(&["pr", "merge", &id, method, &only])?;
        let state = self.json(&["pr", "view", &id, "--json", "state"])?;
        Ok(match state["state"].as_str() {
            Some("MERGED") => MergeResult::Merged,
            _ => MergeResult::Queued,
        })
    }

    fn view(&self, number: u64) -> Result<PullRequest, GitError> {
        let number = number.to_string();
        let (pull, me) = std::thread::scope(|s| {
            let me = s.spawn(|| self.login());
            let pull = self.json(&["pr", "view", &number, "--json", FIELDS]);
            (pull, me.join().ok().flatten())
        });
        let branch = self.repo.status()?.branch;
        Ok(pull_request(&pull?, branch.as_deref(), me.as_deref()))
    }

    /// Who is signed in. Only used to tell whose a pull request is, so not
    /// knowing is fine.
    fn login(&self) -> Option<String> {
        let out = self.run(&["api", "user", "--jq", ".login"]).ok()?;
        Some(String::from_utf8_lossy(&out).trim().to_owned())
    }

    fn json(&self, args: &[&str]) -> Result<Value, GitError> {
        serde_json::from_slice(&self.run(args)?)
            .map_err(|e| GitError::Failed(format!("gh replied with something unexpected: {e}")))
    }

    fn run(&self, args: &[&str]) -> Result<Vec<u8>, GitError> {
        let gh = self.gh.as_ref().ok_or(GitError::NoGh)?;
        let mut command = Command::new(gh);
        // An app opened from the Dock has a short `PATH`, and gh runs git.
        if let Ok(path) = std::env::join_paths(folders()) {
            command.env("PATH", path);
        }
        command
            .args(args)
            .current_dir(&self.repo.root)
            // Never wait on a question nobody can see.
            .env("GH_PROMPT_DISABLED", "1")
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GH_NO_UPDATE_NOTIFIER", "1")
            .env("NO_COLOR", "1")
            .env_remove("GH_FORCE_TTY")
            .stdin(Stdio::null());
        let out = process::network(&mut command)
            .map_err(|e| GitError::Failed(format!("gh could not be started: {e}")))?;
        match out.status.code() {
            Some(0) => Ok(out.stdout),
            Some(4) => Err(GitError::GhSignedOut),
            _ => Err(failed(&out)),
        }
    }

    /// The remote a pull request is on: the one `url` is in, else the one the
    /// branch uses.
    fn remote(&self, url: Option<&str>) -> Result<Option<Remote>, GitError> {
        let out = run(
            &self.repo.root,
            &["config", "-z", "--get-regexp", r"^remote\..*\.url$"],
        )?;
        let text = String::from_utf8_lossy(&out.stdout);
        let mut remotes: Vec<Remote> = Vec::new();
        for (key, url) in text.split('\0').filter_map(|e| e.split_once('\n')) {
            let name = key.strip_prefix("remote.").unwrap_or(key);
            remotes.push(Remote {
                name: name.strip_suffix(".url").unwrap_or(name).into(),
                url: url.into(),
            });
        }
        let on = |r: &Remote| {
            let page = web_page(&r.url, None);
            let (Some(page), Some(url)) = (page, url) else {
                return false;
            };
            let (page, url) = (page.to_lowercase(), url.to_lowercase());
            url.strip_prefix(&page).is_some_and(|r| r.starts_with('/'))
        };
        let status = self.repo.status()?;
        // A repo that moved still has its old address here.
        let upstream = status.upstream.as_deref().unwrap_or_default();
        let name = match status.branch.as_deref() {
            Some(branch) => self.repo.first_push_remote(branch)?,
            None => None,
        };
        let at = remotes
            .iter()
            .position(on)
            .or_else(|| {
                let starts = |r: &Remote| upstream.starts_with(&format!("{}/", r.name));
                remotes.iter().position(starts)
            })
            .or_else(|| remotes.iter().position(|r| Some(&r.name) == name.as_ref()));
        Ok(match at {
            Some(i) => Some(remotes.swap_remove(i)),
            None => remotes.into_iter().next(),
        })
    }
}

struct Remote {
    name: String,
    url: String,
}

const GH: &str = if cfg!(windows) { "gh.exe" } else { "gh" };

/// Where to look for tools: `PATH`, then where package managers put them,
/// which an app opened from the Dock doesn't have on it.
fn folders() -> impl Iterator<Item = PathBuf> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let path: Vec<PathBuf> = std::env::split_paths(&path).collect();
    let usual = [
        "/opt/homebrew/bin",
        "/usr/local/bin",
        "/opt/local/bin",
        "/usr/bin",
        "/bin",
    ];
    // An empty or relative entry would look in the current folder.
    path.into_iter().filter(|p| p.is_absolute()).chain(
        usual
            .map(PathBuf::from)
            .into_iter()
            .filter(|_| !cfg!(windows)),
    )
}

fn pull_request(p: &Value, branch: Option<&str>, me: Option<&str>) -> PullRequest {
    let text = |key: &str| p[key].as_str().unwrap_or_default().to_owned();
    let author = p["author"]["login"].as_str().unwrap_or_default();
    let fork = p["isCrossRepository"] == true;
    let head = text("headRefName");
    let mut checks = Checks::default();
    for check in p["statusCheckRollup"].as_array().into_iter().flatten() {
        // A check run has a status and then a conclusion, a commit status
        // only a state.
        let state = match check["status"].as_str() {
            Some("COMPLETED") => check["conclusion"].as_str(),
            Some(_) => None,
            None => check["state"].as_str(),
        };
        match state {
            Some("SUCCESS" | "NEUTRAL" | "SKIPPED") => checks.passing += 1,
            None | Some("" | "PENDING" | "EXPECTED") => checks.pending += 1,
            Some(_) => checks.failing += 1,
        }
    }
    PullRequest {
        number: p["number"].as_u64().unwrap_or_default(),
        title: text("title"),
        body: text("body"),
        url: text("url"),
        mine: me.is_some_and(|me| me == author),
        author: author.into(),
        current: !fork && branch == Some(head.as_str()),
        branch: head,
        base: text("baseRefName"),
        fork,
        draft: p["isDraft"] == true,
        decision: match p["reviewDecision"].as_str() {
            Some("APPROVED") => Some(Decision::Approved),
            Some("CHANGES_REQUESTED") => Some(Decision::ChangesRequested),
            Some("REVIEW_REQUIRED") => Some(Decision::ReviewRequired),
            _ => None,
        },
        checks,
        conflicts: match p["mergeable"].as_str() {
            Some("MERGEABLE") => Some(false),
            Some("CONFLICTING") => Some(true),
            _ => None,
        },
        head: text("headRefOid"),
    }
}

fn is_github(page: &str) -> bool {
    let host = page.trim_start_matches("https://").split('/').next();
    host.is_some_and(|h| h == "github.com" || h.starts_with("github."))
}

/// The repo's page for a remote's address, or with `branch` the page to open
/// a pull request from it where the host is known. `None` for a local path.
fn web_page(remote: &str, branch: Option<&str>) -> Option<String> {
    let remote = remote.trim().trim_end_matches('/');
    let (host, path) = match remote.split_once("://") {
        Some(("http" | "https" | "ssh" | "git", rest)) => rest.split_once('/')?,
        Some(_) => return None,
        // `git@github.com:owner/repo.git`, but not `C:\repo`.
        None => remote.split_once(':').filter(|(h, _)| h.len() > 1)?,
    };
    if host.contains('/') {
        return None;
    }
    // Never pass on a user name or token.
    let host = host.rsplit('@').next()?;
    let host = host.split(':').next().filter(|h| !h.is_empty())?;
    let path = path.trim_matches('/');
    let page = format!("https://{host}/{}", path.trim_end_matches(".git"));
    Some(match branch {
        Some(branch) if is_github(&page) => {
            format!("{page}/compare/{}?expand=1", encode(branch, true))
        }
        Some(branch) if host.contains("gitlab") => format!(
            "{page}/-/merge_requests/new?merge_request%5Bsource_branch%5D={}",
            encode(branch, false)
        ),
        _ => page,
    })
}

fn encode(text: &str, slashes: bool) -> String {
    let mut out = String::new();
    for b in text.bytes() {
        match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                out.push(b as char);
            }
            b'/' if slashes => out.push('/'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

impl Repo {
    /// What `after` changes since `before`, as a unified diff of one project
    /// file.
    pub fn diff_between(&self, before: &str, after: &str, path: &str) -> Result<String, GitError> {
        super::check_path(path)?;
        let args = ["diff", "--no-color", "--no-renames", before, after];
        let out = self.git(&[&args[..], &["--", path]].concat())?;
        Ok(String::from_utf8_lossy(&out).into_owned())
    }

    /// The project files that are different in two commits, and how many
    /// other files in the repo are.
    pub fn changes_and_others(
        &self,
        before: &str,
        after: &str,
    ) -> Result<(Vec<Change>, usize), GitError> {
        let args = ["diff", "--name-only", "--no-renames", "-z", before, after];
        let out = run(&self.top, &args)?;
        if !out.status.success() {
            return Err(failed(&out));
        }
        let all = out.stdout.split(|b| *b == 0).filter(|p| !p.is_empty());
        let all = all.count();
        let changes = self.changes_between(before, after)?;
        let others = all.saturating_sub(changes.len());
        Ok((changes, others))
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::super::tests::{clones, sh};
    use super::*;
    use serde_json::json;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    use std::path::Path;

    /// Stands in for `gh`: writes down its arguments, and replies with the
    /// file named for the first two of them, such as `pr-list`.
    fn fake(dir: &Path) -> PathBuf {
        let at = dir.join("gh");
        let d = dir.display();
        let script = format!(
            "#!/bin/sh\nfor a in \"$@\"; do printf '%s\\n' \"$a\" >> '{d}/log'; done\n\
             if [ -f '{d}/fail' ]; then cat '{d}/fail' >&2; exit $(cat '{d}/code'); fi\n\
             cat '{d}/'\"$1-$2\" 2>/dev/null\nexit 0\n"
        );
        fs::write(&at, script).unwrap();
        fs::set_permissions(&at, fs::Permissions::from_mode(0o755)).unwrap();
        at
    }

    fn pr(number: u64, branch: &str, head: &str) -> Value {
        json!({
            "number": number, "title": "New headline", "body": "Why", "url": format!("https://github.com/o/r/pull/{number}"),
            "author": { "login": "agent" }, "headRefName": branch, "baseRefName": "main", "headRefOid": head,
            "isCrossRepository": false, "isDraft": false, "reviewDecision": "APPROVED", "mergeable": "MERGEABLE",
            "statusCheckRollup": [
                { "status": "COMPLETED", "conclusion": "SUCCESS" }, { "status": "COMPLETED", "conclusion": "FAILURE" },
                { "status": "IN_PROGRESS", "conclusion": "" }, { "state": "SUCCESS" }, { "state": "PENDING" },
            ],
        })
    }

    #[test]
    fn web_pages() {
        let page = |url| web_page(url, Some("agent/a b")).unwrap_or_default();
        let compare = "https://github.com/o/r/compare/agent/a%20b?expand=1";
        for url in [
            "git@github.com:o/r.git",
            "https://github.com/o/r.git",
            "https://me:secret@github.com/o/r/",
            "ssh://git@github.com:22/o/r.git",
        ] {
            assert_eq!(page(url), compare, "{url}");
        }
        let merge = "https://gitlab.com/o/r/-/merge_requests/new?merge_request%5Bsource_branch%5D=agent%2Fa%20b";
        assert_eq!(page("git@gitlab.com:o/r.git"), merge);
        assert_eq!(
            page("https://git.example.com/o/r"),
            "https://git.example.com/o/r"
        );
        for path in ["/srv/r.git", "../r.git", "file:///srv/r.git", "C:\\r"] {
            assert_eq!(web_page(path, None), None, "{path}");
        }
    }

    #[test]
    fn lists_pull_requests_or_says_why_not() {
        let (_dir, _, root) = clones();
        let repo = Repo::open(&root).unwrap();
        repo.create_branch("agent/home").unwrap();
        let bin = tempfile::tempdir().unwrap();
        let write = |name: &str, text: String| fs::write(bin.path().join(name), text).unwrap();
        let mut other = pr(7, "main", "b");
        other["isCrossRepository"] = json!(true);
        other["mergeable"] = json!("UNKNOWN");
        other["reviewDecision"] = json!("");
        write(
            "pr-list",
            json!([pr(8, "agent/home", "a"), other]).to_string(),
        );
        write("api-user", "agent\n".into());
        let about = json!({
            "defaultBranchRef": { "name": "main" }, "viewerDefaultMergeMethod": "REBASE", "viewerPermission": "WRITE",
            "mergeCommitAllowed": false, "squashMergeAllowed": true, "rebaseMergeAllowed": true,
        });
        write("repo-view", about.to_string());
        let gh = Some(fake(bin.path()));
        let pulls = Pulls { repo: &repo, gh };
        let list = pulls.list().unwrap();
        assert_eq!(list.unavailable, None);
        assert_eq!(list.default_branch.as_deref(), Some("main"));
        assert_eq!(list.methods, [MergeMethod::Rebase, MergeMethod::Squash]);
        assert!(list.can_merge);
        let [a, b] = &list.open[..] else { panic!() };
        assert!(a.current && a.mine && !a.fork);
        let counts = (a.checks.passing, a.checks.failing, a.checks.pending);
        assert_eq!(counts, (2, 1, 2));
        assert_eq!(
            (a.decision, a.conflicts),
            (Some(Decision::Approved), Some(false))
        );
        assert!(!b.current && b.fork);
        assert_eq!((b.decision, b.conflicts), (None, None));

        write(
            "fail",
            "To get started with GitHub CLI, please run:  gh auth login".into(),
        );
        write("code", "4".into());
        assert_eq!(
            pulls.list().unwrap().unavailable,
            Some(Unavailable::SignedOut)
        );
        write(
            "fail",
            "none of the git remotes configured for this repository point to a known GitHub host"
                .into(),
        );
        write("code", "1".into());
        assert_eq!(
            pulls.list().unwrap().unavailable,
            Some(Unavailable::NotGithub)
        );
        write("fail", "HTTP 502".into());
        assert_eq!(pulls.list(), Err(GitError::Failed("HTTP 502".into())));

        sh(
            &root,
            &["remote", "set-url", "origin", "git@github.com:o/r.git"],
        );
        let list = Pulls {
            repo: &repo,
            gh: None,
        }
        .list()
        .unwrap();
        assert_eq!(list.unavailable, Some(Unavailable::NoGh));
        assert!(
            list.web
                .unwrap()
                .starts_with("https://github.com/o/r/compare/")
        );
        sh(&root, &["remote", "remove", "origin"]);
        let list = Pulls {
            repo: &repo,
            gh: None,
        }
        .list()
        .unwrap();
        assert_eq!(list.unavailable, Some(Unavailable::NoRemote));
    }

    #[test]
    fn opens_reviews_and_merges() {
        let (dir, a_root, b_root) = clones();
        let (a, b) = (Repo::open(&a_root).unwrap(), Repo::open(&b_root).unwrap());
        let bin = tempfile::tempdir().unwrap();
        let write = |name: &str, text: String| fs::write(bin.path().join(name), text).unwrap();
        let log = || {
            let at = bin.path().join("log");
            let text = fs::read_to_string(&at).unwrap_or_default();
            let _ = fs::remove_file(at);
            text
        };
        let gh = fake(bin.path());
        let mut new = NewPull {
            title: " --web ".into(),
            body: "Why".into(),
            base: "main".into(),
            draft: true,
        };
        let pulls = Pulls {
            repo: &a,
            gh: Some(gh.clone()),
        };
        assert!(pulls.create(&new).is_err(), "main into itself");
        a.create_branch("agent/home").unwrap();
        fs::write(a_root.join("screens/home.json"), "{\"a\":2}\n").unwrap();
        fs::write(a_root.join("../README.md"), "code\n").unwrap();
        sh(&a_root, &["commit", "--quiet", "-am", "Change home"]);
        write("pr-create", "https://github.com/o/r/pull/8\n".into());
        assert_eq!(pulls.create(&new).unwrap(), "https://github.com/o/r/pull/8");
        assert_eq!(
            log(),
            "pr\ncreate\n--title=--web\n--body=Why\n--base=main\n--draft\n"
        );
        assert_eq!(
            a.status().unwrap().upstream.as_deref(),
            Some("origin/agent/home")
        );
        new.title = " ".into();
        assert!(pulls.create(&new).is_err());

        // GitHub's own ref for it, and work on the base branch since.
        let head = a.head().unwrap().unwrap();
        sh(
            &dir.path().join("hub"),
            &["update-ref", "refs/pull/8/head", &head],
        );
        let start = b.head().unwrap().unwrap();
        fs::write(b_root.join("screens/old.json"), "{}\n").unwrap();
        b.commit("Other work").unwrap();
        b.push().unwrap();
        let pulls = Pulls {
            repo: &b,
            gh: Some(gh),
        };
        write("pr-view", pr(8, "agent/home", &head).to_string());
        let got = pulls.fetch(8).unwrap();
        assert_eq!((&got.before, &got.after), (&start, &head));
        assert!(!got.pull.mine, "nobody is signed in");
        let (changes, others) = b.changes_and_others(&got.before, &got.after).unwrap();
        assert_eq!(changes.len(), 1);
        assert_eq!((changes[0].path.as_str(), others), ("screens/home.json", 1));
        let diff = b.diff_between(&start, &head, "screens/home.json").unwrap();
        assert!(diff.contains("+{\"a\":2}"), "{diff}");
        assert_eq!(b.status().unwrap().branch.as_deref(), Some("main"));

        log();
        let moved = Err(GitError::PullMoved(8));
        assert_eq!(pulls.review(8, &start, Verdict::Approve, ""), moved);
        assert!(
            pulls
                .review(8, &head, Verdict::RequestChanges, " ")
                .is_err()
        );
        assert!(!log().contains("\nreview\n"));
        pulls.review(8, &head, Verdict::Comment, "Nice").unwrap();
        assert!(log().contains("pr\nreview\n8\n--comment\n--body=Nice\n"));

        assert_eq!(
            pulls.merge(8, &start, MergeMethod::Squash),
            Err(GitError::PullMoved(8))
        );
        assert!(!log().contains("\nmerge\n"));
        let merged = pulls.merge(8, &head, MergeMethod::Squash);
        assert_eq!(merged, Ok(MergeResult::Queued), "still open");
        assert!(log().contains(&format!(
            "pr\nmerge\n8\n--squash\n--match-head-commit={head}\n"
        )));
        let mut done = pr(8, "agent/home", &head);
        done["state"] = json!("MERGED");
        write("pr-view", done.to_string());
        let merged = pulls.merge(8, &head, MergeMethod::Merge);
        assert_eq!(merged, Ok(MergeResult::Merged));
    }
}
