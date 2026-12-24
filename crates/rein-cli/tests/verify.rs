mod common;

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use common::{TestRepo, fake_tool};
use rein_core::link::LinkMethod;
use rein_core::outcome::Finding;
use rein_core::runner::CheckStatus;
use rein_core::snapshot::Mode;
use rein_core::summary::{SUMMARY_SCHEMA, Summary, VerifyProfile};
use rein_core::verify::{VerifyRequest, verify};

/// One `[[check]]` that runs the fake tool with `args`.
fn check(id: &str, args: &[&str], extra: &str) -> String {
    let args: Vec<String> = args.iter().map(|a| format!("'{a}'")).collect();
    format!(
        "[[check]]\nid = \"{id}\"\nprogram = '{}'\nargs = [{}]\n{extra}\n",
        fake_tool(),
        args.join(", ")
    )
}

fn test_check(id: &str, cases: &str) -> String {
    let path = "{junit_dir}/r.xml";
    let extra = format!("kind = \"test\"\nresults = {{ junit = \"{path}\" }}");
    check(id, &["--junit", path, "--cases", cases], &extra)
}

/// A repo on branch `feat` with a committed rein.toml and one changed file.
/// A contract that covers everything is linked: these tests are about the
/// rest of the verdict (contracts have their own in contracts.rs).
fn repo(body: &str) -> TestRepo {
    let r = TestRepo::new();
    r.write_rein_toml(body);
    r.write("src/a.txt", b"base\n");
    r.write_contract("work", "kind = \"chore\"\ncovers = [\"**\"]\n");
    r.commit_all("setup");
    r.git(&["checkout", "-q", "-b", "feat"]);
    r.link_contract("work");
    r.write("src/a.txt", b"changed\n");
    r
}

fn request(r: &TestRepo, profile: VerifyProfile) -> VerifyRequest {
    VerifyRequest {
        start_dir: r.path().to_path_buf(),
        profile,
        mode: Mode::Worktree,
        base: None,
        contracts: vec![],
        assume_work: false,
        whole_tree: false,
        ci: false,
        in_hook: false,
        rein_version: semver::Version::parse(env!("CARGO_PKG_VERSION")).unwrap(),
        path_env: std::env::var_os("PATH"),
        env_lookup: |_| None,
        interrupt: None,
    }
}

fn assert_valid(summary: &Summary) {
    let schema = serde_json::from_str(SUMMARY_SCHEMA).unwrap();
    let validator = jsonschema::draft202012::new(&schema).unwrap();
    let value = serde_json::to_value(summary).unwrap();
    let errors: Vec<String> = validator
        .iter_errors(&value)
        .map(|e| format!("{} at {}", e, e.instance_path()))
        .collect();
    assert!(errors.is_empty(), "{errors:#?}\n{value:#}");
    // What was written can be read back.
    let back: Summary = serde_json::from_value(value.clone()).unwrap();
    assert_eq!(serde_json::to_value(back).unwrap(), value);
}

fn judge(req: &VerifyRequest) -> (Summary, Option<PathBuf>) {
    let (summary, path) = verify(req);
    assert_valid(&summary);
    (summary, path)
}

fn fast(r: &TestRepo) -> Summary {
    judge(&request(r, VerifyProfile::Fast)).0
}

/// Without the notes about the contract that `repo` links.
fn keys(s: &Summary) -> Vec<&str> {
    let keys = s.findings.iter().map(|f| f.message_key.as_str());
    let usual = [
        "note-chore-contract",
        "note-broad-covers",
        "note-no-baseline",
        "note-skip-marker-unsupported",
    ];
    keys.filter(|k| !usual.contains(k)).collect()
}

fn finding<'a>(s: &'a Summary, key: &str) -> &'a Finding {
    s.findings
        .iter()
        .find(|f| f.message_key == key)
        .unwrap_or_else(|| panic!("no {key} in {:?}", s.findings))
}

