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
/// `message_key` + `params`; only `raw_message` and `output` carry external
/// tool text.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Finding {
    pub rule_id: String,
    pub severity: Severity,
    pub effect: Outcome,
    pub message_key: String,
    pub params: BTreeMap<String, String>,
    /// Stands for `$detail` in the message.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<Detail>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location: Option<Location>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raw_message: Option<String>,
    /// The end of what the check wrote, if nothing else says why it failed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub output: Vec<LogEnd>,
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
            detail: None,
            location: None,
            raw_message: None,
            output: vec![],
            check_id: None,
        }
    }

    pub fn param(mut self, key: &str, value: impl Into<String>) -> Finding {
        self.params.insert(key.to_string(), value.into());
        self
    }

    pub fn because(mut self, detail: Detail) -> Finding {
        self.detail = Some(detail);
        self
    }

    /// The reason, for tests: keys and values instead of a sentence.
    pub fn why(&self) -> String {
        self.detail
            .as_ref()
            .map(Detail::to_string)
            .unwrap_or_default()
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

/// The last lines of a log.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogEnd {
    pub log: String,
    /// How many lines before `text` were left out.
    pub skipped_lines: usize,
    pub text: String,
}

/// Why something is wrong: a message of the catalog, like the finding itself.
/// A sentence that is put together here would be in English for everyone.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Detail {
    pub message_key: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub params: BTreeMap<String, String>,
    /// Stands for `$detail` in the message.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<Box<Detail>>,
}

/// The message of a [`Detail`] that is the `text` of somebody else.
pub const RAW: &str = "why-raw";

pub fn why(key: &str) -> Detail {
    Detail {
        message_key: key.to_string(),
        params: BTreeMap::new(),
        detail: None,
    }
}

/// What a library or the system says. Texts of rein are no errors of this
/// kind, so that they do not get here by accident.
pub fn foreign(error: impl std::error::Error) -> Detail {
    tool_said(&error.to_string())
}

/// What a program printed.
pub fn tool_said(text: &str) -> Detail {
    why(RAW).with("text", text.trim())
}

/// `name` is what people wrote themselves: a file, a field.
pub(crate) fn named(name: &str, detail: Detail) -> Detail {
    why("why-named").with("name", name).about(detail)
}

pub(crate) fn at_line(line: usize, detail: Detail) -> Detail {
    why("why-line").with("line", line).about(detail)
}

pub(crate) fn in_check(id: &str, detail: Detail) -> Detail {
    why("why-check").with("check", id).about(detail)
}

pub(crate) fn wrong_format(expected: (&str, u32), found: (&str, u32)) -> Detail {
    let shown = |(format, version)| format!("{format} {version}");
    why("why-format")
        .with("expected", shown(expected))
        .with("found", shown(found))
}

impl Detail {
    pub fn with(mut self, name: &str, value: impl ToString) -> Detail {
        self.params.insert(name.to_string(), value.to_string());
        self
    }

    pub fn about(mut self, detail: Detail) -> Detail {
        self.detail = Some(Box::new(detail));
        self
    }

    /// Every text in it.
    pub(crate) fn values_mut(&mut self) -> Vec<&mut String> {
        let mut values: Vec<&mut String> = self.params.values_mut().collect();
        if let Some(detail) = &mut self.detail {
            values.extend(detail.values_mut());
        }
        values
    }
}

/// For developers. People read what the catalog makes of it.
impl std::fmt::Display for Detail {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}", self.message_key)?;
        for (name, value) in &self.params {
            write!(f, " {name}={value}")?;
        }
        match &self.detail {
            Some(detail) => write!(f, ": {detail}"),
            None => Ok(()),
        }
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
