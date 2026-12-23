//! Which policy judges a change: the one of the base branch, unless the
//! change is about nothing but the policy.

mod common;

use common::{TestRepo, fake_tool};
use rein_core::baseline::{BASELINE_FILE, Baseline, CheckTests};
use rein_core::escape_baseline::{ESCAPE_BASELINE_FILE, EscapeBaseline};
use rein_core::git::{Git, RepoPath};
use rein_core::outcome::{Finding, Outcome};
use rein_core::policy::{Policy, PolicyRequest, PolicySource, is_policy_file, load_policy};
use serde_json::{Value, json};

/// A rein.toml whose only check has this ID.
fn toml(check: &str) -> String {
    format!("rein = \"=0.1.0\"\n[[check]]\nid = \"{check}\"\nprogram = \"tool\"\n")
}

/// `main` has rein.toml with the check `old`, CODEOWNERS, a contract and
/// src/a.txt; HEAD is the new branch `feat`.
fn repo() -> TestRepo {
    let r = TestRepo::new();
    r.write("rein.toml", toml("old").as_bytes());
    r.write("CODEOWNERS", b"* @o\n");
    r.write("src/a.txt", b"base\n");
    r.commit_all("setup");
    r.git(&["checkout", "-q", "-b", "feat"]);
    r
}

/// The check `old` ran these tests.
fn baseline(tests: &[&str]) -> Baseline {
    let tests = CheckTests {
        tests: tests.iter().map(|t| t.to_string()).collect(),
        ..CheckTests::default()
    };
    Baseline {
        checks: [("old".to_string(), tests)].into(),
    }
}

fn load(r: &TestRepo) -> (Result<Policy, Finding>, Vec<Finding>) {
    let git = Git::discover(r.path()).unwrap();
    let base_sha = git.rev_parse("main").unwrap().unwrap();
    let merge_base = git.merge_base(&base_sha, "HEAD").unwrap().unwrap();
    let mut findings = vec![];
    let policy = load_policy(
        &PolicyRequest {
            git: &git,
            base_ref: "main",
            base_sha: &base_sha,
            merge_base: &merge_base,
            changes: &git.worktree_changes(&merge_base).unwrap(),
        },
        &mut findings,
    );
    (policy, findings)
}

fn keys(findings: &[Finding]) -> Vec<&str> {
    findings.iter().map(|f| f.message_key.as_str()).collect()
}

/// The policy loads, from `source`, with this check and these findings.
fn assert_policy(r: &TestRepo, source: PolicySource, check: &str, expected: &[&str]) {
    let (policy, findings) = load(r);
    let policy = policy.unwrap_or_else(|f| panic!("{f:?}"));
    assert_eq!(policy.source, source);
    assert_eq!(policy.config.checks[0].id, check);
    assert_eq!(keys(&findings), expected, "{findings:?}");
}

fn error(r: &TestRepo) -> Finding {
    let error = load(r).0.expect_err("the policy must not load");
    assert_eq!(error.effect, Outcome::Error);
    error
}

/// Commits on `main` while `feat` stays where it is.
fn on_main(r: &TestRepo, change: impl Fn()) {
    r.git(&["checkout", "-q", "main"]);
    change();
    r.commit_all("main moved on");
    r.git(&["checkout", "-q", "feat"]);
}

#[test]
fn policy_files_are_known_by_name() {
    let is_policy = |p: &str| is_policy_file(&RepoPath::from_git(p.as_bytes()).unwrap());
    for path in [
        "rein.toml",
        "rules.md",
        "CODEOWNERS",
        ".github/CODEOWNERS",
        "docs/CODEOWNERS",
        ".rein/baseline",
        ".rein/baseline/tests.json",
        ".rein/baseline/escapes.json",
    ] {
        assert!(is_policy(path), "{path}");
    }
    for path in [
        "a/rein.toml",
        "docs/rules.md",
        ".rein/baselines/x",
        ".rein/baseline/evil.rs",
        ".rein/baseline/a/tests.json",
        "src/CODEOWNERS",
    ] {
        assert!(!is_policy(path), "{path}");
    }
}

#[test]
fn unchanged_policy_comes_from_the_base_tip() {
    let r = repo();
    assert_policy(&r, PolicySource::Base, "old", &[]);
    r.write("src/a.txt", b"changed\n");
    assert_policy(&r, PolicySource::Base, "old", &[]);
    let (location, owners) = load(&r).0.unwrap().owners.unwrap();
    assert_eq!(location, "CODEOWNERS");
    assert!(owners.is_owned(&RepoPath::from_git(b"src/a.txt").unwrap()));
}

#[test]
fn base_only_policy_change_is_not_ours() {
    let r = repo();
    r.write("src/a.txt", b"changed\n");
    r.commit_all("work");
    on_main(&r, || r.write("rein.toml", toml("new").as_bytes()));
    assert_policy(&r, PolicySource::Base, "new", &[]);
}

#[test]
fn mixed_change_is_reported_and_judged_by_the_base() {
    for path in [
        "rein.toml",
        "rules.md",
        ".rein/baseline/tests.json",
        "CODEOWNERS",
        ".github/CODEOWNERS",
    ] {
        let r = repo();
        r.write(path, toml("new").as_bytes());
        r.write("src/a.txt", b"changed\n");
        assert_policy(&r, PolicySource::Base, "old", &["pol-mixed"]);
        let finding = &load(&r).1[0];
        assert_eq!(finding.effect, Outcome::Violation);
        assert_eq!(finding.rule_id, "CORE-POL-001");
        assert_eq!(finding.params["policy"], path);
        assert_eq!(finding.params["count"], "1");
        assert_eq!(finding.params["paths"], "src/a.txt");
    }
}

#[test]
fn policy_mixed_with_a_contract_is_mixed_too() {
    let r = repo();
    r.write("rein.toml", toml("new").as_bytes());
    r.write_contract("mine", "kind = \"chore\"\ncovers = [\"**\"]\n");
    assert_policy(&r, PolicySource::Base, "old", &["pol-mixed"]);
}

