//! `rein.toml`: the only configuration file. Unknown keys are rejected so a
//! typo never silently weakens the verdict.

use std::collections::BTreeSet;
use std::path::{Component, Path};
use std::sync::LazyLock;
use std::time::Duration;

use jiff::civil::Date;
use regex::Regex;
use semver::{Op, Version, VersionReq};
use serde::{Deserialize, Serialize, Serializer};

use crate::baseline::SEPARATOR;
use crate::escape_baseline::is_escape_id;
use crate::markers::{Comment, LinePattern, Markers};
use crate::outcome::Finding;
use crate::pattern::PathPattern;
use crate::rules::{self, RuleDef};
use crate::runner::check_templates;
use crate::sarif::Level;
use crate::text::{is_blank, is_hidden};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Profile {
    Fast,
    Full,
}

impl Profile {
    pub fn name(self) -> &'static str {
        match self {
            Profile::Fast => "fast",
            Profile::Full => "full",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CheckKind {
    Test,
    Lint,
    Build,
    #[default]
    Other,
}

/// Where a check writes its results, before placeholders are filled in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Results {
    pub tests: Option<TestFormat>,
    pub sarif: Option<String>,
}

/// The file with the test results, by its format.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TestFormat {
    Junit(String),
    /// [`crate::test_results`]
    Rein(String),
}

impl TestFormat {
    pub fn path(&self) -> &str {
        match self {
            TestFormat::Junit(path) | TestFormat::Rein(path) => path,
        }
    }
}

impl Results {
    /// Every declared path.
    pub fn paths(&self) -> impl Iterator<Item = &str> {
        let tests = self.tests.iter().map(TestFormat::path);
        tests.chain(self.sarif.as_deref())
    }
}

/// How SARIF results become findings.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SarifRules {
    /// Goes before the rule IDs of the tool.
    pub rule_prefix: String,
    /// Results at these levels, or above the lowest of them, are violations.
    pub fail_on: Vec<Level>,
}

impl SarifRules {
    pub fn fails(&self, level: Level) -> bool {
        self.fail_on
            .iter()
            .min()
            .is_some_and(|lowest| level >= *lowest)
    }
}

/// What the declaring tool's exit codes mean. A code in no list is a
/// failure when `fail` is empty (the default: "0 passes, anything else
/// fails"), and a tool error once `fail` is declared.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExitMap {
    pub pass: Vec<i32>,
    #[serde(default)]
    pub fail: Vec<i32>,
    #[serde(default)]
    pub error: Vec<i32>,
}

