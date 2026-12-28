//! Results of linters and other test tools, and markers in the source, end
//! to end through the `rein` binary.

mod common;

use common::{TestRepo, fake_tool};
use rein_core::baseline::BASELINE_FILE;
use rein_core::escape_baseline::{ESCAPE_BASELINE_FILE, EscapeBaseline, Occurrence, escape_ids};
use rein_core::test_results::{TEST_RESULTS_SCHEMA, parse_test_results};
use serde_json::{Value, json};

/// A check that copies `<from>` of the change to its declared result file.
fn check(id: &str, kind: &str, format: &str, from: &str, more: &str) -> String {
    let file = "{out_dir}/result.json";
    format!(
        "[[check]]\nid = \"{id}\"\nprogram = '{}'\nkind = \"{kind}\"\n\
         args = ['--write', '{file}', '--content-from', '{from}']\n\
         results = {{ {format} = \"{file}\" }}\n{more}",
        fake_tool()
    )
}

const FEATURE: &str = "kind = \"feature\"\ncovers = [\"**\"]\n[[criterion]]\nid = \"AC-001\"\n\
                       kind = \"ensures\"\ntext = \"works\"\nverify = \"test\"\n";

/// `main` has the policy, `files` and the contract `work`, which covers
/// everything. HEAD is `feat`, linked to `work`.
fn repo_with(policy: &str, contract: &str, files: &[(&str, &str)]) -> TestRepo {
    let r = TestRepo::new();
    r.write_rein_toml(policy);
    for (path, text) in files {
        r.write(path, text.as_bytes());
    }
    r.write_contract("work", contract);
    r.commit_all("setup");
    r.git(&["checkout", "-q", "-b", "feat"]);
    r.link_contract("work");
    r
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

/// Without the notes that every repository here brings.
fn found(s: &Value) -> Vec<&str> {
    let usual = [
        "note-broad-covers",
        "note-manual-criterion",
        "note-human-review",
        "note-no-baseline",
        "note-empty-test-unsupported",
        "note-no-escape-baseline",
        "note-suppression-unsupported",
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

/// rein's own test results with these (name, status) pairs.
fn results(tests: &[(&str, &str)]) -> String {
    let test =
        |(name, status): &(&str, &str)| json!({"suite": "s", "name": name, "status": status});
    let tests: Vec<Value> = tests.iter().map(test).collect();
    json!({"format": "rein-test-results", "version": 1, "tests": tests}).to_string()
}

const MANUAL: &str = "kind = \"feature\"\ncovers = [\"**\"]\n[[criterion]]\nid = \"AC-001\"\n\
                      kind = \"ensures\"\ntext = \"works\"\nverify = \"manual\"\n";
const RUFF: &str = "sarif = { rule_prefix = \"RUFF\", fail_on = [\"error\"] }\n";

/// A SARIF result: rule, level, file, line and whether it is suppressed.
fn hit(rule: &str, level: &str, path: &str, line: u32, suppressed: bool) -> Value {
    let place = json!({"artifactLocation": {"uri": path}, "region": {"startLine": line}});
    let suppressions = if suppressed {
        json!([{"kind": "inSource"}])
    } else {
        json!([])
    };
    json!({
        "ruleId": rule, "level": level, "message": {"text": format!("about {rule}")},
        "locations": [{"physicalLocation": place}], "suppressions": suppressions,
    })
}

fn sarif(results: &[Value]) -> String {
    let tool = json!({"driver": {"name": "lint"}});
    json!({"version": "2.1.0", "runs": [{"tool": tool, "results": results}]}).to_string()
}

/// The check `lint`, whose tool ends with the exit code in `more`.
fn lint(more: &str) -> String {
    check(
        "lint",
        "lint",
        "sarif",
        "lint.sarif",
        &format!("{RUFF}{more}"),
    )
}

/// The ID of a result of `lint` that is suppressed on this line.
fn escape(path: &str, rule: &str, line: &str) -> String {
    let found = Occurrence {
        path: path.into(),
        rule: format!("RUFF-{rule}"),
        line_text: line.into(),
        line: None,
    };
    escape_ids(&[found]).pop_first().unwrap()
}

/// The escape baseline of `lint`.
fn accepting(ids: &[&str]) -> String {
    let ids = ids.iter().map(|id| id.to_string()).collect();
    let baseline = EscapeBaseline {
        checks: [("lint".to_string(), ids)].into(),
        markers: None,
    };
    String::from_utf8(baseline.to_bytes()).unwrap()
}

/// `main` accepts the suppressed `E1` in the first line of a.py.
fn repo_with_escape() -> TestRepo {
    let baseline = accepting(&[&escape("a.py", "E1", "one")]);
    let files = [
        ("a.py", "one\ntwo\n"),
        ("lint.sarif", &sarif(&[hit("E1", "error", "a.py", 1, true)])),
        (ESCAPE_BASELINE_FILE, &baseline),
    ];
    repo_with(&lint(""), MANUAL, &files)
}

const MARKERS: &str = "[markers]\ntest_files = [\"tests/**\"]\nskip = ['@Skip']\n\
                       assertion = ['\\bassert']\ncomment = [\"//\"]\n";

/// The ID of a skip marker on this line.
fn marker(path: &str, line: &str) -> String {
    let found = Occurrence {
        path: path.into(),
        rule: "skip".into(),
        line_text: line.into(),
        line: None,
    };
    escape_ids(&[found]).pop_first().unwrap()
}

/// `main` accepts these markers, and its tests report no skipped one.
fn repo_with_markers(policy: &str, tests: &str, accepted: &[&str]) -> TestRepo {
    let baseline = EscapeBaseline {
        markers: Some(accepted.iter().map(|id| id.to_string()).collect()),
        ..EscapeBaseline::default()
    };
    let baseline = String::from_utf8(baseline.to_bytes()).unwrap();
    let files = [
        ("tests/a.x", tests),
        ("t.json", &results(&[("a", "passed")])),
        (ESCAPE_BASELINE_FILE, &baseline),
    ];
    let check = check("t", "test", "test_results", "t.json", "");
    repo_with(&(check + policy), MANUAL, &files)
}

/// Starts over from a `main` on which `change` was merged.
fn merged(r: &TestRepo, change: impl Fn()) {
    r.git(&["checkout", "-q", "-f", "main"]);
    change();
    r.commit_all("merged before");
    r.git(&["checkout", "-q", "-B", "feat"]);
    r.link_contract("work");
}

/// The verdict once the linter writes `text`.
fn with_lint(r: &TestRepo, text: &str) -> (i32, Value) {
    r.write("lint.sarif", text.as_bytes());
    verify(r)
}

fn rules(s: &Value) -> Vec<&str> {
    let findings = s["findings"].as_array().unwrap().iter();
    let bad = findings.filter(|f| f["effect"] != 0);
    bad.map(|f| f["rule_id"].as_str().unwrap()).collect()
}

/// The first ones find their file unchanged since the setup.
#[test]
fn an_old_sarif_file_is_not_read() {
    let policy = format!(
        "[[check]]\nid = \"lint\"\nprogram = '{}'\nresults = {{ sarif = \"old.sarif\" }}\n{RUFF}",
        fake_tool()
    );
    let r = repo_with(&policy, MANUAL, &[(".gitignore", "old.sarif\n")]);
    r.write("old.sarif", sarif(&[]).as_bytes());
    let (code, s) = verify(&r);
    assert_eq!((code, found(&s)), (3, vec!["run-results-missing"]));
}

/// The tool says that something is wrong, whatever its report shows.
#[test]
fn a_failing_exit_code_is_never_excused() {
    let failing = lint("").replace("'lint.sarif']", "'lint.sarif', '--exit', '1']");
    let files = [("lint.sarif", "")];
    let r = repo_with(&failing, MANUAL, &files);
    let (code, s) = with_lint(&r, &sarif(&[]));
    assert_eq!((code, found(&s)), (1, vec!["check-failed"]));
    let low = sarif(&[hit("W1", "warning", "a.py", 1, false)]);
    let (code, s) = with_lint(&r, &low);
    assert_eq!(code, 1);
    let excuse = finding(&s, "check-failed-below");
    assert_eq!(excuse["rule_id"], "CORE-CHECK-001");
    assert_eq!(excuse["params"]["count"], "1");
    let high = sarif(&[hit("E1", "error", "a.py", 1, false)]);
    let (code, s) = with_lint(&r, &high);
    assert_eq!((code, rules(&s)), (1, vec!["RUFF-E1"]));

    // What the message suggests.
    let excused = failing + "exit = { pass = [0, 1], error = [2] }\n";
    let r = repo_with(&excused, MANUAL, &files);
    let (code, s) = with_lint(&r, &low);
    assert_eq!(code, 0);
    assert_eq!(finding(&s, "note-sarif-below")["params"]["count"], "1");
    assert_eq!(with_lint(&r, &high).0, 1);
}

#[test]
fn only_the_first_hundred_are_listed() {
    let r = repo_with(
        &lint("rule = \"API-LINT-001\"\n"),
        MANUAL,
        &[("lint.sarif", "")],
    );
    let many: Vec<Value> = (1..=103)
        .map(|n| hit("E1", "error", "a.py", n, false))
        .collect();
    let (code, s) = with_lint(&r, &sarif(&many));
    let rules = rules(&s);
    assert_eq!((code, rules.len()), (1, 101));
    assert!(rules[..100].iter().all(|r| *r == "RUFF-E1"));
    let more = finding(&s, "sarif-more");
    assert_eq!(
        (&more["rule_id"], &more["params"]["count"]),
        (&json!("CORE-SARIF-001"), &json!("3"))
    );
}

#[test]
fn the_schema_accepts_what_the_parser_accepts() {
    let schema = serde_json::from_str(TEST_RESULTS_SCHEMA).unwrap();
    let validator = jsonschema::draft202012::new(&schema).unwrap();
    let base = json!({"suite": "s", "name": "a", "status": "passed"});
    let with = |key: &str, value: Value| {
        let mut test = base.clone();
        test[key] = value;
        test
    };
    for (test, accepted) in [
        (base.clone(), true),
        (with("file", json!("a.lua")), true),
        (with("file", Value::Null), true),
        (with("line", json!(3)), true),
        (with("line", json!(0)), false),
        (with("line", json!(4294967296u64)), false),
        (with("message", json!("m")), true),
        (with("criteria", json!(["c::AC-1"])), true),
        (with("criteria", Value::Null), false),
        (with("status", json!("ok")), false),
        (with("name", json!("")), false),
        (with("name", json!(" ")), false),
        (with("suite", json!("")), true),
        (with("time", json!(1)), false),
    ] {
        let file = json!({"format": "rein-test-results", "version": 1, "tests": [test]});
        assert_eq!(validator.is_valid(&file), accepted, "schema: {file}");
        let parsed = parse_test_results(file.to_string().as_bytes());
        assert_eq!(parsed.is_ok(), accepted, "parser: {file}");
    }
    let out = TestRepo::new().rein(&["schema", "test-results"]);
    assert_eq!(out.stdout, TEST_RESULTS_SCHEMA.as_bytes());
}

fn update(r: &TestRepo) -> (i32, Value) {
    let out = r.rein(&["escapes", "--update-baseline", "--format", "json"]);
    let updates = serde_json::from_slice(&out.stdout).unwrap_or(Value::Null);
    (out.status.code().unwrap(), updates)
}

/// The tests that rein's own contract `adapters` is judged by.
mod adapters {
    use super::*;

    #[test]
    fn ac_031_a_test_tool_without_junit_can_report() {
        let policy = check("t", "test", "test_results", "t.json", "");
        let name = "work::ac_001 works";
        let passed = results(&[(name, "passed"), ("b", "passed")]);
        let r = repo_with(&policy, FEATURE, &[("t.json", &passed)]);
        r.write("other.txt", b"x");
        let (code, s) = verify(&r);
        assert_eq!((code, found(&s)), (0, vec![]), "{s:#}");
        assert_eq!(s["checks"][0]["test_count"], 2);
        assert_eq!(s["criteria"][0]["tests"][0]["name"], name);

        let failed = results(&[(name, "passed"), ("b", "failed")]);
        r.write("t.json", failed.as_bytes());
        let (code, s) = verify(&r);
        assert_eq!((code, found(&s)), (1, vec!["test-failed"]));
        assert_eq!(finding(&s, "test-failed")["params"]["name"], "b");

        // Neither no tests nor half a file is a success.
        for (text, key) in [
            (results(&[]), "run-zero-tests"),
            (passed[..40].to_string(), "run-results-invalid"),
        ] {
            r.write("t.json", text.as_bytes());
            let (code, s) = verify(&r);
            assert_eq!((code, found(&s)), (3, vec![key]));
        }
    }

    #[test]
    fn ac_032_lint_results_are_violations_under_their_own_rule() {
        let r = repo_with(&lint(""), MANUAL, &[("lint.sarif", "")]);
        let (code, s) = with_lint(&r, &sarif(&[]));
        assert_eq!((code, rules(&s)), (0, vec![]));
        let results = [
            hit("E501", "error", "src/a.py", 7, false),
            hit("no-undef", "error", "src/b.js", 9, false),
            hit("W1", "warning", "src/a.py", 8, false),
            hit("N1", "note", "src/a.py", 8, false),
        ];
        let (code, s) = with_lint(&r, &sarif(&results));
        assert_eq!((code, rules(&s)), (1, vec!["RUFF-E501", "RUFF-no-undef"]));
        let first = finding(&s, "sarif-result");
        assert_eq!(first["location"], json!({"path": "src/a.py", "line": 7}));
        assert_eq!(first["raw_message"], "about E501");
        assert_eq!(first["check_id"], "lint");
        assert_eq!(finding(&s, "note-sarif-below")["params"]["count"], "2");
        let out = r.rein(&["verify", "fast"]);
        let text = String::from_utf8_lossy(&out.stdout).into_owned();
        assert!(text.contains("[RUFF-E501]"), "{text}");
        assert!(text.contains("src/a.py:7\n    about E501\n"), "{text}");
        let (code, s) = with_lint(&r, &sarif(&results[2..]));
        assert_eq!((code, rules(&s)), (0, vec![]));
    }

    #[test]
    fn ac_033_a_linter_that_did_not_analyze_is_undecidable() {
        let r = repo_with(&lint(""), MANUAL, &[("lint.sarif", "")]);
        let clean = sarif(&[]);
        for text in [
            "".to_string(),
            clean[..clean.len() - 9].to_string(),
            clean.replace("\"results\":[]", "\"results\":null"),
            r#"{"version": "2.1.0", "runs": []}"#.to_string(),
        ] {
            let (code, s) = with_lint(&r, &text);
            assert_eq!((code, rules(&s)), (3, vec!["CORE-RUN-003"]), "{text}");
        }
    }

    #[test]
    fn ac_034_a_new_suppression_is_a_violation() {
        let r = repo_with_escape();
        let both = sarif(&[
            hit("E1", "error", "a.py", 1, true),
            // Whatever it would have been worth.
            hit("W2", "note", "a.py", 2, true),
        ]);
        let new = escape("a.py", "W2", "two");
        let (code, s) = with_lint(&r, &both);
        assert_eq!((code, found(&s)), (1, vec!["escape-suppressed"]));
        let violation = finding(&s, "escape-suppressed");
        assert_eq!(violation["rule_id"], "CORE-ESC-001");
        assert_eq!(violation["params"]["escapes"], json!(new));
        let entry = |id: &str, state: &str, line: u32| {
            let place = json!({"path": "a.py", "line": line});
            json!({"kind": "suppression", "check_id": "lint", "id": id, "state": state,
                   "location": place})
        };
        let old = escape("a.py", "E1", "one");
        let expected = json!([entry(&old, "accepted", 1), entry(&new, "new", 2)]);
        assert_eq!(s["escapes"], expected);

        // The message says what a waiver needs.
        let waiver = |expires: &str| {
            let text = format!(
                "{}[[waiver]]\nrule = \"CORE-ESC-001\"\ncheck = \"lint\"\n\
                 escapes = ['{new}']\nreason = \"generated\"\n\
                 expires = \"{expires}\"\napproved_by = \"lead\"\n",
                lint("")
            );
            r.write_rein_toml(&text);
        };
        waiver("9999-12-31");
        let (code, s) = verify(&r);
        assert_eq!(code, 1);
        assert_eq!(found(&s), ["pol-mixed", "escape-suppressed"]);
        merged(&r, || waiver("9999-12-31"));
        let (code, s) = with_lint(&r, &both);
        assert_eq!((code, found(&s)), (0, vec!["note-waived"]));
        assert_eq!(finding(&s, "note-waived")["params"]["covers"], json!(new));
        let expected = json!([entry(&old, "accepted", 1), entry(&new, "waived", 2)]);
        assert_eq!(s["escapes"], expected);
        merged(&r, || waiver("2020-01-01"));
        let (code, s) = with_lint(&r, &both);
        assert_eq!(code, 1);
        assert_eq!(found(&s), ["waiver-expired", "escape-suppressed"]);
    }

    #[test]
    fn ac_035_moving_a_suppressed_line_passes() {
        let r = repo_with_escape();
        let at = |path: &str, line: u32| sarif(&[hit("E1", "error", path, line, true)]);
        r.write("a.py", b"zero\n\n    one\ntwo\n");
        let (code, s) = with_lint(&r, &at("a.py", 3));
        assert_eq!((code, found(&s)), (0, vec![]));
        r.remove("a.py");
        r.write("lib/b c.py", b"zero\none\n");
        let (code, s) = with_lint(&r, &at("lib/b%20c.py", 2));
        // It may be a swap, so a person has to see it.
        assert_eq!((code, found(&s)), (0, vec!["note-escape-edited"]));
        assert_eq!(s["escapes"][0]["state"], "accepted");
        assert_eq!(s["escapes"][0]["id"], escape("lib/b c.py", "E1", "one"));

        r.write("a.py", b"uno\n");
        let (code, s) = with_lint(&r, &at("a.py", 1));
        assert_eq!((code, found(&s)), (0, vec!["note-escape-edited"]));
        // Moved and edited at once is somebody's new decision.
        r.write("lib/b c.py", b"uno\n");
        assert_eq!(with_lint(&r, &at("lib/b%20c.py", 1)).0, 1);
    }

    #[test]
    fn ac_036_a_raised_escape_baseline_is_a_violation() {
        let r = repo_with_escape();
        r.git(&["checkout", "-q", "-B", "policy", "main"]);
        let (old, new) = (escape("a.py", "E1", "one"), escape("a.py", "W2", "two"));
        for (ids, expected, note) in [
            (Some(vec![&*old, &*new]), 1, Some("escape-baseline-raised")),
            (Some(vec![]), 0, None),
            (None, 0, Some("note-escape-baseline-gone")),
        ] {
            match ids {
                Some(ids) => r.write(ESCAPE_BASELINE_FILE, accepting(&ids).as_bytes()),
                None => r.remove(ESCAPE_BASELINE_FILE),
            }
            let (code, s) = verify(&r);
            assert_eq!(code, expected, "{s:#}");
            let keys = found(&s);
            assert_eq!(keys[0], "note-policy-change");
            assert_eq!(keys.get(1).copied(), note);
        }

        // Broken in between is not "never was one".
        r.write(ESCAPE_BASELINE_FILE, b"<<<<<<<");
        r.commit_all("broken");
        r.git(&["checkout", "-q", "-B", "main"]);
        r.git(&["checkout", "-q", "-B", "repair"]);
        r.write(ESCAPE_BASELINE_FILE, accepting(&[&old, &new]).as_bytes());
        let (code, s) = verify(&r);
        assert_eq!(code, 1);
        let raised = finding(&s, "escape-baseline-raised");
        assert_eq!(raised["params"]["escapes"], json!(new));
    }

    #[test]
    fn ac_040_what_rein_could_not_see_is_said() {
        let r = repo_with_escape();
        let silent = sarif(&[hit("W1", "warning", "a.py", 1, false)]);
        let silent = silent.replace(",\"suppressions\":[]", "");
        assert!(!silent.contains("suppressions"));
        for text in [silent, sarif(&[])] {
            let (code, s) = with_lint(&r, &text);
            assert_eq!(code, 0);
            let note = finding(&s, "note-suppression-unsupported");
            assert_eq!(note["params"]["check"], "lint");
        }
        merged(&r, || r.remove(ESCAPE_BASELINE_FILE));
        let (code, s) = verify(&r);
        assert_eq!(code, 0);
        finding(&s, "note-no-escape-baseline");
        assert_eq!(s["escapes"][0]["state"], "new");

        let r = repo_with_escape();
        merged(&r, || {
            r.write_rein_toml(&check("t", "other", "sarif", "lint.sarif", RUFF))
        });
        let (code, s) = verify(&r);
        assert_eq!(code, 0);
        assert_eq!(
            finding(&s, "note-escape-source-gone")["params"]["count"],
            "1"
        );

        let id = marker("tests/a.x", "@Skip");
        let undeclared = MARKERS.replace("skip = ['@Skip']\n", "");
        for policy in ["", undeclared.as_str()] {
            let r = repo_with_markers(policy, "@Skip\n", &[&id]);
            let (code, s) = verify(&r);
            assert_eq!(code, 0);
            finding(&s, "note-skip-marker-unsupported");
            let gone = finding(&s, "note-escape-source-gone");
            assert_eq!(gone["params"]["source"], "[markers]");
        }
    }

    #[test]
    fn ac_037_a_new_skip_marker_is_a_violation() {
        let old = marker("tests/a.x", "@Skip one");
        let r = repo_with_markers(MARKERS, "@Skip one\ntwo\n", &[&old]);
        assert_eq!(verify(&r).0, 0);
        // Neither the comment nor the file outside `test_files` counts.
        r.write("tests/a.x", b"zero\n@Skip one\ntwo // @Skip\n");
        r.write("src/a.x", b"@Skip\n");
        let (code, s) = verify(&r);
        assert_eq!((code, found(&s)), (0, vec![]));
        r.write("tests/b/new.x", b"  @Skip two\n");
        let (code, s) = verify(&r);
        assert_eq!((code, found(&s)), (1, vec!["escape-skip-marker"]));
        let new = marker("tests/b/new.x", "@Skip two");
        let violation = finding(&s, "escape-skip-marker");
        assert_eq!(violation["rule_id"], "CORE-ESC-002");
        assert_eq!(violation["params"]["escapes"], json!(new));
        let entry = |id: &str, state: &str, path: &str, line: u32, text: &str| {
            let place = json!({"path": path, "line": line});
            json!({"kind": "skip-marker", "check_id": null, "id": id, "state": state,
                   "location": place, "text": text})
        };
        let expected = json!([
            entry(&old, "accepted", "tests/a.x", 2, "@Skip one"),
            entry(&new, "new", "tests/b/new.x", 1, "@Skip two"),
        ]);
        assert_eq!(s["escapes"], expected);

        let policy = std::fs::read_to_string(r.path().join("rein.toml")).unwrap();
        merged(&r, || {
            let waiver = format!(
                "{policy}[[waiver]]\nrule = \"CORE-ESC-002\"\nescapes = ['{new}']\n\
                 reason = \"r\"\nexpires = \"9999-12-31\"\napproved_by = \"lead\"\n"
            );
            r.write("rein.toml", waiver.as_bytes());
        });
        r.write("tests/b/new.x", b"@Skip two\n");
        let (code, s) = verify(&r);
        assert_eq!((code, found(&s)), (0, vec!["note-waived"]));
        assert_eq!(finding(&s, "note-waived")["params"]["check"], "[markers]");
    }

    #[test]
    fn ac_038_markers_that_match_no_file_are_undecidable() {
        let typo = MARKERS.replace("tests/**", "test/**");
        let r = repo_with_markers(&typo, "@Skip\n", &[]);
        r.write("x", b"");
        let (code, s) = verify(&r);
        assert_eq!((code, found(&s)), (3, vec!["markers-no-files"]));
        assert_eq!(
            finding(&s, "markers-no-files")["params"]["patterns"],
            "test/**"
        );

        // Or it would stop everybody once it is merged.
        let right = std::fs::read_to_string(r.path().join("rein.toml")).unwrap();
        merged(&r, || {
            r.write("rein.toml", right.replace("test/**", "tests/**").as_bytes())
        });
        r.git(&["checkout", "-q", "-B", "policy", "main"]);
        r.write("rein.toml", right.as_bytes());
        let (code, s) = verify(&r);
        assert_eq!(code, 3);
        finding(&s, "markers-no-files");
    }

    /// `main` has the test `ac_001_works` of the contract `work` in this file.
    fn repo_with_test(source: &str) -> TestRepo {
        let policy = check("t", "test", "test_results", "t.json", "") + MARKERS;
        let name = "work::ac_001_works";
        let tests = results(&[(name, "passed"), ("other", "passed")]);
        let r = repo_with(
            &policy,
            FEATURE,
            &[("tests/a.x", source), ("t.json", &tests)],
        );
        r.write("x", b"");
        r
    }

    const EMPTY: &str = "fn ac_001_works() {\n  // assert!(later)\n  check(1)\n}\n\
                         fn other() { assert!(1) }\n";

    #[test]
    fn ac_039_an_empty_test_does_not_cover_a_criterion() {
        let r = repo_with_test(EMPTY);
        let (code, s) = verify(&r);
        assert_eq!((code, found(&s)), (1, vec!["con-empty-test"]));
        let empty = finding(&s, "con-empty-test");
        assert_eq!(empty["rule_id"], "CORE-CON-003");
        let params =
            json!({"contract": "work", "criterion": "AC-001", "test": "work::ac_001_works"});
        assert_eq!(empty["params"], params);
        assert_eq!(s["criteria"][0]["status"], "open");
        r.write("tests/a.x", EMPTY.replace("// ", "").as_bytes());
        let (code, s) = verify(&r);
        assert_eq!((code, found(&s)), (0, vec![]));
        assert_eq!(s["criteria"][0]["status"], "passed");

        // rein cannot tell, and says so.
        r.write("tests/a.x", b"fn generated() {}\n");
        let (code, s) = verify(&r);
        assert_eq!((code, found(&s)), (0, vec!["note-empty-test-unlocated"]));
        let note = finding(&s, "note-empty-test-unlocated");
        assert_eq!(note["params"]["tests"], "work::ac_001_works");
    }

    #[test]
    fn a_helper_can_be_declared_as_an_assertion() {
        let r = repo_with_test(EMPTY);
        let policy = std::fs::read_to_string(r.path().join("rein.toml")).unwrap();
        let wider = policy.replace("'\\bassert'", "'\\bassert', '\\bcheck\\('");
        assert_ne!(policy, wider);
        r.write("rein.toml", wider.as_bytes());
        let (code, s) = verify(&r);
        assert_eq!((code, found(&s)), (1, vec!["pol-mixed", "con-empty-test"]));
        merged(&r, || r.write("rein.toml", wider.as_bytes()));
        r.write("x", b"changed");
        let (code, s) = verify(&r);
        assert_eq!((code, found(&s)), (0, vec![]));
    }

    /// `main` has every source of escapes: a test check, a linter and
    /// markers, and baselines that accept one of each.
    fn repo_with_every_kind() -> TestRepo {
        let policy = check("t", "test", "test_results", "t.json", "") + &lint("") + MARKERS;
        let files = [
            ("t.json", &*results(&[("a", "passed"), ("z", "skipped")])),
            ("a.py", "one\ntwo\n"),
            ("lint.sarif", &sarif(&[hit("E1", "error", "a.py", 1, true)])),
            ("tests/a.x", "@Skip one\n"),
        ];
        let r = repo_with(&policy, MANUAL, &files);
        r.git(&["checkout", "-q", "main"]);
        let (code, updates) = update(&r);
        assert_eq!(code, 0);
        let entry = |file: &str, source: &str| json!({"file": file, "source": source, "added": 1, "dropped": [], "refused": []});
        let expected = json!([
            entry(BASELINE_FILE, "t"),
            entry(ESCAPE_BASELINE_FILE, "lint"),
            entry(ESCAPE_BASELINE_FILE, "[markers]"),
        ]);
        assert_eq!(updates, expected);
        merged(&r, || ());
        r
    }

    fn baselines(r: &TestRepo) -> [Vec<u8>; 2] {
        [BASELINE_FILE, ESCAPE_BASELINE_FILE].map(|f| std::fs::read(r.path().join(f)).unwrap())
    }

    #[test]
    fn ac_041_escapes_shows_and_updates_every_kind() {
        let r = repo_with_every_kind();
        let (code, s) = verify(&r);
        let notes = vec!["note-debt", "note-nothing-changed"];
        assert_eq!((code, found(&s)), (0, notes));
        let out = r.rein(&["escapes"]);
        let text = String::from_utf8_lossy(&out.stdout).into_owned();
        let (one, skip) = (
            escape("a.py", "E1", "one"),
            marker("tests/a.x", "@Skip one"),
        );
        for part in ["s :: z", &*one, &*skip, "[markers]"] {
            assert!(text.contains(part), "no {part} in {text}");
        }

        // One goes and one comes, in another file.
        let old = baselines(&r);
        merged(&r, || {
            r.write("a.py", b"uno\ntwo\n");
            r.write("b.py", b"three\n");
            let results = [
                hit("E1", "error", "a.py", 1, true),
                hit("E1", "error", "b.py", 1, true),
            ];
            r.write("lint.sarif", sarif(&results).as_bytes());
            r.write("tests/a.x", b"one\n");
            r.write("tests/b.x", b"@Skip two\n");
        });
        r.git(&["checkout", "-q", "main"]);
        let (code, updates) = update(&r);
        assert_eq!(code, 0);
        let edited = escape("a.py", "E1", "uno");
        let new = escape("b.py", "E1", "three");
        assert_eq!(updates[1]["added"], 1);
        assert_eq!(updates[1]["dropped"], json!([one]));
        assert_eq!(updates[1]["refused"], json!([new]));
        assert_eq!(updates[2]["dropped"], json!([skip]));
        assert_eq!(
            updates[2]["refused"],
            json!([marker("tests/b.x", "@Skip two")])
        );
        let now = baselines(&r);
        assert_eq!(now[0], old[0]);
        let accepted = EscapeBaseline::parse(&now[1]).unwrap();
        assert!(accepted.checks["lint"].iter().eq([&edited]));
        assert_eq!(accepted.markers, Some([].into()));
    }

    /// Or it would stay accepted when the waiver has expired.
    #[test]
    fn an_update_accepts_nothing_that_is_waived() {
        let r = repo_with_every_kind();
        let new = marker("tests/a.x", "@Skip two");
        merged(&r, || {
            let policy = std::fs::read_to_string(r.path().join("rein.toml")).unwrap();
            let waiver = format!(
                "\n[[waiver]]\nrule = \"CORE-ESC-002\"\nescapes = ['{new}']\nreason = \"r\"\n\
                 expires = \"2999-01-01\"\napproved_by = \"a\"\n"
            );
            r.write("rein.toml", (policy + &waiver).as_bytes());
            r.write("tests/a.x", b"@Skip two\n");
            let tests = [("a", "passed"), ("b", "skipped"), ("z", "skipped")];
            r.write("t.json", results(&tests).as_bytes());
        });
        r.git(&["checkout", "-q", "main"]);
        let text = r.rein(&["escapes", "--update-baseline"]);
        let text = String::from_utf8_lossy(&text.stdout).into_owned();
        // Nobody should delete a test because of this.
        let run_again = text.find("has to run").expect(&text);
        assert!(run_again < text.find("has to go").expect(&text), "{text}");
        r.git(&["checkout", "-q", "-f", "main"]);
        let (code, updates) = update(&r);
        assert_eq!(code, 0);
        assert_eq!(updates[2]["refused"], json!([new]));
        let accepted = EscapeBaseline::parse(&baselines(&r)[1]).unwrap();
        assert_eq!(accepted.markers, Some([].into()));
    }

    /// Or all of them would be new once the tool tells again.
    #[test]
    fn an_update_keeps_what_the_tool_no_longer_tells() {
        let r = repo_with_every_kind();
        let old = baselines(&r);
        let mut silent = hit("E1", "note", "a.py", 1, false);
        silent.as_object_mut().unwrap().remove("suppressions");
        merged(&r, || {
            r.write("lint.sarif", sarif(&[silent.clone()]).as_bytes())
        });
        r.git(&["checkout", "-q", "main"]);
        assert_eq!(update(&r).0, 0);
        assert_eq!(baselines(&r), old);
    }

    /// PowerShell and older editors on Windows write these.
    #[test]
    fn utf_16_test_files_are_read() {
        let new = marker("tests/b.x", "@Skip two");
        let units: Vec<u16> = "// 주석\r\n@Skip two\r\n".encode_utf16().collect();
        let little: Vec<u8> = units.iter().flat_map(|u| u.to_le_bytes()).collect();
        let big: Vec<u8> = units.iter().flat_map(|u| u.to_be_bytes()).collect();
        let r = repo_with_markers(MARKERS, "one\n", &[]);
        for (what, bytes) in [
            ("little", [&b"\xff\xfe"[..], &little].concat()),
            ("big", [&b"\xfe\xff"[..], &big].concat()),
            ("little without a mark", little),
            ("big without a mark", big),
        ] {
            r.write("tests/b.x", &bytes);
            let (code, s) = verify(&r);
            assert_eq!((code, found(&s)), (1, vec!["escape-skip-marker"]), "{what}");
            let escapes = &finding(&s, "escape-skip-marker")["params"]["escapes"];
            assert_eq!(escapes, &json!(new), "{what}");
        }
        // A picture among the test data is no reason to stop.
        r.write(
            "tests/b.x",
            b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\x01\0\0\0\x01\0",
        );
        let (code, s) = verify(&r);
        assert_eq!((code, found(&s)), (0, vec![]));
    }

    /// Bytes that make the file look like something else, but that whatever
    /// runs the tests may not mind.
    #[test]
    fn odd_bytes_hide_no_marker() {
        let r = repo_with_markers(MARKERS, "two\n", &[]);
        for (what, bytes) in [
            ("a mark of UTF-16", &b"\xff\xfeecho x\n@Skip one\n"[..]),
            ("the other mark", b"\xfe\xffecho x\n@Skip one\n"),
            ("a mark and a zero", b"\xff\xfeecho \0x\n@Skip one\n"),
            ("a zero in a pattern", b"/\0/; @Skip one\n"),
            ("UTF-32", b"\xff\xfe\0\0@\0\0\0S\0\0\0k\0\0\0i\0\0\0p\0\0\0"),
        ] {
            r.write("tests/a.x", bytes);
            let (code, s) = verify(&r);
            assert_eq!((code, rules(&s)), (1, vec!["CORE-ESC-002"]), "{what}");
            assert_eq!(s["escapes"].as_array().unwrap().len(), 1, "{what}");
        }
        // As it was before zeros meant anything.
        let line = "f(\"a\0b\"); @Skip";
        let r = repo_with_markers(MARKERS, line, &[&marker("tests/a.x", line)]);
        r.write("src/b", b"");
        let (code, s) = verify(&r);
        assert_eq!((code, rules(&s)), (0, vec![]));
        assert_eq!(s["escapes"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn a_failed_replace_names_the_baseline() {
        let policy = check("t", "test", "test_results", "t.json", "") + &lint("");
        let files = [
            ("t.json", &*results(&[("a", "passed")])),
            ("lint.sarif", &sarif(&[])),
        ];
        let r = repo_with(&policy, MANUAL, &files);
        r.git(&["checkout", "-q", "main"]);
        // git does not see an empty folder.
        std::fs::create_dir_all(r.path().join(ESCAPE_BASELINE_FILE)).unwrap();
        let out = r.rein(&["escapes", "--update-baseline"]);
        let text = String::from_utf8_lossy(&out.stderr).into_owned();
        assert_eq!(out.status.code(), Some(2), "{text}");
        assert!(text.contains("CORE-ARG-002"), "{text}");
        let problem = text.find(ESCAPE_BASELINE_FILE).expect(&text);
        let replaced = text.find(BASELINE_FILE).expect(&text);
        assert!(problem < replaced, "{text}");
        assert!(r.path().join(BASELINE_FILE).is_file());
        let left = std::fs::read_dir(r.path().join(".rein/out")).unwrap();
        let left = left.map(|entry| entry.unwrap().file_name().into_string().unwrap());
        let left: Vec<String> = left.filter(|name| name.ends_with(".tmp")).collect();
        assert_eq!(left, Vec::<String>::new());

        // Then nothing has changed, and nothing says that it has.
        r.remove(BASELINE_FILE);
        std::fs::create_dir(r.path().join(BASELINE_FILE)).unwrap();
        let out = r.rein(&["escapes", "--update-baseline"]);
        let text = String::from_utf8_lossy(&out.stderr).into_owned();
        assert_eq!(out.status.code(), Some(2), "{text}");
        assert!(text.contains(BASELINE_FILE), "{text}");
        assert!(!text.contains(ESCAPE_BASELINE_FILE), "{text}");
    }

    #[test]
    fn escapes_names_markers_that_were_not_counted() {
        let r = repo_with_every_kind();
        r.remove("tests/a.x");
        assert_eq!(verify(&r).0, 3);
        let out = r.rein(&["escapes", "--format", "json"]);
        let report: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(report["unmeasured"], json!(["[markers]"]));
    }

    #[test]
    fn a_failed_check_changes_neither_baseline() {
        let r = repo_with_every_kind();
        let old = baselines(&r);
        let more = results(&[("a", "passed"), ("b", "passed")]);
        for (file, broken) in [
            ("lint.sarif", sarif(&[hit("E1", "error", "a.py", 2, false)])),
            ("lint.sarif", "{".to_string()),
            ("t.json", results(&[("a", "failed")])),
        ] {
            r.git(&["checkout", "-q", "-f", "main"]);
            r.write("t.json", more.as_bytes());
            r.write("tests/a.x", b"one\n");
            r.write(file, broken.as_bytes());
            r.commit_all("broken");
            assert_eq!(update(&r).0, 2, "{file}");
            assert_eq!(baselines(&r), old);
            r.git(&["reset", "-q", "--hard", "HEAD~1"]);
        }
    }

    #[test]
    fn escapes_names_a_linter_that_was_not_measured() {
        let always = check("t", "test", "test_results", "t.json", "");
        let policy = always + &lint("when_changed = [\"src/**\"]\n");
        let files = [
            ("lint.sarif", &*sarif(&[])),
            ("t.json", &results(&[("a", "passed")])),
        ];
        let r = repo_with(&policy, MANUAL, &files);
        r.write("x", b"");
        assert_eq!(verify(&r).0, 0);
        let out = r.rein(&["escapes", "--format", "json"]);
        let shown: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(shown["unmeasured"], json!(["lint"]));
    }
}

mod scoped_markers {
    use super::*;

    const GROUPS: &str = r##"
[[markers]]
test_files = ["api/**"]
assertion = ['shouldBe']
skip = ['@Disabled']
comment = ["//"]
[[markers]]
test_files = ["web/**"]
assertion = ['\bexpect\(']
skip = ['\.skip\(']
comment = ["#"]
[[markers]]
test_files = ["web/**"]
skip = ['it\.skip\(']
comment = ["#"]
"##;

    fn mixed(groups: &str) -> TestRepo {
        let policy = check("t", "test", "test_results", "t.json", "") + groups;
        let tests = results(&[("work::ac_001_works", "passed")]);
        let files = [
            (
                "api/a.kt",
                "fn ac_001_works() { expect(1) // shouldBe\n stream.skip(1) }",
            ),
            ("web/a.ts", "expect(1) // @Disabled\n# it.skip(1)"),
            ("t.json", tests.as_str()),
            (
                ESCAPE_BASELINE_FILE,
                r#"{"format":"rein-escape-baseline","version":1,"checks":{},"markers":[]}"#,
            ),
        ];
        let r = repo_with(&policy, FEATURE, &files);
        r.write("x", b"");
        r
    }

    #[test]
    fn ac_100_only_patterns_of_the_file_count() {
        let r = mixed(GROUPS);
        let (code, s) = verify(&r);
        assert_eq!((code, found(&s)), (1, vec!["con-empty-test"]));
        r.write("api/a.kt", b"fn ac_001_works() { 1 shouldBe 1 }");
        assert_eq!(verify(&r).0, 0);
        r.write("web/a.ts", b"it.skip(1)");
        let (code, s) = verify(&r);
        assert_eq!((code, rules(&s)), (1, vec!["CORE-ESC-002"]));
        assert_eq!(s["escapes"].as_array().unwrap().len(), 1);
        assert_eq!(s["escapes"][0]["id"], marker("web/a.ts", "it.skip(1)"));
    }

    #[test]
    fn ac_100_kotlin_patterns_do_not_count_in_typescript() {
        let r = mixed(GROUPS);
        r.write("api/a.kt", b"stream.skip(1)");
        r.write(
            "web/a.ts",
            b"function ac_001_works() { const shouldBe = 1 }",
        );
        let (code, s) = verify(&r);
        assert_eq!((code, found(&s)), (1, vec!["con-empty-test"]));
        r.write("web/a.ts", b"function ac_001_works() { expect(1).toBe(1) }");
        assert_eq!(verify(&r).0, 0);
    }

    #[test]
    fn ac_100_baseline_counts_each_matching_line_once() {
        let r = mixed(GROUPS);
        r.git(&["checkout", "-q", "main"]);
        r.write("web/a.ts", b"it.skip(1)");
        r.commit_all("new skip");
        let (code, updates) = update(&r);
        assert_eq!(code, 0);
        assert_eq!(updates[1]["source"], "[markers]");
        assert_eq!(
            updates[1]["refused"],
            json!([marker("web/a.ts", "it.skip(1)")])
        );
    }

    #[test]
    fn ac_103_overlapping_groups_keep_the_waived_reading_in_either_order() {
        let line = "@Skip x\0it(1)";
        let id = marker("tests/a.x", line);
        let waiver = format!(
            "[[waiver]]\nrule = 'CORE-ESC-002'\nescapes = ['{id}']\n\
             reason = 'r'\nexpires = '9999-12-31'\napproved_by = 'lead'\n"
        );
        let group = |pattern: &str| {
            format!("[[markers]]\ntest_files = ['tests/**']\nskip = ['{pattern}']\n")
        };
        let literal = group("@Skip");
        let decoded = group("xit");
        for groups in [
            "[markers]\ntest_files = ['tests/**']\nskip = ['@Skip', 'xit']\n".to_string(),
            format!("{decoded}{literal}"),
            format!("{literal}{decoded}"),
        ] {
            let r = repo_with_markers(&(groups + &waiver), line, &[]);
            r.write("x", b"");
            let (code, s) = verify(&r);
            assert_eq!(code, 0, "{}", s["escapes"]);
            assert_eq!(s["escapes"].as_array().unwrap().len(), 1);
            assert_eq!(s["escapes"][0]["id"], id);
            assert_eq!(s["escapes"][0]["state"], "waived");
        }
    }

    #[test]
    fn ac_101_each_group_needs_files() {
        let r = mixed(&GROUPS.replacen("web/**", "typo/**", 1));
        let (code, s) = verify(&r);
        assert_eq!(code, 3);
        assert_eq!(
            finding(&s, "markers-no-files")["params"]["patterns"],
            "typo/**"
        );
    }

    #[test]
    fn ac_102_preview_names_groups_and_counts_distinct_files() {
        let r = mixed(GROUPS);
        let out = r.rein(&["escapes", "--markers", "--format", "json"]);
        assert!(out.status.success());
        let report: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(report["files"], 2);
        let patterns = &report["patterns"];
        assert_eq!(patterns[0]["group"], 1);
        assert_eq!(patterns[0]["lines"], json!([]));
        assert_eq!(patterns[2]["lines"], json!([]));
        assert_eq!(patterns[3]["group"], 2);
        assert_eq!(patterns[3]["lines"].as_array().unwrap().len(), 1);
        assert_eq!(patterns[3]["lines"][0]["path"], "web/a.ts");
        assert_eq!(patterns[4]["group"], 3);
        for lang in ["ko", "en"] {
            let out = r.rein(&["escapes", "--markers", "--lang", lang]);
            assert!(String::from_utf8_lossy(&out.stdout).contains("[[markers]] #3"));
        }
    }
}
