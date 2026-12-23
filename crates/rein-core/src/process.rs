//! Running a declared program: lookup, time limit, and killing the whole
//! process tree when the limit is hit or the user interrupts.

use std::ffi::OsStr;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use process_wrap::std::{ChildWrapper, CommandWrap};

const POLL: Duration = Duration::from_millis(50);
/// How long a stopped check may clean up after itself before it is killed.
pub const GRACE: Duration = Duration::from_secs(5);

pub struct Spawn {
    pub program: PathBuf,
    pub args: Vec<String>,
    pub cwd: PathBuf,
    pub stdout: PathBuf,
    pub stderr: PathBuf,
    pub timeout: Duration,
    /// See [`GRACE`]. Windows has no way to ask, so there it is not used.
    pub grace: Duration,
    /// Variables that the program must not inherit.
    pub env_remove: &'static [&'static str],
    /// Checks run in their own process group, so Ctrl-C does not reach
    /// them; the caller sets this flag instead.
    pub interrupt: Option<&'static AtomicBool>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Exit {
    Code(i32),
    Signal(Option<i32>),
    TimedOut,
    Interrupted,
}

#[derive(Clone, Copy, Debug)]
pub struct ProcessResult {
    pub exit: Exit,
    pub elapsed: Duration,
}

/// A name with a path separator is resolved against `cwd`; a bare name is
/// looked up on `path_env` only. PATHEXT is honored on Windows, where
/// `Command` alone would miss `.cmd` shims such as `npx`.
pub fn resolve_program(program: &str, cwd: &Path, path_env: Option<&OsStr>) -> Option<PathBuf> {
    let found = which::which_in(program, path_env, cwd).ok();
    if found.is_some() || !program.contains(std::path::is_separator) {
        return found;
    }
    // Present but not executable: let the spawn report the real reason.
    let path = cwd.join(program);
    path.is_file().then_some(path)
}

/// The file that `program` starts here, if that is not the one that runs now.
pub fn other_program(program: &str, cwd: &Path, path_env: Option<&OsStr>) -> Option<PathBuf> {
    let found = resolve_program(program, cwd, path_env)?;
    let own = std::env::current_exe().ok()?;
    let is_same = || Some(found.canonicalize().ok()? == own.canonicalize().ok()?);
    let size = |path: &Path| path.metadata().ok().map(|meta| meta.len());
    // A copy of it is the same program.
    let is_copy =
        || size(&found) == size(&own) && std::fs::read(&found).ok() == std::fs::read(&own).ok();
    (is_same() != Some(true) && !is_copy()).then_some(found)
}

/// Whether the system starts this file. Windows has no such permission.
pub fn is_executable(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let meta = path.metadata();
        meta.is_ok_and(|m| m.permissions().mode() & 0o111 != 0)
    }
    #[cfg(not(unix))]
    path.is_file()
}

pub fn run(spec: &Spawn) -> std::io::Result<ProcessResult> {
    let mut command = Command::new(&spec.program);
    command
        .args(&spec.args)
        .current_dir(&spec.cwd)
        .stdin(Stdio::null())
        // Files, not pipes: large output can never block the check.
        .stdout(File::create(&spec.stdout)?)
        .stderr(File::create(&spec.stderr)?);
    for name in spec.env_remove {
        command.env_remove(name);
    }
    let mut wrap = CommandWrap::from(command);
    #[cfg(unix)]
    wrap.wrap(process_wrap::std::ProcessGroup::leader());
    #[cfg(windows)]
    wrap.wrap(process_wrap::std::JobObject);

    let start = Instant::now();
    let mut child = wrap.spawn()?;
    let exit = loop {
        // Poll the leader only. The wrapper's own try_wait also waits for
        // descendants, and a build daemon would look like a hung check.
        if let Some(status) = child.inner_mut().try_wait()? {
            break exit_of(status);
        }
        let interrupted = spec.interrupt.is_some_and(|f| f.load(Ordering::SeqCst));
        if interrupted || start.elapsed() >= spec.timeout {
            stop_tree(child.as_mut(), spec.grace)?;
            break if interrupted {
                Exit::Interrupted
            } else {
                Exit::TimedOut
            };
        }
        std::thread::sleep(POLL.min(spec.timeout.saturating_sub(start.elapsed())));
    };
    Ok(ProcessResult {
        exit,
        elapsed: start.elapsed(),
    })
}

/// Test runners such as nextest give each worker its own process group,
/// which only the runner can stop. So ask first, wait until the whole group
/// is gone, and kill what is left.
#[cfg_attr(windows, allow(unused_variables))]
fn stop_tree(child: &mut dyn ChildWrapper, grace: Duration) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use nix::sys::signal::{Signal, killpg};
        use nix::unistd::Pid;

        let group = Pid::from_raw(child.id() as i32);
        let _ = killpg(group, Signal::SIGTERM);
        let deadline = Instant::now() + grace;
        while Instant::now() < deadline {
            let leader_gone = child.inner_mut().try_wait()?.is_some();
            if leader_gone && killpg(group, None).is_err() {
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }
    // The group may be gone by now; the leader is reaped below.
    let _ = child.start_kill();
    let _ = child.inner_mut().start_kill();
    child.inner_mut().wait()?;
    Ok(())
}

fn exit_of(status: ExitStatus) -> Exit {
    if let Some(code) = status.code() {
        return Exit::Code(code);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        Exit::Signal(status.signal())
    }
    #[cfg(not(unix))]
    Exit::Signal(None)
}