#[test]
fn policy_only_change_uses_the_new_policy() {
    let r = repo();
    r.write("rein.toml", toml("new").as_bytes());
    r.write(BASELINE_FILE, &baseline(&["s :: x"]).to_bytes());
    assert_policy(&r, PolicySource::Change, "new", &["note-policy-change"]);
    let note = &load(&r).1[0];
    assert_eq!(note.effect, Outcome::Pass);
    assert_eq!(
        note.params["policy"],
        ".rein/baseline/tests.json\nrein.toml"
    );
}

#[test]
fn policy_already_on_base_is_not_a_change() {
    let r = repo();
    r.write("rein.toml", toml("new").as_bytes());
    r.commit_all("policy");
    on_main(&r, || {
        r.git(&["merge", "-q", "--squash", "feat"]);
    });
    assert_policy(&r, PolicySource::Base, "new", &[]);
    r.write("src/a.txt", b"changed\n");
    assert_policy(&r, PolicySource::Base, "new", &[]);
    // And the other way around: merged work does not count as mixed in.
    r.commit_all("work");
    on_main(&r, || r.write("src/a.txt", b"changed\n"));
    r.write("rein.toml", toml("newer").as_bytes());
    assert_policy(&r, PolicySource::Change, "newer", &["note-policy-change"]);
}

#[test]
fn first_rein_toml_is_a_bootstrap() {
    let r = TestRepo::new();
    r.git(&["checkout", "-q", "-b", "feat"]);
    r.write("rein.toml", toml("first").as_bytes());
    assert_policy(&r, PolicySource::Bootstrap, "first", &["note-bootstrap"]);
    r.write("src/a.txt", b"new\n");
    r.write("CODEOWNERS", b"* @o\n");
    assert_policy(&r, PolicySource::Bootstrap, "first", &["note-bootstrap"]);
    assert!(load(&r).0.unwrap().owners.is_some());
}

#[test]
fn no_policy_anywhere_is_an_error() {
    let r = TestRepo::new();
    r.git(&["checkout", "-q", "-b", "feat"]);
    r.write("src/a.txt", b"new\n");
    assert_eq!(error(&r).message_key, "cfg-missing");
}

#[test]
fn broken_base_names_the_way_out() {
    let r = repo();
    on_main(&r, || r.write("rein.toml", b"surprise = 1\n"));
    r.write("src/a.txt", b"changed\n");
    let finding = error(&r);
    assert_eq!(finding.rule_id, "CORE-POL-002");
    assert_eq!(finding.message_key, "pol-base-broken");
    assert_eq!(finding.params["base"], "main");
    assert_eq!(keys(&load(&r).1), ["cfg-invalid"]);
    // A change of nothing but the policy repairs it.
    r.git(&["checkout", "-q", "--", "src/a.txt"]);
    r.git(&["merge", "-q", "--no-edit", "main"]);
    r.write("rein.toml", toml("fixed").as_bytes());
    assert_policy(&r, PolicySource::Change, "fixed", &["note-policy-change"]);
}

#[test]
fn removing_the_policy_is_an_error() {
    let r = repo();
    r.remove("rein.toml");
    assert_eq!(error(&r).message_key, "cfg-missing");
}

#[test]
fn policy_that_git_ignores_is_an_error() {
    let r = TestRepo::new();
    r.write(".gitignore", b"rein.toml\n");
    r.commit_all("ignore");
    r.git(&["checkout", "-q", "-b", "feat"]);
    r.write("rein.toml", toml("mine").as_bytes());
    let finding = error(&r);
    assert_eq!(finding.message_key, "cfg-invalid");
    assert!(finding.params["detail"].contains("ignored"), "{finding:?}");
}

#[cfg(unix)]
#[test]
fn symlinked_policy_is_an_error() {
    use std::os::unix::fs::symlink;
    for (path, key) in [
        ("rein.toml", "cfg-invalid"),
        ("CODEOWNERS", "own-codeowners-invalid"),
    ] {
        let link = |r: &TestRepo| {
            let content = std::fs::read(r.path().join(path)).unwrap();
            r.write("real", &content);
            r.remove(path);
            symlink("real", r.path().join(path)).unwrap();
        };
        // In the change set. `real` was merged before, so only the policy changes.
        let r = repo();
        let content = std::fs::read(r.path().join(path)).unwrap();
        on_main(&r, || r.write("real", &content));
        r.git(&["merge", "-q", "--no-edit", "main"]);
        link(&r);
        assert_eq!(error(&r).message_key, key);
        // On the base branch.
        let r = repo();
        on_main(&r, || link(&r));
        r.write("src/a.txt", b"changed\n");
        assert_eq!(error(&r).message_key, "pol-base-broken");
        assert_eq!(keys(&load(&r).1), [key]);
    }
}

/// A link or a submodule could be filled later without counting as a policy
/// change.
#[test]
fn policy_file_that_is_no_file_is_an_error() {
    let submodule = |r: &TestRepo| {
        let head = r.git(&["rev-parse", "HEAD"]);
        let entry = format!("160000,{},.rein/baseline/tests.json", head.trim());
        std::fs::create_dir_all(r.path().join(".rein/baseline/tests.json")).unwrap();
        r.git(&["update-index", "--add", "--cacheinfo", &entry]);
    };
    assert_not_a_file(".rein/baseline/tests.json", submodule);
    #[cfg(unix)]
    for (path, target) in [
        ("rules.md", "src/a.txt"),
        (".rein/baseline", "../src"),
        (".rein/baseline/tests.json", "../../src/a.txt"),
        (".rein/baseline/escapes.json", "../../src/a.txt"),
        (".rein", "src"),
    ] {
        assert_not_a_file(path, |r| {
            let link = r.path().join(path);
            std::fs::create_dir_all(link.parent().unwrap()).unwrap();
            std::os::unix::fs::symlink(target, link).unwrap();
        });
    }
}

