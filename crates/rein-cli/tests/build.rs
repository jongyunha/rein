//! Which build of rein is running.

mod common;

mod which_build {
    use super::common::{TestRepo, fake_tool, json, rein_root};
    use std::process::Command;

    const VERSION: &str = env!("CARGO_PKG_VERSION");

    fn said(r: &TestRepo, args: &[&str]) -> String {
        String::from_utf8(r.rein(args).stdout).unwrap()
    }

    /// The commit of this build, as a test can know it.
    fn commit() -> String {
        let mut git = Command::new("git");
        let git = git.current_dir(rein_root()).args(["rev-parse", "HEAD"]);
        let head = String::from_utf8(git.output().unwrap().stdout).unwrap();
        head[..7].to_string()
    }

    fn repo() -> TestRepo {
        let r = TestRepo::new();
        let check = format!("[[check]]\nid = \"t\"\nprogram = '{}'\n", fake_tool());
        r.write_rein_toml(&check);
        r.commit_all("setup");
        r
    }

    #[test]
    fn ac_093_every_place_names_the_commit() {
        let r = repo();
        let version = said(&r, &["--version"]);
        let shown = version.trim().strip_prefix("rein ").unwrap();
        let clean = format!("{VERSION} ({})", commit());
        let dirty = format!("{VERSION} ({}-dirty)", commit());
        assert!(shown == clean || shown == dirty, "{shown}, not {clean}");
        assert!(said(&r, &["doctor"]).contains(shown));
        let first = said(&r, &["verify", "full"]);
        assert!(first.lines().next().unwrap().contains(shown), "{first}");
        let record = json(&r.rein(&["verify", "full", "--format", "json"]));
        let build = shown.replace(" (", "+").replace(')', "");
        assert_eq!(record["rein_version"], build);
    }

    #[test]
    fn ac_094_the_commit_does_not_decide_which_version_fits() {
        // `repo` asks for exactly the version, without a commit.
        let r = repo();
        assert_eq!(r.rein(&["verify", "full"]).status.code(), Some(0));
        let asked = "rein = \"=9.9.9\"\n[[check]]\nid = \"t\"\nprogram = \"git\"\n";
        r.write("rein.toml", asked.as_bytes());
        assert_eq!(r.rein(&["verify", "full"]).status.code(), Some(2));
    }

    #[test]
    fn ac_094_init_pins_the_version_alone() {
        let r = TestRepo::new();
        let args = ["init", "--test", "git --version", "--test-results", "r.xml"];
        // It ends in 2, because git writes no results, but the policy is there.
        let out = r.rein(&args);
        let policy = std::fs::read_to_string(r.path().join("rein.toml"));
        let policy = policy.unwrap_or_else(|e| panic!("{e}: {out:?}"));
        assert!(
            policy.contains(&format!("rein = \"={VERSION}\"\n")),
            "{policy}"
        );
    }
}