#[test]
fn all_checks_pass_gives_zero_and_writes_summary() {
    let r = repo(&test_check("a:test", "pass:x"));
    let (s, path) = judge(&request(&r, VerifyProfile::Fast));
    assert_eq!(s.exit_code, 0, "{s:?}");
    assert!(keys(&s).is_empty());
    assert_eq!(s.base_ref.as_deref(), Some("main"));
    assert!(s.content_hash.is_some() && s.policy_hash.is_some() && s.patch_id.is_some());
    let contracts: Vec<_> = s
        .contracts
        .iter()
        .map(|c| (c.id.as_str(), c.link))
        .collect();
    assert_eq!(contracts, [("work", LinkMethod::Trailer)]);
    assert!(s.criteria.is_empty() && s.escapes.is_empty());
    assert_eq!(s.checks[0].test_count, 1);

    let latest = std::fs::read(path.unwrap()).unwrap();
    let out = r.path().join(".rein/out");
    let run = out.join(format!("run-{}", s.run_id.as_ref().unwrap()));
    assert_eq!(latest, std::fs::read(out.join("summary.json")).unwrap());
    assert_eq!(latest, std::fs::read(run.join("summary.json")).unwrap());
    let written: serde_json::Value = serde_json::from_slice(&latest).unwrap();
    assert_eq!(written, serde_json::to_value(&s).unwrap());
    assert_eq!(
        std::fs::read_to_string(run.join("changed-files.txt")).unwrap(),
        "src/a.txt\n"
    );
    let left_over = std::fs::read_dir(&out)
        .unwrap()
        .filter(|e| {
            let name = e.as_ref().unwrap().file_name();
            name.to_string_lossy().ends_with(".tmp")
        })
        .count();
    assert_eq!(left_over, 0);
}

#[test]
fn precedence_error_over_undecidable_over_violation() {
    let missing = "[[check]]\nid = \"c\"\nprogram = \"rein-no-such-tool-xyz\"\n";
    let body = test_check("a", "fail:x") + &test_check("b", "") + missing;
    let s = fast(&repo(&body));
    assert_eq!(s.exit_code, 2);
    assert_eq!(
        keys(&s),
        ["test-failed", "run-zero-tests", "run-program-not-found"]
    );
    let two = test_check("a", "fail:x") + &test_check("b", "");
    assert_eq!(fast(&repo(&two)).exit_code, 3);
    assert_eq!(fast(&repo(&test_check("a", "fail:x"))).exit_code, 1);
}

#[test]
fn when_changed_skips_check_but_not_required_ones() {
    let body = check("svc", &["--exit", "1"], "when_changed = [\"svc/**\"]")
        + &check("src", &[], "when_changed = [\"src/*.txt\"]")
        + &check("all", &[], "");
    let s = fast(&repo(&body));
    assert_eq!(s.exit_code, 0);
    let status: Vec<CheckStatus> = s.checks.iter().map(|c| c.status).collect();
    assert_eq!(
        status,
        [CheckStatus::Skipped, CheckStatus::Pass, CheckStatus::Pass]
    );
    assert_eq!(
        s.checks[0].skip_reason.as_deref(),
        Some("skip-reason-not-changed")
    );
}

#[test]
fn malformed_when_changed_glob_is_error_before_any_check_runs() {
    for pattern in ["svc/[", "svc/{a,b}/**", "!svc/**"] {
        let filter = format!("when_changed = [\"{pattern}\"]");
        let body = check("all", &[], "") + &check("svc", &[], &filter);
        let s = fast(&repo(&body));
        assert_eq!(s.exit_code, 2);
        assert_eq!(keys(&s), ["cfg-invalid", "pol-base-broken"]);
        assert!(finding(&s, "cfg-invalid").why().contains(pattern));
        assert!(s.checks.is_empty());
    }
}

#[test]
fn config_without_required_check_is_error() {
    let s = fast(&repo(&check("svc", &[], "when_changed = [\"svc/**\"]")));
    assert_eq!((s.exit_code, keys(&s)), (2, vec!["cfg-no-required-check"]));
}