fn assert_not_a_file(path: &str, add: impl Fn(&TestRepo)) {
    // In the change set.
    let r = repo();
    add(&r);
    let finding = error(&r);
    assert_eq!(finding.message_key, "pol-file-unreadable", "{path}");
    assert_eq!(finding.params["file"], path);
    // On the base branch.
    let r = repo();
    r.git(&["checkout", "-q", "main"]);
    add(&r);
    r.git(&["add", "-A"]);
    r.git(&["commit", "-q", "-m", "odd"]);
    r.git(&["checkout", "-q", "-B", "feat"]);
    r.write("src/a.txt", b"changed\n");
    assert_eq!(error(&r).message_key, "pol-base-broken", "{path}");
    assert_eq!(keys(&load(&r).1), ["pol-file-unreadable"], "{path}");
}

#[test]
fn policy_file_left_out_of_a_sparse_checkout_is_an_error() {
    let r = repo();
    r.write(".github/CODEOWNERS", b"/nothing @o\n");
    r.commit_all("a CODEOWNERS that goes first");
    r.git(&["sparse-checkout", "set", "src"]);
    assert!(!r.path().join(".github").exists());
    let finding = error(&r);
    assert_eq!(finding.message_key, "own-codeowners-invalid");
    assert_eq!(finding.params["file"], ".github/CODEOWNERS");
    assert!(finding.params["detail"].contains("sparse"), "{finding:?}");
}

#[test]
fn unreadable_codeowners_is_an_error() {
    let r = repo();
    r.write("CODEOWNERS", b"* @o\n!src/ @o\n");
    let finding = error(&r);
    assert_eq!(finding.rule_id, "CORE-OWN-002");
    assert_eq!(finding.message_key, "own-codeowners-invalid");
    assert_eq!(finding.params["file"], "CODEOWNERS");
    assert!(
        finding.params["detail"].starts_with("line 2: "),
        "{finding:?}"
    );
    // GitHub stops at the first file, so the broken one is not read.
    r.write(".github/CODEOWNERS", b"* @o\n");
    assert_policy(&r, PolicySource::Change, "old", &["note-policy-change"]);
    r.remove(".github/CODEOWNERS");
    // Without a server nobody asks who owns a file.
    let text = format!("{}[enforce]\nserver = false\n", toml("new"));
    r.write("rein.toml", text.as_bytes());
    let expected = ["note-not-enforced", "note-policy-change"];
    assert_policy(&r, PolicySource::Change, "new", &expected);
    assert!(load(&r).0.unwrap().owners.is_none());
}

#[test]
fn hash_depends_on_every_input() {
    let hash = |r: &TestRepo| load(r).0.unwrap().hash;
    let r = repo();
    let base = hash(&r);
    assert!(base.starts_with("sha256:"));
    r.write("src/a.txt", b"changed\n");
    assert_eq!(hash(&r), base);
    r.git(&["checkout", "-q", "--", "src/a.txt"]);
    let mut seen = vec![base];
    let mut check = |r: &TestRepo| {
        let hash = hash(r);
        assert!(!seen.contains(&hash));
        seen.push(hash);
    };
    // The same files, but as a change of the policy.
    r.write("rules.md", b"# Rules\n");
    check(&r);
    r.write("rein.toml", toml("new").as_bytes());
    check(&r);
    r.write("CODEOWNERS", b"* @p\n");
    check(&r);
    r.remove("CODEOWNERS");
    check(&r);
    r.write("docs/CODEOWNERS", b"* @p\n");
    check(&r);
    r.write(ESCAPE_BASELINE_FILE, &escapes(0));
    check(&r);
    r.write(ESCAPE_BASELINE_FILE, &escapes(1));
    check(&r);
}

/// `[[check]]` tables that run the fake tool, by (id, exit code).
/// Both baselines of the policy.
fn baselines(r: &TestRepo) -> (Option<Baseline>, Option<Baseline>) {
    let policy = load(r).0.unwrap_or_else(|f| panic!("{f:?}"));
    (policy.baseline, policy.baseline_before)
}

#[test]
fn baseline_is_read_with_the_policy() {
    let write = |r: &TestRepo, tests: &[&str]| r.write(BASELINE_FILE, &baseline(tests).to_bytes());
    let (one, two) = (baseline(&["s :: x"]), baseline(&["s :: x", "s :: y"]));
    let r = repo();
    assert_eq!(baselines(&r), (None, None));
    let hash = load(&r).0.unwrap().hash;
    on_main(&r, || write(&r, &["s :: x"]));
    assert_eq!(baselines(&r), (Some(one.clone()), None));
    assert_ne!(load(&r).0.unwrap().hash, hash);
    r.git(&["merge", "-q", "--no-edit", "main"]);
    assert_eq!(baselines(&r), (Some(one.clone()), Some(one.clone())));
    on_main(&r, || write(&r, &["s :: x", "s :: y"]));
    assert_eq!(baselines(&r), (Some(two.clone()), Some(one.clone())));
    // Its own baseline does not count, whatever else it changes.
    write(&r, &[]);
    r.write("src/a.txt", b"changed\n");
    assert_eq!(baselines(&r), (Some(two.clone()), Some(one)));
    // Nothing but policy files.
    r.git(&["checkout", "-q", "-f", "-B", "feat", "main"]);
    write(&r, &[]);
    assert_eq!(baselines(&r), (Some(baseline(&[])), Some(two.clone())));
    r.remove(BASELINE_FILE);
    assert_eq!(baselines(&r), (None, Some(two)));

    let r = TestRepo::new();
    r.git(&["checkout", "-q", "-b", "feat"]);
    r.write("rein.toml", toml("old").as_bytes());
    write(&r, &["s :: x"]);
    assert_eq!(baselines(&r), (Some(baseline(&["s :: x"])), None));
}

