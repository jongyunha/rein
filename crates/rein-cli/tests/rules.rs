//! `rein rules` and `rein check self`.

mod common;

use common::{TestRepo, fake_tool};
use rein_core::baseline::Baseline;
use serde_json::Value;

/// A check that leaves `ran` behind when it runs.
fn check(id: &str, more: &str) -> String {
    let tool = fake_tool();
    format!("[[check]]\nid = \"{id}\"\nprogram = '{tool}'\nargs = ['--touch', 'ran']\n{more}")
}

const PREFIX: &str = "[rules]\nprefix = \"APP\"\n";
const RULES: &str = "# Our rules\n\n\
    ## APP-DB-001 Migrations can be undone\n\n\
    - check: app\n- why: A failed release has to go back\n- fix: Add a down script\n\
    - docs: docs/db.md\n\n\
    ## APP-UI-001 Buttons say what they do\n\n\
    - check: review-only\n- why: People guess wrong\n- fix: Name the action\n";

/// `main` has this policy and this rules.md. HEAD is `feat`.
fn repo_with(policy: &str, rules: Option<&str>) -> TestRepo {
    let r = TestRepo::new();
    r.write_rein_toml(policy);
    r.write(".gitignore", b"ran\n.rein/out/\n");
    if let Some(rules) = rules {
        r.write("rules.md", rules.as_bytes());
    }
    r.commit_all("setup");
    r.git(&["checkout", "-q", "-b", "feat"]);
    r
}

/// Exit code, stdout and stderr.
fn run(r: &TestRepo, args: &[&str]) -> (i32, String, String) {
    let out = r.rein(args);
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    (
        out.status.code().unwrap(),
        text(&out.stdout),
        text(&out.stderr),
    )
}

fn ids(shown: &Value) -> Vec<&str> {
    let rules = shown["rules"].as_array().unwrap().iter();
    rules.map(|r| r["id"].as_str().unwrap()).collect()
}

mod rules {
    use super::*;

    #[test]
    fn ac_043_rules_explains_one_rule() {
        let r = TestRepo::new();
        let outside = tempfile::tempdir().unwrap();
        for id in ["CORE-TEST-003", "core-test-003"] {
            for (lang, parts) in [
                (
                    "en",
                    [
                        "CORE-TEST-003",
                        "newly skipped",
                        "looks like a pass",
                        "waiver",
                    ],
                ),
                (
                    "ko",
                    [
                        "CORE-TEST-003",
                        "새로 건너뛰는",
                        "통과처럼 보이지만",
                        "예외",
                    ],
                ),
            ] {
                let mut cmd = r.rein_command(&["rules", id, "--lang", lang]);
                // Somebody who is stuck may be anywhere.
                let out = cmd.current_dir(outside.path()).output().unwrap();
                let text = String::from_utf8_lossy(&out.stdout).into_owned();
                assert_eq!(out.status.code(), Some(0));
                assert_eq!(String::from_utf8_lossy(&out.stderr), "");
                for part in parts {
                    assert!(text.contains(part), "no {part} in {text}");
                }
            }
        }
        let (code, out, err) = run(&r, &["rules", "CORE-TEST-999"]);
        assert_eq!((code, out.as_str()), (2, ""));
        assert!(
            err.contains("CORE-ARG-001") && err.contains("CORE-TEST-999"),
            "{err}"
        );

        let r = repo_with(&(check("app", "") + PREFIX), Some(RULES));
        let (code, out, _) = run(&r, &["rules", "APP-DB-001"]);
        assert_eq!(code, 0);
        for part in [
            "can be undone",
            "has to go back",
            "down script",
            "docs/db.md",
            "app",
        ] {
            assert!(out.contains(part), "no {part} in {out}");
        }
    }

