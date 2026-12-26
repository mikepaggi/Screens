//! What the designer is looking at in the app, shared with agents.
//!
//! Each open app window writes a small JSON file (its screen, breakpoint,
//! state and selected layers) into a per-user folder outside the project, so nothing
//! lands in git. The MCP server and the CLI read those files to answer "what
//! is selected?", so a request like "make this bigger" needs no extra context.
//!
//! The folder is `~/Library/Application Support/Screens/App State` on macOS,
//! `$XDG_STATE_HOME/screens/app-state` (or `~/.local/state/...`) elsewhere,
//! or `$SCREENS_STATE_DIR` when set. Inside it, each project has a folder
//! named by a hash of its path, holding one file per window. A window removes
//! its file when it closes; files left by a process that is gone are ignored.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// One app window's state, as written to disk.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct WindowState {
    pub version: u32,
    /// The project folder, so a hash collision can't mix projects up.
    pub project: PathBuf,
    pub pid: u32,
    pub window: String,
    /// When the window last became the key window, in Unix milliseconds.
    /// The most recent one is the window the designer is using.
    pub active_at: u64,
    pub updated_at: u64,
    #[serde(default)]
    pub screen: Option<String>,
    /// `None` for the base design.
    #[serde(default)]
    pub breakpoint: Option<String>,
    /// The state of the screen shown, which edits go to at every width, or
    /// `None` for its normal design.
    #[serde(default)]
    pub state: Option<String>,
    /// Every breakpoint is shown side by side; `breakpoint` takes edits.
    #[serde(default)]
    pub show_all: bool,
    /// Selected layer ids, in selection order.
    #[serde(default)]
    pub selection: Vec<String>,
}

pub const STATE_VERSION: u32 = 1;

/// The per-user folder for app state, or `None` when there is no home folder.
pub fn default_state_dir() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("SCREENS_STATE_DIR").filter(|d| !d.is_empty()) {
        return Some(dir.into());
    }
    let home = PathBuf::from(std::env::var_os("HOME").filter(|h| !h.is_empty())?);
    if cfg!(target_os = "macos") {
        return Some(home.join("Library/Application Support/Screens/App State"));
    }
    let base = std::env::var_os("XDG_STATE_HOME")
        .filter(|d| !d.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".local/state"));
    Some(base.join("screens/app-state"))
}

fn canonical(project: &Path) -> PathBuf {
    std::fs::canonicalize(project).unwrap_or_else(|_| project.to_path_buf())
}

