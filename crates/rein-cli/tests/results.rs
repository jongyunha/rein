//! Test tools that write their results into a folder of each module.

mod common;

mod results_in_many_folders {
    use std::path::Path;

    use serde_json::Value;

    use crate::common::{TestRepo, fake_tool, json, keys};

    const OLD: &[u8] = b"<testsuite name=\"s\"><testcase name=\"old\"/></testsuite>";
    const GRADLE: &str = "**/build/test-results/test/*.xml";

    /// A repository whose check looks for `results`, and writes one test to
    /// each of `files`.
    fn repo(results: &str, files: &[&str]) -> TestRepo {
        let r = TestRepo::new();
        let mut args = vec![];
        for (at, file) in files.iter().enumerate() {
            let case = format!("pass:new{at}");
            args.extend(["--junit".into(), file.to_string(), "--cases".into(), case]);
        }
        r.write_rein_toml(&format!(
            "[enforce]\nserver = false\n[[check]]\nid = \"repo:test\"\nkind = \"test\"\n\
             program = {:?}\nargs = {args:?}\nresults = {{ junit = {results:?} }}\n",
            fake_tool()
        ));
        r.write(".gitignore", b"build/\ntarget/\n.rein/out/\n");
        r.commit_all("adopt");
        r
    }

    fn check(r: &TestRepo) -> Value {
        json(&r.rein(&["verify", "full", "--base", "main", "--format", "json"]))
    }

    fn files(said: &Value) -> Vec<&str> {
        let files = said["checks"][0]["result_files"].as_array().unwrap();
        files.iter().map(|f| f.as_str().unwrap()).collect()
    }

    fn there(r: &TestRepo, path: &str) -> bool {
        r.path().join(path).symlink_metadata().is_ok()
    }

    #[test]
    fn ac_078_every_module_counts_and_old_results_go() {
        let new = [
            "api/build/test-results/test/TEST-a.xml",
            "build/test-results/test/TEST-root.xml",
            "libs/core/build/test-results/test/TEST-c.xml",
        ];
        let r = repo(GRADLE, &new);
        let old = [
            "api/build/test-results/test/TEST-gone.xml",
            "left/build/test-results/test/TEST-x.xml",
        ];
        let others = [
            "api/build/test-results/test/binary/output.bin",
            "api/build/test-results/other/TEST-x.xml",
        ];
        for file in old.iter().chain(&others) {
            r.write(file, OLD);
        }
        let said = check(&r);
        assert_eq!(said["exit_code"], 0, "{said}");
        assert_eq!(files(&said), new);
        assert_eq!(said["checks"][0]["test_count"], 3);
        assert!(old.iter().all(|file| !there(&r, file)));
        assert!(others.iter().all(|file| there(&r, file)));
    }

    #[test]
    fn ac_078_a_star_is_one_folder() {
        for (pattern, found) in [
            ("*/target/r.xml", vec!["a/target/r.xml"]),
            ("a/**/r.xml", vec!["a/b/target/r.xml", "a/target/r.xml"]),
            ("a/?/target/*.xml", vec!["a/b/target/r.xml"]),
            ("./**/b/**/*.xml", vec!["a/b/target/r.xml"]),
        ] {
            let r = repo(pattern, &["a/target/r.xml", "a/b/target/r.xml"]);
            let said = check(&r);
            let shown: Vec<_> = files(&said)
                .iter()
                .map(|f| f.trim_start_matches("./"))
                .collect();
            assert_eq!(shown, found, "{pattern}: {said}");
        }
    }

    #[test]
    fn ac_078_init_takes_such_a_path() {
        let r = TestRepo::new();
        let file = "api/build/test-results/test/a.xml";
        let test = format!("{} --junit {file} --cases pass:a", fake_tool());
        let args = ["init", "--test", &test, "--test-results", GRADLE];
        let out = r.rein(&[&args[..], &["--human", "build.gradle.kts"]].concat());
        assert_eq!(out.status.code(), Some(0), "{out:?}");
        let toml = std::fs::read_to_string(r.path().join("rein.toml")).unwrap();
        assert!(toml.contains(GRADLE), "{toml}");
        for module in ["", "api/", "libs/core/"] {
            let file = format!("{module}build/test-results/test/a.xml");
            assert_eq!(r.git(&["check-ignore", &file]).trim(), file);
        }
    }

