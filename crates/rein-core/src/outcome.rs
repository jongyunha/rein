//! Verdict outcomes and findings shared by every part of the verdict.

use std::collections::BTreeMap;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::rules::RuleDef;

/// The result class of a verdict, a check, or a single finding.
///
/// Serialized as its exit code (0-3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Outcome {
    #[default]
    Pass,
    Violation,
    Error,
    Undecidable,
}

impl Outcome {
    pub fn exit_code(self) -> i32 {
        match self {
            Outcome::Pass => 0,
            Outcome::Violation => 1,
            Outcome::Error => 2,
            Outcome::Undecidable => 3,
        }
    }

    pub fn from_exit_code(code: i32) -> Option<Outcome> {
        match code {
            0 => Some(Outcome::Pass),
            1 => Some(Outcome::Violation),
            2 => Some(Outcome::Error),
            3 => Some(Outcome::Undecidable),
            _ => None,
        }
    }

    /// Precedence: Error > Undecidable > Violation > Pass.
    fn rank(self) -> u8 {
        match self {
            Outcome::Pass => 0,
            Outcome::Violation => 1,
            Outcome::Undecidable => 2,
            Outcome::Error => 3,
        }
    }

    pub fn combine(self, other: Outcome) -> Outcome {
        if other.rank() > self.rank() {
            other
        } else {
            self
        }
    }
}

pub fn combine_all(it: impl IntoIterator<Item = Outcome>) -> Outcome {
    it.into_iter().fold(Outcome::Pass, Outcome::combine)
}

impl Serialize for Outcome {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_i32(self.exit_code())
    }
}

impl<'de> Deserialize<'de> for Outcome {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let code = i32::deserialize(d)?;
        Outcome::from_exit_code(code)
            .ok_or_else(|| serde::de::Error::custom(format!("invalid outcome {code}")))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Error,
    Warning,
    Notice,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Location {
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub column: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_line: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_column: Option<u32>,
}

impl Location {
    pub fn file(path: impl Into<String>) -> Location {
        Location {
            path: path.into(),
            line: None,
            column: None,
            end_line: None,
            end_column: None,
        }
    }
}

/// One language-neutral finding. Human text is rendered from
/// `message_key` + `params`; only `raw_message` carries external tool text.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Finding {
    pub rule_id: String,
    pub severity: Severity,
    pub effect: Outcome,
    pub message_key: String,
    pub params: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location: Option<Location>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raw_message: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub check_id: Option<String>,
}

impl Finding {
    pub fn new(rule: &RuleDef, message_key: &str) -> Finding {
        debug_assert!(
            rule.message_keys.contains(&message_key),
            "{message_key} is not a key of {}",
            rule.id
        );
        Finding {
            rule_id: rule.id.to_string(),
            severity: if rule.effect == Outcome::Pass {
                Severity::Notice
            } else {
                Severity::Error
            },
            effect: rule.effect,
            message_key: message_key.to_string(),
            params: BTreeMap::new(),
            location: None,
            raw_message: None,
            check_id: None,
        }
    }

    pub fn param(mut self, key: &str, value: impl Into<String>) -> Finding {
        self.params.insert(key.to_string(), value.into());
        self
    }

    pub fn check(mut self, id: &str) -> Finding {
        self.check_id = Some(id.to_string());
        self
    }

    pub fn at(mut self, location: Location) -> Finding {
        self.location = Some(location);
        self
    }

    pub fn raw(mut self, text: impl Into<String>) -> Finding {
        self.raw_message = Some(text.into());
        self
    }
}

/// How many paths a finding lists before it only counts the rest.
const MAX_LISTED: usize = 20;

/// The `paths` parameter of a finding: one path per line.
pub(crate) fn listed(mut paths: Vec<String>) -> String {
    let hidden = paths.len().saturating_sub(MAX_LISTED);
    paths.truncate(MAX_LISTED);
    if hidden > 0 {
        paths.push(format!("... (+{hidden})"));
    }
    paths.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn combine_uses_precedence_error_undecidable_violation_pass() {
        use Outcome::*;
        assert_eq!(Violation.combine(Undecidable), Undecidable);
        assert_eq!(Undecidable.combine(Error), Error);
        assert_eq!(Pass.combine(Violation), Violation);
        assert_eq!(
            combine_all([Pass, Violation, Undecidable, Pass]),
            Undecidable
        );
        assert_eq!(combine_all(std::iter::empty()), Pass);
    }

    #[test]
    fn outcome_serializes_as_exit_code() {
        assert_eq!(serde_json::to_string(&Outcome::Undecidable).unwrap(), "3");
        assert_eq!(
            serde_json::from_str::<Outcome>("1").unwrap(),
            Outcome::Violation
        );
        assert!(serde_json::from_str::<Outcome>("4").is_err());
    }

    #[test]
    fn long_path_lists_are_cut_with_a_count() {
        let paths = |n: usize| (0..n).map(|i| format!("p{i}")).collect::<Vec<_>>();
        assert_eq!(listed(paths(2)), "p0\np1");
        assert_eq!(listed(paths(20)).lines().count(), 20);
        let cut = listed(paths(25));
        assert_eq!(cut.lines().count(), 21);
        assert!(cut.ends_with("p19\n... (+5)"));
    }
}