#[test]
fn broken_baseline_is_an_error() {
    let conflict = b"<<<<<<< HEAD\n{}\n=======\n{}\n>>>>>>> main\n";
    let r = repo();
    r.write(BASELINE_FILE, conflict);
    let finding = error(&r);
    assert_eq!(finding.message_key, "pol-file-unreadable");
    assert_eq!(finding.params["file"], BASELINE_FILE);
    r.remove(BASELINE_FILE);
    on_main(&r, || r.write(BASELINE_FILE, conflict));
    assert_eq!(error(&r).message_key, "pol-base-broken");
    assert_eq!(keys(&load(&r).1), ["pol-file-unreadable"]);
    // And the way out of it.
    r.git(&["checkout", "-q", "-B", "feat", "main"]);
    r.write(BASELINE_FILE, &baseline(&["s :: x"]).to_bytes());
    assert_eq!(baselines(&r), (Some(baseline(&["s :: x"])), None));
}

/// A baseline that accepts `n` suppressed results of `lint`.
fn escape_baseline(n: usize) -> EscapeBaseline {
    let ids = (1..=n).map(|i| format!("a.py :: R-{i} 0123456789ab"));
    EscapeBaseline {
        checks: [("lint".to_string(), ids.collect())].into(),
        markers: None,
    }
}

fn escapes(n: usize) -> Vec<u8> {
    escape_baseline(n).to_bytes()
}

#[test]
fn escape_baseline_is_read_with_the_policy() {
    let read = |r: &TestRepo| {
        let policy = load(r).0.unwrap_or_else(|f| panic!("{f:?}"));
        let count = |b: Option<EscapeBaseline>| b.map(|b| b.checks["lint"].len());
        (count(policy.escapes), count(policy.escapes_before))
    };
    let r = repo();
    assert_eq!(read(&r), (None, None));
    on_main(&r, || r.write(ESCAPE_BASELINE_FILE, &escapes(2)));
    assert_eq!(read(&r), (Some(2), None));
    r.git(&["merge", "-q", "--no-edit", "main"]);
    on_main(&r, || r.write(ESCAPE_BASELINE_FILE, &escapes(1)));
    assert_eq!(read(&r), (Some(1), Some(2)));
    // Its own does not count, whatever else it changes.
    r.write(ESCAPE_BASELINE_FILE, &escapes(3));
    r.write("src/a.txt", b"changed\n");
    assert_eq!(read(&r), (Some(1), Some(2)));
    // Nothing but policy files.
    r.git(&["checkout", "-q", "-f", "-B", "feat", "main"]);
    r.write(ESCAPE_BASELINE_FILE, &escapes(3));
    assert_policy(&r, PolicySource::Change, "old", &["note-policy-change"]);
    assert_eq!(read(&r), (Some(3), Some(1)));
    r.remove(ESCAPE_BASELINE_FILE);
    assert_eq!(read(&r), (None, Some(1)));
}

#[test]
fn broken_escape_baseline_is_an_error() {
    let conflict = b"<<<<<<< HEAD\n{}\n=======\n{}\n>>>>>>> main\n";
    let r = repo();
    r.write(ESCAPE_BASELINE_FILE, conflict);
    let finding = error(&r);
    assert_eq!(finding.message_key, "pol-file-unreadable");
    assert_eq!(finding.params["file"], ESCAPE_BASELINE_FILE);
    r.remove(ESCAPE_BASELINE_FILE);
    on_main(&r, || r.write(ESCAPE_BASELINE_FILE, &escapes(2)));
    on_main(&r, || r.write(ESCAPE_BASELINE_FILE, conflict));
    assert_eq!(error(&r).message_key, "pol-base-broken");
    // The way out of it is still measured by what was accepted before.
    r.git(&["checkout", "-q", "-B", "feat", "main"]);
    r.remove(ESCAPE_BASELINE_FILE);
    let policy = load(&r).0.unwrap();
    assert_eq!(policy.escapes, None);
    assert_eq!(policy.escapes_before, Some(escape_baseline(2)));
    // A clone with depth 1 cannot know.
    let tip = r.git(&["rev-parse", "main"]);
    let shallow = r.path().join(".git/shallow");
    std::fs::write(shallow, tip.trim().to_owned() + "\n").unwrap();
    let finding = error(&r);
    assert_eq!(finding.message_key, "pol-baseline-shallow");
    assert_eq!(finding.params["file"], ESCAPE_BASELINE_FILE);
}

#[test]
fn an_escape_baseline_does_not_mix_with_other_files() {
    let r = judged_repo(&checks(&[("a", "0")]));
    r.write("src/a.txt", b"changed\n");
    r.write(ESCAPE_BASELINE_FILE, &EscapeBaseline::default().to_bytes());
    let (code, s) = verify(&r, "fast");
    assert_eq!((code, found(&s)), (1, vec!["pol-mixed"]));
}

#[test]
fn other_files_beside_the_baseline_are_no_policy() {
    let r = judged_repo(&checks(&[("a", "0")]));
    r.git(&["checkout", "-q", "-B", "feat", "main"]);
    r.write(".rein/baseline/evil.rs", b"fn main() {}\n");
    let (code, s) = verify(&r, "fast");
    assert_eq!((code, found(&s)), (1, vec!["con-no-contract"]));
    r.write("rules.md", b"# Rules\n");
    let (code, s) = verify(&r, "fast");
    assert_eq!((code, found(&s)), (1, vec!["pol-mixed", "con-no-contract"]));
}

fn checks(list: &[(&str, &str)]) -> String {
    let check = |(id, exit): &(&str, &str)| {
        format!(
            "[[check]]\nid = \"{id}\"\nprogram = '{}'\nargs = ['--exit', '{exit}']\n",
            fake_tool()
        )
    };
    list.iter().map(check).collect()
}

/// `main` with these checks and a contract that covers everything, which
/// the branch `feat` is linked to. Only the policy can get in the way.
fn judged_repo(body: &str) -> TestRepo {
    let r = TestRepo::new();
    r.write_rein_toml(body);
    r.write("src/a.txt", b"base\n");
    r.write_contract("work", "kind = \"chore\"\ncovers = [\"**\"]\n");
    r.commit_all("setup");
    r.git(&["checkout", "-q", "-b", "feat"]);
    r.link_contract("work");
    r
}

