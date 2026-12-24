//! `rein contract new` and `rein contract status`.

mod common;

use std::process::Output;

use common::{TestRepo, fake_tool};
use rein_core::contract::Contract;
use serde_json::{Value, json};

/// `main` with one test check that reports `cases`; HEAD is `feat`.
fn repo(cases: &str) -> TestRepo {
    let r = TestRepo::new();
    let junit = "{junit_dir}/r.xml";
    r.write_rein_toml(&format!(
        "[[check]]\nid = \"unit\"\nprogram = '{}'\nkind = \"test\"\n\
         args = ['--junit', '{junit}', '--cases', '{cases}']\n\
         results = {{ junit = \"{junit}\" }}\n",
        fake_tool()
    ));
    r.write(".gitignore", b".rein/out/\n");
    r.commit_all("setup");
    r.git(&["checkout", "-q", "-b", "feat"]);
    r
}

const FILLED: &str = "kind = \"feature\"\ncovers = [\"src/x/**\"]\n\
    [[criterion]]\nid = \"AC-001\"\nkind = \"ensures\"\ntext = \"locks the account\"\n\
    [[criterion]]\nid = \"AC-002\"\nkind = \"ensures\"\ntext = \"tells people\"\n\
    verify = \"manual\"\n";

fn code(out: &Output) -> i32 {
    out.status.code().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8(bytes.to_vec()).unwrap()
}

fn read(r: &TestRepo, path: &str) -> String {
    std::fs::read_to_string(r.path().join(path)).unwrap()
}

fn status(r: &TestRepo, args: &[&str]) -> Value {
    let out = r.rein(&[&["contract", "status", "--format", "json"], args].concat());
    assert_eq!(code(&out), 0, "{}", text(&out.stderr));
    serde_json::from_slice(&out.stdout).unwrap()
}

#[test]
fn new_creates_a_template_that_does_not_pass_unfilled() {
    let r = repo("pass:login::ac_001");
    let out = r.rein(&["contract", "new", "login"]);
    assert_eq!(code(&out), 0, "{}", text(&out.stderr));
    for file in ["contracts/login/acceptance.toml", "contracts/login/spec.md"] {
        assert!(text(&out.stdout).contains(file));
    }
    let template = read(&r, "contracts/login/acceptance.toml");
    assert!(template.contains("login::AC-001"), "{template}");
    let out = r.rein(&["verify", "fast"]);
    assert_eq!(code(&out), 1);
    assert!(text(&out.stdout).contains("[CORE-CON-004]"));
}

#[test]
fn filled_template_is_valid() {
    let r = repo("pass:login::ac_001");
    r.rein(&["contract", "new", "login"]);
    let spec = read(&r, "contracts/login/spec.md");
    let filled = read(&r, "contracts/login/acceptance.toml")
        .replace("covers = []", "covers = [\"src/x/**\"]")
        .replace("text = \"\"", "text = \"locks\"");
    let parse = |acceptance: &str, spec: &str| {
        Contract::parse("login", acceptance.as_bytes(), spec.as_bytes())
    };
    let problem = parse(&filled, &spec).unwrap_err();
    assert_eq!(problem.message_key, "why-spec-empty");
    let contract = parse(&filled, &(spec + "Lock accounts.\n")).unwrap();
    assert_eq!(contract.criteria[0].id, "AC-001");
}

#[test]
fn new_picks_an_unused_criterion_number() {
    let r = repo("pass:x");
    let with_id = |id: &str| FILLED.replace("AC-001", id);
    r.write_contract("one", &with_id("AC-003"));
    r.write_contract("two", &with_id("ac_007"));
    r.write_contract("other", &with_id("REQ-90"));
    r.write_contract("broken", "id = [\"AC-500\"\n");
    r.rein(&["contract", "new", "login"]);
    let template = read(&r, "contracts/login/acceptance.toml");
    assert!(template.contains("id = \"AC-008\""), "{template}");
}

#[test]
fn new_chore_has_no_criterion() {
    let r = repo("pass:x");
    assert_eq!(code(&r.rein(&["contract", "new", "tidy", "--chore"])), 0);
    let template = read(&r, "contracts/tidy/acceptance.toml");
    assert!(template.contains("kind = \"chore\""));
    assert!(!template.contains("criterion"), "{template}");
}

#[test]
fn new_refuses_bad_or_existing_id_and_writes_nothing() {
    let r = repo("pass:x");
    r.write("contracts/taken/note.md", b"mine\n");
    for id in ["Bad_ID", "../up", "taken"] {
        let out = r.rein(&["contract", "new", id, "--format", "json"]);
        assert_eq!(code(&out), 2, "{id}");
        assert!(text(&out.stderr).contains("[CORE-ARG-001]"));
        assert_eq!(text(&out.stdout), "");
    }
    assert_eq!(read(&r, "contracts/taken/note.md"), "mine\n");
    let changed = r.git(&["status", "--porcelain", "-uall"]);
    assert_eq!(changed, "?? contracts/taken/note.md\n");
}