    /// What is in there belongs to somebody else, or to another run.
    #[test]
    fn ac_079_some_folders_are_never_entered() {
        let r = repo("**/*.xml", &["api/build/r.xml"]);
        let elsewhere = tempfile::tempdir().unwrap();
        std::fs::write(elsewhere.path().join("a.xml"), OLD).unwrap();
        let others = [
            ".git/a.xml",
            ".rein/out/run-1/a.xml",
            "vendor/tool/build/a.xml",
            "build/worktree/a.xml",
        ];
        for file in others {
            r.write(file, OLD);
        }
        r.write("vendor/tool/.git/HEAD", b"ref: refs/heads/main\n");
        r.write("build/worktree/.git", b"gitdir: /nowhere\n");
        r.write(".gitignore", b"build/\nlink\nvendor/\n.rein/out/\n");
        #[cfg(unix)]
        std::os::unix::fs::symlink(elsewhere.path(), r.path().join("link")).unwrap();
        let said = check(&r);
        assert_eq!(files(&said), ["api/build/r.xml"], "{said}");
        assert!(others.iter().all(|file| there(&r, file)));
        assert!(Path::new(&elsewhere.path().join("a.xml")).exists());
    }

    #[test]
    fn ac_080_nothing_goes_if_one_file_is_no_result() {
        for (file, bytes, tracked, why) in [
            (
                "z/build/pom.xml",
                &b"<project/>"[..],
                false,
                "why-no-result",
            ),
            ("z/build/cut.xml", &OLD[..20], false, "why-no-result"),
            ("src/fixture.xml", OLD, true, "why-tracked"),
        ] {
            let r = repo("**/*.xml", &["api/build/r.xml"]);
            r.write(file, bytes);
            if tracked {
                r.commit_all("a file with the look of a result");
            }
            r.write("api/build/old.xml", OLD);
            let said = check(&r);
            assert_eq!(said["exit_code"], 2, "{said}");
            let at = keys(&said)
                .iter()
                .position(|k| *k == "run-stale-results-undeletable");
            let finding = &said["findings"][at.expect("a reason")];
            assert_eq!(finding["params"]["path"], file);
            assert_eq!(finding["detail"]["message_key"], why);
            assert!(there(&r, "api/build/old.xml") && there(&r, file));
            assert!(!there(&r, "api/build/r.xml"), "the check ran");
        }
    }

    /// Two modules may have a test of the same name. The good one says nothing
    /// about the other.
    #[test]
    fn ac_078_a_module_does_not_hide_another() {
        for (cases, exit) in [
            (["fail:t", "pass:t"], 1),
            (["pass:t", "fail:t"], 1),
            (["skip:t", "pass:t"], 1),
            (["pass:t", "skip:t"], 1),
        ] {
            let r = repo("*/build/r.xml", &["a/build/r.xml", "b/build/r.xml"]);
            let toml = std::fs::read_to_string(r.path().join("rein.toml")).unwrap();
            let commit = |cases: [&str; 2]| {
                let toml = toml.replace("pass:new0", cases[0]);
                let toml = toml.replace("pass:new1", cases[1]);
                r.write("rein.toml", toml.as_bytes());
                r.commit_all("cases");
            };
            commit(["pass:t"; 2]);
            let out = r.rein(&["escapes", "--update-baseline", "--base", "main"]);
            assert_eq!(out.status.code(), Some(0), "{out:?}");
            r.commit_all("baseline");
            assert_eq!(check(&r)["exit_code"], 0);
            commit(cases);
            let said = check(&r);
            assert_eq!(said["exit_code"], exit, "{cases:?}: {said}");
        }
    }
}
