//! The contract file format: `contracts/<id>/{acceptance.toml,spec.md}`.

use std::collections::BTreeSet;
use std::sync::LazyLock;

use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::pattern::PathPattern;
use crate::text::is_blank;

pub const CONTRACTS_DIR: &str = "contracts";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ContractKind {
    Feature,
    /// Docs, dependencies, refactoring, reverts: needs no criteria.
    Chore,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ContractStatus {
    #[default]
    Active,
    Closed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CriterionKind {
    Requires,
    Ensures,
    Invariant,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VerifyBy {
    #[default]
    Test,
    Manual,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Criterion {
    pub id: String,
    pub kind: CriterionKind,
    pub text: String,
    #[serde(default)]
    pub verify: VerifyBy,
}

#[derive(Clone, Debug)]
pub struct Contract {
    pub id: String,
    pub kind: ContractKind,
    pub status: ContractStatus,
    pub covers: Vec<PathPattern>,
    pub criteria: Vec<Criterion>,
}

/// `acceptance.toml` as written.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Acceptance {
    kind: ContractKind,
    #[serde(default)]
    status: ContractStatus,
    covers: Vec<String>,
    #[serde(default)]
    criterion: Vec<Criterion>,
}

/// Of acceptance.toml, for editors.
pub const CONTRACT_SCHEMA: &str = include_str!("../../../schemas/contract.v1.json");

static CONTRACT_ID: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[a-z0-9][a-z0-9-]{0,63}$").unwrap());
static CRITERION_ID: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[A-Za-z][A-Za-z0-9]*[-_][0-9]+$").unwrap());

pub fn is_contract_id(s: &str) -> bool {
    CONTRACT_ID.is_match(s)
}

/// IDs are compared in this form: test names often cannot hold `-` or
/// upper case.
pub fn normalize_id(s: &str) -> String {
    s.to_ascii_lowercase().replace('_', "-")
}

impl Contract {
    /// `id` is the folder name. The error says what is wrong, for people.
    pub fn parse(id: &str, acceptance: &[u8], spec: &[u8]) -> Result<Contract, String> {
        if !is_contract_id(id) {
            return Err(format!(
                "folder name \"{id}\" must be 1-64 of a-z, 0-9 and `-`, not starting with `-`"
            ));
        }
        let in_acceptance = |e: String| format!("acceptance.toml: {}", e.trim_end());
        let text = std::str::from_utf8(acceptance).map_err(|e| in_acceptance(e.to_string()))?;
        let raw: Acceptance = toml::from_str(text).map_err(|e| in_acceptance(e.to_string()))?;
        if raw.covers.is_empty() {
            return Err(in_acceptance("covers needs at least one pattern".into()));
        }
        let covers = raw.covers.iter().map(|p| PathPattern::parse(p));
        let covers = covers
            .collect::<Result<_, _>>()
            .map_err(|e| in_acceptance(format!("covers: {e}")))?;
        check_criteria(raw.kind, &raw.criterion).map_err(in_acceptance)?;
        let spec = std::str::from_utf8(spec).map_err(|e| format!("spec.md: {e}"))?;
        if !has_words(spec) {
            return Err("spec.md: describe the change below the title".into());
        }
        Ok(Contract {
            id: id.to_string(),
            kind: raw.kind,
            status: raw.status,
            covers,
            criteria: raw.criterion,
        })
    }
}

fn check_criteria(kind: ContractKind, criteria: &[Criterion]) -> Result<(), String> {
    if kind == ContractKind::Feature && criteria.is_empty() {
        return Err("a feature needs at least one [[criterion]]".into());
    }
    let mut seen = BTreeSet::new();
    for Criterion { id, text, .. } in criteria {
        if !CRITERION_ID.is_match(id) {
            return Err(format!("criterion id \"{id}\" must look like AC-001"));
        }
        if is_blank(text) {
            return Err(format!("criterion {id}: text is empty"));
        }
        if !seen.insert(normalize_id(id)) {
            return Err(format!(
                "criterion id \"{id}\" is used twice (case, `-` and `_` do not matter)"
            ));
        }
    }
    Ok(())
}

/// Anything besides headings and HTML comments.
fn has_words(spec: &str) -> bool {
    let mut text = String::new();
    let mut rest = spec.trim_start_matches('\u{feff}');
    while let Some((before, after)) = rest.split_once("<!--") {
        text.push_str(before);
        rest = after.split_once("-->").map_or("", |(_, tail)| tail);
    }
    text.push_str(rest);
    text.lines()
        .map(str::trim)
        .any(|line| !line.is_empty() && !line.starts_with('#'))
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOGIN: &str = r#"
kind = "feature"          # feature | chore
status = "active"
covers = ["src/auth/**", "tests/auth/**"]

[[criterion]]
id = "AC-001"
kind = "ensures"
text = "5회 실패하면 15분 잠근다"
verify = "test"
"#;
    const SPEC: &str = "# Login\n\nLock after five failures.\n";

    fn parse(acceptance: &str) -> Result<Contract, String> {
        Contract::parse("login-lockout", acceptance.as_bytes(), SPEC.as_bytes())
    }

    fn criterion(id: &str, text: &str) -> String {
        format!("[[criterion]]\nid = \"{id}\"\nkind = \"ensures\"\ntext = \"{text}\"\n")
    }

    #[test]
    fn parses_the_example_from_the_design() {
        let c = parse(LOGIN).unwrap();
        assert_eq!(c.id, "login-lockout");
        assert_eq!(
            (c.kind, c.status),
            (ContractKind::Feature, ContractStatus::Active)
        );
        let covers: Vec<&str> = c.covers.iter().map(|p| p.as_str()).collect();
        assert_eq!(covers, ["src/auth/**", "tests/auth/**"]);
        assert_eq!(
            c.criteria,
            [Criterion {
                id: "AC-001".into(),
                kind: CriterionKind::Ensures,
                text: "5회 실패하면 15분 잠근다".into(),
                verify: VerifyBy::Test,
            }]
        );
    }

    #[test]
    fn defaults_are_active_and_test() {
        let text = format!(
            "kind = \"feature\"\ncovers = [\"a\"]\n{}",
            criterion("A-1", "x")
        );
        let c = parse(&text).unwrap();
        assert_eq!(c.status, ContractStatus::Active);
        assert_eq!(c.criteria[0].verify, VerifyBy::Test);
    }

    #[test]
    fn rejects_malformed_contracts() {
        let feature = |covers: &str, rest: &str| format!("kind = \"feature\"\n{covers}\n{rest}");
        let ok = criterion("AC-1", "x");
        let covers = "covers = [\"a\"]";
        let cases = [
            (feature("covers = []", &ok), "covers"),
            (feature("", &ok), "covers"),
            (feature("covers = [\"{a,b}\"]", &ok), "{a,b}"),
            (feature(covers, ""), "criterion"),
            (feature(covers, &criterion("AC-1", " ")), "text"),
            (feature(covers, &criterion("first", "x")), "first"),
            (
                feature(covers, &(ok.clone() + &criterion("ac_1", "y"))),
                "ac_1",
            ),
            (feature(covers, &format!("colour = 1\n{ok}")), "colour"),
            (format!("{covers}\n{ok}"), "kind"),
        ];
        for (text, hint) in cases {
            let e = parse(&text).unwrap_err();
            assert!(e.contains(hint), "no {hint:?} in {e:?} for:\n{text}");
        }
        let e = Contract::parse("a", b"\xff", SPEC.as_bytes()).unwrap_err();
        assert!(e.contains("utf-8"), "{e}");
        let e = Contract::parse("Bad_ID", LOGIN.as_bytes(), SPEC.as_bytes()).unwrap_err();
        assert!(e.contains("Bad_ID"), "{e}");
    }

    #[test]
    fn spec_needs_words_of_its_own() {
        for empty in [
            "",
            "# T\n<!-- hint -->\n",
            "# T\n\n<!-- a\nb\n-->\n## U\n",
            "<!-- open",
        ] {
            let e = Contract::parse("a", LOGIN.as_bytes(), empty.as_bytes()).unwrap_err();
            assert!(e.contains("spec.md"), "{e}");
        }
        for filled in ["x", "# T\n<!-- a --> words\n"] {
            assert!(Contract::parse("a", LOGIN.as_bytes(), filled.as_bytes()).is_ok());
        }
    }

    #[test]
    fn chore_may_have_no_criteria() {
        let c = parse("kind = \"chore\"\ncovers = [\"docs/**\"]\n").unwrap();
        assert_eq!(c.kind, ContractKind::Chore);
        assert!(c.criteria.is_empty());
    }

    #[test]
    fn contract_ids() {
        for id in ["login-lockout", "001-x", "a", &"a".repeat(64)] {
            assert!(is_contract_id(id), "{id}");
        }
        for id in ["", "Login", "a_b", "-a", "a/b", &"a".repeat(65)] {
            assert!(!is_contract_id(id), "{id}");
        }
    }
}
