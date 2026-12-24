//! Checks that say themselves that they could not decide.

mod common;

mod undecided_checks {
    use super::common::{TestRepo, fake_tool, json, keys};
    use rein_core::config::Config;

    /// A check that ends with `code`.
    fn check(id: &str, code: i32, exit: &str) -> String {
        format!(
            "[[check]]\nid = \"{id}\"\nprogram = '{}'\nargs = [\"--exit\", \"{code}\"]\n{exit}\n",
            fake_tool()
        )
    }

    const EXIT: &str = "exit = { pass = [0], fail = [1], undecided = [3] }";

    /// The verdict on a change to one file, judged by `policy`.
    fn verdict(policy: &str) -> serde_json::Value {
        let r = TestRepo::new();
        r.write_rein_toml(policy);
        r.write_contract("work", "kind = \"chore\"\ncovers = [\"src/**\"]\n");
        r.commit_all("setup");
        r.git(&["switch", "-q", "-c", "feat"]);
        r.link_contract("work");
        r.write("src/a.txt", b"changed\n");
        let out = r.rein(&["verify", "full", "--format", "json"]);
        let said = json(&out);
        assert_eq!(
            said["exit_code"].as_i64(),
            out.status.code().map(Into::into)
        );
        said
    }

    #[test]
    fn ac_086_a_check_can_say_that_it_could_not_decide() {
        let said = verdict(&check("infra", 3, EXIT));
        assert_eq!(said["exit_code"], 3, "{said:#}");
        assert!(keys(&said).contains(&"run-undecided"), "{said:#}");
        let found = said["findings"].as_array().unwrap().iter();
        let found = found.filter(|f| f["rule_id"] == "CORE-RUN-008");
        let found: Vec<_> = found.map(|f| &f["params"]["exit_code"]).collect();
        assert_eq!(found, ["3"]);
        // It decided nothing, so it has not failed.
        assert_eq!(said["checks"][0]["status"], "error");
    }

    #[test]
    fn ac_086_it_ranks_like_every_other_missing_answer() {
        let undecided = check("infra", 3, EXIT);
        for (code, all) in [(0, 3), (1, 3), (2, 2)] {
            let said = verdict(&(undecided.clone() + &check("other", code, EXIT)));
            assert_eq!(said["exit_code"], all, "{code}: {said:#}");
            assert!(keys(&said).contains(&"run-undecided"), "{said:#}");
            // A broken rule is not hidden by it.
            assert_eq!(keys(&said).contains(&"check-failed"), code == 1);
        }
    }

    #[test]
    fn ac_087_codes_in_no_list_mean_what_they_did() {
        for (exit, code, expected) in [
            ("exit = { pass = [0], undecided = [3] }", 7, 1),
            (EXIT, 7, 2),
            (EXIT, 1, 1),
            (EXIT, 0, 0),
            ("", 3, 1),
        ] {
            let said = verdict(&check("infra", code, exit));
            assert_eq!(said["exit_code"], expected, "{exit} {code}: {said:#}");
        }
    }

    #[test]
    fn ac_087_a_code_stands_in_one_list() {
        for other in ["pass = [0, 3]", "pass = [0], fail = [3]"] {
            let exit = format!("exit = {{ {other}, undecided = [3] }}");
            let text = format!("rein = \"=0.1.0\"\n{}", check("infra", 0, &exit));
            let refused = Config::from_toml_str(&text).unwrap_err();
            assert!(refused.why().contains("why-exit-twice"), "{refused:?}");
        }
    }
}