#[test]
fn new_works_from_a_subdirectory_and_in_korean() {
    let r = repo("pass:x");
    r.write("src/x/a.txt", b"a\n");
    let args = [
        "contract", "new", "login", "--lang", "ko", "--format", "json",
    ];
    let mut command = r.rein_command(&args);
    let out = command
        .current_dir(r.path().join("src/x"))
        .output()
        .unwrap();
    let json: Value = serde_json::from_slice(&out.stdout).unwrap();
    let files = ["contracts/login/acceptance.toml", "contracts/login/spec.md"];
    assert_eq!(json, json!({"id": "login", "files": files}));
    let spec = read(&r, "contracts/login/spec.md");
    assert!(spec.starts_with("# login\n"), "{spec}");
    assert!(spec.contains("게으른 구현") && spec.trim_end().ends_with("-->"));
}

#[test]
fn status_shows_links_uncovered_files_and_unknown_criteria() {
    let r = repo("pass:login::ac_001");
    r.write_contract("login", FILLED);
    r.write("src/x/a.txt", b"a\n");
    r.write("other.txt", b"b\n");
    let out = r.rein(&["contract", "status"]);
    assert_eq!(code(&out), 0);
    let shown = text(&out.stdout);
    for part in [
        "contract login  feature  new\n",
        "UNKNOWN  AC-001  locks the account\n",
        "MANUAL   AC-002  tells people\n",
        "[CORE-CON-001]",
        "    other.txt\n",
        "`rein verify fast`",
    ] {
        assert!(shown.contains(part), "no {part:?} in\n{shown}");
    }
    assert!(!r.path().join(".rein").exists(), "status ran something");
    let s = status(&r, &[]);
    assert_eq!(s["uncovered"], json!(["other.txt"]));
    assert_eq!(s["criteria"][0]["status"], Value::Null);
    assert_eq!(s["criteria"][1]["status"], "manual");
    assert_eq!(s["evidence"], Value::Null);
}

#[test]
fn status_without_a_contract_says_so() {
    let r = repo("pass:x");
    assert!(text(&r.rein(&["contract", "status"]).stdout).contains("No contract is linked"));
}

#[test]
fn status_uses_the_last_record_only_when_nothing_changed() {
    let r = repo("pass:login::ac_001");
    r.write_contract("login", FILLED);
    r.write("src/x/a.txt", b"a\n");
    r.commit_all("feature");
    let first = |s: &Value| s["criteria"][0]["status"].clone();
    let verify = || assert_eq!(code(&r.rein(&["verify", "fast"])), 0);
    verify();
    let s = status(&r, &[]);
    assert_eq!(first(&s), "passed");
    assert_eq!(s["evidence"]["profile"], "fast");
    assert!(text(&r.rein(&["contract", "status"]).stdout).contains("PASS    AC-001"));

    r.write("src/x/a.txt", b"b\n");
    let s = status(&r, &[]);
    assert_eq!((first(&s), &s["evidence"]), (Value::Null, &Value::Null));
    r.write("src/x/a.txt", b"a\n");
    assert_eq!(first(&status(&r, &[])), "passed");
    r.commit_all("an empty commit");
    assert_eq!(first(&status(&r, &[])), Value::Null);

    // The record must be about the same contracts.
    verify();
    r.git(&["checkout", "-q", "main"]);
    r.write_contract("more", &FILLED.replace("AC-001", "AC-009"));
    r.commit_all("another contract");
    r.git(&["checkout", "-q", "feat"]);
    r.git(&["merge", "-q", "--no-edit", "main"]);
    verify();
    assert_eq!(first(&status(&r, &[])), "passed");
    assert_eq!(first(&status(&r, &["--contract", "more"])), Value::Null);
}

#[test]
fn status_ignores_a_record_it_cannot_read() {
    let r = repo("pass:login::ac_001");
    r.write_contract("login", FILLED);
    r.write(".rein/out/summary.json", b"{");
    assert_eq!(status(&r, &[])["evidence"], Value::Null);
}

#[test]
fn status_json_is_only_json() {
    let r = repo("pass:x");
    r.write("other.txt", b"b\n");
    let out = r.rein(&["contract", "status", "--format", "json", "--lang", "ko"]);
    let json: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(json["findings"][0]["message_key"], "con-no-contract");
    assert_eq!(json["contracts"], json!([]));
}

#[test]
fn status_with_unknown_flag_contract_exits_two() {
    let out = repo("pass:x").rein(&["contract", "status", "--contract", "nope"]);
    assert_eq!(code(&out), 2);
    assert!(text(&out.stderr).contains("[CORE-ARG-001]"));
    assert_eq!(text(&out.stdout), "");
}
