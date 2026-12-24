mod common;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use common::{TestRepo, fake_tool};
use rein_core::config::{CheckDecl, CheckKind, ExitMap, Profile, Results, TestFormat};
use rein_core::git::Git;
use rein_core::outcome::Outcome;
use rein_core::redact::Redactor;
use rein_core::runner::{CheckContext, CheckRun, CheckStatus, RunDir, run_check, skipped_check};

fn decl(kind: CheckKind, junit: Option<&str>, args: &[&str]) -> CheckDecl {
    CheckDecl {
        id: "api:test".into(),
        program: fake_tool(),
        args: args.iter().map(|a| a.to_string()).collect(),
        cwd: None,
        when_changed: vec![],
        profile: vec![Profile::Fast],
        kind,
        results: junit.map(|j| Results {
            tests: Some(TestFormat::Junit(j.into())),
            sarif: None,
        }),
        sarif: None,
        exit: ExitMap::default(),
        rule: None,
        timeout: Duration::from_secs(60),
    }
}

/// A test check that writes `cases` to its declared result file.
fn test_decl(cases: &str) -> CheckDecl {
    let path = "{junit_dir}/r.xml";
    decl(
        CheckKind::Test,
        Some(path),
        &["--junit", path, "--cases", cases],
    )
}

struct Run {
    check: CheckRun,
    dir: PathBuf,
}

fn run_with(
    repo: &TestRepo,
    decl: &CheckDecl,
    secrets: Vec<String>,
    interrupt: Option<&'static AtomicBool>,
) -> Run {
    let git = Git::discover(repo.path()).unwrap();
    let run_dir = RunDir::create(&git.root().join(".rein/out")).unwrap();
    let manifest = run_dir.path.join("changed-files.txt");
    let redactor = Redactor::new(secrets);
    let check = run_check(
        decl,
        &CheckContext {
            git: &git,
            run_dir: &run_dir,
            changed_manifest: &manifest,
            merge_base: "",
            redactor: &redactor,
            path_env: std::env::var_os("PATH"),
            interrupt,
        },
    );
    Run {
        check,
        dir: run_dir.path,
    }
}

fn run(repo: &TestRepo, decl: &CheckDecl) -> CheckRun {
    run_with(repo, decl, vec![], None).check
}

fn keys(check: &CheckRun) -> Vec<(&str, &str)> {
    check
        .findings
        .iter()
        .map(|f| (f.rule_id.as_str(), f.message_key.as_str()))
        .collect()
}

#[test]
fn passing_test_check_reports_tests() {
    let c = run(&TestRepo::new(), &test_decl("pass:a,pass:b"));
    assert_eq!((c.outcome, c.status), (Outcome::Pass, CheckStatus::Pass));
    assert_eq!(c.test_count, 2);
    assert_eq!(c.exit_code, Some(0));
    assert_eq!(c.result_files.len(), 1);
    assert!(c.result_files[0].ends_with("junit/r.xml"), "{c:?}");
    assert!(c.findings.is_empty());
}

#[test]
fn failing_test_yields_test_failed_per_case() {
    // The tool exits 0: the report alone makes it a violation.
    let c = run(&TestRepo::new(), &test_decl("pass:a,fail:b,error:c"));
    assert_eq!(
        (c.outcome, c.status),
        (Outcome::Violation, CheckStatus::Fail)
    );
    assert_eq!(keys(&c), [("CORE-TEST-001", "test-failed"); 2]);
    assert_eq!(c.findings[0].params["name"], "b");
    assert_eq!(c.findings[0].params["suite"], "fake");
    assert_eq!(c.findings[0].raw_message.as_deref(), Some("boom"));
    assert_eq!(c.findings[0].check_id.as_deref(), Some("api:test"));
}

#[test]
fn failing_exit_code_is_not_reported_twice() {
    let mut d = test_decl("fail:b");
    d.args.extend(["--exit".into(), "1".into()]);
    assert_eq!(
        keys(&run(&TestRepo::new(), &d)),
        [("CORE-TEST-001", "test-failed")]
    );
}

#[test]
fn custom_rule_id_replaces_test_failed() {
    let mut d = test_decl("fail:b");
    d.rule = Some("API-TEST-001".into());
    let c = run(&TestRepo::new(), &d);
    assert_eq!(keys(&c), [("API-TEST-001", "test-failed")]);
    assert_eq!(c.outcome, Outcome::Violation);
}

#[test]
fn zero_tests_is_undecidable() {
    let c = run(&TestRepo::new(), &test_decl(""));
    assert_eq!(c.outcome, Outcome::Undecidable);
    assert_eq!(keys(&c), [("CORE-RUN-004", "run-zero-tests")]);
}

#[test]
fn skipped_only_is_zero_tests() {
    let c = run(&TestRepo::new(), &test_decl("skip:a"));
    assert_eq!(c.outcome, Outcome::Undecidable);
    assert_eq!(c.test_count, 0);
}