#[test]
fn missing_rein_toml_is_error() {
    let s = fast(&TestRepo::new());
    assert_eq!((s.exit_code, keys(&s)), (2, vec!["cfg-missing"]));
    assert!(s.run_id.is_some());
}

#[test]
fn outside_a_repository_nothing_is_written() {
    let dir = tempfile::tempdir().unwrap();
    let r = TestRepo::new();
    let mut req = request(&r, VerifyProfile::Fast);
    req.start_dir = dir.path().to_path_buf();
    let (s, path) = judge(&req);
    assert_eq!((s.exit_code, keys(&s)), (2, vec!["git-not-a-repo"]));
    assert_eq!((path, s.run_id), (None, None));
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
}

#[test]
fn starts_from_a_subdirectory() {
    let r = repo(&check("all", &["--touch", ".rein/out/here"], ""));
    let mut req = request(&r, VerifyProfile::Fast);
    req.start_dir = r.path().join("src");
    assert_eq!(judge(&req).0.exit_code, 0);
    assert!(r.path().join(".rein/out/here").exists());
}

#[test]
fn commit_mode_rejects_dirty_worktree() {
    let r = repo(&check("all", &[], ""));
    r.commit_all("change");
    let mut req = request(&r, VerifyProfile::Fast);
    req.mode = Mode::Commit;
    assert_eq!(judge(&req).0.exit_code, 0);
    r.write("new file.txt", b"x");
    let s = judge(&req).0;
    assert_eq!((s.exit_code, keys(&s)), (2, vec!["git-dirty-commit-mode"]));
    assert_eq!(finding(&s, "git-dirty-commit-mode").rule_id, "CORE-GIT-002");
    assert_eq!(
        finding(&s, "git-dirty-commit-mode").params["paths"],
        "new file.txt"
    );
}

#[test]
fn source_change_during_run_is_undecidable() {
    let s = fast(&repo(&check("all", &["--touch", "src/a.txt"], "")));
    assert_eq!((s.exit_code, keys(&s)), (3, vec!["run-source-changed"]));
    assert_eq!(finding(&s, "run-source-changed").rule_id, "CORE-RUN-005");
    assert_eq!(
        finding(&s, "run-source-changed").params["paths"],
        "src/a.txt"
    );
    assert_eq!(finding(&s, "run-source-changed").params["count"], "1");
}

#[test]
fn tool_written_untracked_file_is_reported_by_path() {
    let s = fast(&repo(&check("all", &["--touch", "cache/tmp.db"], "")));
    assert_eq!(s.exit_code, 3);
    assert_eq!(
        finding(&s, "run-source-changed").params["paths"],
        "cache/tmp.db"
    );
}

#[test]
fn moved_head_during_run_is_undecidable() {
    // The commit contains exactly the judged content: only HEAD differs.
    let body = "[[check]]\nid = \"all\"\nprogram = \"git\"\nargs = [\"-c\", \"user.name=t\", \
                \"-c\", \"user.email=t@example.invalid\", \"-c\", \"commit.gpgsign=false\", \
                \"commit\", \"-qam\", \"moved\"]\n";
    let s = fast(&repo(body));
    assert_eq!((s.exit_code, keys(&s)), (3, vec!["run-source-changed"]));
    assert!(finding(&s, "run-source-changed").params["paths"].starts_with("HEAD "));
}

#[test]
fn base_not_found_is_error() {
    let r = repo(&check("all", &[], ""));
    let mut req = request(&r, VerifyProfile::Fast);
    req.base = Some("nope".into());
    let s = judge(&req).0;
    assert_eq!((s.exit_code, keys(&s)), (2, vec!["git-base-not-found"]));
    assert_eq!(finding(&s, "git-base-not-found").params["base"], "nope");
}

