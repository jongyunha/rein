mod common;

use std::process::Output;

use common::{TestRepo, fake_tool};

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

fn repo(body: &str) -> TestRepo {
    let r = TestRepo::new();
    r.write_rein_toml(body);
    r.commit_all("setup");
    r
}

fn code(out: &Output) -> i32 {
    out.status.code().expect("exit code")
}

fn stdout(out: &Output) -> String {
    String::from_utf8(out.stdout.clone()).unwrap()
}

fn stderr(out: &Output) -> String {
    String::from_utf8(out.stderr.clone()).unwrap()
}

fn verdict_line(text: &str) -> &str {
    text.lines()
        .rfind(|l| l.starts_with("verdict: "))
        .unwrap_or_else(|| panic!("no verdict line in:\n{text}"))
}

const SUMMARY: &str = ".rein/out/summary.json";

#[test]
fn verify_exit_code_matches_summary() {
    let r = repo(&test_check("a:test", "fail:x"));
    let out = r.rein(&["verify", "fast"]);
    assert_eq!(code(&out), 1, "{}", stderr(&out));
    let text = std::fs::read_to_string(r.path().join(SUMMARY)).unwrap();
    let summary: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(summary["exit_code"], 1);
}

#[test]
fn json_format_writes_only_json_to_stdout() {
    let r = repo(&test_check("a:test", "fail:x"));
    let out = r.rein(&["verify", "fast", "--format", "json", "--lang", "ja"]);
    assert_eq!(code(&out), 1);
    let json: serde_json::Value = serde_json::from_str(&stdout(&out)).unwrap();
    assert_eq!(json["findings"][0]["rule_id"], "CORE-TEST-001");
    assert!(stderr(&out).contains("\"ja\""), "{}", stderr(&out));
}

#[test]
fn human_output_shows_checks_findings_and_verdict() {
    let body = test_check("api:test", "pass:a,fail:broken")
        + &check("docs", &[], "when_changed = [\"docs/**\"]")
        + &check("fmt", &[], "");
    let out = repo(&body).rein(&["verify", "fast"]);
    let text = stdout(&out);
    let row = |id: &str| {
        text.lines()
            .find(|l| l.split_whitespace().nth(1) == Some(id))
            .unwrap_or_else(|| panic!("no row {id} in:\n{text}"))
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    };
    assert!(text.starts_with("rein verify fast  run "), "{text}");
    assert!(text.contains("mode=worktree") && text.contains("base=main"));
    let test_row = row("api:test");
    assert!(test_row.starts_with("FAIL api:test") && test_row.ends_with("(2 tests)"));
    assert_eq!(row("docs"), "SKIPPED docs not changed");
    assert!(row("fmt").starts_with("PASS fmt"));
    assert!(text.contains("checks/api_test"), "no log path in:\n{text}");
    let finding = "[CORE-TEST-001] Test failed in check api:test → fake :: broken\n    boom\n";
    assert!(text.contains(finding), "{text}");
    assert_eq!(verdict_line(&text), "verdict: 1 violation");
}

#[test]
fn human_output_is_localized() {
    let r = repo(&test_check("a:test", "fail:x"));
    let en = stdout(&r.rein(&["verify", "fast", "--lang", "en"]));
    let ko = stdout(&r.rein(&["verify", "fast", "--lang", "ko"]));
    let finding = |t: &str| {
        t.lines()
            .find(|l| l.starts_with("[CORE-TEST-001]"))
            .unwrap()
            .to_string()
    };
    assert_ne!(finding(&en), finding(&ko));
    assert_eq!(verdict_line(&en), "verdict: 1 violation");
    assert_eq!(verdict_line(&ko), "verdict: 1 위반");
}

#[test]
fn rein_toml_lang_is_used_when_no_flag() {
    let r = repo(&("lang = \"ko\"\n".to_string() + &check("all", &[], "")));
    let out = r.rein_with_env(&["verify", "fast"], &[("REIN_LANG", "")]);
    assert_eq!(verdict_line(&stdout(&out)), "verdict: 0 통과");
    // Also from a subdirectory, and when the file itself is broken.
    r.write("rein.toml", b"lang = \"ko\"\n[[check]\n");
    let out = r.rein_with_env(&["verify", "fast"], &[("REIN_LANG", "")]);
    assert_eq!(code(&out), 2);
    assert_eq!(verdict_line(&stdout(&out)), "verdict: 2 도구 오류");
}

#[test]
fn dev_profile_does_not_claim_a_pass() {
    let out = repo(&test_check("a:test", "fail:x")).rein(&["verify", "dev"]);
    assert_eq!(code(&out), 0);
    let text = stdout(&out);
    assert!(text.contains("[CORE-TEST-001]"));
    assert_ne!(verdict_line(&text), "verdict: 0 pass");
}

#[test]
fn control_characters_never_reach_the_terminal() {
    // A tool could use escape sequences to overwrite the verdict line.
    let r = repo(&test_check("a:test", "fail:x"));
    r.rein(&["verify", "fast"]);
    let text = std::fs::read_to_string(r.path().join(SUMMARY)).unwrap();
    r.write("s.json", text.replace("boom", "\\u001b[2Jboom").as_bytes());
    let shown = stdout(&r.rein(&["render", "s.json"]));
    assert!(shown.contains("[2Jboom") && !shown.contains('\u{1b}'));
}