    #[test]
    fn ac_044_rules_lists_the_rules_in_force() {
        let r = repo_with(&(check("app", "") + PREFIX), Some(RULES));
        let json = ["rules", "--format", "json"];
        let (code, out, _) = run(&r, &json);
        assert_eq!(code, 0);
        let shown: Value = serde_json::from_str(&out).unwrap();
        let mut expected: Vec<&str> = rein_core::rules::ALL.iter().map(|r| r.id).collect();
        expected.extend(["APP-DB-001", "APP-UI-001"]);
        assert_eq!(ids(&shown), expected);
        let rule = |id: &str| {
            let mut rules = shown["rules"].as_array().unwrap().iter();
            rules.find(|r| r["id"] == id).unwrap().clone()
        };
        assert_eq!(rule("CORE-RUN-004")["effect"], 3);
        assert_eq!(rule("CORE-RUN-004")["source"], "core");
        assert_eq!(rule("CORE-NOTE-001")["effect"], 0);
        let own = rule("APP-DB-001");
        assert_eq!((&own["effect"], &own["check"]), (&1.into(), &"app".into()));
        assert_eq!(own["source"], "repository");
        assert_eq!(own["title"], "Migrations can be undone");
        let review = rule("APP-UI-001");
        assert_eq!(
            (&review["effect"], &review["check"]),
            (&0.into(), &Value::Null)
        );
        let korean = [&json[..], &["--lang", "ko"]].concat();
        assert_eq!(run(&r, &korean).1, out);

        for lang in ["en", "ko"] {
            let (code, text, err) = run(&r, &["rules", "--lang", lang]);
            assert_eq!((code, err.as_str()), (0, ""));
            assert_eq!(text.lines().count(), expected.len(), "{text}");
            for id in &expected {
                assert!(text.contains(id), "no {id} in {text}");
            }
        }
        let text = run(&r, &["rules"]).1;
        for (id, effect, title) in [
            ("CORE-RUN-004", "undecidable", "at least one test"),
            ("APP-DB-001", "blocks", "Migrations can be undone"),
            ("APP-UI-001", "note", "Buttons say what they do"),
        ] {
            let line = text.lines().find(|l| l.contains(id)).unwrap();
            assert!(line.contains(effect) && line.contains(title), "{line}");
        }
    }

    /// The core rules still hold, and explain what is wrong.
    #[test]
    fn a_broken_policy_does_not_hide_the_core_rules() {
        let good = check("app", "") + PREFIX;
        let core = rein_core::rules::ALL.len();
        for (policy, rules, reason) in [
            ("[[check]\n", Some(RULES), "rein.toml"),
            (good.as_str(), Some("## APP-1 x\n"), "line 1"),
            (good.as_str(), None, "rules.md"),
        ] {
            let r = repo_with(policy, rules);
            let (code, out, err) = run(&r, &["rules"]);
            assert_eq!((code, out.lines().count()), (2, core), "{err}");
            assert!(err.contains(reason), "{err}");
            let (code, _, err) = run(&r, &["rules", "APP-DB-001"]);
            assert_eq!(code, 2);
            assert!(err.contains(reason), "{err}");
        }
        // This is a repository, whatever git makes of it.
        let r = repo_with(&good, Some(RULES));
        r.write(".git/config", b"[core\n");
        let (code, out, err) = run(&r, &["rules"]);
        assert_eq!((code, out.lines().count()), (2, core), "{err}");
        assert!(err.contains("CORE-GIT-001"), "{err}");
    }

    /// Without a prefix rules.md is whatever the repository wants it to be.
    #[test]
    fn rules_md_is_only_read_if_it_is_declared() {
        let r = repo_with(&check("app", ""), Some("## APP-1 x\n"));
        let (code, out, err) = run(&r, &["rules", "--format", "json"]);
        assert_eq!((code, err.as_str()), (0, ""));
        let shown = serde_json::from_str(&out).unwrap();
        assert_eq!(ids(&shown).len(), rein_core::rules::ALL.len());
    }

    /// Exit code and message keys of `rein check self`, or of a verdict.
    fn judged(r: &TestRepo, args: &[&str]) -> (i32, Vec<String>) {
        let (code, out, err) = run(r, &[args, &["--format", "json"]].concat());
        let shown: Value = serde_json::from_str(&out).unwrap_or_else(|e| panic!("{e}: {err}"));
        assert_eq!(shown["exit_code"], code);
        let findings = shown["findings"].as_array().unwrap().iter();
        // What keeps it from being a pass.
        let blocking = findings.filter(|f| f["effect"] != 0);
        let key = |f: &Value| format!("{} {}", f["rule_id"], f["message_key"]).replace('"', "");
        (code, blocking.map(key).collect())
    }

    const SELF: [&str; 2] = ["check", "self"];