#[test]
fn unrelated_base_has_no_merge_base() {
    let r = repo(&check("all", &[], ""));
    r.commit_all("change");
    r.git(&["checkout", "-q", "--orphan", "island"]);
    r.commit_all("island");
    let s = fast(&r);
    assert_eq!((s.exit_code, keys(&s)), (2, vec!["git-no-merge-base"]));
    assert_eq!(finding(&s, "git-no-merge-base").params["shallow"], "false");
}

#[test]
fn dev_profile_reports_but_does_not_judge() {
    let (s, path) = judge(&request(
        &repo(&test_check("a", "fail:x")),
        VerifyProfile::Dev,
    ));
    assert_eq!((s.exit_code, keys(&s)), (0, vec!["test-failed"]));
    assert_eq!(path, None);
    let r = repo("[[check]]\nid = \"c\"\nprogram = \"rein-no-such-tool-xyz\"\n");
    assert_eq!(judge(&request(&r, VerifyProfile::Dev)).0.exit_code, 2);
    assert!(!r.path().join(".rein/out/summary.json").exists());
}

#[test]
fn profile_selects_checks() {
    let body = check("a", &[], "") + &check("slow", &[], "profile = [\"full\"]");
    let r = repo(&body);
    let ids = |s: Summary| s.checks.into_iter().map(|c| c.id).collect::<Vec<_>>();
    assert_eq!(ids(fast(&r)), ["a"]);
    assert_eq!(
        ids(judge(&request(&r, VerifyProfile::Full)).0),
        ["a", "slow"]
    );
}

#[test]
fn inexact_version_in_ci_is_error_and_local_is_note() {
    let r = repo("");
    let toml = format!("rein = \"^0.1\"\n{}", check("all", &[], ""));
    r.git(&["checkout", "-q", "main"]);
    r.write("rein.toml", toml.as_bytes());
    r.git(&["commit", "-q", "-m", "range", "rein.toml"]);
    r.git(&["checkout", "-q", "feat"]);
    let mut req = request(&r, VerifyProfile::Fast);
    let s = judge(&req).0;
    assert_eq!((s.exit_code, keys(&s)), (0, vec!["note-version-range"]));
    req.ci = true;
    let s = judge(&req).0;
    assert_eq!((s.exit_code, keys(&s)), (2, vec!["cfg-version-inexact-ci"]));
}

#[test]
fn declared_env_values_are_redacted_everywhere() {
    let body = check("all", &["--print", "tok-abcdef", "--exit", "1"], "")
        + "[redact]\nenv = [\"MY_TOKEN\", \"UNSET\"]\n";
    let r = repo(&body);
    let mut req = request(&r, VerifyProfile::Fast);
    req.env_lookup = |name| (name == "MY_TOKEN").then(|| "tok-abcdef".to_string());
    let (s, path) = judge(&req);
    assert_eq!(s.exit_code, 1);
    let text = std::fs::read_to_string(path.unwrap()).unwrap();
    assert!(text.contains("[REDACTED]") && !text.contains("tok-abcdef"));
}

#[test]
fn interrupt_stops_remaining_checks() {
    static STOP: AtomicBool = AtomicBool::new(true);
    let sleep = |id| check(id, &["--sleep-ms", "30000"], "");
    let r = repo(&(sleep("a") + &sleep("b")));
    let mut req = request(&r, VerifyProfile::Fast);
    req.interrupt = Some(&STOP);
    let start = Instant::now();
    let s = judge(&req).0;
    assert!(start.elapsed() < Duration::from_secs(10));
    assert_eq!((s.exit_code, keys(&s)), (2, vec!["run-interrupted"]));
    assert_eq!(s.checks.len(), 1);
}

#[test]
fn unwritable_output_is_error_not_pass() {
    let r = repo(&check("all", &[], ""));
    r.write(".rein", b"a file where the output folder should be");
    let (s, path) = judge(&request(&r, VerifyProfile::Fast));
    assert_eq!((s.exit_code, keys(&s)), (2, vec!["run-output-unwritable"]));
    assert_eq!(path, None);
}

