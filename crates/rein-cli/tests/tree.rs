//! `rein verify --all`: a merged commit as a whole, not a change.

mod common;

mod judge_a_tree {
    use super::common::{TestRepo, fake_tool, json, keys};
    use serde_json::Value;

    fn policy(web: &str) -> String {
        let tool = fake_tool();
        format!(
            "[[check]]\nid = \"t\"\nprogram = '{tool}'\nkind = \"test\"\n\
             args = [\"--junit\", \"{{junit_dir}}/r.xml\", \"--cases-from\", \"t.txt\"]\n\
             results = {{ junit = \"{{junit_dir}}/r.xml\" }}\n\
             [[check]]\nid = \"web\"\nprogram = '{tool}'\nargs = [{web}]\n\
             when_changed = [\"web/**\"]\n"
        )
    }

    /// `main` with merged work and a baseline. `web` only runs for `web/`.
    fn repo(web: &str) -> TestRepo {
        let r = TestRepo::new();
        r.write(".gitignore", b"/.rein/out/\n");
        r.write_rein_toml(&policy(web));
        r.write("t.txt", b"pass:a,pass:b,pass:c,pass:d");
        r.commit_all("setup");
        let out = r.rein(&["escapes", "--update-baseline", "--base", "main"]);
        assert_eq!(out.status.code(), Some(0), "{out:?}");
        r.commit_all("baseline");
        r
    }

    fn verify(r: &TestRepo, args: &[&str]) -> Value {
        let out = r.rein(&[&["verify", "full", "--format", "json"], args].concat());
        let said = json(&out);
        assert_eq!(
            said["exit_code"].as_i64(),
            out.status.code().map(Into::into)
        );
        said
    }

    #[test]
    fn ac_090_every_check_runs_on_what_is_merged() {
        let r = repo("\"--exit\", \"1\"");
        for mode in ["worktree", "commit"] {
            let said = verify(&r, &["--mode", mode]);
            assert_eq!(said["exit_code"], 0, "{said:#}");
            assert_eq!(said["checks"][1]["status"], "skipped");
            let said = verify(&r, &["--mode", mode, "--all"]);
            assert_eq!(said["exit_code"], 1, "{said:#}");
            assert_eq!(said["checks"][1]["status"], "fail");
        }
    }

    #[test]
    fn ac_090_tests_are_compared_with_the_baseline() {
        let r = repo("");
        assert_eq!(verify(&r, &["--all"])["exit_code"], 0);
        r.write("t.txt", b"pass:a");
        r.commit_all("lose tests");
        let said = verify(&r, &["--all"]);
        assert_eq!(said["exit_code"], 1, "{said:#}");
        assert!(keys(&said).contains(&"test-gone"), "{said:#}");
    }

    #[test]
    fn ac_090_a_check_of_changed_files_sees_all_of_them() {
        let r = repo("\"--print\", \"{changed_files_manifest}\"");
        let said = verify(&r, &["--all"]);
        let run = said["run_id"].as_str().unwrap();
        let listed = r
            .path()
            .join(format!(".rein/out/run-{run}/changed-files.txt"));
        let listed = std::fs::read_to_string(listed).unwrap();
        assert!(listed.lines().any(|path| path == "t.txt"), "{listed}");
        assert!(listed.lines().any(|path| path == "README.md"), "{listed}");
    }

    #[test]
    fn ac_091_what_is_not_merged_is_refused() {
        let r = repo("");
        let refused = |args: &[&str], key: &str| {
            let said = verify(&r, args);
            assert_eq!(said["exit_code"], 2, "{said:#}");
            assert_eq!(keys(&said), [key], "{said:#}");
            assert_eq!(said["findings"][0]["rule_id"], "CORE-ARG-005");
            assert!(said["checks"].as_array().unwrap().is_empty());
        };
        r.write("new.txt", b"x");
        refused(&["--all"], "arg-all-changed");
        r.git(&["switch", "-q", "-c", "feat"]);
        r.commit_all("work without a contract");
        refused(&["--all"], "arg-all-not-merged");
        refused(&["--all", "--mode", "commit"], "arg-all-not-merged");
        // Nor does a call that asks for both.
        let out = r.rein(&["verify", "full", "--all", "--contract", "x"]);
        assert_eq!(out.status.code(), Some(2), "{out:?}");
        // Merged elsewhere is merged.
        r.git(&["branch", "release"]);
        assert_eq!(verify(&r, &["--all", "--base", "release"])["exit_code"], 0);
    }

    #[test]
    fn ac_092_a_release_is_judged_by_its_own_policy() {
        let r = repo("");
        r.git(&["tag", "v1"]);
        r.write_rein_toml(&policy("\"--exit\", \"1\""));
        r.commit_all("a stricter policy");
        assert_eq!(verify(&r, &["--all"])["exit_code"], 1);
        r.git(&["switch", "-q", "--detach", "v1"]);
        let said = verify(&r, &["--all"]);
        assert_eq!(said["exit_code"], 0, "{said:#}");
        assert_eq!(said["base_sha"], said["head_sha"]);
    }

    #[test]
    fn ac_092_it_always_says_that_no_change_was_judged() {
        let r = repo("");
        let has = |said: &Value, key: &str| keys(said).contains(&key);
        let said = verify(&r, &["--all"]);
        assert!(has(&said, "note-whole-tree") && !has(&said, "note-nothing-changed"));
        assert!(!has(&verify(&r, &[]), "note-whole-tree"));
    }
}
