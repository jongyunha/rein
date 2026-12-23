//! `rein init` and the files it creates.

mod common;

use common::{TestRepo, rein_root};
use rein_core::templates;

fn code_spans(line: &str) -> impl Iterator<Item = &str> {
    line.split('`').skip(1).step_by(2)
}

/// The headings by depth, and all code: spans, and lines of blocks.
fn shape(text: &str) -> (Vec<usize>, Vec<String>) {
    let mut depths = vec![];
    let mut code = vec![];
    let mut is_block = false;
    // A span may go on in the next line.
    let mut paragraph = String::new();
    for line in text.lines().chain([""]) {
        if line.starts_with("```") {
            is_block = !is_block;
        } else if is_block {
            code.push(line.to_string());
        } else {
            depths.extend(
                line.starts_with('#')
                    .then(|| line.split(' ').next().unwrap().len()),
            );
            paragraph += line.trim();
            paragraph.push(' ');
        }
        if line.is_empty() {
            code.extend(code_spans(&paragraph).map(String::from));
            paragraph.clear();
        }
    }
    code.sort();
    (depths, code)
}

mod init {
    use std::collections::BTreeMap;
    use std::process::Output;

    use common::{fake_tool, json, keys};
    use rein_core::baseline::BASELINE_FILE;

    use super::*;

    #[test]
    fn ac_054_templates_say_the_same_in_both_languages() {
        let pairs = [
            (templates::agents("en"), templates::agents("ko")),
            (templates::trust("en"), templates::trust("ko")),
        ];
        let r = TestRepo::new();
        for (en, ko) in pairs {
            assert_ne!(en, ko);
            let (depths, code) = shape(en);
            assert!(depths.len() > 4, "{depths:?}");
            assert_eq!(shape(ko), (depths, code.clone()));
            for command in code.iter().filter(|code| code.starts_with("rein ")) {
                let words = command.split(' ').skip(1);
                let mut args: Vec<&str> = words.map(|w| w.trim_matches(['<', '>'])).collect();
                args.push("--help");
                let out = r.rein(&args);
                assert_eq!(out.status.code(), Some(0), "{command}");
            }
        }
        for agents in [templates::agents("en"), templates::agents("ko")] {
            assert!(agents.lines().count() <= 120);
            for code in 0..=3 {
                assert!(agents.contains(&format!("\n- `{code}`: ")), "{code}");
            }
        }
        assert_eq!(templates::agents("fr"), templates::agents("en"));
    }

    /// What it says of itself is what it tells others.
    #[test]
    fn this_repository_follows_its_own_template() {
        let read = |name: &str| std::fs::read_to_string(rein_root().join(name)).unwrap();
        assert!(read("TRUST.md").starts_with(templates::trust("en")));
        let agents = read("AGENTS.md");
        let (_, rules) = templates::agents("en").split_once("\n## ").unwrap();
        assert!(agents.contains(rules));
        assert_eq!(read("CLAUDE.md"), "@AGENTS.md\n");
    }

    const CASES: &str = "pass:a,pass:b,pass:c,pass:d";
    const RESULTS: &str = "out/junit.xml";

    /// A project whose tests are listed in `cases.txt`.
    fn project(cases: &str) -> TestRepo {
        let r = TestRepo::new();
        r.write("cases.txt", cases.as_bytes());
        r.commit_all("a project");
        r
    }

    fn test_command() -> String {
        format!(
            "\"{}\" --junit {RESULTS} --cases-from cases.txt",
            fake_tool()
        )
    }

    fn init(r: &TestRepo, more: &[&str]) -> Output {
        let test = test_command();
        let args = ["init", "--test", &test, "--test-results", RESULTS];
        r.rein(&[&args[..], more].concat())
    }

    fn text(bytes: &[u8]) -> String {
        String::from_utf8(bytes.to_vec()).expect("UTF-8")
    }

    fn read(r: &TestRepo, path: &str) -> String {
        std::fs::read_to_string(r.path().join(path)).expect(path)
    }

    /// Every file that git would commit, with its bytes.
    fn files(r: &TestRepo) -> BTreeMap<String, Vec<u8>> {
        let listed = r.git(&[
            "ls-files",
            "-z",
            "--cached",
            "--others",
            "--exclude-standard",
        ]);
        let paths = listed.split('\0').filter(|p| !p.is_empty());
        let there = paths.filter(|p| r.path().join(p).is_file());
        there
            .map(|p| (p.to_string(), std::fs::read(r.path().join(p)).unwrap()))
            .collect()
    }

    const VERIFY: [&str; 8] = [
        "verify", "full", "--mode", "commit", "--base", "main", "--format", "json",
    ];

    #[test]
    fn ac_055_init_leaves_a_repository_that_is_judged() {
        let r = project(CASES);
        r.git(&["switch", "-q", "-c", "start"]);
        let out = init(&r, &["--owner", "@me"]);
        assert_eq!(out.status.code(), Some(0), "{out:?}");
        assert_eq!(read(&r, "CODEOWNERS"), "* @me\n");
        r.commit_all("start with rein");
        let out = r.rein(&VERIFY);
        assert_eq!(out.status.code(), Some(0), "{}", text(&out.stdout));

        r.git(&["switch", "-q", "main"]);
        r.git(&["merge", "-q", "--no-edit", "start"]);
        r.git(&["switch", "-q", "-c", "work"]);
        r.write_contract("tidy", "kind = \"chore\"\ncovers = [\"cases.txt\"]\n");
        r.write("cases.txt", CASES.replace(",pass:d", "").as_bytes());
        r.commit_all("one test less");
        let out = r.rein(&VERIFY);
        assert_eq!(out.status.code(), Some(1), "{}", text(&out.stdout));
        assert!(keys(&json(&out)).contains(&"test-gone-chore"));
    }

