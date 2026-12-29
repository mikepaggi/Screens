//! Runs `git` and `gh` so that they always end: when they are done, when the
//! other side stops answering, or when the app quits.

use std::collections::BTreeSet;
use std::io::{Error, Read, Result, Seek};
use std::process::{Child, Command, ExitStatus, Output, Stdio};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

/// Commands using the network now, stopped when this process exits.
static RUNNING: Running = Running(Mutex::new(State {
    pids: BTreeSet::new(),
    stopped: false,
}));

/// Runs a command that works on this computer only. It is left to finish if
/// the app quits: stopping it could leave a commit or a merge half done.
pub(super) fn local(command: &mut Command) -> Result<Output> {
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    spawn(command)?.wait_with_output()
}

/// Runs a command that uses the network. It is stopped if the app quits.
pub(super) fn network(command: &mut Command) -> Result<Output> {
    #[cfg(unix)]
    {
        extern "C" fn stop() {
            RUNNING.stop();
        }
        static AT_EXIT: std::sync::Once = std::sync::Once::new();
        // SAFETY: `stop` is a plain function that doesn't unwind.
        AT_EXIT.call_once(|| {
            unsafe { libc::atexit(stop) };
        });
    }
    RUNNING.output(command)
}

struct Running(Mutex<State>);

struct State {
    pids: BTreeSet<u32>,
    /// Set for good once the app is quitting.
    stopped: bool,
}

impl Running {
    /// Like [`Command::output`], but done when the command is. A helper it
    /// leaves behind, such as a shared ssh connection, can hold on to its
    /// output, and waiting for a pipe to close would mean waiting for that.
    fn output(&self, command: &mut Command) -> Result<Output> {
        let (mut out, mut err) = (tempfile::tempfile()?, tempfile::tempfile()?);
        command.stdout(out.try_clone()?).stderr(err.try_clone()?);
        let mut child = self.start(command)?;
        let mut pause = Duration::from_millis(1);
        let status = loop {
            if let Some(status) = self.ended(&mut child)? {
                break status;
            }
            std::thread::sleep(pause);
            pause = (pause * 2).min(Duration::from_millis(20));
        };
        let mut output = Output {
            status,
            stdout: Vec::new(),
            stderr: Vec::new(),
        };
        out.rewind()?;
        out.read_to_end(&mut output.stdout)?;
        err.rewind()?;
        err.read_to_end(&mut output.stderr)?;
        Ok(output)
    }

    fn start(&self, command: &mut Command) -> Result<Child> {
        let mut state = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if state.stopped {
            return Err(Error::other("the app is quitting"));
        }
        let child = spawn(command)?;
        // Into the job before it is known of, so anything that finds it in
        // `pids` can rely on the job holding it.
        #[cfg(windows)]
        join_job(child.id());
        state.pids.insert(child.id());
        Ok(child)
    }

    /// Checks under the lock, so [`Running::stop`] never signals a process id
    /// that is free for another program to have.
    fn ended(&self, child: &mut Child) -> Result<Option<ExitStatus>> {
        let mut state = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let status = child.try_wait();
        if !matches!(status, Ok(None)) {
            state.pids.remove(&child.id());
        }
        status
    }

    /// Asks every command to stop, and starts no more. Git removes its locks
    /// and partial files when asked this way, but not every helper it started:
    /// the one for https would go on waiting for the server.
    #[cfg(unix)]
    fn stop(&self) {
        let mut state = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        state.stopped = true;
        for pid in with_children(&state.pids) {
            // SAFETY: only sends a signal.
            unsafe { libc::kill(pid as libc::pid_t, libc::SIGTERM) };
        }
    }
}