#[test]
fn missing_results_is_undecidable() {
    let d = decl(CheckKind::Test, Some("{junit_dir}/r.xml"), &[]);
    let c = run(&TestRepo::new(), &d);
    assert_eq!(c.outcome, Outcome::Undecidable);
    assert_eq!(keys(&c), [("CORE-RUN-003", "run-results-missing")]);
}

#[test]
fn unreadable_results_are_undecidable() {
    let repo = TestRepo::new();
    let args = ["--touch", "{junit_dir}/r.xml"];
    let d = decl(CheckKind::Test, Some("{junit_dir}/r.xml"), &args);
    let c = run(&repo, &d);
    assert_eq!(c.outcome, Outcome::Undecidable);
    assert_eq!(keys(&c), [("CORE-RUN-003", "run-results-invalid")]);
}

#[test]
fn stale_results_from_earlier_run_are_not_read() {
    let repo = TestRepo::new();
    let old = b"<testsuite name=\"s\"><testcase name=\"a\"/></testsuite>";
    repo.write("reports/r.xml", old);
    let c = run(&repo, &decl(CheckKind::Test, Some("reports/r.xml"), &[]));
    assert_eq!(c.outcome, Outcome::Undecidable);
    assert_eq!(keys(&c), [("CORE-RUN-003", "run-results-missing")]);
    assert!(!repo.path().join("reports/r.xml").exists());
}

#[test]
fn result_glob_clears_and_reads_matching_files_only() {
    let repo = TestRepo::new();
    repo.write("reports/TEST-old.xml", b"stale");
    repo.write("reports/keep.txt", b"keep");
    let args = [
        "--junit",
        "reports/TEST-1.xml",
        "--cases",
        "pass:a",
        "--junit",
        "reports/TEST-2.xml",
        "--cases",
        "fail:b",
    ];
    let c = run(
        &repo,
        &decl(CheckKind::Test, Some("reports/TEST-*.xml"), &args),
    );
    assert_eq!(c.result_files, ["reports/TEST-1.xml", "reports/TEST-2.xml"]);
    assert_eq!(c.test_count, 2);
    assert_eq!(c.outcome, Outcome::Violation);
    assert!(repo.path().join("reports/keep.txt").exists());
}

#[test]
fn result_paths_must_stay_simple_and_inside() {
    let repo = TestRepo::new();
    let outside = tempfile::tempdir().unwrap();
    let victim = outside.path().join("r.xml");
    std::fs::write(&victim, "precious").unwrap();
    let absolute = victim.to_string_lossy().replace('\\', "/");
    for path in ["a**/r.xml", "../r.xml", absolute.as_str(), "{nope}/r.xml"] {
        let c = run(&repo, &decl(CheckKind::Test, Some(path), &[]));
        assert_eq!(keys(&c), [("CORE-CFG-001", "cfg-invalid")], "{path}");
        assert_eq!(c.outcome, Outcome::Error);
    }
    assert!(victim.exists());
}

#[test]
fn exit_map_error_is_tool_error() {
    let mut d = decl(CheckKind::Other, None, &["--exit", "2"]);
    d.exit = ExitMap {
        pass: vec![0],
        fail: vec![1],
        error: vec![2],
        undecided: vec![],
    };
    let c = run(&TestRepo::new(), &d);
    assert_eq!((c.outcome, c.status), (Outcome::Error, CheckStatus::Error));
    assert_eq!(keys(&c), [("CORE-RUN-001", "run-tool-error")]);
    assert_eq!(c.findings[0].params["exit_code"], "2");
}

#[test]
fn plain_failure_without_tests_is_check_failed() {
    let c = run(
        &TestRepo::new(),
        &decl(CheckKind::Other, None, &["--exit", "1"]),
    );
    assert_eq!(c.outcome, Outcome::Violation);
    assert_eq!(keys(&c), [("CORE-CHECK-001", "check-failed")]);
}

#[test]
fn timed_out_check_is_undecidable() {
    let mut d = test_decl("pass:a");
    d.args.extend(["--sleep-ms".into(), "30000".into()]);
    d.timeout = Duration::from_secs(1);
    let c = run(&TestRepo::new(), &d);
    assert_eq!(
        (c.outcome, c.status),
        (Outcome::Undecidable, CheckStatus::Timeout)
    );
    assert_eq!(keys(&c), [("CORE-RUN-002", "run-timeout")]);
    assert_eq!(c.findings[0].params["timeout"], "1s");
    assert_eq!(c.test_count, 0);
}

#[test]
fn interrupted_check_is_a_tool_error() {
    static STOP: AtomicBool = AtomicBool::new(true);
    assert!(STOP.load(Ordering::SeqCst));
    let d = decl(CheckKind::Other, None, &["--sleep-ms", "30000"]);
    let c = run_with(&TestRepo::new(), &d, vec![], Some(&STOP)).check;
    assert_eq!((c.outcome, c.status), (Outcome::Error, CheckStatus::Error));
    assert_eq!(keys(&c), [("CORE-RUN-001", "run-interrupted")]);
}

