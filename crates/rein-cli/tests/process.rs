mod common;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use common::fake_tool;
use rein_core::process::{Exit, GRACE, ProcessResult, Spawn, resolve_program, run};
use tempfile::TempDir;

fn spec(dir: &TempDir, args: &[&str], timeout_ms: u64) -> Spawn {
    Spawn {
        program: PathBuf::from(fake_tool()),
        args: args.iter().map(|a| a.to_string()).collect(),
        cwd: dir.path().to_path_buf(),
        stdout: dir.path().join("stdout.log"),
        stderr: dir.path().join("stderr.log"),
        timeout: Duration::from_millis(timeout_ms),
        grace: GRACE,
        env_remove: &[],
        interrupt: None,
    }
}

fn run_fake(dir: &TempDir, args: &[&str], timeout_ms: u64) -> ProcessResult {
    run(&spec(dir, args, timeout_ms)).unwrap()
}

fn size(path: &Path) -> u64 {
    std::fs::metadata(path).map(|m| m.len()).unwrap_or(0)
}

/// Asserts that the heartbeat existed and no longer grows.
fn assert_heartbeat_stopped(path: &Path) {
    std::thread::sleep(Duration::from_millis(300));
    let first = size(path);
    assert!(first > 0, "heartbeat never started");
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(first, size(path), "grandchild is still running");
}

#[test]
fn maps_exit_code_and_captures_output() {
    let d = tempfile::tempdir().unwrap();
    let r = run_fake(
        &d,
        &["--print", "hi", "--stderr", "oops", "--exit", "3"],
        30_000,
    );
    assert_eq!(r.exit, Exit::Code(3));
    let read = |n: &str| std::fs::read_to_string(d.path().join(n)).unwrap();
    assert_eq!(read("stdout.log"), "hi\n");
    assert_eq!(read("stderr.log"), "oops\n");
}

#[test]
fn timeout_returns_timed_out_quickly() {
    let d = tempfile::tempdir().unwrap();
    let r = run_fake(&d, &["--sleep-ms", "30000"], 500);
    assert_eq!(r.exit, Exit::TimedOut);
    assert!(r.elapsed < Duration::from_secs(5), "{:?}", r.elapsed);
}

#[test]
fn timeout_kills_grandchildren() {
    let d = tempfile::tempdir().unwrap();
    let args = ["--spawn-heartbeat", "hb.txt", "--sleep-ms", "30000"];
    let r = run_fake(&d, &args, 1500);
    assert_eq!(r.exit, Exit::TimedOut);
    assert_heartbeat_stopped(&d.path().join("hb.txt"));
}

#[test]
fn finished_check_does_not_wait_for_background_children() {
    let d = tempfile::tempdir().unwrap();
    let args = ["--spawn-heartbeat", "hb.txt", "--exit", "0"];
    let r = run_fake(&d, &args, 5_000);
    assert_eq!(r.exit, Exit::Code(0));
}

#[test]
fn interrupt_stops_the_whole_tree() {
    static STOP: AtomicBool = AtomicBool::new(false);
    let d = tempfile::tempdir().unwrap();
    let args = ["--spawn-heartbeat", "hb.txt", "--sleep-ms", "30000"];
    let mut s = spec(&d, &args, 30_000);
    s.interrupt = Some(&STOP);
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_millis(1500));
        STOP.store(true, Ordering::SeqCst);
    });
    let r = run(&s).unwrap();
    assert_eq!(r.exit, Exit::Interrupted);
    assert_heartbeat_stopped(&d.path().join("hb.txt"));
}

#[test]
fn large_output_does_not_block() {
    let d = tempfile::tempdir().unwrap();
    let r = run_fake(&d, &["--print-bytes", "5242880"], 30_000);
    assert_eq!(r.exit, Exit::Code(0));
    assert_eq!(size(&d.path().join("stdout.log")), 5_242_880);
}

#[test]
fn missing_program_resolves_to_none() {
    let d = tempfile::tempdir().unwrap();
    let path = std::env::var_os("PATH");
    assert_eq!(
        resolve_program("rein-no-such-tool-xyz", d.path(), path.as_deref()),
        None
    );
    assert_eq!(resolve_program("./nope", d.path(), path.as_deref()), None);
}

#[test]
fn program_is_found_on_path_and_relative_to_cwd() {
    let d = tempfile::tempdir().unwrap();
    let name = if cfg!(windows) { "t.exe" } else { "t" };
    std::fs::create_dir(d.path().join("scripts")).unwrap();
    std::fs::copy(fake_tool(), d.path().join("scripts").join(name)).unwrap();
    let rel = format!("scripts/{name}");
    assert!(resolve_program(&rel, d.path(), None).is_some());
    // A bare name is never taken from cwd, only from PATH.
    let elsewhere = tempfile::tempdir().unwrap();
    let scripts = d.path().join("scripts");
    assert_eq!(
        resolve_program(name, &scripts, Some(elsewhere.path().as_os_str())),
        None
    );
    let path = d.path().join("scripts");
    assert!(resolve_program("t", d.path(), Some(path.as_os_str())).is_some());
}

#[cfg(unix)]
#[test]
fn killed_by_signal_is_not_an_exit_code() {
    let d = tempfile::tempdir().unwrap();
    let mut s = spec(&d, &["-c", "kill -9 $$"], 30_000);
    s.program = PathBuf::from("/bin/sh");
    assert_eq!(run(&s).unwrap().exit, Exit::Signal(Some(9)));
}

#[cfg(windows)]
#[test]
fn resolves_cmd_shim_on_path() {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("shim.cmd"), "@echo off\r\nexit /b 7\r\n").unwrap();
    let found = resolve_program("shim", d.path(), Some(d.path().as_os_str())).unwrap();
    let mut s = spec(&d, &[], 30_000);
    s.program = found;
    assert_eq!(run(&s).unwrap().exit, Exit::Code(7));
}

#[cfg(unix)]
#[test]
fn timeout_lets_the_check_stop_workers_in_their_own_group() {
    // Runners such as nextest isolate each test in its own process group.
    let d = tempfile::tempdir().unwrap();
    let args = ["--spawn-worker", "hb.txt", "--sleep-ms", "30000"];
    assert_eq!(run_fake(&d, &args, 1500).exit, Exit::TimedOut);
    assert_heartbeat_stopped(&d.path().join("hb.txt"));

    // The same behind a shell, which dies first and must not end the wait.
    let d = tempfile::tempdir().unwrap();
    let script = format!("'{}' {} & wait", fake_tool(), args.join(" "));
    let mut s = spec(&d, &["-c", &script], 1500);
    s.program = PathBuf::from("/bin/sh");
    assert_eq!(run(&s).unwrap().exit, Exit::TimedOut);
    assert_heartbeat_stopped(&d.path().join("hb.txt"));
}

#[cfg(unix)]
#[test]
fn check_that_ignores_termination_is_killed() {
    let d = tempfile::tempdir().unwrap();
    let script = "trap '' TERM; while :; do sleep 0.1; done";
    let mut s = spec(&d, &["-c", script], 500);
    s.program = PathBuf::from("/bin/sh");
    let r = run(&s).unwrap();
    assert_eq!(r.exit, Exit::TimedOut);
    assert!(r.elapsed < Duration::from_secs(15), "{:?}", r.elapsed);
}