    #[test]
    fn ac_056_init_without_answers_writes_nothing() {
        let r = project(CASES);
        let test = test_command();
        let before = files(&r);
        for (args, named) in [
            (vec![], "--test"),
            (vec!["--test", &test], "--test-results"),
            (vec!["--test-results", RESULTS], ": --test\n"),
            (vec!["--lint", "a | b"], "a | b"),
            (
                vec!["--test", &test, "--test-results", "out/a.txt"],
                "a.txt",
            ),
            (
                vec!["--test", &test, "--test-results", "../a.xml"],
                "../a.xml",
            ),
            (vec!["--lint", "x", "--owner", "me"], "me"),
        ] {
            let out = r.rein(&[&["init"], &args[..]].concat());
            assert_eq!(out.status.code(), Some(2), "{args:?}");
            let said = text(&out.stderr);
            assert!(said.contains(named), "{args:?}: {said}");
            assert!(out.stdout.is_empty(), "{args:?}");
            assert_eq!(files(&r), before, "{args:?}");
            assert!(!r.path().join(".rein").exists(), "{args:?}");
        }
        let said = text(&r.rein(&["init"]).stderr);
        assert!(said.contains("[CORE-ARG-004]"), "{said}");
    }

    #[test]
    fn ac_057_init_again_changes_nothing() {
        let r = project(CASES);
        assert_eq!(init(&r, &["--owner", "@me"]).status.code(), Some(0));
        let first = files(&r);
        for path in [
            "rein.toml",
            "AGENTS.md",
            "TRUST.md",
            ".gitignore",
            BASELINE_FILE,
        ] {
            assert!(first.contains_key(path), "{path}");
        }
        let out = r.rein(&["init", "--format", "json"]);
        assert_eq!(out.status.code(), Some(0), "{out:?}");
        let said = json(&out);
        assert_eq!(said["created"], serde_json::json!([]));
        assert_eq!(said["changed"], serde_json::json!([]));
        assert_eq!(said["baseline"], "kept");
        assert_eq!(files(&r), first);

        r.remove("AGENTS.md");
        let said = json(&r.rein(&["init", "--format", "json"]));
        assert_eq!(said["created"], serde_json::json!(["AGENTS.md"]));
        assert_eq!(files(&r), first);

        // Somebody's own file stays, and they learn what it lacks.
        r.write("AGENTS.md", b"Mine.\n");
        let out = text(&r.rein(&["init"]).stdout);
        assert!(out.contains(templates::agents_rules("en")), "{out}");
        assert!(out.contains("@AGENTS.md"), "{out}");
        assert_eq!(read(&r, "AGENTS.md"), "Mine.\n");
        // Once both are there, there is nothing left to say.
        r.write("AGENTS.md", templates::agents_rules("en").as_bytes());
        r.write("CLAUDE.md", b"@AGENTS.md\n");
        let out = text(&r.rein(&["init"]).stdout);
        assert!(!out.contains("## ") && !out.contains("@AGENTS.md"), "{out}");
    }

    #[test]
    fn ac_058_init_says_why_there_is_no_baseline() {
        let failing = project("pass:a,fail:b");
        let trunk = project(CASES);
        trunk.git(&["branch", "-q", "-m", "trunk"]);
        let empty = project(CASES);
        empty.git(&["update-ref", "-d", "HEAD"]);
        for (r, why, again) in [
            (&failing, "CORE-TEST-001", "`rein init`"),
            // The same call again would find no base either.
            (&trunk, "CORE-GIT-003", "`rein init --base <branch>`"),
            (&empty, "no commit", "`rein init`"),
        ] {
            let out = init(r, &[]);
            let said = text(&out.stdout);
            assert_eq!(out.status.code(), Some(2), "{said}");
            assert!(said.contains(why) && said.contains(again), "{said}");
            assert!(r.path().join("rein.toml").is_file());
            assert!(!r.path().join(BASELINE_FILE).exists());
            let shown = json(&r.rein(&["init", "--format", "json"]));
            assert_eq!(shown["baseline"], "failed");
        }
        let out = trunk.rein(&["init", "--base", "trunk"]);
        assert_eq!(out.status.code(), Some(0), "{out:?}");
        // `rein verify` needs it as well.
        let said = text(&out.stdout);
        assert!(said.contains("`--base trunk`"), "{said}");
        failing.write("cases.txt", CASES.as_bytes());
        assert_eq!(failing.rein(&["init"]).status.code(), Some(0));
        empty.commit_all("first");
        assert_eq!(empty.rein(&["init"]).status.code(), Some(0));
        for r in [&failing, &trunk, &empty] {
            assert!(r.path().join(BASELINE_FILE).is_file());
        }
    }

