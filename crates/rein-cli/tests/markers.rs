//! Where the markers in the source are, and what each pattern finds.

mod common;

mod where_markers_are {
    use serde_json::{Value, json};

    use crate::common::{TestRepo, json as parsed};

    const TOKEN: &str = "ghp_0123456789abcdefghijklmnopqrstuvwxyz";
    const MARKERS: &str = "[markers]\ntest_files = [\"tests/**\"]\nskip = ['@Skip', '\\bxit\\(']\n\
                           assertion = ['\\bassert']\ncomment = [\"//\"]\n";
    const CHECK: &str = "[enforce]\nserver = false\n[[check]]\nid = \"lint\"\nkind = \"lint\"\n\
                         program = \"git\"\nargs = [\"--version\"]\n";
    const NO_ESCAPES: &[u8] =
        b"{\"format\":\"rein-escape-baseline\",\"version\":1,\"checks\":{},\"markers\":[]}";

    /// `main` accepts no marker, and has a test file without one.
    fn repo() -> TestRepo {
        let r = TestRepo::new();
        r.write_rein_toml(&format!("{CHECK}{MARKERS}"));
        r.write(".rein/baseline/escapes.json", NO_ESCAPES);
        r.write(".gitignore", b".rein/out/\n");
        r.write("tests/a.x", b"one\n");
        r.commit_all("adopt");
        r
    }

    fn verify(r: &TestRepo) -> Value {
        parsed(&r.rein(&["verify", "full", "--base", "main", "--format", "json"]))
    }

    fn human(r: &TestRepo, args: &[&str]) -> String {
        String::from_utf8(r.rein(args).stdout).unwrap()
    }

    fn violation(said: &Value) -> &Value {
        let mut findings = said["findings"].as_array().unwrap().iter();
        findings
            .find(|f| f["message_key"] == "escape-skip-marker")
            .unwrap()
    }

    #[test]
    fn ac_083_a_new_marker_is_shown_with_its_place() {
        let r = repo();
        r.write(
            "tests/b.x",
            b"zero\n\t@Skip  two // why\none\n@Skip  two // why\n",
        );
        let said = verify(&r);
        let escapes = said["escapes"].as_array().unwrap();
        let ids: Vec<&str> = escapes.iter().map(|e| e["id"].as_str().unwrap()).collect();
        // Baselines and waivers name it, so it stays what it was.
        assert!(ids[0].starts_with("tests/b.x :: skip "), "{ids:?}");
        assert_eq!(ids[1], format!("{}#2", ids[0]));
        assert_eq!(violation(&said)["params"]["escapes"], ids.join("\n"));
        for (escape, line) in escapes.iter().zip([2, 4]) {
            let place = json!({"path": "tests/b.x", "line": line});
            assert_eq!(escape["location"], place);
            assert_eq!(escape["text"], "@Skip  two // why");
        }

        let shown = |id: &str, line: u32| {
            format!("    {id}\n        tests/b.x:{line}: @Skip  two // why\n")
        };
        let both = shown(ids[0], 2) + &shown(ids[1], 4);
        for args in [
            &["verify", "full", "--base", "main"][..],
            &["verify", "full", "--base", "main", "--lang", "ko"],
            &["render", ".rein/out/summary.json"],
        ] {
            let text = human(&r, args);
            assert!(text.contains(&both), "{args:?}: {text}");
        }
        let text = human(&r, &["escapes", "--base", "main"]);
        for (id, line) in ids.iter().zip([2, 4]) {
            let row = format!("{id}\n        tests/b.x:{line}: @Skip  two // why\n");
            assert!(text.contains(&row), "{text}");
        }
    }

    #[test]
    fn ac_084_secrets_are_masked_before_the_line_is_cut() {
        let r = repo();
        // Cut first, the rest of the token would not look like one any more.
        for filler in (100..200).step_by(10) {
            let line = format!("@Skip {} {TOKEN} end\n", "x".repeat(filler));
            r.write("tests/b.x", line.as_bytes());
            let said = verify(&r).to_string() + &human(&r, &["escapes", "--markers"]);
            assert!(!said.contains("ghp_"), "{filler}: {said}");
        }
        let long = format!("@Skip {}\n", "가".repeat(400));
        r.write("tests/b.x", long.as_bytes());
        let said = verify(&r);
        let text = said["escapes"][0]["text"].as_str().unwrap();
        assert!(text.ends_with('…') && text.chars().count() < 200, "{text}");
        // Nothing in a file may drive the terminal.
        r.write("tests/b.x", b"@Skip \x1b[2Kgone\n");
        let said = verify(&r);
        assert_eq!(said["escapes"][0]["text"], "@Skip \\u{1b}[2Kgone");
    }