#[test]
fn program_not_found_names_the_program() {
    let mut d = decl(CheckKind::Other, None, &[]);
    d.program = "rein-no-such-tool-xyz".into();
    let c = run(&TestRepo::new(), &d);
    assert_eq!(c.outcome, Outcome::Error);
    assert_eq!(keys(&c), [("CORE-RUN-006", "run-program-not-found")]);
    assert_eq!(c.findings[0].params["program"], "rein-no-such-tool-xyz");
}

#[test]
fn missing_cwd_is_reported_as_such() {
    let mut d = decl(CheckKind::Other, None, &[]);
    d.cwd = Some("no/such/dir".into());
    let c = run(&TestRepo::new(), &d);
    assert_eq!(keys(&c), [("CORE-RUN-001", "run-spawn-failed")]);
    assert!(c.findings[0].why().contains("no/such/dir"));
}

#[test]
fn check_runs_in_its_declared_cwd() {
    let repo = TestRepo::new();
    repo.write("svc/x.txt", b"x");
    let mut d = decl(CheckKind::Other, None, &["--touch", "here.txt"]);
    d.cwd = Some("svc".into());
    let c = run(&repo, &d);
    assert_eq!(c.cwd, "svc");
    assert!(repo.path().join("svc/here.txt").exists());
}

fn assert_absent(dir: &Path, needle: &str) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            assert_absent(&path, needle);
        } else {
            let text = String::from_utf8_lossy(&std::fs::read(&path).unwrap()).into_owned();
            assert!(!text.contains(needle), "secret in {}", path.display());
        }
    }
}

#[test]
fn secrets_are_redacted_in_args_and_logs() {
    let token = format!("ghp_{}", "a1B2".repeat(9));
    let secret = "correct-horse".to_string();
    let cases = format!("fail:{secret}");
    let mut d = test_decl(&cases);
    d.args.splice(
        0..0,
        ["--print", &token, "--stderr", &secret].map(String::from),
    );
    let repo = TestRepo::new();
    let r = run_with(&repo, &d, vec![secret.clone()], None);
    let json = serde_json::to_string(&(&r.check, &r.check.findings)).unwrap();
    assert_eq!(r.check.outcome, Outcome::Violation);
    assert!(json.contains("[REDACTED]"));
    for hidden in [&token, &secret] {
        assert!(!json.contains(hidden.as_str()), "{json}");
        assert_absent(&r.dir, hidden);
    }
    let log = r.dir.join("checks/api_test/stdout.log");
    assert_eq!(std::fs::read_to_string(log).unwrap(), "[REDACTED]\n");
}

#[test]
fn skipped_check_records_its_reason() {
    let c = skipped_check(&test_decl("pass:a"), "skip-reason-not-changed");
    assert_eq!((c.outcome, c.status), (Outcome::Pass, CheckStatus::Skipped));
    assert_eq!(c.skip_reason.as_deref(), Some("skip-reason-not-changed"));
    assert_eq!(c.stdout_log, None);
}

#[test]
fn concurrent_runs_get_distinct_run_dirs() {
    let d = tempfile::tempdir().unwrap();
    let out = d.path().join(".rein/out");
    let handles: Vec<_> = (0..8)
        .map(|_| {
            let out = out.clone();
            std::thread::spawn(move || RunDir::create(&out).unwrap())
        })
        .collect();
    let runs: Vec<RunDir> = handles.into_iter().map(|h| h.join().unwrap()).collect();
    let ids: BTreeSet<&String> = runs.iter().map(|r| &r.id).collect();
    assert_eq!(ids.len(), 8);
    for r in &runs {
        assert_eq!(r.path, out.join(format!("run-{}", r.id)));
        assert!(r.path.is_dir());
    }
}

#[test]
fn result_paths_never_delete_git_data_or_tracked_files() {
    let repo = TestRepo::new();
    for path in [".git/*", ".git/HEAD", ".GIT/config", "./.git/index", ".git"] {
        let c = run(&repo, &decl(CheckKind::Test, Some(path), &[]));
        assert_eq!(keys(&c), [("CORE-CFG-001", "cfg-invalid")], "{path}");
    }
    repo.write("src/새 b.txt", b"tracked");
    repo.commit_all("src");
    for path in ["README.md", "*", "src/*.txt"] {
        let c = run(&repo, &decl(CheckKind::Test, Some(path), &[]));
        assert_eq!(
            keys(&c),
            [("CORE-RUN-001", "run-stale-results-undeletable")],
            "{path}"
        );
    }
    assert_eq!(
        repo.git(&["status", "--porcelain", "--untracked-files=no"]),
        ""
    );
}

#[cfg(unix)]
#[test]
fn result_folder_linked_into_git_data_is_rejected() {
    let repo = TestRepo::new();
    std::os::unix::fs::symlink(".git", repo.path().join("reports")).unwrap();
    let c = run(&repo, &decl(CheckKind::Test, Some("reports/*"), &[]));
    assert_eq!(c.outcome, Outcome::Error);
    assert!(repo.path().join(".git/HEAD").exists());
}
