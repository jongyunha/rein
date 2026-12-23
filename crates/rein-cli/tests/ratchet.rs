//! Skipped and vanished tests, end to end through the `rein` binary.

mod common;

use common::{TestRepo, fake_tool};
use rein_core::baseline::{BASELINE_FILE, Baseline, CheckTests};
use serde_json::{Value, json};

/// Test checks that report what `<id>.txt` in the change says.
fn checks(ids: &[&str]) -> String {
    let check = |id: &&str| {
        let junit = "{junit_dir}/r.xml";
        format!(
            "[[check]]\nid = \"{id}\"\nprogram = '{}'\nkind = \"test\"\n\
             args = ['--junit', '{junit}', '--cases-from', '{id}.txt']\n\
             results = {{ junit = \"{junit}\" }}\n",
            fake_tool()
        )
    };
    ids.iter().map(check).collect()
}

fn waiver(rule: &str, check: &str, test: &str, expires: &str) -> String {
    format!(
        "[[waiver]]\nrule = \"{rule}\"\ncheck = \"{check}\"\ntests = [\"{test}\"]\n\
         reason = \"no license server\"\nexpires = \"{expires}\"\napproved_by = \"lead\"\n"
    )
}

const FAR: &str = "9999-12-31";

fn set(tests: &[&str]) -> std::collections::BTreeSet<String> {
    tests.iter().map(|t| t.to_string()).collect()
}

fn baseline(checks: &[(&str, &[&str], &[&str])]) -> Vec<u8> {
    let entry = |(id, tests, skipped): &(&str, &[&str], &[&str])| {
        let (tests, skipped) = (set(tests), set(skipped));
        (id.to_string(), CheckTests { tests, skipped })
    };
    let checks = checks.iter().map(entry).collect();
    Baseline { checks }.to_bytes()
}

/// Ten tests that run and one that may be skipped.
const CASES: &str = "pass:a,pass:b,pass:c,pass:d,pass:e,pass:f,pass:g,pass:h,pass:i,pass:j,skip:z";

/// `main` has the checks `t` and `u`, the baseline of both, and the contracts
/// `work` and `tidy`, which cover everything. HEAD is `feat`, linked to
/// `work`.
fn repo_with(extra: &str) -> TestRepo {
    let r = TestRepo::new();
    r.write_rein_toml(&(checks(&["t", "u"]) + extra));
    r.write("t.txt", CASES.as_bytes());
    r.write("u.txt", b"pass:a");
    let of = |n: &str| format!("fake :: {n}");
    let ran: Vec<String> = ('a'..='j').map(|c| of(&c.to_string())).collect();
    let ran: Vec<&str> = ran.iter().map(String::as_str).collect();
    let both: [(&str, &[&str], &[&str]); 2] =
        [("t", &ran, &["fake :: z"]), ("u", &["fake :: a"], &[])];
    r.write(BASELINE_FILE, &baseline(&both));
    let feature = "kind = \"feature\"\ncovers = [\"**\"]\n[[criterion]]\nid = \"AC-001\"\n\
                   kind = \"ensures\"\ntext = \"works\"\nverify = \"manual\"\n";
    r.write_contract("work", feature);
    r.write_contract("tidy", "kind = \"chore\"\ncovers = [\"**\"]\n");
    r.commit_all("setup");
    r.git(&["checkout", "-q", "-b", "feat"]);
    r.link_contract("work");
    r
}

fn repo() -> TestRepo {
    repo_with("")
}