    #[test]
    fn ac_084_a_suppressed_result_shows_only_its_line() {
        let r = TestRepo::new();
        let hit = json!({
            "ruleId": "KEY", "level": "error", "message": {"text": "a secret"},
            "locations": [{"physicalLocation": {
                "artifactLocation": {"uri": "a.py"}, "region": {"startLine": 2}}}],
            "suppressions": [{"kind": "inSource"}],
        });
        let tool = json!({"driver": {"name": "secrets"}});
        let sarif = json!({"version": "2.1.0", "runs": [{"tool": tool, "results": [hit]}]});
        r.write("found.sarif", sarif.to_string().as_bytes());
        r.write_rein_toml(&format!(
            "[enforce]\nserver = false\n[[check]]\nid = \"lint\"\nkind = \"lint\"\n\
             program = {:?}\nargs = [\"--write\", \"out.sarif\", \"--content-from\", \"found.sarif\"]\n\
             results = {{ sarif = \"out.sarif\" }}\n\
             sarif = {{ rule_prefix = \"S\", fail_on = [\"error\"] }}\n",
            crate::common::fake_tool()
        ));
        r.write(".gitignore", b".rein/out/\nout.sarif\n");
        r.write(
            ".rein/baseline/escapes.json",
            b"{\"format\":\"rein-escape-baseline\",\"version\":1,\"checks\":{\"lint\":[]}}",
        );
        r.commit_all("adopt");
        r.write("a.py", b"one\nkey = \"hunter22\"\n");
        let said = verify(&r);
        let escape = &said["escapes"][0];
        assert_eq!(escape["location"], json!({"path": "a.py", "line": 2}));
        assert_eq!(escape.get("text"), None);
        assert!(!said.to_string().contains("hunter22"), "{said}");
        let text = human(&r, &["verify", "full", "--base", "main"]);
        assert!(text.contains("\n        a.py:2\n"), "{text}");
        assert!(!text.contains("hunter22"), "{text}");
    }

    #[test]
    fn ac_085_each_pattern_shows_what_it_finds() {
        let r = repo();
        r.write("tests/b.x", b"zero\n  @Skip two\n// @Skip\nassert(1)\n");
        // As it is here, not on the base: this is for trying a pattern.
        let policy = format!("{CHECK}{MARKERS}").replace(r"\bxit\(", r"\bxshould\(");
        r.write_rein_toml(&policy);
        let args = ["escapes", "--markers", "--format", "json"];
        let said = parsed(&r.rein(&args));
        let line = |line: u32, text: &str| json!({"path": "tests/b.x", "line": line, "text": text});
        let expected = json!({"files": 2, "patterns": [
            {"kind": "skip", "pattern": "@Skip", "lines": [line(2, "@Skip two")]},
            {"kind": "skip", "pattern": r"\bxshould\(", "lines": []},
            {"kind": "assertion", "pattern": r"\bassert", "lines": [line(4, "assert(1)")]},
        ]});
        assert_eq!(said, expected);
        assert!(!r.path().join(".rein/out").exists(), "a check ran");

        for lang in ["en", "ko"] {
            let text = human(&r, &["escapes", "--markers", "--lang", lang]);
            assert!(text.contains("\n    tests/b.x:2: @Skip two\n"), "{text}");
            let without = text.lines().find(|l| l.contains(r"\bxshould\(")).unwrap();
            assert!(without.contains('0'), "{text}");
        }
        let many = "assert(1)\n".repeat(50);
        r.write("tests/b.x", many.as_bytes());
        let text = human(&r, &["escapes", "--markers"]);
        assert!(text.contains("tests/b.x:20:") && !text.contains("tests/b.x:21:"));
        assert!(text.contains("(+30)"), "{text}");
    }

    #[test]
    fn ac_085_what_cannot_be_searched_is_said() {
        let r = repo();
        r.write_rein_toml(CHECK);
        let out = r.rein(&["escapes", "--markers"]);
        assert_eq!(out.status.code(), Some(0));
        let text = String::from_utf8(out.stdout).unwrap();
        assert!(text.contains("[markers]"), "{text}");

        r.write_rein_toml(&format!("{CHECK}{MARKERS}").replace("tests/**", "test/**"));
        let out = r.rein(&["escapes", "--markers"]);
        assert_eq!(out.status.code(), Some(2));
        let text = String::from_utf8_lossy(&out.stderr).into_owned();
        assert!(text.contains("[CORE-RUN-007]"), "{text}");
        for other in [&["--update-baseline"][..], &["--base", "main"]] {
            let args = [&["escapes", "--markers"], other].concat();
            assert_eq!(r.rein(&args).status.code(), Some(2), "{args:?}");
        }
    }
}