fn verify(r: &TestRepo, profile: &str) -> (i32, Value) {
    let out = r.rein(&["verify", profile, "--format", "json"]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    let summary: Value =
        serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("{e}: {stderr}"));
    let schema = serde_json::from_str(rein_core::summary::SUMMARY_SCHEMA).unwrap();
    let validator = jsonschema::draft202012::new(&schema).unwrap();
    let errors: Vec<String> = validator
        .iter_errors(&summary)
        .map(|e| format!("{e} at {}", e.instance_path()))
        .collect();
    assert!(errors.is_empty(), "{errors:#?}\n{summary:#}");
    (out.status.code().unwrap(), summary)
}

/// Without the notes that every linked contract or edited policy brings.
fn found(s: &Value) -> Vec<&str> {
    let usual = [
        "note-chore-contract",
        "note-broad-covers",
        "note-human-review",
        "note-skip-marker-unsupported",
    ];
    let findings = s["findings"].as_array().unwrap().iter();
    let keys = findings.map(|f| f["message_key"].as_str().unwrap());
    keys.filter(|k| !usual.contains(k)).collect()
}

fn finding<'a>(s: &'a Value, key: &str) -> &'a Value {
    let mut findings = s["findings"].as_array().unwrap().iter();
    findings
        .find(|f| f["message_key"] == key)
        .unwrap_or_else(|| panic!("no {key} in {:#}", s["findings"]))
}

fn check_results(s: &Value) -> Vec<(&str, &str)> {
    let checks = s["checks"].as_array().unwrap().iter();
    checks
        .map(|c| (c["id"].as_str().unwrap(), c["status"].as_str().unwrap()))
        .collect()
}

/// The tests that rein's own contract `policy-inputs` is judged by.
mod policy_inputs {
    use super::*;

    #[test]
    fn ac_010_a_change_cannot_loosen_its_own_policy() {
        let strict = checks(&[("strict", "1"), ("easy", "0")]);
        let tolerant = strict.replacen(
            "--exit', '1']",
            "--exit', '1']\nexit = { pass = [0, 1] }",
            1,
        );
        assert_ne!(tolerant, strict);
        for loosened in [checks(&[("easy", "0")]), tolerant] {
            let r = judged_repo(&strict);
            r.write("src/a.txt", b"changed\n");
            r.write_rein_toml(&loosened);
            for commit in [false, true] {
                if commit {
                    r.commit_all("loosen");
                }
                let (code, s) = verify(&r, "fast");
                assert_eq!(code, 1);
                assert_eq!(check_results(&s), [("strict", "fail"), ("easy", "pass")]);
                assert_eq!(s["policy_source"], "base");
                assert_eq!(found(&s), ["pol-mixed", "check-failed"]);
            }
        }
    }

    #[test]
    fn ac_011_policy_and_other_files_do_not_mix() {
        let r = judged_repo(&checks(&[("a", "0")]));
        r.write("src/a.txt", b"changed\n");
        assert_eq!(verify(&r, "fast").0, 0);
        r.write(BASELINE_FILE, &Baseline::default().to_bytes());
        let (code, s) = verify(&r, "fast");
        assert_eq!((code, found(&s)), (1, vec!["pol-mixed"]));
        assert_eq!(s["findings"][0]["params"]["paths"], "src/a.txt");
        r.git(&["checkout", "-q", "--", "src/a.txt"]);
        assert_eq!(verify(&r, "fast").0, 0);
    }

    #[test]
    fn ac_012_policy_only_change_is_judged_by_the_new_policy() {
        let r = judged_repo(&checks(&[("old", "1")]));
        // No check runs, not even the failing one: they judge code.
        r.write_rein_toml(&checks(&[("new", "1")]));
        let (code, s) = verify(&r, "full");
        assert_eq!((code, found(&s)), (0, vec!["note-policy-change"]));
        assert_eq!(s["checks"], json!([]));
        assert_eq!(s["policy_source"], "change");
        // `dev` tries the new checks.
        let (_, s) = verify(&r, "dev");
        assert_eq!(check_results(&s), [("new", "fail")]);

        for (body, key) in [
            (
                "[[check]]\nid = \"x\"\nprogram = \"rein-no-such-tool\"\n",
                "run-program-not-found",
            ),
            (
                "[[check]]\nid = \"x\"\nprogram = \"git\"\ncwd = \"nowhere\"\n",
                "run-spawn-failed",
            ),
            ("", "cfg-no-required-check"),
            ("surprise = 1\n", "cfg-invalid"),
        ] {
            r.write_rein_toml(body);
            let (code, s) = verify(&r, "fast");
            assert_eq!(code, 2, "{body}");
            assert!(found(&s).contains(&key), "{:?}", found(&s));
        }
        let text = checks(&[("a", "0")]);
        r.write("rein.toml", format!("rein = \"=9.9.9\"\n{text}").as_bytes());
        let (code, s) = verify(&r, "fast");
        assert_eq!(code, 2);
        assert!(found(&s).contains(&"cfg-version-unmet"));
    }

    #[test]
    fn ac_013_broken_base_policy_can_be_repaired() {
        let r = judged_repo(&checks(&[("a", "0")]));
        r.git(&["checkout", "-q", "main"]);
        r.write_rein_toml("surprise = 1\n");
        r.commit_all("break the policy");
        r.git(&["checkout", "-q", "feat"]);
        r.write("src/a.txt", b"changed\n");
        let (code, s) = verify(&r, "fast");
        assert_eq!(
            (code, found(&s)),
            (2, vec!["cfg-invalid", "pol-base-broken"])
        );
        r.git(&["checkout", "-q", "main"]);
        r.git(&["checkout", "-q", "-b", "repair"]);
        r.git(&["checkout", "-q", "--", "src/a.txt"]);
        r.write_rein_toml(&checks(&[("a", "0")]));
        let (code, s) = verify(&r, "fast");
        assert_eq!((code, found(&s)), (0, vec!["note-policy-change"]));
    }

