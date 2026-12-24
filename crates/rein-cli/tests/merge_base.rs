//! What a check learns about the commit that rein compares with.

mod common;

mod merge_base_for_checks {
    use super::common::{TestRepo, fake_tool, json, keys};
    use rein_core::config::Config;

    const RESULTS: &str = "kind = \"test\"\nresults = { junit = \"{junit_dir}/r.xml\" }\n";

    /// A test check that is told the merge base and reports what `t.txt` says.
    fn policy() -> String {
        format!(
            "[[check]]\nid = \"t\"\nprogram = '{}'\nargs = [\"--print\", \"at {{merge_base}}\", \
             \"--junit\", \"{{junit_dir}}/r.xml\", \"--cases-from\", \"t.txt\"]\n{RESULTS}",
            fake_tool()
        )
    }

    /// On `feat`, which `main` has left behind since.
    fn repo() -> TestRepo {
        let r = TestRepo::new();
        r.write(".gitignore", b"/.rein/out/\n");
        r.write_rein_toml(&policy());
        r.write("t.txt", b"pass:a,pass:b,pass:c,pass:d");
        r.write_contract(
            "work",
            "kind = \"feature\"\ncovers = [\"*\"]\n\
             [[criterion]]\nid = \"AC-1\"\nkind = \"ensures\"\ntext = \"x\"\nverify = \"manual\"\n",
        );
        r.commit_all("setup");
        let out = r.rein(&["escapes", "--update-baseline", "--base", "main"]);
        assert_eq!(out.status.code(), Some(0), "{out:?}");
        r.commit_all("baseline");
        r.git(&["switch", "-q", "-c", "feat"]);
        r.link_contract("work");
        r
    }

    fn verdict(r: &TestRepo, base: &str) -> serde_json::Value {
        json(&r.rein(&["verify", "full", "--base", base, "--format", "json"]))
    }

    fn commit(r: &TestRepo, name: &str) -> String {
        r.git(&["rev-parse", name]).trim().to_string()
    }

    #[test]
    fn ac_088_a_check_gets_the_commit_that_rein_compares_with() {
        let r = repo();
        let start = commit(&r, "main");
        r.write("new.txt", b"x");
        let first = r.commit_all("first\n\nRein-Contract: work");
        r.git(&["switch", "-q", "-c", "ahead", "main"]);
        r.commit_all("main moved on");
        r.git(&["branch", "-f", "main"]);
        r.git(&["switch", "-q", "feat"]);
        r.write("new.txt", b"y");
        assert_ne!(commit(&r, "main"), start);
        for (base, expected) in [("main", &start), (first.as_str(), &first)] {
            let said = verdict(&r, base);
            assert_eq!(said["merge_base_sha"], **expected, "{said:#}");
            let check = &said["checks"][0];
            assert_eq!(check["args"][1], format!("at {expected}"));
            let log = r.path().join(check["stdout_log"].as_str().unwrap());
            let log = std::fs::read_to_string(log).unwrap();
            assert_eq!(log.trim(), format!("at {expected}"));
        }
    }

    #[test]
    fn ac_089_lost_tests_are_still_missed() {
        let r = repo();
        r.write("t.txt", b"pass:a");
        let said = verdict(&r, "main");
        assert_eq!(said["exit_code"], 1, "{said:#}");
        assert!(keys(&said).contains(&"test-gone"), "{said:#}");
    }

    #[test]
    fn ac_089_results_cannot_name_it() {
        let text = |toml: &str| Config::from_toml_str(&format!("rein = \"=0.1.0\"\n{toml}"));
        assert!(text(&policy()).is_ok());
        let wrong = policy().replace("junit = \"{junit_dir}", "junit = \"{merge_base}");
        let refused = text(&wrong).unwrap_err();
        let why = "why-placeholder name={merge_base}";
        assert!(refused.why().contains(why), "{refused:?}");
    }
}
