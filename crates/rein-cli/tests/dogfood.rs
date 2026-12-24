//! rein verifies its own repository.

use std::path::Path;

use rein_core::config::{Config, Profile, check_version};
use rein_core::contract::{CONTRACTS_DIR, Contract};

#[test]
fn repo_rein_toml_is_valid() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../rein.toml");
    let text = std::fs::read_to_string(path).unwrap();
    let cfg = Config::from_toml_str(&text).unwrap();
    assert!(cfg.require_checks(Profile::Fast).is_ok());
}

mod raise_the_version {
    use super::*;

    fn root() -> &'static Path {
        Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."))
    }

    fn read(path: &str) -> String {
        std::fs::read_to_string(root().join(path)).unwrap_or_else(|e| panic!("{path}: {e}"))
    }

    /// Whether this repository may ask for `raw` while the program is `current`.
    fn may_ask_for(raw: &str, current: &str) -> bool {
        let current = semver::Version::parse(current).unwrap();
        let Some(asked) = raw.strip_prefix('=') else {
            return false;
        };
        let Ok(asked) = semver::Version::parse(asked) else {
            return false;
        };
        let wanted = semver::VersionReq::parse(raw).unwrap();
        // As CI does: one exact version.
        check_version(&wanted, raw, &asked, true).is_ok() && asked <= current
    }

    /// The program goes first, and rein.toml follows in a pull request of its
    /// own. `cargo xtask release-check` asks for the same version in both.
    #[test]
    fn ac_098_the_policy_may_only_be_behind() {
        let cfg = Config::from_toml_str(&read("rein.toml")).unwrap();
        let current = env!("CARGO_PKG_VERSION");
        assert!(may_ask_for(&cfg.rein_raw, current), "{}", cfg.rein_raw);
        assert!(may_ask_for("=0.1.1", "0.1.1"));
        assert!(may_ask_for("=0.1.0", "0.1.1"));
        for wrong in ["=0.1.2", "=0.2.0", "0.1.0", "^0.1.0", "=0.1", "*"] {
            assert!(!may_ask_for(wrong, "0.1.1"), "{wrong}");
        }
    }

    #[test]
    fn ac_099_the_small_repositories_ask_for_this_version() {
        let mut count = 0;
        for entry in std::fs::read_dir(root().join("fixtures")).unwrap() {
            let entry = entry.unwrap();
            if !entry.file_type().unwrap().is_dir() {
                continue;
            }
            count += 1;
            let name = entry.file_name().into_string().unwrap();
            let text = read(&format!("fixtures/{name}/rein.toml"));
            let cfg = Config::from_toml_str(&text).unwrap();
            let wanted = concat!("=", env!("CARGO_PKG_VERSION"));
            assert_eq!(cfg.rein_raw, wanted, "{name}");
        }
        assert!(count >= 4, "{count}");
    }

    /// The judge may be the rein of the base, which fits no fixture then.
    #[test]
    fn ac_099_ci_runs_the_cases_with_the_rein_of_the_change() {
        let ci = read(".github/workflows/ci.yml");
        let runs: Vec<&str> = ci
            .lines()
            .map(str::trim)
            .filter(|line| line.starts_with("run:") && line.contains("redteam"))
            .collect();
        assert_eq!(runs, ["run: target/debug/rein redteam"]);
    }
}

#[test]
fn repo_contracts_are_valid() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut ids = vec![];
    for entry in std::fs::read_dir(root.join(CONTRACTS_DIR)).unwrap() {
        let dir = entry.unwrap();
        let id = dir.file_name().into_string().unwrap();
        let read = |name: &str| std::fs::read(dir.path().join(name)).unwrap();
        if let Err(e) = Contract::parse(&id, &read("acceptance.toml"), &read("spec.md")) {
            panic!("{id}: {e}");
        }
        ids.push(id);
    }
    for expected in ["change-contracts", "docs", "policy-inputs"] {
        assert!(ids.iter().any(|id| id == expected), "{ids:?}");
    }
}