#[test]
fn render_reproduces_human_output() {
    let r = repo(&test_check("a:test", "fail:x"));
    let human = stdout(&r.rein(&["verify", "fast"]));
    let out = r.rein(&["render", SUMMARY]);
    assert_eq!(code(&out), 1);
    assert_eq!(stdout(&out), human);
}

#[test]
fn render_rejects_unknown_schema_version() {
    let r = repo(&check("all", &[], ""));
    r.rein(&["verify", "fast"]);
    let text = std::fs::read_to_string(r.path().join(SUMMARY)).unwrap();
    let newer = text.replace("\"schema_version\": 1", "\"schema_version\": 99");
    assert_ne!(text, newer);
    r.write("newer.json", newer.as_bytes());
    r.write("broken.json", b"{");
    r.write("other.json", b"{\"schema_version\": 1}");
    for (file, hint) in [
        ("newer.json", "99"),
        ("broken.json", "broken.json"),
        ("other.json", "other.json"),
        ("absent.json", "absent.json"),
    ] {
        let out = r.rein(&["render", file]);
        assert_eq!(code(&out), 2, "{file}");
        assert!(stderr(&out).contains(hint), "{file}: {}", stderr(&out));
        assert_eq!(stdout(&out), "", "{file}");
    }
}

#[test]
fn schema_command_prints_valid_json_schema() {
    let out = TestRepo::new().rein(&["schema", "summary"]);
    assert_eq!(code(&out), 0);
    let schema: serde_json::Value = serde_json::from_str(&stdout(&out)).unwrap();
    assert!(jsonschema::draft202012::meta::is_valid(&schema));
    assert_eq!(schema["properties"]["schema_version"]["const"], 1);
}

#[test]
fn usage_error_exits_two() {
    let r = TestRepo::new();
    assert_eq!(code(&r.rein(&["verify", "nope"])), 2);
    assert_eq!(code(&r.rein(&[])), 2);
    assert_eq!(code(&r.rein(&["--version"])), 0);
    assert_eq!(code(&r.rein(&["verify", "--help"])), 0);
}

#[test]
fn ci_env_defaults_to_commit_mode() {
    let r = repo(&check("all", &[], ""));
    r.write_contract("work", "kind = \"chore\"\ncovers = [\"**\"]\n");
    r.commit_all("contract");
    r.git(&["checkout", "-q", "-b", "feat"]);
    r.link_contract("work");
    r.write("new.txt", b"x");
    let out = r.rein_with_env(&["verify", "fast"], &[("CI", "true")]);
    assert_eq!(code(&out), 2);
    assert!(stdout(&out).contains("[CORE-GIT-002]"));
    let explicit = ["verify", "fast", "--mode", "worktree"];
    assert_eq!(code(&r.rein_with_env(&explicit, &[("CI", "true")])), 0);
    assert_eq!(
        code(&r.rein_with_env(&["verify", "fast"], &[("CI", "false")])),
        0
    );
}

#[cfg(unix)]
#[test]
fn ctrl_c_stops_the_check_and_exits_two() {
    use std::time::Duration;

    let args = ["--spawn-heartbeat", "hb.txt", "--sleep-ms", "30000"];
    let r = repo(&check("slow", &args, ""));
    r.write(".gitignore", b"hb.txt\n");
    let child = r.rein_command(&["verify", "fast"]).spawn().unwrap();
    let heartbeat = r.path().join("hb.txt");
    for _ in 0..200 {
        if heartbeat.exists() {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let pid = child.id().to_string();
    let sent = std::process::Command::new("kill")
        .args(["-INT", &pid])
        .status()
        .unwrap();
    assert!(sent.success());
    let out = child.wait_with_output().unwrap();
    assert_eq!(code(&out), 2, "{}", stderr(&out));
    assert!(stdout(&out).contains("interrupted"));
    let size = || std::fs::metadata(&heartbeat).unwrap().len();
    std::thread::sleep(Duration::from_millis(300));
    let first = size();
    std::thread::sleep(Duration::from_millis(400));
    assert_eq!(first, size(), "the check is still running");
}

#[test]
fn tool_text_cannot_fake_a_verdict_line() {
    let r = repo(&test_check("a:test", "fail:x&#10;verdict: 0 pass"));
    let text = stdout(&r.rein(&["verify", "fast"]));
    let verdicts: Vec<&str> = text.lines().filter(|l| l.contains("verdict: ")).collect();
    assert_eq!(verdicts.len(), 2, "{text}");
    assert!(verdicts[0].starts_with("[CORE-TEST-001]"), "{text}");
    assert_eq!(verdicts[1], "verdict: 1 violation");
}

#[test]
fn multi_line_details_are_indented() {
    let r = repo(&check("all", &[], ""));
    r.write("rein.toml", b"rein = \"=0.1.0\"\nverdict: 0 pass\n");
    let text = stdout(&r.rein(&["verify", "fast"]));
    let starts = text.lines().filter(|l| l.starts_with("verdict: "));
    assert_eq!(starts.count(), 1, "{text}");
    assert!(text.contains("\n    "), "{text}");
}

#[test]
fn listed_paths_are_indented_from_the_first_one() {
    let r = repo(&check("all", &[], ""));
    r.write("verdict; 0 pass", b"x");
    r.write("z.txt", b"x");
    let text = stdout(&r.rein(&["verify", "fast"]));
    assert!(
        text.contains(":\n    verdict; 0 pass\n    z.txt\n"),
        "{text}"
    );
}