    fn waiver(expires: &str) -> String {
        format!(
            "[[waiver]]\nrule = \"CORE-TEST-003\"\ncheck = \"unit\"\ntests = ['s :: a']\n\
             reason = \"r\"\nexpires = \"{expires}\"\napproved_by = \"lead\"\n"
        )
    }

    const NO_TESTS: &str = "[markers]\ntest_files = [\"nope/**\"]\nskip = [\"@Skip\"]\n";

    /// Everything that `check self` looks at is there and fits.
    fn good_policy() -> String {
        let unit = check(
            "unit",
            "kind = \"test\"\nresults = { junit = \"{junit_dir}/a.xml\" }\n",
        );
        check("app", "rule = \"APP-DB-001\"\n") + &unit + PREFIX + &waiver("2999-01-01")
    }

    #[test]
    fn ac_045_check_self_finds_what_does_not_fit() {
        let good = good_policy();
        let r = repo_with(&good, Some(RULES));
        // A verdict does run them.
        r.write("src/a", b"");
        run(&r, &["verify", "fast"]);
        r.remove("ran");
        r.remove("src/a");
        r.write(".rein/baseline/tests.json", &Baseline::default().to_bytes());
        assert_eq!(judged(&r, &SELF), (0, vec![]));
        assert!(!r.path().join("ran").exists(), "a check was run");
        let (code, text, _) = run(&r, &SELF);
        assert_eq!(code, 0);
        assert!(text.contains("Waiver until 2999-01-01"), "{text}");
        let korean = [&SELF[..], &["--format", "json"]].concat();
        let english = run(&r, &korean).1;
        assert_eq!(
            run(&r, &[&korean[..], &["--lang", "ko"]].concat()).1,
            english
        );

        let unlisted = good.replace("APP-DB-001", "APP-DB-002");
        let unknown = RULES.replace("check: app", "check: gone");
        let broken = RULES.replace("- why: People guess wrong\n", "");
        let toml = |body: &str| format!("rein = \"={}\"\n{body}", env!("CARGO_PKG_VERSION"));
        for (path, text, code, expected) in [
            (
                "rein.toml",
                Some(toml("[[check]\n")),
                2,
                "CORE-CFG-001 cfg-invalid",
            ),
            ("rein.toml", None, 2, "CORE-CFG-001 cfg-missing"),
            (
                "rein.toml",
                Some("rein = \"=99.0.0\"\n".into()),
                2,
                "CORE-CFG-002 cfg-version-unmet",
            ),
            (
                ".rein/baseline/tests.json",
                Some("{".into()),
                2,
                "CORE-POL-004 pol-file-unreadable",
            ),
            (
                ".rein/baseline/escapes.json",
                Some("{".into()),
                2,
                "CORE-POL-004 pol-file-unreadable",
            ),
            (
                "rein.toml",
                Some(toml(&good.replace("2999", "2001"))),
                1,
                "CORE-WVR-001 waiver-expired",
            ),
            ("CODEOWNERS", None, 1, "CORE-OWN-001 own-no-codeowners"),
            (
                "CODEOWNERS",
                Some("/src/ @a\n".into()),
                1,
                "CORE-OWN-001 own-unowned",
            ),
            ("rules.md", Some(broken), 2, "CORE-CFG-003 rules-invalid"),
            (
                "rules.md",
                Some(unknown),
                2,
                "CORE-CFG-003 rules-unknown-check",
            ),
            (
                "rein.toml",
                Some(toml(&unlisted)),
                2,
                "CORE-CFG-003 rules-unlisted",
            ),
            ("rules.md", None, 2, "CORE-CFG-003 rules-missing"),
            (
                "rules.md",
                Some("# Our rules\n\n## APQ-DB-001 x\n".into()),
                2,
                "CORE-CFG-003 rules-none",
            ),
            (
                "rules.md",
                Some(RULES.replace("check: app", "check: review-only")),
                2,
                "CORE-CFG-003 rules-check-not-named",
            ),
            (
                "rein.toml",
                Some(toml(&(good.clone() + NO_TESTS))),
                3,
                "CORE-RUN-007 markers-no-files",
            ),
            (
                "rein.toml",
                Some(toml(&good.replacen("rule =", "cwd = \"gone\"\nrule =", 1))),
                2,
                "CORE-RUN-001 run-spawn-failed",
            ),
            (
                "rein.toml",
                Some(toml(&good.replacen(&fake_tool(), "./gone.sh", 1))),
                2,
                "CORE-RUN-006 run-program-not-found",
            ),
        ] {
            r.git(&["checkout", "-q", "-f", "feat"]);
            let _ = std::fs::remove_file(r.path().join(".rein/baseline/escapes.json"));
            r.write(".rein/baseline/tests.json", &Baseline::default().to_bytes());
            match text {
                Some(text) => r.write(path, text.as_bytes()),
                None => r.remove(path),
            }
            assert_eq!(
                judged(&r, &SELF),
                (code, vec![expected.to_string()]),
                "{path}"
            );
        }

        // What is installed is up to the machine, not to the policy.
        r.git(&["checkout", "-q", "-f", "feat"]);
        let elsewhere = good.replacen(&fake_tool(), "rein-no-such-tool", 1);
        let elsewhere = elsewhere.replacen("args =", "cwd = \".rein\"\nargs =", 1);
        r.write("rein.toml", toml(&elsewhere).as_bytes());
        assert_eq!(judged(&r, &SELF), (0, vec![]));

        // CI takes no range of versions.
        r.write(
            "rein.toml",
            format!("rein = \">=0.0.1\"\n{good}").as_bytes(),
        );
        assert_eq!(judged(&r, &SELF), (0, vec![]));
        let ci = r.rein_command(&SELF).env("CI", "true").output().unwrap();
        assert_eq!(ci.status.code(), Some(2));

        // Nobody asks for owners then.
        r.git(&["checkout", "-q", "-f", "feat"]);
        r.remove("CODEOWNERS");
        let own = good + "[enforce]\nserver = false\n";
        r.write("rein.toml", toml(&own).as_bytes());
        assert_eq!(judged(&r, &SELF), (0, vec![]));
        let outside = tempfile::tempdir().unwrap();
        let out = r.rein_command(&SELF).current_dir(outside.path()).output();
        assert_eq!(out.unwrap().status.code(), Some(2));
    }