fn verify(r: &TestRepo) -> (i32, Value) {
    let out = r.rein(&["verify", "fast", "--format", "json"]);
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

/// Without the notes that the contracts and the accepted debt always bring.
fn found(s: &Value) -> Vec<&str> {
    let usual = [
        "note-chore-contract",
        "note-broad-covers",
        "note-manual-criterion",
        "note-human-review",
        "note-debt",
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

fn escapes(r: &TestRepo) -> (i32, Value) {
    let out = r.rein(&["escapes", "--format", "json"]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    let shown = serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("{e}: {stderr}"));
    (out.status.code().unwrap(), shown)
}

/// The exit code, what was updated (null on failure) and stderr.
fn update(r: &TestRepo, args: &[&str]) -> (i32, Value, String) {
    let command = ["escapes", "--update-baseline", "--format", "json"];
    let out = r.rein(&[&command[..], args].concat());
    let updates = serde_json::from_slice(&out.stdout).unwrap_or(Value::Null);
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    (out.status.code().unwrap(), updates, stderr)
}

/// The verdict once check `t` reports `cases`.
fn with_cases(r: &TestRepo, cases: &str) -> (i32, Value) {
    r.write("t.txt", cases.as_bytes());
    verify(r)
}

/// The tests that rein's own contract `test-ratchet` is judged by.
mod test_ratchet {
    use super::*;

    #[test]
    fn ac_020_new_skips_are_violations() {
        let r = repo();
        r.write("other.txt", b"x");
        let (code, s) = verify(&r);
        assert_eq!((code, found(&s)), (0, vec![]));
        for (cases, tests) in [
            (CASES.replace("pass:c", "skip:c"), "fake :: c"),
            (format!("{CASES},skip:new"), "fake :: new"),
            // One revived, another skipped.
            (
                CASES
                    .replace("skip:z", "pass:z")
                    .replace("pass:c", "skip:c"),
                "fake :: c",
            ),
        ] {
            let (code, s) = with_cases(&r, &cases);
            assert_eq!((code, found(&s)), (1, vec!["test-skipped"]), "{cases}");
            let finding = finding(&s, "test-skipped");
            assert_eq!(finding["rule_id"], "CORE-TEST-003");
            assert_eq!(finding["check_id"], "t");
            assert_eq!(finding["params"]["tests"], tests);
        }
    }

    #[test]
    fn ac_021_losing_many_tests_is_a_violation() {
        let r = repo();
        let (code, s) = with_cases(&r, &CASES.replace("pass:a,pass:b,", ""));
        assert_eq!((code, found(&s)), (0, vec!["note-tests-gone"]));
        let note = finding(&s, "note-tests-gone");
        assert_eq!(note["params"]["tests"], "fake :: a\nfake :: b");
        let (code, s) = with_cases(&r, &CASES.replace("pass:a,pass:b,pass:c,", ""));
        assert_eq!((code, found(&s)), (1, vec!["test-gone"]));
        let params = &finding(&s, "test-gone")["params"];
        assert_eq!(params["tests"], "fake :: a\nfake :: b\nfake :: c");
        assert_eq!(
            (&params["count"], &params["total"]),
            (&json!("3"), &json!("10"))
        );
    }

    #[test]
    fn ac_022_moving_and_renaming_is_fine() {
        let r = repo();
        // Even the skipped one may move.
        let moved = CASES.replace(':', ":other@");
        let (code, s) = with_cases(&r, &moved);
        assert_eq!((code, found(&s)), (0, vec![]));
        for (from, to) in [
            ("pass:a,pass:b,pass:c", "pass:a2,pass:b2,pass:c2"),
            ("pass:a,", "pass:a[1],pass:a[2],pass:a[3],"),
        ] {
            let (code, s) = with_cases(&r, &CASES.replace(from, to));
            let expected = vec!["note-tests-gone", "note-baseline-old"];
            assert_eq!((code, found(&s)), (0, expected), "{to}");
        }
    }

    #[test]
    fn ac_023_chores_lose_no_tests() {
        let r = repo();
        r.git(&["checkout", "-q", "-B", "feat", "main"]);
        r.link_contract("tidy");
        let less = CASES.replace("pass:a,", "");
        let (code, s) = with_cases(&r, &less);
        assert_eq!((code, found(&s)), (1, vec!["test-gone-chore"]));
        assert_eq!(finding(&s, "test-gone-chore")["rule_id"], "CORE-TEST-002");
        let renamed = CASES.replace("pass:a,", "pass:a2,");
        assert_eq!(with_cases(&r, &renamed).0, 0);
        r.link_contract("work");
        let (code, s) = with_cases(&r, &less);
        assert_eq!((code, found(&s)), (0, vec!["note-tests-gone"]));
    }

    #[test]
    fn ac_024_waivers_come_from_the_base_and_cover_what_they_name() {
        let skipped = CASES.replace("pass:c", "skip:c");
        let right = waiver("CORE-TEST-003", "t", "fake :: c", FAR);
        let r = repo_with(&right);
        let (code, s) = with_cases(&r, &skipped);
        assert_eq!((code, found(&s)), (0, vec!["note-waived"]));
        let params = &finding(&s, "note-waived")["params"];
        assert_eq!(params["expires"], FAR);
        assert_eq!(params["approved_by"], "lead");
        assert_eq!(params["reason"], "no license server");
        assert_eq!(params["covers"], "fake :: c");

        let r = repo();
        r.write_rein_toml(&(checks(&["t", "u"]) + &right));
        let (code, s) = with_cases(&r, &skipped);
        assert_eq!((code, found(&s)), (1, vec!["pol-mixed", "test-skipped"]));

        for wrong in [
            waiver("CORE-TEST-003", "t", "fake :: d", FAR),
            waiver("CORE-TEST-003", "u", "fake :: c", FAR),
            waiver("CORE-TEST-002", "t", "fake :: c", FAR),
        ] {
            let r = repo_with(&wrong);
            let (code, s) = with_cases(&r, &skipped);
            assert_eq!((code, found(&s)), (1, vec!["note-waived", "test-skipped"]));
        }
    }

    #[test]
    fn ac_025_expired_waivers_block_until_removed() {
        let r = repo_with(&waiver("CORE-TEST-003", "t", "fake :: c", "2020-01-01"));
        r.write("other.txt", b"x");
        let (code, s) = verify(&r);
        assert_eq!((code, found(&s)), (1, vec!["waiver-expired"]));
        assert_eq!(finding(&s, "waiver-expired")["rule_id"], "CORE-WVR-001");
        // And it covers nothing any more.
        let (code, s) = with_cases(&r, &CASES.replace("pass:c", "skip:c"));
        assert_eq!(
            (code, found(&s)),
            (1, vec!["waiver-expired", "test-skipped"])
        );

        r.git(&["checkout", "-q", "-f", "-B", "feat", "main"]);
        r.remove("other.txt");
        r.write("rules.md", b"# Rules\n");
        let (code, s) = verify(&r);
        let expected = vec!["note-policy-change", "waiver-expired"];
        assert_eq!((code, found(&s)), (1, expected));
        r.write_rein_toml(&checks(&["t", "u"]));
        let (code, s) = verify(&r);
        assert_eq!((code, found(&s)), (0, vec!["note-policy-change"]));
    }

    #[test]
    fn ac_026_a_missing_baseline_is_said() {
        let r = repo();
        r.git(&["checkout", "-q", "main"]);
        r.write(BASELINE_FILE, &baseline(&[("u", &["fake :: a"], &[])]));
        r.commit_all("forget t");
        r.git(&["checkout", "-q", "-B", "feat"]);
        r.link_contract("work");
        let (code, s) = with_cases(&r, &format!("{CASES},skip:y"));
        assert_eq!((code, found(&s)), (0, vec!["note-no-baseline"]));
        let note = finding(&s, "note-no-baseline");
        assert_eq!(note["params"], json!({"check": "t", "skipped": "2"}));
    }

    #[test]
    fn ac_027_debt_never_grows_in_the_baseline() {
        let r = repo();
        r.git(&["checkout", "-q", "-B", "feat", "main"]);
        let u: (&str, &[&str], &[&str]) = ("u", &["fake :: a"], &[]);
        for (skipped, tests) in [
            (&["fake :: y", "fake :: z"][..], "fake :: y"),
            (&["fake :: a", "fake :: z"][..], "fake :: a"),
        ] {
            let tests_of_t: Vec<String> = ('a'..='j').map(|c| format!("fake :: {c}")).collect();
            let ran = tests_of_t.iter().map(String::as_str);
            let ran: Vec<&str> = ran.filter(|t| !skipped.contains(t)).collect();
            r.write(BASELINE_FILE, &baseline(&[("t", &ran, skipped), u]));
            let (code, s) = verify(&r);
            let expected = vec!["note-policy-change", "test-baseline-raised"];
            assert_eq!((code, found(&s)), (1, expected), "{skipped:?}");
            let finding = finding(&s, "test-baseline-raised");
            assert_eq!(finding["rule_id"], "CORE-TEST-004");
            assert_eq!(finding["params"]["tests"], tests);
        }
    }

    #[test]
    fn ac_027_less_debt_and_the_first_debt_are_fine() {
        let r = repo();
        r.git(&["checkout", "-q", "main"]);
        let u: (&str, &[&str], &[&str]) = ("u", &["fake :: a"], &[]);
        let paid: (&str, &[&str], &[&str]) = ("t", &["fake :: a", "fake :: z"], &[]);
        let owed: (&str, &[&str], &[&str]) = ("t", &["fake :: a"], &["fake :: z"]);
        r.write(BASELINE_FILE, &baseline(&[owed, u]));
        r.commit_all("smaller");
        r.git(&["checkout", "-q", "-B", "feat"]);
        for (checks, expected) in [
            (&[paid, u][..], vec!["note-policy-change"]),
            // Moved to another suite.
            (
                &[("t", &["fake :: a"], &["other :: z"]), u],
                vec!["note-policy-change"],
            ),
        ] {
            r.write(BASELINE_FILE, &baseline(checks));
            let (code, s) = verify(&r);
            assert_eq!((code, found(&s)), (0, expected));
        }
        // A check that had no entry: what it skips now is accepted, aloud.
        r.git(&["checkout", "-q", "main"]);
        r.write(BASELINE_FILE, &baseline(&[u]));
        r.commit_all("forget t");
        r.git(&["checkout", "-q", "-B", "feat"]);
        r.write(BASELINE_FILE, &baseline(&[owed, u]));
        let (code, s) = verify(&r);
        let expected = vec!["note-policy-change", "note-baseline-change"];
        assert_eq!((code, found(&s)), (0, expected));
        let params = json!({"check": "t", "dropped": "0", "skipped": "1", "tests": "fake :: z"});
        assert_eq!(finding(&s, "note-baseline-change")["params"], params);
    }

    #[test]
    fn ac_028_the_baseline_is_updated_only_at_the_base() {
        let r = repo();
        let more = format!("{CASES},pass:k");
        let old = std::fs::read(r.path().join(BASELINE_FILE)).unwrap();
        r.write("t.txt", more.as_bytes());
        let refused = update(&r, &[]);
        assert_eq!(refused.0, 2);
        assert!(refused.2.contains("[CORE-ARG-002]"), "{}", refused.2);
        assert!(refused.2.contains("t.txt"), "{}", refused.2);
        assert_eq!(std::fs::read(r.path().join(BASELINE_FILE)).unwrap(), old);
        r.commit_all("more");
        r.git(&["checkout", "-q", "main"]);
        r.git(&["merge", "-q", "--no-edit", "feat"]);
        // Behind the base: nothing of its own, but not the same code.
        r.git(&["checkout", "-q", "-b", "stale", "main~1"]);
        assert_eq!(update(&r, &["--base", "main"]).0, 2);

        r.git(&["checkout", "-q", "-B", "update", "main"]);
        let (code, updates, stderr) = update(&r, &[]);
        assert_eq!(code, 0, "{stderr}");
        assert_eq!(
            updates[0],
            json!({"file": BASELINE_FILE, "source": "t", "added": 1, "dropped": [], "refused": []})
        );
        let new = std::fs::read(r.path().join(BASELINE_FILE)).unwrap();
        let new = Baseline::parse(&new).unwrap();
        assert!(new.checks["t"].tests.contains("fake :: k"));
        assert_eq!(new.checks["t"].skipped, set(&["fake :: z"]));
        let (code, s) = verify(&r);
        assert_eq!((code, found(&s)), (0, vec!["note-policy-change"]));
    }

    #[test]
    fn ac_028_the_first_baseline_comes_with_rein_toml() {
        let r = TestRepo::new();
        r.git(&["checkout", "-q", "-b", "feat"]);
        r.write_rein_toml(&checks(&["t"]));
        r.write("t.txt", CASES.as_bytes());
        assert_eq!(update(&r, &[]).0, 0);
        let new = std::fs::read(r.path().join(BASELINE_FILE)).unwrap();
        let new = Baseline::parse(&new).unwrap();
        assert_eq!(new.checks["t"].skipped, set(&["fake :: z"]));
        let (code, s) = verify(&r);
        let expected = vec!["note-bootstrap", "note-baseline-change"];
        assert_eq!((code, found(&s)), (0, expected));
    }

    #[test]
    fn ac_029_debt_is_recorded_and_shown() {
        let r = repo_with(&waiver("CORE-TEST-003", "t", "fake :: c", FAR));
        let (_, before) = escapes(&r);
        assert_eq!(before["evidence"], Value::Null);
        assert_eq!(before["waivers"][0]["expires"], FAR);
        let cases = CASES.replace("pass:c", "skip:c") + ",skip:new";
        let (code, s) = with_cases(&r, &cases);
        assert_eq!(code, 1);
        let escape = |test: &str, state: &str| json!({"kind": "skipped-test", "check_id": "t", "id": test, "state": state});
        let expected = json!([
            escape("fake :: c", "waived"),
            escape("fake :: new", "new"),
            escape("fake :: z", "accepted"),
        ]);
        assert_eq!(s["escapes"], expected);
        let (code, shown) = escapes(&r);
        assert_eq!((code, &shown["escapes"]), (0, &expected));
        assert_eq!(shown["evidence"]["run_id"], s["run_id"]);
        assert_eq!(shown["waivers"][0]["tests"], json!(["fake :: c"]));
        let text = r.rein(&["escapes"]).stdout;
        let text = String::from_utf8(text).unwrap();
        for part in ["fake :: c", "fake :: new", "fake :: z", FAR, "lead"] {
            assert!(text.contains(part), "no {part} in {text}");
        }
        // The record is about other files now.
        r.write("t.txt", CASES.as_bytes());
        let (code, shown) = escapes(&r);
        assert_eq!((code, &shown["escapes"]), (0, &json!([])));
        assert_eq!(shown["evidence"], Value::Null);
    }
}

#[test]
fn failing_checks_leave_the_baseline_alone() {
    let r = repo();
    r.git(&["checkout", "-q", "main"]);
    r.write("t.txt", CASES.replace("pass:c", "fail:c").as_bytes());
    r.commit_all("broken");
    let old = std::fs::read(r.path().join(BASELINE_FILE)).unwrap();
    let (code, _, stderr) = update(&r, &[]);
    assert_eq!(code, 2);
    assert!(stderr.contains("[CORE-TEST-001]"), "{stderr}");
    assert!(stderr.contains("[CORE-ARG-002]"), "{stderr}");
    assert_eq!(std::fs::read(r.path().join(BASELINE_FILE)).unwrap(), old);
}

#[test]
fn update_reports_what_it_refused() {
    let r = repo_with(&waiver("CORE-TEST-003", "t", "fake :: c", FAR));
    r.git(&["checkout", "-q", "main"]);
    r.write("t.txt", CASES.replace("pass:c", "skip:c").as_bytes());
    r.commit_all("skip c under the waiver");
    let old = std::fs::read(r.path().join(BASELINE_FILE)).unwrap();
    let (code, updates, _) = update(&r, &[]);
    assert_eq!((code, &updates[0]["refused"]), (0, &json!(["fake :: c"])));
    assert_eq!(std::fs::read(r.path().join(BASELINE_FILE)).unwrap(), old);
}

#[test]
fn undeclared_checks_leave_the_baseline() {
    let r = repo();
    r.git(&["checkout", "-q", "main"]);
    r.write_rein_toml(&checks(&["t"]));
    r.commit_all("no u");
    let (code, updates, _) = update(&r, &[]);
    assert_eq!(code, 0);
    assert_eq!(updates[1]["source"], "u");
    assert_eq!(updates[1]["dropped"], json!(["fake :: a"]));
    let new = std::fs::read(r.path().join(BASELINE_FILE)).unwrap();
    assert_eq!(Baseline::parse(&new).unwrap().checks.len(), 1);
}

#[test]
fn a_check_of_changed_files_runs_everything_for_the_baseline() {
    let r = repo();
    r.git(&["checkout", "-q", "main"]);
    let per_line = checks(&["t"]).replace("--cases-from", "--case-per-line");
    r.write_rein_toml(&per_line.replace("'t.txt'", "'{changed_files_manifest}'"));
    r.write(BASELINE_FILE, &Baseline::default().to_bytes());
    r.commit_all("look at changed files");
    let (code, _, stderr) = update(&r, &[]);
    assert_eq!(code, 0, "{stderr}");
    let new = std::fs::read(r.path().join(BASELINE_FILE)).unwrap();
    let new = Baseline::parse(&new).unwrap();
    let tests = &new.checks["t"].tests;
    assert!(tests.contains("fake :: README.md") && tests.contains("fake :: t.txt"));
}

#[test]
fn json_output_is_language_neutral() {
    let r = repo_with(&waiver("CORE-TEST-003", "t", "fake :: c", FAR));
    r.write("t.txt", CASES.replace("pass:c", "skip:c").as_bytes());
    assert_eq!(verify(&r).0, 0);
    let shown = |lang: &str| {
        r.rein(&["escapes", "--format", "json", "--lang", lang])
            .stdout
    };
    assert_eq!(shown("en"), shown("ko"));
    let text = |lang: &str| r.rein(&["escapes", "--lang", lang]).stdout;
    assert_ne!(text("en"), text("ko"));
}

#[test]
fn dropped_tests_are_listed() {
    let r = repo();
    r.git(&["checkout", "-q", "main"]);
    let u: (&str, &[&str], &[&str]) = ("u", &["fake :: a"], &[]);
    r.write(
        BASELINE_FILE,
        &baseline(&[("t", &["fake :: a", "fake :: b"], &[]), u]),
    );
    r.commit_all("smaller");
    r.git(&["checkout", "-q", "-B", "feat"]);
    let left: (&str, &[&str], &[&str]) = ("t", &["fake :: a"], &[]);
    for (checks, count, tests) in [
        (Some(&[left, u][..]), "1", "fake :: b"),
        (Some(&[u][..]), "2", "fake :: a\nfake :: b"),
        (None, "2", "fake :: a\nfake :: b"),
    ] {
        match checks {
            Some(checks) => r.write(BASELINE_FILE, &baseline(checks)),
            None => r.remove(BASELINE_FILE),
        }
        let (code, s) = verify(&r);
        assert_eq!(code, 0);
        let params = json!({"check": "t", "dropped": count, "skipped": "0", "tests": tests});
        assert_eq!(finding(&s, "note-baseline-change")["params"], params);
    }
}

/// Commits to `main` and comes back to `feat`.
fn on_main(r: &TestRepo, change: impl Fn()) {
    r.git(&["checkout", "-q", "main"]);
    change();
    r.commit_all("main moved on");
    r.git(&["checkout", "-q", "feat"]);
}

const CONFLICT: &[u8] = b"<<<<<<< HEAD\n=======\n>>>>>>> x\n";

#[test]
fn deleting_tests_that_the_baseline_learned_later_is_not_a_pass() {
    let r = repo();
    // At the fork point the tests are there, but the baseline is old.
    r.git(&["checkout", "-q", "main"]);
    let full = std::fs::read(r.path().join(BASELINE_FILE)).unwrap();
    r.write(
        BASELINE_FILE,
        &baseline(&[("t", &["fake :: j"], &["fake :: z"])]),
    );
    r.commit_all("old baseline");
    r.git(&["checkout", "-q", "-B", "feat"]);
    r.link_contract("work");
    on_main(&r, || r.write(BASELINE_FILE, &full));
    let (code, s) = with_cases(&r, "pass:j,skip:z");
    assert_eq!(code, 3, "{:?}", found(&s));
    assert!(found(&s).contains(&"test-gone-unknown"));
}

#[test]
fn a_broken_baseline_is_compared_with_the_last_readable_one() {
    let r = repo();
    on_main(&r, || r.write(BASELINE_FILE, CONFLICT));
    r.git(&["checkout", "-q", "main"]);
    r.write("t.txt", CASES.replace("pass:c", "skip:c").as_bytes());
    r.commit_all("c is skipped meanwhile");
    r.git(&["checkout", "-q", "-B", "repair"]);
    r.remove(BASELINE_FILE);
    let (code, updates, stderr) = update(&r, &[]);
    assert_eq!(code, 0, "{stderr}");
    assert_eq!(updates[0]["refused"], json!(["fake :: c"]));
    let (code, s) = verify(&r);
    assert_eq!((code, found(&s)), (0, vec!["note-policy-change"]));
}

/// "Broken" must not turn into "there never was one".
#[test]
fn a_broken_baseline_without_its_history_is_an_error() {
    let r = repo();
    on_main(&r, || r.write(BASELINE_FILE, CONFLICT));
    r.git(&["checkout", "-q", "-B", "repair", "main"]);
    r.remove(BASELINE_FILE);
    // What a clone with depth 1 knows.
    let shallow = r.path().join(".git/shallow");
    std::fs::write(
        &shallow,
        r.git(&["rev-parse", "main"]).trim().to_owned() + "\n",
    )
    .unwrap();
    let (code, _, stderr) = update(&r, &[]);
    assert_eq!(code, 2, "{stderr}");
    assert!(stderr.contains("fetch-depth: 0"), "{stderr}");
    r.write(BASELINE_FILE, &baseline(&[("t", &[], &["fake :: c"])]));
    let (code, s) = verify(&r);
    assert_eq!((code, found(&s)), (2, vec!["pol-baseline-shallow"]));
    // With all of the history nobody is stuck.
    std::fs::remove_file(&shallow).unwrap();
    assert_eq!(verify(&r).0, 1);
}

/// What a merged branch wrote into the file was never the base's.
#[test]
fn a_broken_merge_is_not_compared_with_the_merged_branch() {
    let r = repo();
    r.git(&["checkout", "-q", "-b", "side", "main"]);
    let raised = baseline(&[
        ("t", &["fake :: a"], &["fake :: c", "fake :: z"]),
        ("u", &["fake :: a"], &[]),
    ]);
    r.write(BASELINE_FILE, &raised);
    // Git tells commits apart by the second.
    std::thread::sleep(std::time::Duration::from_millis(1100));
    r.commit_all("side");
    r.git(&["checkout", "-q", "main"]);
    r.git(&["merge", "-q", "--no-ff", "--no-commit", "side"]);
    r.write(BASELINE_FILE, CONFLICT);
    r.commit_all("broken merge");
    r.git(&["checkout", "-q", "-B", "repair"]);
    r.write(BASELINE_FILE, &raised);
    let (code, s) = verify(&r);
    assert_eq!(code, 1, "{:?}", found(&s));
    assert_eq!(
        finding(&s, "test-baseline-raised")["params"]["tests"],
        "fake :: c"
    );
}

#[test]
fn a_check_with_nothing_but_debt_does_not_leave_quietly() {
    let r = repo();
    r.git(&["checkout", "-q", "main"]);
    r.write(
        BASELINE_FILE,
        &baseline(&[
            ("t", &["fake :: a"], &["fake :: z"]),
            ("u", &[], &["fake :: a"]),
        ]),
    );
    r.commit_all("u only has debt");
    r.git(&["checkout", "-q", "-B", "feat"]);
    r.write_rein_toml(&checks(&["t"]));
    let (_, s) = verify(&r);
    assert_eq!(finding(&s, "note-check-gone")["params"]["count"], "1");
}

#[test]
fn a_test_check_does_not_leave_quietly() {
    let r = repo();
    r.git(&["checkout", "-q", "-B", "feat", "main"]);
    r.write_rein_toml(&checks(&["t"]));
    let (code, s) = verify(&r);
    let expected = vec!["note-policy-change", "note-check-gone"];
    assert_eq!((code, found(&s)), (0, expected));
    let params = json!({"check": "u", "count": "1"});
    assert_eq!(finding(&s, "note-check-gone")["params"], params);
}

#[test]
fn a_policy_change_is_not_blamed_for_debt_paid_on_the_base() {
    let r = repo();
    r.git(&["checkout", "-q", "-B", "feat", "main"]);
    r.write("rules.md", b"# Rules\n");
    let u: (&str, &[&str], &[&str]) = ("u", &["fake :: a"], &[]);
    on_main(&r, || {
        r.remove("rules.md");
        r.write(BASELINE_FILE, &baseline(&[("t", &["fake :: z"], &[]), u]));
    });
    r.write("rules.md", b"# Rules\n");
    let (code, s) = verify(&r);
    assert_eq!(code, 3);
    assert!(
        !found(&s).contains(&"test-baseline-raised"),
        "{:?}",
        found(&s)
    );
}

#[test]
fn a_baseline_that_git_ignores_is_an_error() {
    let r = TestRepo::new();
    r.git(&["checkout", "-q", "-b", "feat"]);
    r.write_rein_toml(&checks(&["t"]));
    r.write("t.txt", CASES.as_bytes());
    r.write(".gitignore", b".rein/\n");
    let (code, _, stderr) = update(&r, &[]);
    assert_eq!(code, 2);
    assert!(stderr.contains(BASELINE_FILE), "{stderr}");
    assert!(!r.path().join(BASELINE_FILE).exists());
}

#[test]
fn a_newline_in_a_name_does_not_look_like_another_test() {
    let r = repo();
    let cases = format!("{CASES},skip:evil&#10;verdict,skip:\u{202e}n");
    let (code, s) = with_cases(&r, &cases);
    assert_eq!(code, 1);
    let tests = r"fake :: \u{202e}n
fake :: evil\nverdict";
    assert_eq!(finding(&s, "test-skipped")["params"]["tests"], tests);
    let (_, shown) = escapes(&r);
    let shown = shown["escapes"].as_array().unwrap();
    assert!(shown.iter().any(|e| e["id"] == r"fake :: evil\nverdict"));
}

#[test]
fn escapes_names_the_checks_that_were_not_measured() {
    // The addition belongs to the last check, `u`.
    let r = repo_with("profile = [\"full\"]\n");
    r.write("u.txt", b"skip:a");
    verify(&r);
    let (code, shown) = escapes(&r);
    assert_eq!((code, &shown["unmeasured"]), (0, &json!(["u"])));
    let out = r.rein(&["escapes"]);
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(
        text.contains("not measured") && text.contains(" u"),
        "{text}"
    );

    r.write("t.txt", b"pass:a");
    verify(&r);
    let out = r.rein(&["escapes"]);
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(!text.contains("Nothing was skipped"), "{text}");
}

#[test]
fn escapes_tells_a_failed_run_from_none() {
    let r = repo();
    assert_eq!(escapes(&r).1["last_run_failed"], false);
    let (_, mut summary) = verify(&r);
    assert_eq!(escapes(&r).1["last_run_failed"], false);
    summary["exit_code"] = json!(2);
    r.write(".rein/out/summary.json", summary.to_string().as_bytes());
    let (code, shown) = escapes(&r);
    assert_eq!((code, &shown["last_run_failed"]), (0, &json!(true)));
    let out = r.rein(&["escapes"]);
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(text.contains("tool error"), "{text}");
}

/// `note-check-gone` sends people here.
#[test]
fn the_baseline_can_be_emptied_once_no_test_check_is_left() {
    let r = repo();
    r.git(&["checkout", "-q", "main"]);
    let lint = format!("[[check]]\nid = \"lint\"\nprogram = '{}'\n", fake_tool());
    r.write_rein_toml(&lint);
    r.commit_all("no test check");
    r.git(&["checkout", "-q", "-B", "baseline"]);
    let (code, updates, stderr) = update(&r, &[]);
    assert_eq!(code, 0, "{stderr}");
    assert_eq!(updates.as_array().unwrap().len(), 2);
    let (code, s) = verify(&r);
    assert_eq!(code, 0, "{:?}", s["findings"]);
    assert!(!found(&s).contains(&"note-check-gone"), "{:?}", found(&s));
}

#[test]
fn a_broken_base_names_the_file_outside_a_verdict() {
    let r = repo();
    on_main(&r, || r.write(BASELINE_FILE, CONFLICT));
    for command in [&["contract", "status"][..], &["escapes"]] {
        let out = r.rein(command);
        let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
        assert_eq!(out.status.code(), Some(2));
        assert!(stderr.contains(BASELINE_FILE), "{stderr}");
    }
}