    #[test]
    fn init_writes_to_the_root_in_the_chosen_language() {
        let shown: Vec<_> = ["en", "ko"]
            .into_iter()
            .map(|lang| {
                let r = project(CASES);
                r.write("deep/down/x", b"");
                let test = test_command();
                let mut args = vec!["init", "--test", &test, "--test-results", RESULTS];
                args.extend(["--lang", lang, "--format", "json"]);
                let mut command = r.rein_command(&args);
                let out = command.current_dir(r.path().join("deep/down")).output();
                let out = out.unwrap();
                assert_eq!(out.status.code(), Some(0), "{out:?}");
                let config = read(&r, "rein.toml");
                assert!(
                    config.contains(&format!("\nlang = \"{lang}\"\n")),
                    "{config}"
                );
                let is_korean = config.contains("정확한 버전");
                assert_eq!(is_korean, lang == "ko", "{config}");
                assert_eq!(read(&r, "AGENTS.md"), templates::agents(lang));
                assert_eq!(read(&r, "TRUST.md"), templates::trust(lang));
                // Nobody was named, so no server enforces anything.
                assert!(!r.path().join("CODEOWNERS").exists());
                assert!(config.contains("server = false"));
                json(&out)
            })
            .collect();
        assert_eq!(shown[0], shown[1]);
        assert_eq!(shown[0]["baseline"], "written");
        let created = [
            "rein.toml",
            "AGENTS.md",
            "TRUST.md",
            ".gitignore",
            BASELINE_FILE,
        ];
        assert_eq!(shown[0]["created"], serde_json::json!(created));
        assert!(keys(&shown[0]).is_empty());
    }

    #[test]
    fn init_without_tests_has_no_baseline_to_write() {
        let r = project(CASES);
        let lint = format!("\"{}\" --exit 0", fake_tool());
        let out = r.rein(&["init", "--lint", &lint, "--format", "json"]);
        assert_eq!(out.status.code(), Some(0), "{out:?}");
        assert_eq!(json(&out)["baseline"], "none");
    }

    /// Their owners stay, and rein says if those leave something out.
    #[test]
    fn init_respects_owners_that_are_there() {
        for (owners, code, key) in [
            ("* @team\n", 0, None),
            ("src/ @team\n", 2, Some("own-unowned-yet")),
        ] {
            let r = project(CASES);
            r.write(".github/CODEOWNERS", owners.as_bytes());
            r.commit_all("owners");
            let out = init(&r, &["--owner", "@me", "--format", "json"]);
            let said = json(&out);
            assert_eq!(out.status.code(), Some(code), "{said}");
            assert_eq!(keys(&said), key.into_iter().collect::<Vec<_>>());
            assert_eq!(said["kept"], serde_json::json!([".github/CODEOWNERS"]));
            assert!(!r.path().join("CODEOWNERS").exists());
            assert!(read(&r, "rein.toml").contains("server = true"));
        }
    }

    /// rein cannot set up a server, so it must not look as if it had.
    #[test]
    fn init_says_what_the_server_still_needs() {
        for (options, server) in [
            (&["--owner", "@me"][..], "server = true"),
            (&[], "server = false"),
        ] {
            let r = project(CASES);
            let said = text(&init(&r, options).stdout);
            assert!(said.contains(server), "{said}");
            // Later calls have not written that line.
            let said = text(&r.rein(&["init"]).stdout);
            assert!(!said.contains("server ="), "{said}");
        }
    }

    /// Each run deletes old results first: nothing else may have their name.
    #[test]
    fn init_never_takes_a_file_for_a_result() {
        let r = project(CASES);
        r.write(".gitignore", b"mine/\n");
        r.write("tracked.xml", b"<testsuite/>");
        r.commit_all("more");
        r.write("data.json", b"{\"mine\": 1}");
        r.write("mine/local.json", b"{}");
        r.write("page.xml", b"<html/>");
        let test = test_command();
        let before = files(&r);
        for (path, named) in [
            ("data.json", "data.json"),
            ("*.json", "data.json"),
            ("mine/local.json", "mine/local.json"),
            ("./page.xml", "page.xml"),
            ("tracked.xml", "git rm --cached"),
        ] {
            let out = r.rein(&["init", "--test", &test, "--test-results", path]);
            let said = text(&out.stderr);
            assert_eq!(out.status.code(), Some(2), "{path}: {said}");
            assert!(
                said.contains("[CORE-ARG-004]") && said.contains(named),
                "{said}"
            );
            assert_eq!(files(&r), before, "{path}");
            assert_eq!(read(&r, "mine/local.json"), "{}");
        }
        // What an earlier run of the tests left behind is no reason to stop.
        r.write(
            RESULTS,
            b"<testsuite name=\"a\"><testcase name=\"b\"/></testsuite>",
        );
        assert_eq!(init(&r, &[]).status.code(), Some(0));
    }

    /// What is written is judged the next time: also the linter has to pass.
    #[test]
    fn init_runs_the_linter_as_well() {
        for (lint, why) in [
            ("no-such-linter .".to_string(), "[CORE-RUN-006]"),
            (format!("\"{}\" --exit 1", fake_tool()), "[CORE-CHECK-001]"),
        ] {
            let r = project(CASES);
            let said = [
                init(&r, &["--lint", &lint]),
                project(CASES).rein(&["init", "--lint", &lint]),
            ];
            for out in said {
                assert_eq!(out.status.code(), Some(2), "{out:?}");
                assert!(text(&out.stdout).contains(why), "{out:?}");
            }
            assert!(!r.path().join(BASELINE_FILE).exists());
        }
    }

