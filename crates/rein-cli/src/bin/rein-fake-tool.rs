//! Test helper: a fake check tool. Flags are executed left to right.
//! Not shipped; releases build `--bin rein` only.

use std::fs::OpenOptions;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio, exit};
use std::time::Duration;

fn main() {
    let mut args = std::env::args().skip(1);
    let mut junit: Option<String> = None;
    let mut target: Option<String> = None;
    while let Some(flag) = args.next() {
        let value = args
            .next()
            .unwrap_or_else(|| fail(&format!("{flag} needs a value")));
        match flag.as_str() {
            "--print" => println!("{value}"),
            "--stderr" => eprintln!("{value}"),
            "--print-bytes" => print_bytes(number(&value)),
            "--junit" => junit = Some(value),
            "--cases" => {
                let path = junit
                    .take()
                    .unwrap_or_else(|| fail("--cases needs --junit first"));
                write_file(&path, junit_xml(&value).as_bytes());
            }
            "--cases-from" => {
                let path = junit
                    .take()
                    .unwrap_or_else(|| fail("--cases-from needs --junit first"));
                let cases = std::fs::read_to_string(&value)
                    .unwrap_or_else(|e| fail(&format!("cannot read {value}: {e}")));
                write_file(&path, junit_xml(cases.trim()).as_bytes());
            }
            // One passed test per line.
            "--case-per-line" => {
                let path = junit
                    .take()
                    .unwrap_or_else(|| fail("--case-per-line needs --junit first"));
                let lines = std::fs::read_to_string(&value)
                    .unwrap_or_else(|e| fail(&format!("cannot read {value}: {e}")));
                let cases: Vec<String> = lines.lines().map(|l| format!("pass:{l}")).collect();
                write_file(&path, junit_xml(&cases.join(",")).as_bytes());
            }
            "--write" => target = Some(value),
            "--content-from" => {
                let path = target
                    .take()
                    .unwrap_or_else(|| fail("--content-from needs --write first"));
                let content = std::fs::read(&value)
                    .unwrap_or_else(|e| fail(&format!("cannot read {value}: {e}")));
                write_file(&path, &content);
            }
            "--touch" => append(&value, b"touched\n"),
            "--sleep-ms" => std::thread::sleep(Duration::from_millis(number(&value))),
            "--spawn-heartbeat" => spawn_heartbeat(&value),
            "--spawn-worker" => spawn_worker(&value),
            "--heartbeat" => heartbeat(&value),
            "--exit" => exit(number(&value) as i32),
            _ => fail(&format!("unknown flag {flag}")),
        }
    }
}

fn fail(message: &str) -> ! {
    eprintln!("rein-fake-tool: {message}");
    exit(70)
}

fn number(value: &str) -> u64 {
    value
        .parse()
        .unwrap_or_else(|_| fail(&format!("not a number: {value}")))
}

fn print_bytes(count: u64) {
    let chunk = [b'x'; 8192];
    let mut out = std::io::stdout().lock();
    let mut left = count as usize;
    while left > 0 {
        let n = left.min(chunk.len());
        out.write_all(&chunk[..n]).expect("write stdout");
        left -= n;
    }
}

fn create_parent(path: &str) {
    if let Some(parent) = Path::new(path).parent() {
        std::fs::create_dir_all(parent).expect("create parent");
    }
}

fn write_file(path: &str, bytes: &[u8]) {
    create_parent(path);
    std::fs::write(path, bytes).expect("write file");
}

fn append(path: &str, bytes: &[u8]) {
    create_parent(path);
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .expect("open file");
    file.write_all(bytes).expect("append");
}

/// `pass:a,fail:b,error:c,skip:d` → one suite named "fake". A name like
/// `x@a` belongs to the class `x` instead.
fn junit_xml(cases: &str) -> String {
    let mut xml = String::from("<?xml version=\"1.0\"?>\n<testsuite name=\"fake\">\n");
    for case in cases.split(',').filter(|c| !c.is_empty()) {
        let (status, name) = case
            .split_once(':')
            .unwrap_or_else(|| fail("case is status:name"));
        let child = match status {
            "pass" => "",
            "fail" => "<failure message=\"boom\"/>",
            "error" => "<error message=\"crash\"/>",
            "skip" => "<skipped/>",
            _ => fail(&format!("unknown status {status}")),
        };
        let class = name.split_once('@');
        let (class, name) = class.map_or((String::new(), name), |(class, name)| {
            (format!(" classname=\"{class}\""), name)
        });
        xml.push_str(&format!(
            "<testcase name=\"{name}\"{class}>{child}</testcase>\n"
        ));
    }
    xml.push_str("</testsuite>\n");
    xml
}

// Leaving the child behind is the point: rein must clean it up.
#[allow(clippy::zombie_processes)]
fn spawn_heartbeat(path: &str) {
    Command::new(std::env::current_exe().expect("own path"))
        .args(["--heartbeat", path])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn heartbeat");
}

/// Like a test runner that isolates its workers: the heartbeat gets its own
/// process group and is stopped only by this process's signal handler, which
/// takes a moment.
fn spawn_worker(path: &str) {
    let mut command = Command::new(std::env::current_exe().expect("own path"));
    command
        .args(["--heartbeat", path])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    let mut worker = command.spawn().expect("spawn worker");
    ctrlc::set_handler(move || {
        std::thread::sleep(Duration::from_millis(300));
        let _ = worker.kill();
        let _ = worker.wait();
        exit(1);
    })
    .expect("install handler");
}

/// Bounded so that a test that leaves it behind does not leak a process.
fn heartbeat(path: &str) {
    for _ in 0..200 {
        append(path, b".");
        std::thread::sleep(Duration::from_millis(50));
    }
}
