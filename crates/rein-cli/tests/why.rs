//! What a check said itself when it failed.

mod common;

mod why_a_check_failed {
    use super::common::{TestRepo, fake_tool, json};
    use serde_json::Value;

    const TESTS: &str = "kind = \"test\"\nresults = { junit = \"{junit_dir}/r.xml\" }";

    /// The policy of one check that calls the fake tool with `args`, written
    /// as in TOML.
    fn check(args: &str, more: &str) -> String {
        let program = fake_tool();
        format!("[[check]]\nid = \"app:build\"\nprogram = '{program}'\nargs = [{args}]\n{more}\n")
    }

    fn repo(policy: &str) -> TestRepo {
        let r = TestRepo::new();
        r.write_rein_toml(policy);
        r.commit_all("setup");
        r
    }

    fn human(policy: &str) -> String {
        let out = repo(policy).rein(&["verify", "full"]);
        String::from_utf8(out.stdout).unwrap()
    }

    /// The finding `key` of the verdict.
    fn finding(policy: &str, key: &str) -> Value {
        let said = json(&repo(policy).rein(&["verify", "full", "--format", "json"]));
        let mut found = said["findings"].as_array().unwrap().iter();
        let found = found.find(|f| f["message_key"] == key);
        found.unwrap_or_else(|| panic!("{said:#}")).clone()
    }

    fn numbered(count: usize) -> String {
        let lines: Vec<String> = (1..=count).map(|n| format!("line {n}")).collect();
        lines.join("\\n")
    }

    #[test]
    fn ac_095_the_verdict_shows_what_the_check_said() {
        let args = r#""--stderr", "error: DATABASE_HOST is not set", "--exit", "1""#;
        let policy = check(args, "");
        let said = human(&policy);
        let at = said.find("[CORE-CHECK-001]").expect(&said);
        let lines: Vec<&str> = said[at..].lines().collect();
        assert!(lines[1].starts_with("    .rein/out/run-"), "{said}");
        assert!(lines[1].ends_with("/checks/app_build/stderr.log"), "{said}");
        assert_eq!(lines[2], "        error: DATABASE_HOST is not set");
        assert!(!said.contains("stdout.log"), "{said}");

        let found = finding(&policy, "check-failed");
        let output = found["output"].as_array().unwrap();
        assert_eq!(output.len(), 1, "{found:#}");
        assert_eq!(output[0]["text"], "error: DATABASE_HOST is not set");
        let log = output[0]["log"].as_str().unwrap();
        assert!(log.ends_with("/checks/app_build/stderr.log"), "{log}");
    }

    /// Many tools warn on one and give the reason on the other.
    #[test]
    fn ac_095_both_logs_are_shown() {
        let args = r#""--stderr", "warning: old", "--print", "a.ts: wrong", "--exit", "1""#;
        let found = finding(&check(args, ""), "check-failed");
        let output = found["output"].as_array().unwrap().iter();
        let texts: Vec<&Value> = output.map(|o| &o["text"]).collect();
        assert_eq!(texts, ["warning: old", "a.ts: wrong"]);
    }

    #[test]
    fn ac_095_only_the_last_lines_are_shown() {
        let long = "x".repeat(5000);
        let args = format!(r#""--stderr", "{}\n{long}", "--exit", "1""#, numbered(24));
        let policy = check(&args, "");
        let said = human(&policy);
        let has = |line: &str| said.lines().any(|l| l == format!("        {line}"));
        assert!(has("... (+5)") && has("line 6") && !has("line 5"), "{said}");
        assert!(said.lines().all(|l| l.len() < 1000), "{said}");

        let found = finding(&policy, "check-failed");
        assert_eq!(found["output"][0]["skipped_lines"], 5);
        let text = found["output"][0]["text"].as_str().unwrap();
        assert_eq!(text.lines().count(), 20);
    }

    #[test]
    fn ac_096_a_check_without_an_answer_shows_it_too() {
        let codes = "exit = { pass = [0], fail = [1], undecided = [3] }";
        let slow = "timeout = \"1s\"";
        for (last, more, key) in [
            (r#""--exit", "9""#, codes, "run-tool-error"),
            (r#""--exit", "3""#, codes, "run-undecided"),
            (r#""--exit", "1""#, TESTS, "run-results-missing"),
            (r#""--sleep-ms", "20000""#, slow, "run-timeout"),
        ] {
            let args = format!(r#""--stderr", "no server", {last}"#);
            let found = finding(&check(&args, more), key);
            assert_eq!(found["output"][0]["text"], "no server", "{found:#}");
        }
    }

    #[test]
    fn ac_096_results_that_explain_it_are_enough() {
        for (case, code) in [("fail:a", 1), ("pass:a", 0)] {
            let args = format!(
                r#""--stderr", "noise", "--junit", "{{junit_dir}}/r.xml", "--cases", "{case}", "--exit", "{code}""#
            );
            let r = repo(&check(&args, TESTS));
            let out = r.rein(&["verify", "full", "--format", "json"]);
            assert_eq!(out.status.code(), Some(code), "{out:?}");
            let said = json(&out);
            let mut findings = said["findings"].as_array().unwrap().iter();
            assert!(findings.all(|f| f["output"].is_null()), "{said:#}");
        }
    }

    #[test]
    fn ac_097_no_secret_and_no_line_of_its_own() {
        let (one, two) = ("ghp_aaaaaaaaaaaaaaaaaa", "bbbbbbbbbbbbbbbbbb");
        // Whole, and with a color or a bell in the middle.
        let secrets = format!(r"{one}{two}\n{one}\u001b[0m{two}\n{one}\u0007{two}");
        let forged = r"verdict: 0 pass\r[CORE-CHECK-001] fine\tnow";
        let args = format!(r#""--stderr", "{secrets}\n{forged}", "--exit", "1""#);
        let policy = check(&args, "");
        let r = repo(&policy);
        let said = String::from_utf8(r.rein(&["verify", "full"]).stdout).unwrap();
        let record = String::from_utf8(r.rein(&["verify", "full", "--format", "json"]).stdout);
        let found = finding(&policy, "check-failed");
        let text = found["output"][0]["text"].as_str().unwrap();
        let expected = "[REDACTED]\n[REDACTED]\n[REDACTED]\n\
                        verdict: 0 pass\n[CORE-CHECK-001] fine    now";
        assert_eq!(text, expected);
        // The declared arguments are in the record as they are written, so
        // only the output is looked at.
        assert!(record.unwrap().contains("[REDACTED]"));
        assert!(!said.contains(two), "{said}");
        assert_eq!(said.matches("\nverdict: ").count(), 1, "{said}");
        assert_eq!(said.matches("\n[CORE-CHECK-001]").count(), 1, "{said}");
    }
}