    #[test]
    fn init_keeps_only_a_baseline_that_knows_the_checks() {
        let tests = |id: &str| {
            format!(
                "{{\"format\": \"rein-test-baseline\", \"version\": 1, \"checks\": \
                 {{\"{id}\": {{\"tests\": [\"fake :: a\"], \"skipped\": []}}}}}}"
            )
        };
        let r = project(CASES);
        r.write(BASELINE_FILE, tests("api:test").as_bytes());
        let out = init(&r, &["--format", "json"]);
        let said = json(&out);
        assert_eq!(out.status.code(), Some(2), "{said}");
        assert_eq!(said["baseline"], "failed");
        assert_eq!(keys(&said), ["start-baseline-incomplete"]);
        assert_eq!(read(&r, BASELINE_FILE), tests("api:test"));
        r.write(BASELINE_FILE, tests("repo:test").as_bytes());
        assert_eq!(
            json(&r.rein(&["init", "--format", "json"]))["baseline"],
            "kept"
        );
    }

    /// git compares names, not paths: `./x` and `a/../x` match nothing.
    #[test]
    fn init_ignores_results_however_they_are_written() {
        for path in ["./x.xml", "a/../x.xml", "out//x.xml"] {
            let r = project(CASES);
            let test = format!("\"{}\" --junit x.xml --cases-from cases.txt", fake_tool());
            let test = test.replace("x.xml", path);
            r.write("a/b", b"");
            let args = ["init", "--test", &test, "--test-results", path];
            assert_eq!(r.rein(&args).status.code(), Some(0), "{path}");
            let first = files(&r);
            assert!(!first.keys().any(|name| name.ends_with(".xml")), "{path}");
            assert_eq!(r.rein(&["init"]).status.code(), Some(0));
            assert_eq!(files(&r), first, "{path}");
        }
    }

    #[test]
    fn init_says_what_git_does_with_its_files() {
        let r = project(CASES);
        r.write(".gitignore", b"TRUST.md\n");
        r.write("out/.gitignore", b"!*\n");
        let first = json(&init(&r, &["--format", "json"]));
        let found = keys(&first);
        assert!(found.contains(&"start-not-ignored"), "{first}");
        assert!(found.contains(&"start-file-ignored"), "{first}");
        let lines = read(&r, ".gitignore");
        let out = r.rein(&["init"]);
        assert_eq!(out.status.code(), Some(2), "{out:?}");
        assert_eq!(read(&r, ".gitignore"), lines);
    }

    #[test]
    fn init_takes_several_patterns_and_a_late_owner() {
        let r = project(CASES);
        let out = init(&r, &["--human", "a.ini, b/**", "--human", "c"]);
        assert_eq!(out.status.code(), Some(0), "{out:?}");
        let config = read(&r, "rein.toml");
        assert!(
            config.contains("human = [\"a.ini\", \"b/**\", \"c\"]"),
            "{config}"
        );
        let said = text(&r.rein(&["init", "--owner", "@me"]).stdout);
        assert!(
            said.contains("CODEOWNERS") && said.contains("server = false"),
            "{said}"
        );
    }

    /// Options that come too late must not look as if they had worked.
    #[test]
    fn init_says_which_options_changed_nothing() {
        let r = project(CASES);
        assert_eq!(init(&r, &[]).status.code(), Some(0));
        let before = files(&r);
        let said = text(&r.rein(&["init", "--lint", "x", "--human", "a"]).stdout);
        assert!(said.contains("--lint, --human"), "{said}");
        let said = json(&r.rein(&["init", "--lint", "x", "--format", "json"]));
        assert_eq!(said["unused"], serde_json::json!(["--lint"]));
        assert_eq!(files(&r), before);
        // A broken policy is said before anything is written.
        r.write("rein.toml", b"surprise = 1\n");
        r.remove("TRUST.md");
        let out = r.rein(&["init"]);
        assert_eq!(out.status.code(), Some(2));
        assert!(text(&out.stderr).contains("[CORE-CFG-001]"), "{out:?}");
        assert!(!r.path().join("TRUST.md").exists());
    }
}

mod github {
    use std::process::Command;

    use common::{bash, json, keys, path_env};

    use super::*;

    const WORKFLOW: &str = ".github/workflows/rein.yml";
    const RULESET: &str = ".github/rein-ruleset.json";
    const LINT: [&str; 3] = ["init", "--lint", "git --version"];

    fn read(r: &TestRepo, path: &str) -> String {
        std::fs::read_to_string(r.path().join(path)).expect(path)
    }

