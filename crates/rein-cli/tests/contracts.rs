//! Contracts in the verdict, end to end through the `rein` binary.

mod common;

use common::{TestRepo, fake_tool};
use serde_json::Value;

const SUMMARY: &str = ".rein/out/summary.json";

/// The one test check of these repositories, reporting `cases`.
fn tests(cases: &str) -> String {
    test_check(cases, "")
}

fn test_check(cases: &str, extra: &str) -> String {
    let junit = "{junit_dir}/r.xml";
    format!(
        "[[check]]\nid = \"unit\"\nprogram = '{}'\nkind = \"test\"\n\
         args = ['--junit', '{junit}', '--cases', '{cases}']\n\
         results = {{ junit = \"{junit}\" }}\n{extra}\n",
        fake_tool()
    )
}

/// A plain check that always passes.
fn build() -> String {
    format!(
        "[[check]]\nid = \"build\"\nprogram = '{}'\nargs = []\n",
        fake_tool()
    )
}

/// Covers src/x/**, with these (id, verify) criteria.
fn contract(status: &str, criteria: &[(&str, &str)]) -> String {
    let mut text = format!("kind = \"feature\"\nstatus = \"{status}\"\ncovers = [\"src/x/**\"]\n");
    for (id, verify) in criteria {
        text += &format!(
            "[[criterion]]\nid = \"{id}\"\nkind = \"ensures\"\n\
             text = \"does {id}\"\nverify = \"{verify}\"\n"
        );
    }
    text
}

const AC1: &[(&str, &str)] = &[("AC-001", "test")];

/// `main` with `checks` and the contracts `old`; HEAD is `feat`.
fn repo(checks: &str, old: &[(&str, &str)]) -> TestRepo {
    let r = TestRepo::new();
    r.write_rein_toml(checks);
    r.write("src/x/a.txt", b"base\n");
    for (id, acceptance) in old {
        r.write_contract(id, acceptance);
    }
    r.commit_all("setup");
    r.git(&["checkout", "-q", "-b", "feat"]);
    r
}

/// A repo whose branch implements the new contract `new`.
fn feature_repo(checks: &str, old: &[(&str, &str)], criteria: &[(&str, &str)]) -> TestRepo {
    let r = repo(checks, old);
    r.write("src/x/a.txt", b"changed\n");
    r.write_contract("new", &contract("active", criteria));
    r
}

fn verify_with(r: &TestRepo, args: &[&str]) -> (i32, Value) {
    let out = r.rein(&[&["verify"], args, &["--format", "json"]].concat());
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
    let code = out.status.code().unwrap();
    assert_eq!(summary["exit_code"], code);
    (code, summary)
}

fn verify(r: &TestRepo) -> (i32, Value) {
    verify_with(r, &["fast"])
}

/// Without the notes that every new contract and every test check bring here
/// (see policy.rs and ratchet.rs).
fn keys(s: &Value) -> Vec<&str> {
    let findings = s["findings"].as_array().unwrap().iter();
    findings
        .map(|f| f["message_key"].as_str().unwrap())
        .filter(|k| {
            ![
                "note-human-review",
                "note-no-baseline",
                "note-skip-marker-unsupported",
            ]
            .contains(k)
        })
        .collect()
}

fn finding<'a>(s: &'a Value, key: &str) -> &'a Value {
    let mut findings = s["findings"].as_array().unwrap().iter();
    findings
        .find(|f| f["message_key"] == key)
        .unwrap_or_else(|| panic!("no {key} in {:#}", s["findings"]))
}

/// The tests that rein's own contract `change-contracts` is judged by.
mod change_contracts {
    use super::*;

    #[test]
    fn ac_001_unlinked_change_is_a_violation() {
        let r = repo(&build(), &[("old", &contract("active", AC1))]);
        r.write("src/x/a.txt", b"changed\n");
        let (code, s) = verify(&r);
        assert_eq!(code, 1);
        assert_eq!(keys(&s), ["con-no-contract"]);
        assert_eq!(s["findings"][0]["rule_id"], "CORE-CON-001");
        assert_eq!(s["contracts"], serde_json::json!([]));
        // The checks still ran: people see everything at once.
        assert_eq!(s["checks"][0]["status"], "pass");
    }

    #[test]
    fn ac_002_file_outside_covers_is_a_violation() {
        let r = feature_repo(&tests("pass:new::ac_001"), &[], AC1);
        r.write("elsewhere.txt", b"x\n");
        let (code, s) = verify(&r);
        assert_eq!(code, 1);
        let f = finding(&s, "con-uncovered");
        assert_eq!(f["rule_id"], "CORE-CON-001");
        assert_eq!(f["params"]["paths"], "elsewhere.txt");
    }