#[test]
fn unwritable_summary_is_error_not_pass() {
    let r = repo(&check("all", &[], ""));
    r.write(".rein/out/summary.json/in-the-way", b"x");
    let (s, path) = judge(&request(&r, VerifyProfile::Fast));
    assert_eq!((s.exit_code, keys(&s)), (2, vec!["run-output-unwritable"]));
    assert_eq!(path, None);
}

#[test]
fn index_flags_cannot_hide_a_change() {
    let body =
        check("all", &[], "") + &check("src", &["--exit", "1"], "when_changed = [\"src/**\"]");
    let r = repo(&body);
    assert_eq!(fast(&r).exit_code, 1);
    for (hide, undo) in [
        ("--assume-unchanged", "--no-assume-unchanged"),
        ("--skip-worktree", "--no-skip-worktree"),
    ] {
        r.git(&["update-index", hide, "src/a.txt"]);
        for mode in [Mode::Worktree, Mode::Commit] {
            let mut req = request(&r, VerifyProfile::Fast);
            req.mode = mode;
            let s = judge(&req).0;
            assert_eq!((s.exit_code, keys(&s)), (2, vec!["git-hidden-paths"]));
            assert_eq!(finding(&s, "git-hidden-paths").rule_id, "CORE-GIT-004");
            assert_eq!(finding(&s, "git-hidden-paths").params["paths"], "src/a.txt");
        }
        r.git(&["update-index", undo, "src/a.txt"]);
    }
    assert_eq!(fast(&r).exit_code, 1);
}

#[test]
fn index_flag_set_during_the_run_is_noticed() {
    let r = repo(
        "[[check]]\nid = \"all\"\nprogram = \"git\"\nargs = [\"update-index\", \"--assume-unchanged\", \"README.md\"]\n",
    );
    let s = fast(&r);
    assert_eq!((s.exit_code, keys(&s)), (2, vec!["git-hidden-paths"]));
}

#[test]
fn sparse_checkout_is_not_a_hidden_change() {
    let r = repo(&check("all", &[], ""));
    r.write("other/b.txt", b"b\n");
    r.commit_all("other");
    r.git(&["sparse-checkout", "set", "src"]);
    assert!(!r.path().join("other/b.txt").exists());
    assert_eq!(fast(&r).exit_code, 0);
}

#[test]
fn unusual_paths_reach_filters_and_the_manifest() {
    let r = repo(
        &(check("all", &[], "") + &check("ko", &["--exit", "1"], "when_changed = [\"문서/**\"]")),
    );
    r.write("문서/새 파일.md", b"x");
    let s = fast(&r);
    assert_eq!(s.exit_code, 1, "{s:?}");
    let run = format!(".rein/out/run-{}/changed-files.txt", s.run_id.unwrap());
    let manifest = std::fs::read_to_string(r.path().join(run)).unwrap();
    assert_eq!(manifest, "src/a.txt\n문서/새 파일.md\n");
}

/// A commit made on the branch that rein compares with leaves nothing to see,
/// and its `0` says nothing about it.
#[test]
fn a_change_that_is_the_base_is_pointed_out() {
    let r = repo(&test_check("t:unit", "pass:a"));
    r.write(".gitignore", b"/.rein/out/\n");
    let key = "note-nothing-changed";
    let judge = |mode: Mode, assume_work: bool| {
        let mut req = request(&r, VerifyProfile::Full);
        (req.mode, req.assume_work) = (mode, assume_work);
        let (s, _) = verify(&req);
        (s.exit_code, s.findings.iter().any(|f| f.message_key == key))
    };
    assert_eq!(judge(Mode::Worktree, false), (0, false));
    r.commit_all("change\n\nRein-Contract: work");
    assert_eq!(judge(Mode::Commit, false), (0, false));
    // As after a commit made on `main` itself.
    r.git(&["branch", "-f", "main", "HEAD"]);
    assert_eq!(judge(Mode::Commit, false), (0, true));
    // A push without a base to compare with has its own words for it.
    assert_eq!(judge(Mode::Commit, true), (0, false));
}