    #[test]
    fn ac_014_bootstrap_runs_the_checks_without_a_contract() {
        for (exit, expected, keys) in [
            ("0", 0, vec!["note-bootstrap"]),
            ("1", 1, vec!["note-bootstrap", "check-failed"]),
        ] {
            let r = TestRepo::new();
            r.git(&["checkout", "-q", "-b", "feat"]);
            r.write_rein_toml(&checks(&[("a", exit)]));
            r.write("src/a.txt", b"new\n");
            let (code, s) = verify(&r, "fast");
            assert_eq!((code, found(&s)), (expected, keys));
            assert_eq!(s["policy_source"], "bootstrap");
            assert_eq!(s["contracts"], json!([]));
            // The owners belong into this very change, not into the next one.
            r.remove("CODEOWNERS");
            let (code, s) = verify(&r, "fast");
            assert_eq!(code, 1);
            assert!(found(&s).contains(&"own-no-codeowners-yet"), "{s:#}");
        }
    }

    #[test]
    fn ac_015_human_files_need_an_owner() {
        let owned_by = |codeowners: Option<&str>| {
            let r = judged_repo(&checks(&[("a", "0")]));
            r.git(&["checkout", "-q", "main"]);
            match codeowners {
                Some(text) => r.write("CODEOWNERS", text.as_bytes()),
                None => r.remove("CODEOWNERS"),
            }
            r.commit_all("owners");
            r.git(&["checkout", "-q", "feat"]);
            r.git(&["merge", "-q", "--no-edit", "main"]);
            r.write("src/a.txt", b"changed\n");
            r
        };
        let r = owned_by(None);
        let (code, s) = verify(&r, "fast");
        assert_eq!((code, found(&s)), (1, vec!["own-no-codeowners"]));
        let f = finding(&s, "own-no-codeowners");
        assert_eq!(f["rule_id"], "CORE-OWN-001");
        assert_eq!(f["params"]["count"], "3");
        // The change itself cannot name the owner.
        r.write("CODEOWNERS", b"* @o\n");
        assert_eq!(
            found(&verify(&r, "fast").1),
            ["pol-mixed", "own-no-codeowners"]
        );

        let r = owned_by(Some("* @o\n/contracts/\n"));
        let (code, s) = verify(&r, "fast");
        assert_eq!((code, found(&s)), (1, vec!["own-unowned"]));
        let f = finding(&s, "own-unowned");
        assert_eq!(f["params"]["file"], "CODEOWNERS");
        assert_eq!(
            f["params"]["paths"],
            "contracts/work/acceptance.toml\ncontracts/work/spec.md"
        );

        let r = owned_by(Some("/rein.toml @o\n/CODEOWNERS @o\n/contracts/ @o\n"));
        assert_eq!(verify(&r, "fast").0, 0);
        r.write(".claude/settings.json", b"{}");
        let (code, s) = verify(&r, "fast");
        assert_eq!((code, found(&s)), (1, vec!["own-unowned"]));
        let f = finding(&s, "own-unowned");
        assert_eq!(f["params"]["paths"], ".claude/settings.json");
    }

    #[test]
    fn ac_016_changed_human_files_are_listed() {
        let script = "[[check]]\nid = \"s\"\nprogram = \"./tools/../tools/check.sh\"\n\
                      when_changed = [\"never\"]\n[ownership]\nhuman = [\"pytest.ini\"]\n";
        let r = judged_repo(&(checks(&[("a", "0")]) + script));
        r.write(".github/x", b"x\n");
        r.commit_all("x");
        r.git(&["checkout", "-q", "-B", "main"]);
        r.git(&["checkout", "-q", "-B", "feat"]);
        r.link_contract("work");
        r.write("src/a.txt", b"changed\n");
        let (code, s) = verify(&r, "fast");
        assert_eq!(code, 0);
        let findings = s["findings"].as_array().unwrap().iter();
        assert!(
            findings
                .clone()
                .all(|f| f["message_key"] != "note-human-review")
        );

        r.remove(".github/x");
        r.write("pytest.ini", b"x\n");
        r.write("tools/check.sh", b"x\n");
        r.write("tools/other.sh", b"x\n");
        r.write_contract("new", "kind = \"chore\"\ncovers = [\"src/a.txt\"]\n");
        let (code, s) = verify(&r, "fast");
        assert_eq!(code, 0, "{s:#}");
        let f = finding(&s, "note-human-review");
        assert_eq!(f["rule_id"], "CORE-NOTE-008");
        assert_eq!(f["params"]["count"], "5");
        assert_eq!(
            f["params"]["paths"],
            ".github/x\ncontracts/new/acceptance.toml\ncontracts/new/spec.md\n\
             pytest.ini\ntools/check.sh"
        );
    }

    #[test]
    fn ac_017_missing_enforcement_is_said_first() {
        let r = judged_repo(&(checks(&[("a", "0")]) + "[enforce]\nserver = false\n"));
        r.git(&["checkout", "-q", "main"]);
        r.remove("CODEOWNERS");
        r.commit_all("no owners");
        r.git(&["checkout", "-q", "feat"]);
        r.git(&["merge", "-q", "--no-edit", "main"]);
        r.write("src/a.txt", b"changed\n");
        r.write("rules.md", b"# Rules\n");
        let (code, s) = verify(&r, "fast");
        assert_eq!(
            (code, found(&s)),
            (1, vec!["note-not-enforced", "pol-mixed"])
        );
        r.remove("rules.md");
        let (code, s) = verify(&r, "fast");
        assert_eq!((code, found(&s)), (0, vec!["note-not-enforced"]));
        assert_eq!(s["findings"][0]["message_key"], "note-not-enforced");
        assert_eq!(s["findings"][0]["rule_id"], "CORE-NOTE-009");
    }