    #[test]
    fn ac_003_trailer_links_active_contracts_only() {
        for (id, code, key) in [
            ("open", 0, None),
            ("done", 1, Some("con-link-closed")),
            ("nope", 1, Some("con-link-unknown")),
        ] {
            let old = [
                ("open", &*contract("active", AC1)),
                ("done", &*contract("closed", &[("AC-002", "test")])),
            ];
            let r = repo(&tests("pass:open::ac_001"), &old);
            r.write("src/x/a.txt", b"changed\n");
            r.commit_all(&format!("change\n\nRein-Contract: {id}"));
            let (got, s) = verify_with(&r, &["fast", "--mode", "commit"]);
            assert_eq!(got, code, "{id}: {:#}", s["findings"]);
            if let Some(key) = key {
                assert_eq!(keys(&s), [key]);
            } else {
                assert_eq!(s["contracts"][0]["link"], "trailer");
            }
        }
    }

    #[test]
    fn ac_004_merged_contract_changes_go_alone() {
        let r = repo(&tests("pass:x"), &[("old", &contract("active", AC1))]);
        r.write_contract("old", &contract("closed", AC1));
        let (code, s) = verify(&r);
        assert_eq!((code, keys(&s)), (0, vec![]));
        r.write("src/x/a.txt", b"changed\n");
        r.link_contract("old");
        let (code, s) = verify(&r);
        // The criterion is open as well, and undecidable outranks it.
        assert_eq!(code, 3);
        assert_eq!(finding(&s, "con-merged-mixed")["effect"], 1);

        let r = repo(
            &tests("pass:old::ac_001"),
            &[("old", &contract("active", AC1))],
        );
        r.write_contract("old", &contract("closed", AC1));
        r.write("src/x/a.txt", b"changed\n");
        r.link_contract("old");
        assert_eq!(verify(&r).0, 1);
    }

    #[test]
    fn ac_005_criteria_need_a_passing_test() {
        for (cases, code, status) in [
            ("pass:other", 3, "open"),
            ("pass:other,skip:new::ac_001", 3, "open"),
            ("pass:new::ac_001_a,fail:new::ac_001_b", 1, "failed"),
            ("pass:new::ac_001", 0, "passed"),
        ] {
            let (got, s) = verify(&feature_repo(&tests(cases), &[], AC1));
            assert_eq!(got, code, "{cases}: {:#}", s["findings"]);
            assert_eq!(s["criteria"][0]["status"], status, "{cases}");
            let open = keys(&s).contains(&"con-criterion-open");
            assert_eq!(open, status == "open", "{cases}");
        }
    }

    #[test]
    fn ac_006_only_tests_that_name_the_contract_count() {
        let closed = contract("closed", AC1);
        let broken = format!("surprise = 1\n{closed}");
        let old: [&[(&str, &str)]; 3] = [&[], &[("old", &closed)], &[("old", &broken)]];
        for old in old {
            // `gone` is a contract that was deleted; its test stayed.
            for test in ["ac_001_old", "gone::ac_001"] {
                let cases = tests(&format!("pass:{test}"));
                let (code, s) = verify(&feature_repo(&cases, old, AC1));
                assert_eq!(code, 3, "{test} {old:?}");
                let f = finding(&s, "con-criterion-short-id");
                assert_eq!(f["params"]["expected"], "new::AC-001");
                assert_eq!(f["params"]["test"], test);
            }
            let cases = tests("pass:ac_001_old,pass:new::ac_001");
            let (code, s) = verify(&feature_repo(&cases, old, AC1));
            assert_eq!(code, 0);
            let paired = s["criteria"][0]["tests"].as_array().unwrap();
            assert_eq!(paired.len(), 1);
            assert_eq!(paired[0]["name"], "new::ac_001");
            assert_eq!(paired[0]["check_id"], "unit");
        }
    }

    #[test]
    fn ac_007_contract_only_change_is_not_blocked() {
        let r = repo(&tests("pass:other"), &[]);
        r.write_contract("new", &contract("active", AC1));
        let (code, s) = verify(&r);
        assert_eq!((code, keys(&s)), (0, vec![]));
        assert_eq!(s["contracts"][0]["id"], "new");
        assert_eq!(s["criteria"][0]["status"], "open");
    }

    #[test]
    fn ac_008_contract_flag_is_rejected_in_commit_mode() {
        let r = repo(
            &tests("pass:old::ac_001"),
            &[("old", &contract("active", AC1))],
        );
        r.write("src/x/a.txt", b"changed\n");
        let (code, s) = verify_with(&r, &["fast", "--contract", "old"]);
        assert_eq!(code, 0, "{:#}", s["findings"]);
        assert_eq!(s["contracts"][0]["link"], "flag");
        r.commit_all("change");
        let args = ["fast", "--mode", "commit", "--contract", "old"];
        let (code, s) = verify_with(&r, &args);
        assert_eq!((code, keys(&s)), (2, vec!["arg-contract-commit-mode"]));
        assert_eq!(s["findings"][0]["rule_id"], "CORE-ARG-001");
        assert_eq!(s["checks"], serde_json::json!([]));
        let (code, s) = verify_with(&r, &["fast", "--contract", "nope"]);
        assert_eq!((code, keys(&s)), (2, vec!["arg-contract-unknown"]));
    }
}