impl Default for ExitMap {
    fn default() -> Self {
        ExitMap {
            pass: vec![0],
            fail: vec![],
            error: vec![],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExitClass {
    Pass,
    Fail,
    Error,
}

impl ExitMap {
    pub fn classify(&self, code: i32) -> ExitClass {
        if self.pass.contains(&code) {
            ExitClass::Pass
        } else if self.fail.contains(&code) {
            ExitClass::Fail
        } else if self.error.contains(&code) || !self.fail.is_empty() {
            ExitClass::Error
        } else {
            ExitClass::Fail
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RedactConfig {
    #[serde(default)]
    pub env: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckDecl {
    pub id: String,
    pub program: String,
    pub args: Vec<String>,
    pub cwd: Option<String>,
    pub when_changed: Vec<String>,
    pub profile: Vec<Profile>,
    pub kind: CheckKind,
    pub results: Option<Results>,
    /// There if and only if `results` names a SARIF file.
    pub sarif: Option<SarifRules>,
    pub exit: ExitMap,
    pub rule: Option<String>,
    pub timeout: Duration,
}

/// The rules that a waiver can suspend.
const WAIVABLE: [&str; 4] = [
    rules::TEST_GONE.id,
    rules::TEST_SKIPPED.id,
    rules::ESC_SUPPRESSED.id,
    rules::ESC_SKIP_MARKER.id,
];

/// Lets the named tests be skipped or gone, or the named escapes be there,
/// until a date.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Waiver {
    pub rule: String,
    /// `None` for skip markers, which belong to no check.
    pub check: Option<String>,
    /// Exact test IDs; there are no patterns.
    pub tests: Vec<String>,
    /// Exact IDs of suppressed results or skip markers.
    pub escapes: Vec<String>,
    pub reason: String,
    /// The last day it holds, in UTC.
    #[serde(serialize_with = "date_text")]
    pub expires: Date,
    pub approved_by: String,
}

fn date_text<S: Serializer>(date: &Date, s: S) -> Result<S::Ok, S::Error> {
    s.collect_str(date)
}

impl Waiver {
    pub fn is_expired(&self, today: Date) -> bool {
        today > self.expires
    }

    /// Whether it names `id`, expired or not.
    pub fn covers(&self, rule: &RuleDef, check: Option<&str>, id: &str) -> bool {
        self.rule == rule.id
            && self.check.as_deref() == check
            && self.tests.iter().chain(&self.escapes).any(|own| own == id)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    pub rein: VersionReq,
    pub rein_raw: String,
    pub lang: Option<String>,
    pub checks: Vec<CheckDecl>,
    pub redact: RedactConfig,
    /// Files people must review, besides those rein always counts.
    pub human: Vec<PathPattern>,
    /// Whether the server refuses to merge without a verdict and a review.
    pub server: bool,
    pub waivers: Vec<Waiver>,
    pub markers: Option<Markers>,
    /// What the IDs of the rules in rules.md start with.
    pub rules_prefix: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawConfig {
    rein: String,
    lang: Option<String>,
    #[serde(default, rename = "check")]
    checks: Vec<RawCheck>,
    #[serde(default)]
    redact: RedactConfig,
    #[serde(default)]
    ownership: RawOwnership,
    #[serde(default)]
    enforce: RawEnforce,
    #[serde(default, rename = "waiver")]
    waivers: Vec<RawWaiver>,
    markers: Option<RawMarkers>,
    rules: Option<RawRules>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawRules {
    prefix: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawMarkers {
    test_files: Vec<String>,
    #[serde(default)]
    assertion: Vec<String>,
    #[serde(default)]
    skip: Vec<String>,
    #[serde(default)]
    comment: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawWaiver {
    rule: String,
    check: Option<String>,
    tests: Option<Vec<String>>,
    escapes: Option<Vec<String>>,
    reason: String,
    expires: String,
    approved_by: String,
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawOwnership {
    #[serde(default)]
    human: Vec<String>,
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawEnforce {
    server: Option<bool>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawCheck {
    id: String,
    program: String,
    #[serde(default)]
    args: Vec<String>,
    cwd: Option<String>,
    #[serde(default)]
    when_changed: Vec<String>,
    profile: Option<Vec<Profile>>,
    #[serde(default)]
    kind: CheckKind,
    results: Option<RawResults>,
    sarif: Option<SarifRules>,
    exit: Option<ExitMap>,
    rule: Option<String>,
    timeout: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawResults {
    junit: Option<String>,
    test_results: Option<String>,
    sarif: Option<String>,
}

/// For editors. Not everything that [`Config`] refuses can be said there.
pub const CONFIG_SCHEMA: &str = include_str!("../../../schemas/config.v1.json");

static CHECK_ID: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[a-z0-9][a-z0-9-]*(:[a-z0-9][a-z0-9-]*)?$").unwrap());
static RULE_ID: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[A-Z][A-Z0-9]*(-[A-Z0-9]+)+$").unwrap());
static RULE_PREFIX: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[A-Z][A-Z0-9]*$").unwrap());
static REPO_PREFIX: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[A-Z][A-Z0-9]{1,9}$").unwrap());
static TIMEOUT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^([1-9][0-9]*)(s|m|h)$").unwrap());
static LANG_LINE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?m)^\s*lang\s*=\s*"([^"]*)""#).unwrap());

const DEFAULT_TIMEOUT: Duration = Duration::from_secs(600);
const MAX_TIMEOUT: Duration = Duration::from_secs(24 * 3600);

pub(crate) fn invalid(detail: impl Into<String>) -> Finding {
    Finding::new(&rules::CFG_INVALID, "cfg-invalid").param("detail", detail)
}

impl Config {
    pub fn from_toml_str(s: &str) -> Result<Config, Finding> {
        let raw: RawConfig = toml::from_str(s).map_err(|e| invalid(e.to_string().trim()))?;
        let rein = VersionReq::parse(raw.rein.trim())
            .map_err(|e| invalid(format!("rein = \"{}\": {e}", raw.rein)))?;
        let mut checks: Vec<CheckDecl> = Vec::with_capacity(raw.checks.len());
        for c in raw.checks {
            let check = validate_check(c)?;
            if checks.iter().any(|other| other.id == check.id) {
                return Err(invalid(format!("duplicate check id \"{}\"", check.id)));
            }
            checks.push(check);
        }
        let human = raw.ownership.human.iter();
        let human = human
            .map(|text| PathPattern::parse(text))
            .collect::<Result<_, _>>()
            .map_err(|e| invalid(format!("[ownership] human: {e}")))?;
        let waivers = raw.waivers.into_iter().enumerate();
        let waivers = waivers
            .map(|(i, waiver)| {
                validate_waiver(waiver, &checks)
                    .map_err(|e| invalid(format!("[[waiver]] {}: {e}", i + 1)))
            })
            .collect::<Result<_, _>>()?;
        let markers = raw.markers.map(validate_markers).transpose();
        let markers = markers.map_err(|e| invalid(format!("[markers] {e}")))?;
        let rules_prefix = raw
            .rules
            .map(|rules| validate_prefix(rules.prefix, &checks));
        let rules_prefix = rules_prefix.transpose();
        let rules_prefix = rules_prefix.map_err(|e| invalid(format!("[rules] prefix {e}")))?;
        Ok(Config {
            rein,
            rein_raw: raw.rein,
            lang: raw.lang,
            checks,
            redact: raw.redact,
            human,
            server: raw.enforce.server.unwrap_or(true),
            waivers,
            markers,
            rules_prefix,
        })
    }

    /// Whether a waiver that still holds names `id`.
    pub fn is_waived(&self, rule: &RuleDef, check: Option<&str>, id: &str, today: Date) -> bool {
        let mut waivers = self.waivers.iter();
        waivers.any(|w| !w.is_expired(today) && w.covers(rule, check, id))
    }

    pub fn checks_for(&self, p: Profile) -> Vec<&CheckDecl> {
        self.checks
            .iter()
            .filter(|c| c.profile.contains(&p))
            .collect()
    }

    pub fn require_checks(&self, p: Profile) -> Result<(), Finding> {
        if self.checks_for(p).iter().any(|c| c.when_changed.is_empty()) {
            Ok(())
        } else {
            Err(Finding::new(&rules::CFG_INVALID, "cfg-no-required-check")
                .param("profile", p.name()))
        }
    }
}

/// An ID must say who made the rule.
fn validate_prefix(prefix: String, checks: &[CheckDecl]) -> Result<String, String> {
    if !REPO_PREFIX.is_match(&prefix) {
        return Err(format!(
            "\"{prefix}\" must be 2 to 10 uppercase letters and digits, starting with a letter"
        ));
    }
    if prefix == "CORE" {
        return Err("\"CORE\" is for the rules of rein itself".into());
    }
    let is_taken = |c: &&CheckDecl| c.sarif.as_ref().is_some_and(|s| s.rule_prefix == prefix);
    match checks.iter().find(is_taken) {
        Some(check) => Err(format!(
            "\"{prefix}\" is the rule_prefix of check \"{}\" already",
            check.id
        )),
        None => Ok(prefix),
    }
}

fn validate_check(c: RawCheck) -> Result<CheckDecl, Finding> {
    let id = c.id;
    if !CHECK_ID.is_match(&id) {
        return Err(invalid(format!(
            "check id \"{id}\" must look like <scope>:<name> (lowercase letters, digits, '-')"
        )));
    }
    let ctx = |msg: String| invalid(format!("check \"{id}\": {msg}"));
    if is_blank(&c.program) {
        return Err(ctx("program is empty".into()));
    }
    if let Some(cwd) = &c.cwd
        && !stays_inside(cwd)
    {
        return Err(ctx(format!(
            "cwd \"{cwd}\" must be a relative path inside the repository"
        )));
    }
    if let Some(rule) = &c.rule
        && !RULE_ID.is_match(rule)
    {
        return Err(ctx(format!("rule \"{rule}\" must look like AREA-KIND-001")));
    }
    let results = c.results.map(validate_results).transpose().map_err(ctx)?;
    if c.kind == CheckKind::Test && results.as_ref().is_none_or(|r| r.tests.is_none()) {
        return Err(ctx(
            "kind = \"test\" requires results = { junit = \"...\" } or { test_results = \"...\" }"
                .into(),
        ));
    }
    let writes_sarif = results.as_ref().is_some_and(|r| r.sarif.is_some());
    match &c.sarif {
        Some(rules) if writes_sarif => validate_sarif(rules).map_err(ctx)?,
        Some(_) => return Err(ctx("sarif needs results = { sarif = \"...\" }".into())),
        None if writes_sarif => {
            return Err(ctx(
                "results.sarif needs sarif = { rule_prefix = \"...\", fail_on = [\"error\"] }"
                    .into(),
            ));
        }
        None => {}
    }
    let exit = match c.exit {
        None => ExitMap::default(),
        Some(map) => {
            if map.pass.is_empty() {
                return Err(ctx("exit.pass must not be empty".into()));
            }
            let mut seen = BTreeSet::new();
            for code in map.pass.iter().chain(&map.fail).chain(&map.error) {
                if !seen.insert(*code) {
                    return Err(ctx(format!(
                        "exit code {code} appears in more than one list"
                    )));
                }
            }
            map
        }
    };
    let timeout = match &c.timeout {
        None => DEFAULT_TIMEOUT,
        Some(t) => parse_timeout(t).ok_or_else(|| {
            ctx(format!(
                "timeout \"{t}\" must be <number>s|m|h, at most 24h"
            ))
        })?,
    };
    let profile = match c.profile {
        None => vec![Profile::Fast, Profile::Full],
        Some(p) if p.is_empty() => return Err(ctx("profile must not be empty".into())),
        Some(p) => p,
    };
    let decl = CheckDecl {
        id: id.clone(),
        program: c.program,
        args: c.args,
        cwd: c.cwd,
        when_changed: c.when_changed,
        profile,
        kind: c.kind,
        results,
        sarif: c.sarif,
        exit,
        rule: c.rule,
        timeout,
    };
    check_templates(&decl).map_err(ctx)?;
    for text in &decl.when_changed {
        PathPattern::parse(text).map_err(|e| ctx(format!("when_changed: {e}")))?;
    }
    Ok(decl)
}

fn validate_results(raw: RawResults) -> Result<Results, String> {
    let tests = match (raw.junit, raw.test_results) {
        (Some(_), Some(_)) => {
            return Err("results names junit or test_results, not both".to_string());
        }
        (Some(path), None) => Some(TestFormat::Junit(path)),
        (None, Some(path)) => Some(TestFormat::Rein(path)),
        (None, None) if raw.sarif.is_none() => {
            return Err("results names at least one of junit, test_results, sarif".to_string());
        }
        (None, None) => None,
    };
    Ok(Results {
        tests,
        sarif: raw.sarif,
    })
}

fn validate_sarif(rules: &SarifRules) -> Result<(), String> {
    let prefix = rules.rule_prefix.as_str();
    if !RULE_PREFIX.is_match(prefix) || ["CORE", "REIN"].contains(&prefix) {
        return Err(format!(
            "sarif.rule_prefix \"{prefix}\" must be capital letters and digits, and not CORE or REIN"
        ));
    }
    if rules.fail_on.is_empty() || rules.fail_on.contains(&Level::None) {
        return Err("sarif.fail_on must name at least one of note, warning, error".to_string());
    }
    Ok(())
}

fn validate_markers(raw: RawMarkers) -> Result<Markers, String> {
    fn each<T>(
        name: &str,
        texts: &[String],
        parse: impl Fn(&str) -> Result<T, String>,
    ) -> Result<Vec<T>, String> {
        let parsed = texts.iter().map(|text| parse(text));
        let parsed: Result<Vec<T>, String> = parsed.collect();
        parsed.map_err(|e| format!("{name}: {e}"))
    }
    if raw.test_files.is_empty() {
        return Err("test_files must name at least one pattern".to_string());
    }
    if raw.assertion.is_empty() && raw.skip.is_empty() {
        return Err("needs assertion, skip or both".to_string());
    }
    Ok(Markers {
        test_files: each("test_files", &raw.test_files, PathPattern::parse)?,
        assertion: each("assertion", &raw.assertion, LinePattern::parse)?,
        skip: each("skip", &raw.skip, LinePattern::parse)?,
        comment: each("comment", &raw.comment, Comment::parse)?,
    })
}

fn validate_waiver(w: RawWaiver, checks: &[CheckDecl]) -> Result<Waiver, String> {
    if !WAIVABLE.contains(&w.rule.as_str()) {
        let known = WAIVABLE.join(" or ");
        return Err(format!("rule \"{}\" must be {known}", w.rule));
    }
    let is_escape = [rules::ESC_SUPPRESSED.id, rules::ESC_SKIP_MARKER.id].contains(&&*w.rule);
    let (named, name, other) = if is_escape {
        (&w.escapes, "escapes", ("tests", &w.tests))
    } else {
        (&w.tests, "tests", ("escapes", &w.escapes))
    };
    if let (other, Some(_)) = other {
        return Err(format!("{} takes {name}, not {other}", w.rule));
    }
    let declared = |fits: &dyn Fn(&CheckDecl) -> bool| {
        let id = w.check.as_deref();
        checks.iter().any(|c| Some(&*c.id) == id && fits(c))
    };
    let check = w.check.as_deref().unwrap_or_default();
    if w.rule == rules::ESC_SKIP_MARKER.id {
        if w.check.is_some() {
            return Err(format!("{} takes no check", w.rule));
        }
    } else if is_escape {
        if !declared(&|c| c.sarif.is_some()) {
            return Err(format!(
                "check \"{check}\" is not a declared check with results.sarif"
            ));
        }
    } else if !declared(&|c| c.kind == CheckKind::Test) {
        return Err(format!(
            "check \"{check}\" is not a declared check of kind = \"test\""
        ));
    }
    let ids = named.iter().flatten();
    if ids.clone().next().is_none() || ids.clone().any(|id| is_blank(id)) {
        return Err(format!(
            "{name} must name at least one, and none may be empty"
        ));
    }
    if ids.clone().any(|id| id.contains(is_hidden)) {
        return Err(format!(
            "{name} must be written the way rein prints them, in single quotes: \
             a line break in a name is printed as \\n"
        ));
    }
    let (shape, is_id): (_, fn(&str) -> bool) = if is_escape {
        ("path :: rule hash", is_escape_id)
    } else {
        ("suite :: name", |id| id.contains(SEPARATOR))
    };
    if let Some(id) = ids.clone().find(|id| !is_id(id)) {
        return Err(format!(
            "\"{id}\" must be a full ID as rein prints it, {shape}; there are no patterns"
        ));
    }
    for (name, value) in [("reason", &w.reason), ("approved_by", &w.approved_by)] {
        if is_blank(value) {
            return Err(format!("{name} must not be empty"));
        }
    }
    let expires = w.expires.parse::<Date>().ok();
    // The parser accepts more than one way to write a date.
    let expires = expires.filter(|date| date.to_string() == w.expires);
    let expires = expires
        .ok_or_else(|| format!("expires \"{}\" must be a date like 2027-01-31", w.expires))?;
    Ok(Waiver {
        rule: w.rule,
        check: w.check,
        tests: w.tests.unwrap_or_default(),
        escapes: w.escapes.unwrap_or_default(),
        reason: w.reason,
        expires,
        approved_by: w.approved_by,
    })
}

fn parse_timeout(t: &str) -> Option<Duration> {
    let caps = TIMEOUT.captures(t)?;
    let n: u64 = caps[1].parse().ok()?;
    let unit = match &caps[2] {
        "s" => 1,
        "m" => 60,
        _ => 3600,
    };
    let d = Duration::from_secs(n.checked_mul(unit)?);
    (d <= MAX_TIMEOUT).then_some(d)
}

/// A relative path that never climbs above its starting folder.
pub(crate) fn stays_inside(path: &str) -> bool {
    let mut depth: i32 = 0;
    for component in Path::new(path).components() {
        match component {
            Component::Normal(_) => depth += 1,
            Component::CurDir => {}
            Component::ParentDir => {
                depth -= 1;
                if depth < 0 {
                    return false;
                }
            }
            Component::RootDir | Component::Prefix(_) => return false,
        }
    }
    true
}

fn is_exact(req: &VersionReq) -> bool {
    matches!(
        req.comparators.as_slice(),
        [c] if c.op == Op::Exact && c.minor.is_some() && c.patch.is_some()
    )
}

/// `Ok(Some(note))` when a local run uses a version range.
pub fn check_version(
    req: &VersionReq,
    raw: &str,
    current: &Version,
    ci: bool,
) -> Result<Option<Finding>, Finding> {
    if !req.matches(current) {
        return Err(Finding::new(&rules::CFG_VERSION, "cfg-version-unmet")
            .param("required", raw)
            .param("current", current.to_string()));
    }
    if is_exact(req) {
        return Ok(None);
    }
    if ci {
        Err(Finding::new(&rules::CFG_VERSION, "cfg-version-inexact-ci")
            .param("required", raw)
            .param("current", current.to_string()))
    } else {
        Ok(Some(
            Finding::new(&rules::NOTE_VERSION_RANGE, "note-version-range").param("required", raw),
        ))
    }
}

/// Reads only `lang`, even from a config that does not parse, so errors
/// about a broken config can still be shown in the configured language.
pub fn read_lang_hint(toml_text: &str) -> Option<String> {
    if let Ok(table) = toml_text.parse::<toml::Table>() {
        return table
            .get("lang")
            .and_then(|v| v.as_str())
            .map(str::to_string);
    }
    LANG_LINE.captures(toml_text).map(|c| c[1].to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;
    use semver::{Version, VersionReq};
    use std::time::Duration;

    const HEAD: &str = "rein = \"=0.1.0\"\n";

    fn parse(body: &str) -> Result<Config, crate::outcome::Finding> {
        Config::from_toml_str(&format!("{HEAD}{body}"))
    }

    const ONE: &str = "[[check]]\nid = \"api:test\"\nprogram = \"tool\"\n";

    #[test]
    fn parses_minimal_config() {
        let cfg = parse(ONE).unwrap();
        let c = &cfg.checks[0];
        assert_eq!(c.profile, vec![Profile::Fast, Profile::Full]);
        assert_eq!(c.kind, CheckKind::Other);
        assert_eq!(c.timeout, Duration::from_secs(600));
        assert_eq!(c.exit, ExitMap::default());
        assert!(c.args.is_empty() && c.when_changed.is_empty());
    }

    #[test]
    fn ownership_and_enforce_defaults() {
        let cfg = parse(ONE).unwrap();
        assert!(cfg.human.is_empty() && cfg.server);
        let cfg = parse(&format!("{ONE}[ownership]\n[enforce]\n")).unwrap();
        assert!(cfg.human.is_empty() && cfg.server);
        let body = "[ownership]\nhuman = [\"a/**\"]\n[enforce]\nserver = false\n";
        let cfg = parse(&format!("{ONE}{body}")).unwrap();
        assert_eq!(cfg.human, [PathPattern::parse("a/**").unwrap()]);
        assert!(!cfg.server);
    }

    #[test]
    fn ownership_patterns_are_checked() {
        let err = parse("[ownership]\nhuman = [\"a\", \"!a\"]\n").unwrap_err();
        assert_eq!(err.message_key, "cfg-invalid");
        assert!(err.params["detail"].contains("!a"), "{:?}", err.params);
    }

    #[test]
    fn unknown_ownership_and_enforce_keys_are_rejected() {
        for (table, key) in [("ownership", "agent"), ("enforce", "client")] {
            let err = parse(&format!("[{table}]\n{key} = true\n")).unwrap_err();
            assert!(err.params["detail"].contains(key), "{:?}", err.params);
        }
    }

    #[test]
    fn rejects_unknown_keys() {
        let err = parse(&format!("{ONE}shell = \"x\"\n")).unwrap_err();
        assert_eq!(err.message_key, "cfg-invalid");
        assert!(err.params["detail"].contains("shell"), "{:?}", err.params);
        assert!(parse("surprise = 1\n").is_err());
    }

    #[test]
    fn rejects_duplicate_and_malformed_ids() {
        assert!(parse(&format!("{ONE}{ONE}")).is_err());
        assert!(parse("[[check]]\nid = \"API test\"\nprogram = \"t\"\n").is_err());
        assert!(parse("[[check]]\nid = \"a:b:c\"\nprogram = \"t\"\n").is_err());
        assert!(parse("[[check]]\nid = \"lint\"\nprogram = \"t\"\n").is_ok());
    }

    #[test]
    fn test_kind_requires_junit_results() {
        assert!(parse(&format!("{ONE}kind = \"test\"\n")).is_err());
        assert!(
            parse(&format!(
                "{ONE}kind = \"test\"\nresults = {{ junit = \"r.xml\" }}\n"
            ))
            .is_ok()
        );
    }

    #[test]
    fn results_name_one_test_format() {
        let with = |kind: &str, results: &str| {
            let rules = if results.contains("sarif") {
                "sarif = { rule_prefix = \"X\", fail_on = [\"error\"] }\n"
            } else {
                ""
            };
            let body = format!("{ONE}kind = \"{kind}\"\nresults = {{ {results} }}\n{rules}");
            parse(&body).map(|c| c.checks[0].results.clone().unwrap())
        };
        let junit = with("test", "junit = \"r.xml\"").unwrap();
        assert_eq!(junit.tests, Some(TestFormat::Junit("r.xml".into())));
        let rein = with("test", "test_results = \"r.json\", sarif = \"s.json\"").unwrap();
        assert_eq!(rein.tests, Some(TestFormat::Rein("r.json".into())));
        assert_eq!(rein.sarif.as_deref(), Some("s.json"));
        for (kind, results, part) in [
            ("test", "junit = \"a\", test_results = \"b\"", "not both"),
            ("lint", "", "at least one"),
            ("test", "sarif = \"s.json\"", "kind = \"test\""),
            ("lint", "sarif = \"/abs/s.json\"", "/abs/s.json"),
            ("test", "test_results = \"{nope}/r.json\"", "{nope}"),
        ] {
            let finding = with(kind, results).expect_err(results);
            let detail = &finding.params["detail"];
            assert!(detail.contains(part), "{detail}");
        }
    }

    #[test]
    fn sarif_rules_are_checked() {
        let with = |rules: &str| {
            let results = "results = { sarif = \"s.json\" }";
            parse(&format!("{ONE}{results}\n{rules}\n")).map(|c| c.checks[0].sarif.clone().unwrap())
        };
        let rules = with("sarif = { rule_prefix = \"RUFF\", fail_on = [\"error\", \"warning\"] }");
        let rules = rules.unwrap();
        assert_eq!(rules.rule_prefix, "RUFF");
        assert!(rules.fails(Level::Error) && rules.fails(Level::Warning));
        assert!(!rules.fails(Level::Note) && !rules.fails(Level::None));
        for bad in [
            "",
            "sarif = { rule_prefix = \"RUFF\" }",
            "sarif = { rule_prefix = \"RUFF\", fail_on = [] }",
            "sarif = { rule_prefix = \"RUFF\", fail_on = [\"none\"] }",
            "sarif = { rule_prefix = \"RUFF\", fail_on = [\"info\"] }",
            "sarif = { rule_prefix = \"ruff\", fail_on = [\"error\"] }",
            "sarif = { rule_prefix = \"CORE\", fail_on = [\"error\"] }",
            "sarif = { rule_prefix = \"REIN\", fail_on = [\"error\"] }",
        ] {
            assert_eq!(with(bad).expect_err(bad).message_key, "cfg-invalid");
        }
        let lonely = "sarif = { rule_prefix = \"RUFF\", fail_on = [\"error\"] }";
        assert!(parse(&format!("{ONE}{lonely}\n")).is_err());
    }

    #[test]
    fn exit_map_classifies_codes() {
        let m = ExitMap {
            pass: vec![0],
            fail: vec![1],
            error: vec![2, 3, 4, 5],
        };
        assert_eq!(m.classify(0), ExitClass::Pass);
        assert_eq!(m.classify(1), ExitClass::Fail);
        assert_eq!(m.classify(4), ExitClass::Error);
        assert_eq!(m.classify(9), ExitClass::Error);
        assert_eq!(ExitMap::default().classify(9), ExitClass::Fail);
    }

    #[test]
    fn rejects_overlapping_exit_lists() {
        assert!(parse(&format!("{ONE}exit = {{ pass = [0], fail = [0] }}\n")).is_err());
        assert!(parse(&format!("{ONE}exit = {{ pass = [], fail = [1] }}\n")).is_err());
        assert!(parse(&format!("{ONE}exit = {{ pass = [0], error = [2] }}\n")).is_ok());
    }

    #[test]
    fn parses_and_bounds_timeouts() {
        let t = |v: &str| parse(&format!("{ONE}timeout = \"{v}\"\n")).map(|c| c.checks[0].timeout);
        assert_eq!(t("30s").unwrap(), Duration::from_secs(30));
        assert_eq!(t("2h").unwrap(), Duration::from_secs(7200));
        for bad in ["0m", "25h", "10 m", "1d", "", "m"] {
            assert!(t(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn rejects_cwd_escaping_repo() {
        let c = |v: &str| parse(&format!("{ONE}cwd = \"{v}\"\n"));
        assert!(c("../x").is_err());
        assert!(c("/abs").is_err());
        assert!(c("a/../..").is_err());
        assert!(c("a/../b").is_ok());
    }

    /// Whatever could never run must not be merged as a policy either.
    #[test]
    fn rejects_what_no_run_could_expand() {
        for (body, part) in [
            ("args = [\"{nope}\"]", "{nope}"),
            ("args = [\"{out_dir\"]", "out_dir"),
            ("results = { junit = \"{nope}/r.xml\" }", "{nope}"),
            ("results = { junit = \"/abs/r.xml\" }", "/abs/r.xml"),
            (
                "results = { junit = \"{out_dir}/../../../r.xml\" }",
                "r.xml",
            ),
            ("results = { junit = \"*/r.xml\" }", "glob"),
            ("results = { junit = \".git/r.xml\" }", ".git"),
            ("when_changed = [\"!a\"]", "when_changed"),
        ] {
            let err = parse(&format!("{ONE}{body}\n")).expect_err(body);
            assert_eq!(err.message_key, "cfg-invalid");
            let detail = &err.params["detail"];
            assert!(detail.contains("api:test"), "{detail}");
            assert!(detail.contains(part), "{detail}");
        }
        let body = "args = [\"{{x}}\", \"{out_dir}\", \"{changed_files_manifest}\"]\n\
                    results = { junit = \"{junit_dir}/*.xml\" }\n";
        parse(&format!("{ONE}{body}")).unwrap();
    }

    #[test]
    fn rejects_malformed_rule_ids() {
        assert!(parse(&format!("{ONE}rule = \"api-1\"\n")).is_err());
        assert!(parse(&format!("{ONE}rule = \"API\"\n")).is_err());
        assert!(parse(&format!("{ONE}rule = \"API-TEST-001\"\n")).is_ok());
    }

    #[test]
    fn requires_an_always_required_check_per_profile() {
        let all_conditional = parse(&format!("{ONE}when_changed = [\"svc/**\"]\n")).unwrap();
        let err = all_conditional.require_checks(Profile::Fast).unwrap_err();
        assert_eq!(err.message_key, "cfg-no-required-check");
        assert_eq!(err.params["profile"], "fast");
        let full_only = parse(&format!("{ONE}profile = [\"full\"]\n")).unwrap();
        assert!(full_only.require_checks(Profile::Fast).is_err());
        assert!(full_only.require_checks(Profile::Full).is_ok());
    }

    #[test]
    fn version_rules() {
        let v = Version::parse("0.1.0").unwrap();
        let exact = VersionReq::parse("=0.1.0").unwrap();
        let range = VersionReq::parse("^0.1").unwrap();
        assert!(check_version(&exact, "=0.1.0", &v, true).unwrap().is_none());
        assert_eq!(
            check_version(&range, "^0.1", &v, true)
                .unwrap_err()
                .message_key,
            "cfg-version-inexact-ci"
        );
        assert_eq!(
            check_version(&range, "^0.1", &v, false)
                .unwrap()
                .unwrap()
                .rule_id,
            "CORE-NOTE-001"
        );
        let other = VersionReq::parse("=0.2.0").unwrap();
        assert_eq!(
            check_version(&other, "=0.2.0", &v, false)
                .unwrap_err()
                .message_key,
            "cfg-version-unmet"
        );
        let partial = VersionReq::parse("=0.1").unwrap();
        assert!(check_version(&partial, "=0.1", &v, true).is_err());
    }

    const WAIVER: &str = r#"
[[check]]
id = "api:test"
program = "tool"
kind = "test"
results = { junit = "out.xml" }
[[check]]
id = "lint"
program = "tool"
[[waiver]]
rule = "CORE-TEST-003"
check = "api:test"
tests = ["login :: locks"]
reason = "needs a license server"
expires = "2027-01-31"
approved_by = "lead"
"#;

    #[test]
    fn markers_are_checked() {
        let markers = r#"
[markers]
test_files = ["tests/**"]
assertion = ['\bassert']
skip = ['@Disabled']
comment = ["//", "/*…*/"]
"#;
        let with = |from: &str, to: &str| {
            let text = markers.replace(from, to);
            assert!(from.is_empty() || text != markers, "{from}");
            parse(&format!("{ONE}{text}"))
        };
        let found = with("", "").unwrap().markers.unwrap();
        assert_eq!(found.test_files[0].as_str(), "tests/**");
        assert_eq!((found.assertion.len(), found.skip.len()), (1, 1));
        assert_eq!(found.comment.len(), 2);
        assert_eq!(parse(ONE).unwrap().markers, None);
        for optional in ["assertion = ['\\bassert']", "skip = ['@Disabled']"] {
            assert!(with(optional, "").is_ok(), "{optional}");
        }
        assert!(with("comment = [\"//\", \"/*…*/\"]", "").is_ok());
        for (from, to) in [
            ("[\"tests/**\"]", "[]"),
            ("test_files = [\"tests/**\"]", ""),
            ("tests/**", "/tests"),
            ("@Disabled", "("),
            ("\\bassert", "x*"),
            ("/*…*/", "/**/"),
            ("skip =", "skips ="),
            ("assertion = ['\\bassert']\nskip = ['@Disabled']", ""),
            (
                "assertion = ['\\bassert']\nskip = ['@Disabled']",
                "skip = []",
            ),
        ] {
            let finding = with(from, to).expect_err(to);
            assert_eq!(finding.message_key, "cfg-invalid", "{to}");
        }
        let finding = with("/*…*/", "/**/").unwrap_err();
        assert!(finding.params["detail"].starts_with("[markers] comment"));
    }

    #[test]
    fn waivers_are_checked() {
        let waiver = &parse(WAIVER).unwrap().waivers[0];
        assert_eq!(waiver.rule, "CORE-TEST-003");
        assert_eq!(waiver.tests, ["login :: locks"]);
        assert_eq!(waiver.expires, date(2027, 1, 31));
        assert!(parse(&WAIVER.replace("TEST-003", "TEST-002")).is_ok());
        for (from, to) in [
            ("CORE-TEST-003", "CORE-TEST-001"),
            ("check = \"api:test\"", "check = \"lint\""),
            ("check = \"api:test\"", "check = \"other\""),
            ("tests = [\"login :: locks\"]", "tests = []"),
            ("tests = [\"login :: locks\"]", "tests = [\" \"]"),
            ("tests = [\"login :: locks\"]", "tests = [\"*\"]"),
            ("tests = [\"login :: locks\"]", "tests = [\"locks\"]"),
            ("needs a license server", " "),
            ("\"lead\"", "\"\""),
            ("approved_by = \"lead\"", ""),
            ("\"2027-01-31\"", "\"2027-02-30\""),
            ("\"2027-01-31\"", "\"20270131\""),
            ("\"2027-01-31\"", "\"2027-01-31T10:00\""),
            ("\"2027-01-31\"", "2027-01-31"),
            ("reason =", "surprise = 1\nreason ="),
        ] {
            let text = WAIVER.replace(from, to);
            assert_ne!(text, WAIVER);
            let finding = parse(&text).expect_err(&text);
            assert_eq!(finding.message_key, "cfg-invalid", "{text}");
        }
        let finding = parse(&WAIVER.replace("needs a license server", "")).unwrap_err();
        assert!(finding.params["detail"].starts_with("[[waiver]] 1: reason"));
    }

    const ESCAPE_WAIVER: &str = r#"
[[check]]
id = "api:test"
program = "tool"
kind = "test"
results = { junit = "out.xml" }
[[check]]
id = "lint"
program = "tool"
results = { sarif = "out.sarif" }
sarif = { rule_prefix = "RUFF", fail_on = ["error"] }
[[waiver]]
rule = "CORE-ESC-001"
check = "lint"
escapes = ["src/a.py :: RUFF-E501 3f2a9c1b04de#2"]
reason = "generated"
expires = "2027-01-31"
approved_by = "lead"
"#;

    #[test]
    fn waivers_for_escapes_have_fields_of_their_own() {
        let waiver = parse(ESCAPE_WAIVER).unwrap().waivers.remove(0);
        assert_eq!(waiver.check.as_deref(), Some("lint"));
        assert_eq!(waiver.escapes, ["src/a.py :: RUFF-E501 3f2a9c1b04de#2"]);
        assert!(waiver.tests.is_empty());
        let markers = ESCAPE_WAIVER.replace("ESC-001\"\ncheck = \"lint\"", "ESC-002\"");
        let waiver = parse(&markers).unwrap().waivers.remove(0);
        assert_eq!(waiver.check, None);
        let id = "\"src/a.py :: RUFF-E501 3f2a9c1b04de#2\"";
        for (text, from, to) in [
            (ESCAPE_WAIVER, "ESC-001", "ESC-002"),
            (ESCAPE_WAIVER, "ESC-001", "ESC-003"),
            (ESCAPE_WAIVER, "ESC-001", "TEST-003"),
            (ESCAPE_WAIVER, "check = \"lint\"", ""),
            (ESCAPE_WAIVER, "check = \"lint\"", "check = \"api:test\""),
            (
                ESCAPE_WAIVER,
                "escapes =",
                "tests = [\"a :: b\"]\nescapes =",
            ),
            (ESCAPE_WAIVER, "escapes =", "tests = []\nescapes ="),
            (ESCAPE_WAIVER, "escapes =", "tests ="),
            (ESCAPE_WAIVER, id, ""),
            (ESCAPE_WAIVER, id, "\"src/a.py\""),
            (ESCAPE_WAIVER, id, "\"src/*.py :: RUFF-E501 *\""),
            (ESCAPE_WAIVER, id, "\"a\\nb :: RUFF-E501 3f2a9c1b04de\""),
            (markers.as_str(), "escapes =", "tests ="),
            (markers.as_str(), id, ""),
            (WAIVER, "tests =", "escapes = []\ntests ="),
            (WAIVER, "check = \"api:test\"", ""),
            (WAIVER, "tests = [\"login :: locks\"]", ""),
        ] {
            let broken = text.replace(from, to);
            assert_ne!(broken, text, "{from}");
            let finding = parse(&broken).expect_err(&broken);
            let detail = &finding.params["detail"];
            assert!(detail.starts_with("[[waiver]] 1: "), "{detail}\n{broken}");
        }
    }

    /// rein writes such a character out, so the entry would never match.
    #[test]
    fn a_waiver_names_tests_the_way_rein_prints_them() {
        let with = |test: &str| parse(&WAIVER.replace("\"login :: locks\"", test));
        let waiver = with(r"'login :: a\nb'").unwrap().waivers.remove(0);
        assert_eq!(waiver.tests, [r"login :: a\nb"]);
        let finding = with(r#""login :: a\nb""#).unwrap_err();
        assert!(finding.params["detail"].contains("single quotes"));
    }

    #[test]
    fn a_waiver_holds_through_its_last_day() {
        let waiver = &parse(WAIVER).unwrap().waivers[0];
        assert!(!waiver.is_expired(date(2027, 1, 31)));
        assert!(waiver.is_expired(date(2027, 2, 1)));
    }

    #[test]
    fn requires_rein_version_key() {
        assert!(Config::from_toml_str(ONE).is_err());
        assert!(Config::from_toml_str("rein = \"not a version\"\n").is_err());
    }

    #[test]
    fn lang_hint_survives_broken_config() {
        assert_eq!(
            read_lang_hint("lang = \"ko\"\n[[check]\n").as_deref(),
            Some("ko")
        );
        assert_eq!(
            read_lang_hint("rein = \"=0.1.0\"\nlang = \"en\"\n").as_deref(),
            Some("en")
        );
        assert_eq!(read_lang_hint("rein = \"=0.1.0\"\n"), None);
    }

    #[test]
    fn the_prefix_of_the_repository_rules_is_its_own() {
        let toml = |prefix: &str| format!("rein = \"=0.1.0\"\n[rules]\nprefix = \"{prefix}\"\n");
        for prefix in ["APP", "A1", "ABCDEFGHIJ"] {
            let config = Config::from_toml_str(&toml(prefix)).unwrap();
            assert_eq!(config.rules_prefix.as_deref(), Some(prefix));
        }
        let none = Config::from_toml_str("rein = \"=0.1.0\"\n").unwrap();
        assert_eq!(none.rules_prefix, None);
        for prefix in ["", "A", "app", "1A", "A-B", "ABCDEFGHIJK", "CORE"] {
            assert!(Config::from_toml_str(&toml(prefix)).is_err(), "{prefix:?}");
        }
        let lint = "[[check]]\nid = \"lint\"\nprogram = \"ruff\"\n\
                    results = { sarif = \"{out_dir}/x\" }\n\
                    sarif = { rule_prefix = \"RUFF\", fail_on = [\"error\"] }\n";
        let taken = toml("RUFF") + lint;
        let detail = &Config::from_toml_str(&taken).unwrap_err().params["detail"];
        assert!(detail.contains("RUFF"), "{detail}");
        assert!(Config::from_toml_str(&(toml("APP") + lint)).is_ok());
        assert!(Config::from_toml_str("rein = \"=0.1.0\"\n[rules]\n").is_err());
    }
}