    #[test]
    fn ac_019_policy_change_behind_the_base_is_undecidable() {
        let a = checks(&[("a", "0")]);
        let unenforced = format!("{a}[enforce]\nserver = false\n");
        let human = format!("{a}[ownership]\nhuman = [\"src/**\"]\n");
        let commented = format!("{a}# note\n");
        let not_src = "* @o\n/src/\n";
        // The policy before, then what the branch and the base do to it.
        for (before, on_branch, on_base, missing) in [
            (
                &unenforced,
                ("CODEOWNERS", "/src/ @o\n"),
                ("rein.toml", &*a),
                "rein.toml",
            ),
            (
                &a,
                ("CODEOWNERS", not_src),
                ("rein.toml", &*human),
                "rein.toml",
            ),
            (
                &a,
                ("rein.toml", &*commented),
                ("CODEOWNERS", ""),
                "CODEOWNERS",
            ),
            (
                &a,
                ("CODEOWNERS", FEW_OWNERS),
                (".claude/x", "x"),
                ".claude/x",
            ),
        ] {
            let r = judged_repo(before);
            let write = |(path, text): (&str, &str)| match path {
                "rein.toml" => {
                    let owners = std::fs::read(r.path().join("CODEOWNERS")).unwrap();
                    r.write_rein_toml(text);
                    r.write("CODEOWNERS", &owners);
                }
                _ => r.write(path, text.as_bytes()),
            };
            write(on_branch);
            r.commit_all("policy");
            on_main(&r, || write(on_base));
            let (code, s) = verify(&r, "fast");
            let f = finding(&s, "pol-behind-base");
            assert_eq!(f["rule_id"], "CORE-POL-003");
            assert_eq!(f["params"]["paths"], missing);
            assert_eq!(code, 3, "{missing}");
            r.git(&["merge", "-q", "--no-edit", "main"]);
            let (code, s) = verify(&r, "fast");
            assert_eq!(code, 1, "{missing}: {s:#}");
            assert_eq!(found(&s), ["note-policy-change", "own-unowned"]);
        }
        // Whoever is behind in other files only is judged as usual.
        let r = judged_repo(&a);
        r.write("CODEOWNERS", FEW_OWNERS.as_bytes());
        r.commit_all("policy");
        on_main(&r, || r.write("src/a.txt", b"moved on\n"));
        let (code, s) = verify(&r, "fast");
        assert_eq!((code, found(&s)), (0, vec!["note-policy-change"]));
    }
}

#[test]
fn status_reads_the_same_policy() {
    let r = judged_repo(&checks(&[("a", "0")]));
    let status = || -> Value {
        let out = r.rein(&["contract", "status", "--format", "json"]);
        assert_eq!(out.status.code(), Some(0));
        serde_json::from_slice(&out.stdout).unwrap()
    };
    // Judged by the base, by the base with a violation, and by the change.
    r.write("src/a.txt", b"changed\n");
    let (_, s) = verify(&r, "fast");
    assert_eq!(status()["evidence"]["run_id"], s["run_id"]);
    r.write_rein_toml(&checks(&[("b", "0")]));
    let (_, s) = verify(&r, "fast");
    let now = status();
    assert_eq!(now["evidence"]["run_id"], s["run_id"]);
    assert!(found(&now).contains(&"pol-mixed"), "{now:#}");
    r.git(&["checkout", "-q", "--", "src/a.txt"]);
    let (_, s) = verify(&r, "fast");
    let now = status();
    assert_eq!(now["evidence"]["run_id"], s["run_id"]);
    assert_eq!(found(&now), ["note-policy-change"]);
}

#[test]
fn policy_change_during_the_run_is_undecidable() {
    let touch = checks(&[("a", "0")]).replace("'--exit', '0'", "'--touch', 'rein.toml'");
    let r = judged_repo(&touch);
    r.write("src/a.txt", b"changed\n");
    let (code, s) = verify(&r, "fast");
    assert_eq!((code, found(&s)), (3, vec!["run-source-changed"]));
}

#[test]
fn status_lists_human_files_too() {
    let r = judged_repo(&checks(&[("a", "0")]));
    r.write(".claude/settings.json", b"{}");
    let out = r.rein(&["contract", "status", "--format", "json"]);
    let status: Value = serde_json::from_slice(&out.stdout).unwrap();
    let f = finding(&status, "note-human-review");
    assert_eq!(f["params"]["paths"], ".claude/settings.json");
}

/// Names an owner for what every judged repository has, and nothing else.
const FEW_OWNERS: &str = "/rein.toml @o\n/CODEOWNERS @o\n/contracts/ @o\n";

/// `judged_repo` whose base has this CODEOWNERS and whatever `setup` adds.
fn repo_with(body: &str, codeowners: &str, setup: impl Fn(&TestRepo)) -> TestRepo {
    let r = judged_repo(body);
    r.git(&["checkout", "-q", "main"]);
    r.write("CODEOWNERS", codeowners.as_bytes());
    setup(&r);
    r.commit_all("more");
    r.git(&["checkout", "-q", "-B", "feat"]);
    r.link_contract("work");
    r
}

#[test]
fn bootstrap_must_not_miss_what_the_base_changed() {
    let r = TestRepo::new();
    r.write("CODEOWNERS", b"* @o\n");
    r.commit_all("owners");
    r.git(&["checkout", "-q", "-b", "feat"]);
    r.write_rein_toml(&checks(&[("a", "0")]));
    r.write("CODEOWNERS", b"* @o\n");
    r.commit_all("rein");
    assert_eq!(verify(&r, "fast").0, 0);
    on_main(&r, || r.write("CODEOWNERS", b"/src/ @o\n"));
    let (code, s) = verify(&r, "fast");
    assert_eq!(code, 3);
    assert_eq!(found(&s), ["note-bootstrap", "pol-behind-base"]);
}

#[test]
fn human_folders_count_in_any_letter_case() {
    let r = repo_with(&checks(&[("a", "0")]), FEW_OWNERS, |_| {});
    r.write(".Claude/settings.json", b"{}");
    let (code, s) = verify(&r, "fast");
    assert_eq!((code, found(&s)), (1, vec!["own-unowned"]));
    let f = finding(&s, "note-human-review");
    assert_eq!(f["params"]["paths"], ".Claude/settings.json");
}