/// These processes, what they started, what those started, and so on. (A
/// process group would do, but ssh can't ask for a passphrase in a terminal
/// from a group of its own.)
#[cfg(unix)]
fn with_children(pids: &BTreeSet<u32>) -> BTreeSet<u32> {
    let mut all = pids.clone();
    if all.is_empty() {
        return all;
    }
    let mut ps = Command::new("ps");
    let list = local(ps.args(["-A", "-o", "pid=,ppid="]).stdin(Stdio::null()));
    let list = list.map(|out| out.stdout).unwrap_or_default();
    let list = String::from_utf8_lossy(&list);
    let pairs: Vec<(u32, u32)> = list
        .lines()
        .filter_map(|l| {
            let mut ids = l.split_whitespace().map(str::parse);
            Some((ids.next()?.ok()?, ids.next()?.ok()?))
        })
        .collect();
    loop {
        let before = all.len();
        for (pid, parent) in &pairs {
            if all.contains(parent) {
                all.insert(*pid);
            }
        }
        if all.len() == before {
            return all;
        }
    }
}

/// Starts a command with no signals blocked.
///
/// A command inherits the blocked signals of the thread that starts it, and
/// macOS blocks nearly all of them on the background threads an app does its
/// work on. When git fails it stops its helper with SIGTERM and, in some
/// versions, waits for it to end. With the signal blocked, neither ever did.
fn spawn(command: &mut Command) -> Result<Child> {
    #[cfg(unix)]
    let _unblocked = Unblocked::new();
    command.spawn()
}

/// Unblocks this thread's signals, and blocks them again when dropped.
#[cfg(unix)]
struct Unblocked(libc::sigset_t);

#[cfg(unix)]
impl Unblocked {
    fn new() -> Self {
        // SAFETY: both sets are initialized before they are read.
        unsafe {
            let mut none = std::mem::zeroed();
            let mut before = std::mem::zeroed();
            libc::sigemptyset(&mut none);
            libc::sigemptyset(&mut before);
            libc::pthread_sigmask(libc::SIG_SETMASK, &none, &mut before);
            Unblocked(before)
        }
    }
}

#[cfg(unix)]
impl Drop for Unblocked {
    fn drop(&mut self) {
        // SAFETY: puts back the set `new` read.
        unsafe { libc::pthread_sigmask(libc::SIG_SETMASK, &self.0, std::ptr::null_mut()) };
    }
}

/// On Windows, a job object does what the signal at exit does elsewhere:
/// when the app quits, every command in the job ends. A command's children
/// join its job too, so a whole fetch ends, not only the process started.
#[cfg(windows)]
static JOB: std::sync::OnceLock<JobHandle> = std::sync::OnceLock::new();

/// A job object, kept for the life of the process: the system closes the
/// handle at exit, and `KILL_ON_JOB_CLOSE` ends everything in the job with
/// it. Never closed here, so it outlives every command in it.
#[cfg(windows)]
struct JobHandle(windows_sys::Win32::Foundation::HANDLE);

// SAFETY: made once, then only read.
#[cfg(windows)]
unsafe impl Send for JobHandle {}

// SAFETY: the same.
#[cfg(windows)]
unsafe impl Sync for JobHandle {}

/// Ends every command in the job when this process ends, however it ends.
#[cfg(windows)]
fn join_job(pid: u32) {
    let job = job();
    if job.is_null() {
        return;
    }
    // SAFETY: opening a process to put it in the job. It may have ended
    // already; then the calls fail and there is nothing to put in the job.
    unsafe {
        let process = windows_sys::Win32::System::Threading::OpenProcess(
            windows_sys::Win32::System::Threading::PROCESS_SET_QUOTA
                | windows_sys::Win32::System::Threading::PROCESS_TERMINATE,
            0,
            pid,
        );
        if !process.is_null() {
            windows_sys::Win32::System::JobObjects::AssignProcessToJobObject(job, process);
            windows_sys::Win32::Foundation::CloseHandle(process);
        }
    }
}

