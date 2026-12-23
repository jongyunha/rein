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
    let current = semver::Version::parse(env!("CARGO_PKG_VERSION")).unwrap();
    assert!(check_version(&cfg.rein, &cfg.rein_raw, &current, true).is_ok());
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