/// FNV-1a, so every build of the app, CLI and MCP server agree on folder names.
fn fnv1a(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

/// The folder holding one file per open window of `project`.
pub fn project_dir(state_dir: &Path, project: &Path) -> PathBuf {
    let path = canonical(project);
    let key = fnv1a(path.to_string_lossy().as_bytes());
    state_dir.join(format!("{key:016x}"))
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// A name for a new window, unique on this machine while the process runs.
pub fn new_window_id() -> String {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    format!(
        "{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    )
}

/// Writes a window's state, replacing the file in one step so readers never
/// see half of it.
pub fn write(state_dir: &Path, state: &WindowState) -> std::io::Result<()> {
    let dir = project_dir(state_dir, &state.project);
    std::fs::create_dir_all(&dir)?;
    let file = dir.join(format!("{}.json", state.window));
    let tmp = dir.join(format!(".{}.json.tmp", state.window));
    std::fs::write(
        &tmp,
        serde_json::to_vec_pretty(state).map_err(std::io::Error::other)?,
    )?;
    std::fs::rename(&tmp, &file)
}

/// Removes a window's file, when it closes.
pub fn remove(state_dir: &Path, project: &Path, window: &str) {
    let file = project_dir(state_dir, project).join(format!("{window}.json"));
    let _ = std::fs::remove_file(file);
}

#[cfg(unix)]
fn process_alive(pid: u32) -> bool {
    let Ok(pid) = i32::try_from(pid) else {
        return false;
    };
    // Signal 0 checks the process exists without touching it. EPERM means it
    // exists but belongs to someone else.
    // SAFETY: kill with signal 0 sends nothing.
    let sent = unsafe { libc::kill(pid, 0) } == 0;
    sent || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
}

#[cfg(windows)]
fn process_alive(pid: u32) -> bool {
    use windows_sys::Win32::Foundation::{
        CloseHandle, ERROR_ACCESS_DENIED, GetLastError, WAIT_TIMEOUT,
    };
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject,
    };
    // SAFETY: the handle is checked before use and closed once.
    unsafe {
        let process = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
        if process.is_null() {
            // Access denied means it exists but belongs to someone else.
            return GetLastError() == ERROR_ACCESS_DENIED;
        }
        // A process that ended can still be opened while others hold a handle
        // to it, but waiting on it returns at once.
        let running = WaitForSingleObject(process, 0) == WAIT_TIMEOUT;
        CloseHandle(process);
        running
    }
}

#[cfg(not(any(unix, windows)))]
fn process_alive(_pid: u32) -> bool {
    true
}

/// Every open window of `project`, the one the designer used last first.
/// Files from processes that are gone (a crash) are removed and skipped.
pub fn read(state_dir: &Path, project: &Path) -> Vec<WindowState> {
    let dir = project_dir(state_dir, project);
    let project = canonical(project);
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut windows: Vec<WindowState> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.extension().is_some_and(|x| x == "json")
                && !p
                    .file_name()
                    .is_some_and(|n| n.to_string_lossy().starts_with('.'))
        })
        .filter_map(|p| {
            let state: WindowState = serde_json::from_slice(&std::fs::read(&p).ok()?).ok()?;
            if !process_alive(state.pid) {
                let _ = std::fs::remove_file(&p);
                return None;
            }
            (canonical(&state.project) == project).then_some(state)
        })
        .collect();
    windows.sort_by(|a, b| {
        b.active_at
            .cmp(&a.active_at)
            .then(b.updated_at.cmp(&a.updated_at))
    });
    windows
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(project: &Path, window: &str, active_at: u64) -> WindowState {
        WindowState {
            version: STATE_VERSION,
            project: project.to_path_buf(),
            pid: std::process::id(),
            window: window.into(),
            active_at,
            updated_at: active_at,
            screen: Some("home".into()),
            state: None,
            breakpoint: None,
            show_all: false,
            selection: vec!["title".into()],
        }
    }

    #[test]
    fn windows_come_back_most_recently_active_first() {
        let dir = tempfile::tempdir().unwrap();
        let project = tempfile::tempdir().unwrap();
        write(dir.path(), &state(project.path(), "a", 10)).unwrap();
        write(dir.path(), &state(project.path(), "b", 20)).unwrap();
        let got = read(dir.path(), project.path());
        assert_eq!(
            got.iter().map(|w| w.window.as_str()).collect::<Vec<_>>(),
            ["b", "a"]
        );
        remove(dir.path(), project.path(), "b");
        assert_eq!(read(dir.path(), project.path()).len(), 1);
    }

    #[test]
    fn other_projects_and_dead_processes_are_ignored() {
        let dir = tempfile::tempdir().unwrap();
        let project = tempfile::tempdir().unwrap();
        let other = tempfile::tempdir().unwrap();
        write(dir.path(), &state(other.path(), "o", 1)).unwrap();
        assert!(read(dir.path(), project.path()).is_empty());

        let mut dead = state(project.path(), "dead", 5);
        dead.pid = i32::MAX as u32;
        write(dir.path(), &dead).unwrap();
        assert!(read(dir.path(), project.path()).is_empty());
        // The stale file is cleaned up.
        assert!(
            !project_dir(dir.path(), project.path())
                .join("dead.json")
                .exists()
        );
    }

    #[test]
    fn no_folder_means_no_windows() {
        let dir = tempfile::tempdir().unwrap();
        assert!(read(&dir.path().join("missing"), Path::new("/nowhere")).is_empty());
    }
}