/// The job, made the first time a command joins it. A null handle means it
/// could not be made; commands then end as they did before this existed.
#[cfg(windows)]
fn job() -> windows_sys::Win32::Foundation::HANDLE {
    JOB.get_or_init(|| {
        // SAFETY: making a job object and giving it one limit.
        unsafe {
            let job = windows_sys::Win32::System::JobObjects::CreateJobObjectW(
                std::ptr::null_mut(),
                std::ptr::null(),
            );
            if job.is_null() {
                return JobHandle(std::ptr::null_mut());
            }
            let mut limits =
                windows_sys::Win32::System::JobObjects::JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            limits.BasicLimitInformation.LimitFlags =
                windows_sys::Win32::System::JobObjects::JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let set = windows_sys::Win32::System::JobObjects::SetInformationJobObject(
                job,
                windows_sys::Win32::System::JobObjects::JobObjectExtendedLimitInformation,
                std::ptr::from_mut(&mut limits).cast(),
                std::mem::size_of_val(&limits) as u32,
            );
            if set == 0 {
                windows_sys::Win32::Foundation::CloseHandle(job);
                return JobHandle(std::ptr::null_mut());
            }
            JobHandle(job)
        }
    })
    .0
}

#[cfg(all(test, unix))]
mod tests {
    use super::super::tests::{clones, sh};
    use super::super::{GitError, Repo, run_network};
    use super::*;
    use std::net::TcpListener;
    use std::path::Path;
    use std::sync::mpsc;

    /// Longer than any of this takes, and shorter than waiting forever.
    const LONG: Duration = Duration::from_secs(20);