    /// Every file with its bytes, but for what any verdict writes.
    fn everything(r: &TestRepo) -> Vec<(String, Vec<u8>)> {
        let mut found = vec![];
        let mut folders = vec![r.path().to_path_buf()];
        while let Some(folder) = folders.pop() {
            for entry in std::fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if path.ends_with(".rein/out") || path.ends_with(".git/index") {
                    continue;
                }
                if path.is_dir() {
                    folders.push(path);
                } else {
                    let bytes = std::fs::read(&path).unwrap();
                    found.push((path.display().to_string(), bytes));
                }
            }
        }
        found.sort();
        found
    }

    #[test]
    fn ac_072_enforce_writes_and_changes_nothing_else() {
        // Whatever would talk to a server leaves a trace, and gets nowhere.
        let trace = tempfile::tempdir().unwrap();
        let mut path = path_env(true);
        #[cfg(unix)]
        for name in ["gh", "curl", "wget", "ssh"] {
            use std::os::unix::fs::PermissionsExt;
            let file = trace.path().join(name);
            let text = format!(
                "#!/bin/sh\ntouch '{}/called'\nexit 1\n",
                trace.path().display()
            );
            std::fs::write(&file, text).unwrap();
            std::fs::set_permissions(&file, PermissionsExt::from_mode(0o755)).unwrap();
        }
        path.insert_str(0, if cfg!(windows) { ";" } else { ":" });
        path.insert_str(0, trace.path().to_str().unwrap());
        let env = [("PATH", path.as_str())];

        for is_there in [false, true] {
            let r = TestRepo::new();
            r.git(&["remote", "add", "origin", "ssh://git@example.invalid/x"]);
            let config = read(&r, ".git/config");
            if is_there {
                let out = r.rein(&[&LINT[..], &["--owner", "@me"]].concat());
                assert_eq!(out.status.code(), Some(0), "{out:?}");
                r.commit_all("rein");
            }
            let before = everything(&r);
            let enforce = ["--enforce", "github"];
            let args = match is_there {
                false => [&LINT[..], &["--owner", "@me"], &enforce].concat(),
                true => [&["init"], &enforce[..]].concat(),
            };
            let out = r.rein_with_env(&args, &env);
            let said = String::from_utf8_lossy(&out.stdout);
            assert_eq!(out.status.code(), Some(0), "{out:?}");
            for part in [WORKFLOW, RULESET, "Import a ruleset", "--no-owner-review"] {
                assert!(said.contains(part), "{part}: {said}");
            }
            assert!(!said.contains("in its branch rules"), "{said}");
            assert_eq!(read(&r, "CODEOWNERS"), "* @me\n");
            assert_eq!(read(&r, ".git/config"), config);
            let after = everything(&r);
            assert!(before.iter().all(|file| after.contains(file)));
            if is_there {
                assert_eq!(after.len(), before.len() + 2);
            }

            // A second time, and with files that somebody has changed.
            r.write(WORKFLOW, b"mine\n");
            let before = everything(&r);
            let again = [
                "init",
                "--enforce",
                "github",
                "--no-owner-review",
                "--format",
                "json",
            ];
            let out = r.rein_with_env(&again, &env);
            assert_eq!(out.status.code(), Some(0), "{out:?}");
            assert_eq!(json(&out)["unused"], serde_json::json!([]));
            assert_eq!(json(&out)["ruleset"], "other");
            assert_eq!(json(&out)["created"], serde_json::json!([]));
            assert!(everything(&r) == before);
        }
        assert!(!trace.path().join("called").exists());
    }

    /// The baseline of a policy that has none yet is measured on what is merged,
    /// and these files are not.
    #[test]
    fn enforce_comes_after_the_baseline() {
        let r = TestRepo::new();
        r.write("cases.txt", b"pass:a,pass:b");
        let tool = common::fake_tool();
        let test = format!("\"{tool}\" --junit out/j.xml --cases-from cases.txt");
        r.git(&["add", "-A"]);
        r.commit_all("a project");
        let args = [
            "init",
            "--test",
            &test,
            "--test-results",
            "out/j.xml",
            "--owner",
            "@me",
        ];
        assert_eq!(r.rein(&args).status.code(), Some(0));
        std::fs::remove_dir_all(r.path().join(".rein/baseline")).unwrap();
        r.commit_all("without a baseline");
        let out = r.rein(&["init", "--enforce", "github", "--format", "json"]);
        assert_eq!(out.status.code(), Some(0), "{out:?}");
        assert_eq!(json(&out)["baseline"], "written");
        assert!(r.path().join(WORKFLOW).exists());
    }

    #[test]
    fn ac_072_without_an_owner_nothing_is_written() {
        let r = TestRepo::new();
        let before = everything(&r);
        let refused = |args: &[&str], key: &str| {
            let out = r.rein(&[&LINT[..], args].concat());
            assert_eq!(out.status.code(), Some(2), "{out:?}");
            let said = String::from_utf8_lossy(&out.stderr);
            assert!(said.contains(key), "{said}");
            assert!(everything(&r) == before);
        };
        refused(&["--enforce", "github"], "--no-owner-review");
        refused(&["--no-owner-review"], "--enforce");
        refused(&["--enforce", "gitlab"], "github");

        // The only one here cannot approve what they wrote.
        let alone = ["--enforce", "github", "--no-owner-review"];
        let out = r.rein(&[&LINT[..], &alone].concat());
        assert_eq!(out.status.code(), Some(0), "{out:?}");
        let said = String::from_utf8_lossy(&out.stdout);
        assert!(said.contains("without anybody having looked"), "{said}");
        assert!(!r.path().join("CODEOWNERS").exists());
        assert!(read(&r, "rein.toml").contains("server = false"));
        assert!(said.contains("Leave `server = false`"), "{said}");
        assert!(!said.contains("set it to `true`"), "{said}");
    }

    /// `server = true` promises a review as well, and rein would block every
    /// change for the CODEOWNERS that is not there.
    #[test]
    fn ac_072_without_a_review_the_server_is_not_stated() {
        let alone = ["--enforce", "github", "--no-owner-review"];
        let r = TestRepo::new();
        let out = r.rein(&[&LINT[..], &["--owner", "@me"], &alone].concat());
        assert_eq!(out.status.code(), Some(0), "{out:?}");
        assert!(read(&r, "rein.toml").contains("server = false"));

        let r = TestRepo::new();
        let check = "[[check]]\nid = \"t:git\"\nprogram = \"git\"\nargs = [\"--version\"]\n";
        r.write_rein_toml(&format!(
            "{check}kind = \"lint\"\n[enforce]\nserver = true\n"
        ));
        r.write("CODEOWNERS", b"* @me\n");
        r.commit_all("rein");
        let out = r.rein(&[&["init"], &alone[..]].concat());
        assert_eq!(out.status.code(), Some(0), "{out:?}");
        let said = String::from_utf8_lossy(&out.stdout);
        assert!(said.contains("write `server = false`"), "{said}");
    }

    /// Once rein.toml is merged, the policy and the rest go apart: together
    /// they are blocked, and so is the rest without a contract.
    #[test]
    fn ac_072_what_is_added_later_can_be_merged() {
        let r = TestRepo::new();
        let out = r.rein(&LINT);
        let said = String::from_utf8_lossy(&out.stdout);
        assert!(said.contains("commit them together"), "{said}");
        r.commit_all("rein");
        let out = r.rein(&["init", "--enforce", "github", "--owner", "@me"]);
        let said = String::from_utf8_lossy(&out.stdout);
        assert!(!said.contains("commit them together"), "{said}");
        let line = |of: &str| said.lines().find(|l| l.contains(of)).unwrap().to_string();
        let (policy, rest) = (line("the policy alone"), line("need a contract"));
        assert!(policy.contains("CODEOWNERS") && !policy.contains(RULESET));
        assert!(rest.contains(RULESET) && !rest.contains("CODEOWNERS"));

        r.git(&["checkout", "-q", "-b", "owners"]);
        r.git(&["add", "CODEOWNERS"]);
        r.git(&["commit", "-q", "-m", "owners"]);
        r.git(&["branch", "-f", "main", "HEAD"]);
        r.git(&["checkout", "-q", "-b", "server"]);
        let out = r.rein(&["contract", "new", "server", "--chore"]);
        assert_eq!(out.status.code(), Some(0), "{out:?}");
        let chore = "kind = \"chore\"\ncovers = [\".github/**\"]\n";
        r.write_contract("server", chore);
        r.commit_all("server");
        let out = r.rein(&["verify", "full", "--mode", "commit"]);
        assert_eq!(out.status.code(), Some(0), "{out:?}");
    }

    /// The ruleset that is there may say something else than the options.
    #[test]
    fn ac_072_another_ruleset_is_pointed_out() {
        let review = ["--owner", "@me", "--enforce", "github"];
        let alone = ["--enforce", "github", "--no-owner-review"];
        for (first, second) in [(&review[..], &alone[..]), (&alone, &review)] {
            let r = TestRepo::new();
            let out = r.rein(&[&LINT[..], first].concat());
            assert_eq!(out.status.code(), Some(0), "{out:?}");
            let out = r.rein(&[&["init"], second].concat());
            let said = String::from_utf8_lossy(&out.stdout);
            assert!(said.contains("differs from the one"), "{said}");
            for wrong in ["approve their own", "without anybody", "server = "] {
                assert!(!said.contains(wrong), "{wrong}: {said}");
            }
            // As it was, however git has written its lines.
            let text = read(&r, RULESET).replace('\n', "\r\n");
            r.write(RULESET, text.as_bytes());
            let out = r.rein(&[&["init"], first].concat());
            let said = String::from_utf8_lossy(&out.stdout);
            assert!(!said.contains("differs from the one"), "{said}");
        }
    }

    #[test]
    fn enforce_is_part_of_the_next_call() {
        let r = TestRepo::new();
        let alone = ["--enforce", "github", "--no-owner-review"];
        let out = r.rein(&[&["init", "--lint", "git no-such-command"], &alone[..]].concat());
        assert_eq!(out.status.code(), Some(2), "{out:?}");
        let said = String::from_utf8_lossy(&out.stdout);
        let again = "`rein init --enforce github --no-owner-review`";
        assert!(said.contains(again), "{said}");
    }

    #[test]
    fn ac_072_a_folder_that_is_none_stops_everything() {
        for path in [".github", ".github/workflows"] {
            let r = TestRepo::new();
            r.write(path, b"a file\n");
            let before = everything(&r);
            let args = [&LINT[..], &["--owner", "@me", "--enforce", "github"]].concat();
            let out = r.rein(&args);
            assert_eq!(out.status.code(), Some(2), "{out:?}");
            assert!(everything(&r) == before, "{path}");
        }
    }

    /// The lines of a job in a workflow.
    fn job(workflow: &str, name: &str) -> String {
        let (_, text) = workflow.split_once(&format!("\n  {name}:\n")).expect(name);
        let lines = text.lines();
        let lines = lines.take_while(|line| line.is_empty() || line.starts_with("    "));
        lines.map(|line| format!("{line}\n")).collect()
    }

    /// The only command of a job, called as GitHub would.
    fn run(job: &str, name: &str, value: &str) -> Option<i32> {
        let mut commands = job.lines().filter_map(|line| line.split_once("run: "));
        let (_, command) = commands.next().unwrap();
        assert!(commands.next().is_none(), "{job}");
        assert!(!command.contains("${{"), "{job}");
        let mut shell = Command::new(bash());
        shell.args(["--noprofile", "--norc", "-eo", "pipefail", "-c", command]);
        shell.env(name, value).status().unwrap().code()
    }

    /// GitHub keeps the result of a check with the commit, and another pull
    /// request may have the same one.
    const NAME: &str = "    name: ${{ (github.event_name == 'merge_group' || \
        github.base_ref == github.event.repository.default_branch) && 'verdict' || \
        'verdict (not for the default branch)' }}\n";

    #[test]
    fn ac_073_a_skipped_verdict_is_no_pass() {
        let version = semver::Version::parse(env!("CARGO_PKG_VERSION")).unwrap();
        let workflow = templates::github_workflow(&version);
        let verdict = job(&workflow, "verdict");
        for line in [
            NAME,
            "    if: always()\n",
            "    needs: [judge]\n",
            "          RESULT: ${{ needs.judge.result }}\n",
        ] {
            assert!(verdict.contains(line), "{line}: {verdict}");
        }
        assert_eq!(run(&verdict, "RESULT", "success"), Some(0));
        for result in ["failure", "cancelled", "skipped", "", "success x"] {
            assert_eq!(run(&verdict, "RESULT", result), Some(1), "{result}");
        }

        let judge = job(&workflow, "judge");
        assert!(judge.contains(&format!("- uses: jongyunha/rein@v{version}\n")));
        let head =
            "ref: ${{ github.event.pull_request.head.sha || github.event.merge_group.head_sha }}";
        for part in [head, "fetch-depth: 0", "persist-credentials: false"] {
            assert!(judge.contains(part), "{part}");
        }
        for part in [
            "continue-on-error",
            "\n    if:",
            "{version}",
            "pull_request_target",
        ] {
            assert!(
                !workflow.replace("    if: always()", "").contains(part),
                "{part}"
            );
        }
        assert!(workflow.contains("\n  merge_group:\n"));
        // A pull request that moves to another base has to be judged again.
        assert!(workflow.contains("types: [opened, synchronize, reopened, edited]"));
    }

    #[test]
    fn ac_073_the_ruleset_asks_for_the_verdict() {
        for needs_review in [true, false] {
            let text = templates::github_ruleset(needs_review);
            let ruleset: serde_json::Value = serde_json::from_str(&text).unwrap();
            assert_eq!(ruleset["enforcement"], "active");
            assert_eq!(ruleset["bypass_actors"], serde_json::json!([]));
            let branches = &ruleset["conditions"]["ref_name"];
            assert_eq!(branches["include"], serde_json::json!(["~DEFAULT_BRANCH"]));
            assert_eq!(branches["exclude"], serde_json::json!([]));
            let rules = ruleset["rules"].as_array().unwrap();
            let rule = |name: &str| {
                let found = rules.iter().find(|rule| rule["type"] == name);
                found.expect(name)["parameters"].clone()
            };
            rule("deletion");
            rule("non_fast_forward");
            let review = serde_json::json!({
                "required_approving_review_count": u8::from(needs_review),
                "require_code_owner_review": needs_review,
                "dismiss_stale_reviews_on_push": needs_review,
                "require_last_push_approval": needs_review,
                "required_review_thread_resolution": false,
            });
            assert_eq!(rule("pull_request"), review);
            // The name of the job, from GitHub Actions and from nobody else.
            let checks = serde_json::json!({
                "strict_required_status_checks_policy": true,
                "required_status_checks": [{"context": "verdict", "integration_id": 15368}],
            });
            assert_eq!(rule("required_status_checks"), checks);
        }
    }

    /// rein itself has no use for the action, but for the same ruleset.
    #[test]
    fn ac_073_this_repository_has_a_verdict_as_well() {
        let ci = std::fs::read_to_string(rein_root().join(".github/workflows/ci.yml")).unwrap();
        let verdict = job(&ci, "verdict");
        assert!(verdict.contains("    if: always()\n"), "{verdict}");
        assert!(verdict.contains(NAME), "{verdict}");
        let (_, jobs) = ci.split_once("\njobs:\n").unwrap();
        let names = jobs
            .lines()
            .filter_map(|line| line.strip_prefix("  ")?.strip_suffix(':'));
        let names = names.filter(|name| !name.starts_with([' ', '#']) && *name != "verdict");
        let names: Vec<&str> = names.collect();
        assert!(names.len() >= 4, "{names:?}");
        let needs = format!("    needs: [{}]\n", names.join(", "));
        assert!(verdict.contains(&needs), "{needs}: {verdict}");
        assert!(verdict.contains("RESULTS: ${{ join(needs.*.result, ' ') }}"));
        let all = vec!["success"; names.len()].join(" ");
        assert_eq!(run(&verdict, "RESULTS", &all), Some(0));
        for result in ["failure", "cancelled", "skipped", ""] {
            let some = all.replacen("success", result, 1);
            assert_eq!(run(&verdict, "RESULTS", &some), Some(1), "{result}");
        }
        assert_eq!(run(&verdict, "RESULTS", ""), Some(1));
        assert!(ci.contains("types: [opened, synchronize, reopened, edited]"));
    }

    /// In both languages, with the policy that is there.
    #[test]
    fn enforce_says_what_is_left_to_do() {
        let r = TestRepo::new();
        let args = ["--lang", "ko", "--enforce", "github", "--owner", "@me"];
        let out = r.rein(&[&LINT[..], &args].concat());
        let said = String::from_utf8_lossy(&out.stdout);
        assert!(
            said.contains("Import a ruleset") && said.contains("유료"),
            "{said}"
        );
        assert!(said.contains("`server = true`"), "{said}");
        // Judged by its own binary, the result is a repository that passes.
        r.git(&["switch", "-q", "-c", "start"]);
        r.commit_all("start");
        let verify = [
            "verify", "full", "--mode", "commit", "--base", "main", "--format", "json",
        ];
        let out = r.rein(&verify);
        assert_eq!(out.status.code(), Some(0), "{:?}", keys(&json(&out)));
    }
}