#[test]
fn broken_test_check_does_not_flood_open_criteria() {
    let check = format!(
        "[[check]]\nid = \"unit\"\nprogram = '{}'\nkind = \"test\"\nargs = ['--exit', '101']\n\
         results = {{ junit = \"{{junit_dir}}/r.xml\" }}\n\
         exit = {{ pass = [0], fail = [100], error = [] }}\n",
        fake_tool()
    );
    let criteria = [("AC-001", "test"), ("AC-002", "test")];
    let (code, s) = verify(&feature_repo(&check, &[], &criteria));
    assert_eq!((code, keys(&s)), (2, vec!["run-tool-error"]));
    let statuses = s["criteria"].as_array().unwrap().iter();
    let statuses: Vec<_> = statuses.map(|c| c["status"].as_str().unwrap()).collect();
    assert_eq!(statuses, ["open", "open"]);
}

#[test]
fn criterion_test_in_a_skipped_check_is_open() {
    let skipped = test_check("pass:new::ac_001", "when_changed = [\"svc/**\"]");
    let (code, s) = verify(&feature_repo(&(build() + &skipped), &[], AC1));
    assert_eq!((code, keys(&s)), (3, vec!["con-criterion-open"]));
}

#[test]
fn dev_shows_open_criteria_and_exits_zero() {
    let r = feature_repo(&tests("pass:other"), &[], AC1);
    let (code, s) = verify_with(&r, &["dev"]);
    assert_eq!((code, keys(&s)), (0, vec!["con-criterion-open"]));
}

#[test]
fn reverting_a_feature_that_came_with_its_contract() {
    let checks = tests("pass:unrelated");
    let r = feature_repo(&checks, &[], AC1);
    r.write(".gitignore", b".rein/out/\n");
    r.git(&["checkout", "-q", "main"]);
    r.git(&["add", ".gitignore"]);
    r.git(&["commit", "-q", "-m", "ignore the output"]);
    r.commit_all("feature");
    r.git(&["checkout", "-q", "-B", "feat"]);
    r.git(&["revert", "--no-edit", "HEAD"]);
    let (code, s) = verify(&r);
    assert_ne!(code, 0);
    finding(&s, "con-merged-mixed");
    for lang in ["en", "ko"] {
        let out = r.rein(&["verify", "fast", "--lang", lang]);
        let text = String::from_utf8(out.stdout).unwrap();
        assert!(text.contains("`chore`"), "no way out in\n{text}");
    }

    // The way out that the message names: keep the contract, link a chore.
    r.git(&["checkout", "-q", "main", "--", "contracts/new"]);
    r.write_contract("undo", "kind = \"chore\"\ncovers = [\"src/x/**\"]\n");
    r.commit_all("keep the contract");
    let (code, s) = verify(&r);
    assert_eq!(code, 0, "{:#}", s["findings"]);
}

#[test]
fn human_output_lists_contracts_and_criteria() {
    let criteria = [("AC-001", "test"), ("AC-002", "test"), ("AC-003", "manual")];
    let r = feature_repo(
        &tests("pass:new::ac_001_a,pass:new::ac_001_b"),
        &[],
        &criteria,
    );
    let shown = |lang: &str| {
        let out = r.rein(&["verify", "fast", "--lang", lang]);
        assert_eq!(out.status.code(), Some(3));
        String::from_utf8(out.stdout).unwrap()
    };
    let en = shown("en");
    let block = "contract new  feature  new\n\
                 \x20 PASS    AC-001  2 tests\n\
                 \x20 OPEN    AC-002\n\
                 \x20 MANUAL  AC-003\n";
    assert!(en.contains(block), "{en}");
    assert!(en.contains("`new::AC-002`"), "{en}");
    assert!(en.contains("\n    does AC-002\n"), "{en}");
    let ko = shown("ko");
    for text in ["  열림", "AC-002", "`new::AC-002`", "\n    does AC-002\n"] {
        assert!(ko.contains(text), "no {text:?} in\n{ko}");
    }
    assert!(!ko.contains("OPEN") && !ko.contains("criterion-"), "{ko}");
}

#[test]
fn secrets_in_paired_test_names_are_redacted() {
    let token = format!("ghp_{}", "a1".repeat(18));
    let r = feature_repo(&tests(&format!("pass:new::ac_001_{token}")), &[], AC1);
    let (code, s) = verify(&r);
    assert_eq!(code, 0, "{:#}", s["findings"]);
    assert_eq!(
        s["criteria"][0]["tests"][0]["name"],
        "new::ac_001_[REDACTED]"
    );
    let written = std::fs::read_to_string(r.path().join(SUMMARY)).unwrap();
    assert!(!written.contains(&token));
}

#[test]
fn contract_edited_during_the_run_is_undecidable() {
    let edit = format!(
        "[[check]]\nid = \"edit\"\nprogram = '{}'\nargs = ['--touch', 'contracts/new/spec.md']\n",
        fake_tool()
    );
    let r = feature_repo(&(tests("pass:new::ac_001") + &edit), &[], AC1);
    let (code, s) = verify(&r);
    assert_eq!(code, 3);
    let f = finding(&s, "run-source-changed");
    assert_eq!(f["params"]["paths"], "contracts/new/spec.md");
}