    /// Runs `work` on a thread that blocks signals, as the Mac app's do.
    fn as_in_the_app<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
        let (done, wait) = mpsc::channel();
        std::thread::spawn(move || {
            unsafe {
                let mut all = std::mem::zeroed();
                libc::sigfillset(&mut all);
                libc::pthread_sigmask(libc::SIG_SETMASK, &all, std::ptr::null_mut());
            }
            let _ = done.send(work());
        });
        wait.recv_timeout(LONG).expect("it never ended")
    }

    fn shell(script: &str) -> Command {
        let mut command = Command::new("sh");
        command.args(["-c", script]).stdin(Stdio::null());
        command
    }

    /// A remote that takes connections and never says anything.
    fn silent(root: &Path) -> TcpListener {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/r.git", server.local_addr().unwrap());
        sh(root, &["remote", "set-url", "origin", &url]);
        server
    }

    #[test]
    fn commands_can_be_stopped_from_any_thread() {
        for run in [local, network] {
            let out = as_in_the_app(move || run(&mut shell("kill -TERM $$; echo still here")));
            assert_eq!(String::from_utf8_lossy(&out.unwrap().stdout), "");
        }
    }

    /// Hung in the Mac app with Apple's git 2.54, though not with every git.
    #[test]
    fn a_fetch_that_fails_ends() {
        let (_dir, a, _) = clones();
        let out = as_in_the_app(move || {
            run_network(&a, &["fetch", "--quiet", "origin", "refs/pull/9/head"])
        });
        let error = String::from_utf8_lossy(&out.unwrap().stderr).into_owned();
        assert!(error.contains("refs/pull/9/head"), "{error}");
    }

    #[test]
    fn a_helper_left_behind_is_not_waited_for() {
        let out = as_in_the_app(|| network(&mut shell("sleep 30 & echo $!; echo oops >&2")));
        let out = out.unwrap();
        let helper = String::from_utf8_lossy(&out.stdout).trim().to_owned();
        shell(&format!("kill {helper}")).status().unwrap();
        assert_eq!(out.stderr, b"oops\n");
    }

    #[test]
    fn a_silent_remote_is_given_up_on() {
        let (_dir, a, _) = clones();
        let _server = silent(&a);
        sh(&a, &["config", "http.lowSpeedLimit", "1"]);
        sh(&a, &["config", "http.lowSpeedTime", "1"]);
        let repo = Repo::open(&a).unwrap();
        let error = as_in_the_app(move || repo.fetch()).unwrap_err();
        assert!(matches!(error, GitError::NoAnswer), "{error:?}");
    }

    /// The part of the next test that quits, in a process of its own.
    #[test]
    #[ignore = "run by quitting_stops_a_fetch"]
    fn quits_during_a_fetch() {
        let Some(root) = std::env::var_os("SCREENS_TEST_QUIT") else {
            return;
        };
        std::thread::spawn(move || Repo::open(Path::new(&root)).unwrap().fetch());
        let mut line = String::new();
        std::io::stdin().read_line(&mut line).unwrap();
        std::process::exit(0);
    }

    #[test]
    fn quitting_stops_a_fetch() {
        let (_dir, a, _) = clones();
        let server = silent(&a);
        let mut app = Command::new(std::env::current_exe().unwrap())
            .args(["--ignored", "--exact"])
            .arg("git::process::tests::quits_during_a_fetch")
            .env("SCREENS_TEST_QUIT", &a)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        let (sent, accepted) = mpsc::channel();
        std::thread::spawn(move || sent.send(server.accept()));
        let (mut git, _) = accepted.recv_timeout(LONG).unwrap().unwrap();
        // Dropping its input is what makes it quit.
        drop(app.stdin.take());
        assert!(app.wait().unwrap().success());
        // Git's side of the connection closes when git is gone.
        git.set_read_timeout(Some(LONG)).unwrap();
        let mut request = Vec::new();
        git.read_to_end(&mut request).expect("git outlived the app");
        let locks = shell("find .. -name '*.lock'").current_dir(&a).output();
        assert_eq!(String::from_utf8_lossy(&locks.unwrap().stdout), "");
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::super::Repo;
    use super::super::tests::{clones, sh};
    use super::*;
    use std::net::TcpListener;
    use std::path::Path;
    use std::sync::mpsc;

    /// Longer than any of this takes, and shorter than waiting forever.
    const LONG: Duration = Duration::from_secs(20);

    /// A remote that takes connections and never says anything.
    fn silent(root: &Path) -> TcpListener {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/r.git", server.local_addr().unwrap());
        sh(root, &["remote", "set-url", "origin", &url]);
        server
    }

    /// The part of the next test that quits, in a process of its own.
    #[test]
    #[ignore = "run by quitting_stops_a_fetch"]
    fn quits_during_a_fetch() {
        let Some(root) = std::env::var_os("SCREENS_TEST_QUIT") else {
            return;
        };
        std::thread::spawn(move || Repo::open(Path::new(&root)).unwrap().fetch());
        let mut line = String::new();
        std::io::stdin().read_line(&mut line).unwrap();
        // Quit once the fetch's process is known of: the job holds it from
        // then on, and ending it is what the next test looks for.
        let started = std::time::Instant::now();
        while started.elapsed() < LONG {
            let known = RUNNING
                .0
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .pids
                .len();
            if known > 0 {
                break;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        std::process::exit(0);
    }

    #[test]
    fn quitting_stops_a_fetch() {
        let (_dir, a, _) = clones();
        let server = silent(&a);
        let mut app = Command::new(std::env::current_exe().unwrap())
            .args(["--ignored", "--exact"])
            .arg("git::process::tests::quits_during_a_fetch")
            .env("SCREENS_TEST_QUIT", &a)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let (sent, accepted) = mpsc::channel();
        std::thread::spawn(move || sent.send(server.accept()));
        let (mut git, _) = accepted
            .recv_timeout(LONG)
            .unwrap()
            .expect("git never connected");
        // Dropping its input is what makes it quit.
        drop(app.stdin.take());
        assert!(app.wait().unwrap().success());
        // Git's side of the connection ends when git is gone: cleanly, or
        // reset, which is what ending a process does on Windows. Either way
        // it did not outlive the app.
        git.set_read_timeout(Some(LONG)).unwrap();
        let mut request = Vec::new();
        match git.read_to_end(&mut request) {
            Ok(_) => {}
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::ConnectionReset | std::io::ErrorKind::ConnectionAborted
                ) => {}
            Err(e) => panic!("git outlived the app: {e}"),
        }
    }
}