mod files {
    use std::path::Path;

    use rein_core::git::Git;
    use rein_core::init::write_files;

    use super::*;

    fn is_there(path: &Path) -> bool {
        path.symlink_metadata().is_ok()
    }

    #[test]
    fn nothing_that_exists_is_written_over() {
        let r = TestRepo::new();
        r.write("TRUST.md", b"mine");
        r.write("CODEOWNERS/x", b"a folder");
        let new = |name: &'static str| (name, format!("new {name}"));
        let outside = tempfile::tempdir().unwrap();
        let target = outside.path().join("target");
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&target, r.path().join("AGENTS.md")).unwrap();
        }
        #[cfg(not(unix))]
        r.write("AGENTS.md", b"mine");
        let git = Git::discover(r.path()).unwrap();
        let files = [
            new("TRUST.md"),
            new("CODEOWNERS"),
            new("AGENTS.md"),
            new("rein.toml"),
        ];
        let written = write_files(&git, &files, &[]).unwrap();
        assert_eq!(written.kept, ["TRUST.md", "CODEOWNERS", "AGENTS.md"]);
        assert_eq!(std::fs::read(r.path().join("TRUST.md")).unwrap(), b"mine");
        assert_eq!(
            std::fs::read(r.path().join("rein.toml")).unwrap(),
            b"new rein.toml"
        );
        assert!(!is_there(&target));
    }

    #[test]
    fn gitignore_only_grows() {
        let paths = |paths: &[&str]| paths.iter().map(|p| p.to_string()).collect::<Vec<_>>();
        let ignore = paths(&["out/[a] b.xml", "{out_dir}/c.xml", "build/*/TEST-*.xml"]);
        let lines = "/.rein/out/\n/out/\\[a] b.xml\n/build/*/TEST-*.xml\n";
        for (before, after) in [
            (None, lines.to_string()),
            (Some("target"), format!("target\n{lines}")),
            (
                Some("a\r\nb\r\n"),
                format!("a\r\nb\r\n{}", lines.replace('\n', "\r\n")),
            ),
            (
                Some("/out/\nbuild/\n"),
                "/out/\nbuild/\n/.rein/out/\n".into(),
            ),
            (Some("*.xml\n.rein/\n"), "*.xml\n.rein/\n".into()),
        ] {
            let r = TestRepo::new();
            if let Some(text) = before {
                r.write(".gitignore", text.as_bytes());
            }
            let git = Git::discover(r.path()).unwrap();
            let written = write_files(&git, &[], &ignore).unwrap();
            let now = std::fs::read_to_string(r.path().join(".gitignore")).unwrap();
            assert_eq!(now, after);
            let (created, changed) = match before {
                None => (1, 0),
                Some(text) => (0, usize::from(text != after)),
            };
            assert_eq!(
                (written.created.len(), written.changed.len()),
                (created, changed)
            );
            // What it wrote does what it is for.
            assert!(git.is_ignored("out/[a] b.xml").unwrap());
            assert!(write_files(&git, &[], &ignore).unwrap().changed.is_empty());
        }
    }

    /// Whoever cannot add to it learns that before anything is written.
    #[test]
    fn a_gitignore_that_is_no_file_stops_everything() {
        #[cfg(unix)]
        {
            let r = TestRepo::new();
            let outside = tempfile::tempdir().unwrap();
            let target = outside.path().join("ignore");
            std::fs::write(&target, "x\n").unwrap();
            std::os::unix::fs::symlink(&target, r.path().join(".gitignore")).unwrap();
            let git = Git::discover(r.path()).unwrap();
            assert!(write_files(&git, &[("rein.toml", "x".into())], &[]).is_err());
            assert!(!is_there(&r.path().join("rein.toml")));
            assert_eq!(std::fs::read_to_string(&target).unwrap(), "x\n");
        }
        let r = TestRepo::new();
        r.write(".gitignore/x", b"a folder");
        let git = Git::discover(r.path()).unwrap();
        let error = write_files(&git, &[("rein.toml", "x".into())], &[]).unwrap_err();
        assert_eq!(error.message_key, "start-unwritable");
        assert!(!is_there(&r.path().join("rein.toml")));
    }

    #[test]
    fn a_gitignore_that_cannot_grow_stops_everything() {
        let r = TestRepo::new();
        r.write(".gitignore", b"target\n");
        let path = r.path().join(".gitignore");
        let mut permissions = path.metadata().unwrap().permissions();
        permissions.set_readonly(true);
        std::fs::set_permissions(&path, permissions).unwrap();
        // Whoever runs this as root can write to it all the same.
        if std::fs::OpenOptions::new()
            .append(true)
            .open(&path)
            .is_err()
        {
            let git = Git::discover(r.path()).unwrap();
            let error = write_files(&git, &[("rein.toml", "x".into())], &[]).unwrap_err();
            assert_eq!(error.message_key, "start-unwritable");
            assert!(!is_there(&r.path().join("rein.toml")));
        }
    }
}