#[cfg(unix)]
#[test]
fn links_at_human_paths_make_their_targets_human() {
    use std::os::unix::fs::symlink;
    let body = checks(&[("a", "0")]) + "[ownership]\nhuman = [\"ops/**\"]\n";
    for (link, target, file) in [
        (".claude", "tools", "tools/settings.json"),
        (".claude/skills", "../tools", "tools/x/y.md"),
        (".codex/config", "../tools/c", "tools/c"),
        ("ops", "./tools", "tools/run"),
    ] {
        let add_link = |r: &TestRepo| {
            let link = r.path().join(link);
            std::fs::create_dir_all(link.parent().unwrap()).unwrap();
            symlink(target, link).unwrap();
        };
        // A new link, without an owner.
        let r = repo_with(&body, FEW_OWNERS, |_| {});
        add_link(&r);
        r.write(file, b"x\n");
        let (code, s) = verify(&r, "fast");
        assert_eq!((code, found(&s)), (1, vec!["own-unowned"]), "{link}");
        let paths = format!("{link}\n{file}");
        assert_eq!(finding(&s, "own-unowned")["params"]["paths"], paths);
        assert_eq!(finding(&s, "note-human-review")["params"]["paths"], paths);
        // An edit behind a merged one.
        let r = repo_with(&body, "* @o\n", |r| {
            add_link(r);
            r.write(file, b"x\n");
        });
        r.write(file, b"y\n");
        let (code, s) = verify(&r, "fast");
        assert_eq!((code, found(&s)), (0, vec![]), "{link}");
        assert_eq!(finding(&s, "note-human-review")["params"]["paths"], file);
    }
}

/// A check that never runs here but that names this program.
fn check_with_program(program: &str) -> String {
    let rest = "when_changed = [\"never\"]\n";
    checks(&[("a", "0")]) + &format!("[[check]]\nid = \"s\"\nprogram = \"{program}\"\n{rest}")
}

#[cfg(unix)]
#[test]
fn program_behind_links_is_human() {
    use std::os::unix::fs::symlink;
    let r = repo_with(&check_with_program("./bin/check"), "* @o\n", |r| {
        // bin -> tools, tools/check -> ../scripts/c -> d
        std::fs::create_dir_all(r.path().join("tools")).unwrap();
        r.write("scripts/d", b"x\n");
        symlink("tools", r.path().join("bin")).unwrap();
        symlink("../scripts/c", r.path().join("tools/check")).unwrap();
        symlink("d", r.path().join("scripts/c")).unwrap();
        // Going around in circles, or out of the repository, ends too.
        symlink(".claude/loop/x", r.path().join("loop")).unwrap();
        std::fs::create_dir_all(r.path().join(".claude")).unwrap();
        symlink("../.claude/loop/x", r.path().join(".claude/loop")).unwrap();
        symlink("../../elsewhere", r.path().join(".claude/out")).unwrap();
    });
    r.write("scripts/d", b"y\n");
    r.write("scripts/other", b"y\n");
    let (code, s) = verify(&r, "fast");
    assert_eq!(code, 0, "{s:#}");
    let f = finding(&s, "note-human-review");
    assert_eq!(f["params"]["paths"], "scripts/d");
}

#[test]
fn program_in_a_submodule_makes_the_submodule_human() {
    let point_at = |r: &TestRepo, commit: &str| {
        let entry = format!("160000,{commit},sub");
        std::fs::create_dir_all(r.path().join("sub")).unwrap();
        r.git(&["update-index", "--add", "--cacheinfo", &entry]);
    };
    let r = judged_repo(&check_with_program("./sub/check"));
    r.git(&["checkout", "-q", "main"]);
    let first = r.git(&["rev-parse", "HEAD~1"]);
    let second = r.git(&["rev-parse", "HEAD"]);
    point_at(&r, first.trim());
    r.git(&["commit", "-q", "-m", "submodule"]);
    r.git(&["checkout", "-q", "-B", "feat"]);
    r.link_contract("work");
    point_at(&r, second.trim());
    let (code, s) = verify(&r, "fast");
    assert_eq!(code, 0, "{s:#}");
    assert_eq!(finding(&s, "note-human-review")["params"]["paths"], "sub");
}

#[test]
fn sparse_checkout_hides_no_human_file() {
    let r = repo_with(&checks(&[("a", "0")]), FEW_OWNERS, |_| {});
    r.write(".github/workflows/n.yml", b"x\n");
    r.commit_all("workflow");
    r.git(&["sparse-checkout", "set", "src"]);
    let (code, s) = verify(&r, "fast");
    assert_eq!((code, found(&s)), (1, vec!["own-unowned"]));
    let f = finding(&s, "own-unowned");
    assert_eq!(f["params"]["paths"], ".github/workflows/n.yml");
}

/// `full` is what a server runs, so `fast` must not wave through a policy
/// that `full` cannot work with.
#[test]
fn fast_notices_that_the_new_policy_leaves_full_without_a_check() {
    let fast_only = format!("{}profile = [\"fast\"]\n", checks(&[("a", "0")]));
    let change = judged_repo(&checks(&[("a", "0")]));
    change.write_rein_toml(&fast_only);
    let bootstrap = TestRepo::new();
    bootstrap.git(&["checkout", "-q", "-b", "feat"]);
    bootstrap.write_rein_toml(&fast_only);
    for r in [change, bootstrap] {
        let (code, s) = verify(&r, "fast");
        assert_eq!(code, 2, "{s:#}");
        let finding = finding(&s, "cfg-no-required-check");
        assert_eq!(finding["params"]["profile"], "full");
        // A policy without `fast` is fine: nobody has to use it.
        r.write_rein_toml(&fast_only.replace("fast", "full"));
        assert_eq!(verify(&r, "full").0, 0);
    }
}