    #[test]
    fn ac_046_a_policy_change_is_checked_the_same_way() {
        let verify = ["verify", "fast"];
        let good = check("app", "") + &check("db", "") + PREFIX;
        let rules = RULES.replace("check: app", "check: db");
        let r = repo_with(&good, Some(&rules));
        let without = check("app", "") + PREFIX;
        r.write_rein_toml(&without);
        let expected = (2, vec!["CORE-CFG-003 rules-unknown-check".to_string()]);
        assert_eq!(judged(&r, &verify), expected);
        assert_eq!(judged(&r, &SELF), expected);
        for (policy, code) in [
            (good.clone() + NO_TESTS, 3),
            (good.replacen(&fake_tool(), "./gone.sh", 1), 2),
            (
                good.replacen("[[check]]", "[[check]]\ncwd = \"gone\"", 1),
                2,
            ),
        ] {
            r.write_rein_toml(&policy);
            let verdict = judged(&r, &verify);
            assert_eq!((verdict.0, verdict.1.len()), (code, 1), "{verdict:?}");
            assert_eq!(judged(&r, &SELF), verdict);
        }
        r.write_rein_toml(&without);

        // It was merged all the same. That is not the fault of a change of
        // the code, and a change of the policy can repair it.
        r.commit_all("broken");
        r.git(&["checkout", "-q", "-B", "main"]);
        r.git(&["checkout", "-q", "-b", "code"]);
        r.write("src/a", b"");
        let chore = "kind = \"chore\"\ncovers = [\"src/**\"]\n";
        r.write_contract("work", chore);
        assert_eq!(judged(&r, &verify), (0, vec![]));
        r.git(&["checkout", "-q", "-b", "repair", "main"]);
        r.git(&["clean", "-q", "-fd", "src", "contracts"]);
        r.write("rules.md", RULES.as_bytes());
        assert_eq!(judged(&r, &verify), (0, vec![]));

        // Whoever introduces rein starts with a policy that fits.
        let r = TestRepo::new();
        r.git(&["checkout", "-q", "-b", "feat"]);
        r.write(".gitignore", b"ran\n");
        r.write_rein_toml(&without);
        r.write("rules.md", rules.as_bytes());
        assert_eq!(judged(&r, &verify), expected);
    }
}
