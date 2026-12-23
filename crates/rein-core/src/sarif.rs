//! SARIF 2.1.0 adapter: the report format, not the tool. Where the standard
//! allows a value to be left out, its default is taken from there.

use std::collections::BTreeMap;
use std::path::Path;

use serde::Deserialize;

use crate::junit::cut;

const VERSION: &str = "2.1.0";

/// From harmless to severe.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    None,
    Note,
    Warning,
    Error,
}

impl Level {
    pub fn name(self) -> &'static str {
        match self {
            Level::None => "none",
            Level::Note => "note",
            Level::Warning => "warning",
            Level::Error => "error",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SarifResult {
    /// As the tool names it.
    pub rule: String,
    pub level: Level,
    /// Relative to the repository if it is inside, with `/` separators.
    pub path: Option<String>,
    pub line: Option<u32>,
    pub message: Option<String>,
    pub suppressed: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SarifReport {
    pub results: Vec<SarifResult>,
    /// Some result says whether it is suppressed. If none does, the tool may
    /// have dropped the suppressed ones without a word.
    pub knows_suppressions: bool,
}

/// Where the tool ran, to tell which file a path means.
pub struct PathBase<'a> {
    pub root: &'a Path,
    pub cwd: &'a Path,
}

/// Only what is read here; the standard allows any other property.
#[derive(Deserialize)]
struct Log {
    version: Option<String>,
    runs: Option<Vec<Run>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Run {
    tool: Tool,
    results: Option<Vec<RawResult>>,
    #[serde(default)]
    invocations: Vec<Invocation>,
    #[serde(default)]
    artifacts: Vec<Artifact>,
    #[serde(default)]
    original_uri_base_ids: BTreeMap<String, ArtifactLocation>,
    external_property_file_references: Option<External>,
}

#[derive(Deserialize)]
struct External {
    results: Option<Vec<serde::de::IgnoredAny>>,
}

#[derive(Deserialize)]
struct Tool {
    driver: Component,
    #[serde(default)]
    extensions: Vec<Component>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Component {
    name: Option<String>,
    guid: Option<String>,
    #[serde(default)]
    rules: Vec<Rule>,
    #[serde(default)]
    global_message_strings: BTreeMap<String, Text>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Rule {
    id: Option<String>,
    default_configuration: Option<Configuration>,
    #[serde(default)]
    message_strings: BTreeMap<String, Text>,
}

#[derive(Deserialize)]
struct Configuration {
    level: Option<Level>,
}

#[derive(Deserialize)]
struct Text {
    text: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Invocation {
    execution_successful: Option<bool>,
    #[serde(default)]
    rule_configuration_overrides: Vec<Override>,
    #[serde(default)]
    tool_execution_notifications: Vec<Notification>,
    #[serde(default)]
    tool_configuration_notifications: Vec<Notification>,
}

#[derive(Deserialize)]
struct Notification {
    level: Option<Level>,
}

#[derive(Deserialize)]
struct Override {
    descriptor: RuleRef,
    configuration: Configuration,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RuleRef {
    id: Option<String>,
    index: Option<i64>,
    tool_component: Option<ComponentRef>,
}

#[derive(Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Kind {
    NotApplicable,
    Pass,
    Fail,
    Review,
    Open,
    Informational,
}

#[derive(Clone, Deserialize)]
struct ComponentRef {
    name: Option<String>,
    guid: Option<String>,
    index: Option<i64>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawResult {
    rule_id: Option<String>,
    rule_index: Option<i64>,
    rule: Option<RuleRef>,
    kind: Option<Kind>,
    level: Option<Level>,
    message: Option<Message>,
    #[serde(default)]
    locations: Vec<Location>,
    suppressions: Option<Vec<Suppression>>,
    baseline_state: Option<String>,
    provenance: Option<Provenance>,
}

#[derive(Deserialize)]
struct Message {
    text: Option<String>,
    markdown: Option<String>,
    id: Option<String>,
    #[serde(default)]
    arguments: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Location {
    physical_location: Option<PhysicalLocation>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PhysicalLocation {
    artifact_location: Option<ArtifactLocation>,
    region: Option<Region>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ArtifactLocation {
    uri: Option<String>,
    uri_base_id: Option<String>,
    index: Option<i64>,
}

#[derive(Deserialize)]
struct Artifact {
    location: Option<ArtifactLocation>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Region {
    start_line: Option<u32>,
}

#[derive(Deserialize)]
struct Suppression {
    status: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Provenance {
    invocation_index: Option<i64>,
}

/// An error unless every run says that it analyzed something: a tool that
/// broke off must not look like one that found nothing.
pub fn parse_sarif(json: &[u8], base: &PathBase) -> Result<SarifReport, String> {
    let json = json.strip_prefix("\u{feff}".as_bytes()).unwrap_or(json);
    let log: Log = serde_json::from_slice(json).map_err(|e| e.to_string())?;
    if log.version.as_deref() != Some(VERSION) {
        let found = log.version.as_deref().unwrap_or("none");
        return Err(format!("expected SARIF version {VERSION}, found {found}"));
    }
    let runs = log.runs.filter(|runs| !runs.is_empty());
    let mut report = SarifReport::default();
    for run in runs.ok_or("it has no runs, so nothing was analyzed")? {
        run.read(base, &mut report)?;
    }
    Ok(report)
}

/// An index of -1 is the standard's way to say that there is none.
fn at<T>(list: &[T], index: Option<i64>) -> Option<&T> {
    list.get(usize::try_from(index?).ok()?)
}

impl Run {
    fn read(&self, base: &PathBase, report: &mut SarifReport) -> Result<(), String> {
        let failed = |i: &Invocation| i.execution_successful == Some(false);
        if self.invocations.iter().any(failed) {
            return Err("the tool says that it failed (executionSuccessful = false)".into());
        }
        let mut notes = self.invocations.iter().flat_map(|i| {
            let execution = i.tool_execution_notifications.iter();
            execution.chain(&i.tool_configuration_notifications)
        });
        if notes.any(|n| n.level == Some(Level::Error)) {
            return Err("the tool reports an error of its own, so results may be missing".into());
        }
        let external = self.external_property_file_references.as_ref();
        if external.is_some_and(|e| e.results.is_some()) {
            return Err("its results are in other files, which rein does not read".into());
        }
        let results = self.results.as_ref();
        let results = results.ok_or("a run has no results, so the analysis did not finish")?;
        for result in results {
            if result.baseline_state.as_deref() == Some("absent") {
                continue;
            }
            report.knows_suppressions |= result.suppressions.is_some();
            let rule = self.rule_of(result);
            let level = self.level(result, rule);
            let id = result.rule_id.as_ref();
            let id = id.or_else(|| result.rule.as_ref()?.id.as_ref());
            let id = id.or_else(|| rule?.id.as_ref());
            let Some(id) = id.filter(|id| !id.trim().is_empty()) else {
                if level == Level::None {
                    continue;
                }
                return Err("a result does not name its rule".into());
            };
            let place = result.locations.first();
            let place = place.and_then(|l| l.physical_location.as_ref());
            let region = place.and_then(|p| p.region.as_ref());
            let artifact = place.and_then(|p| p.artifact_location.as_ref());
            report.results.push(SarifResult {
                rule: id.clone(),
                level,
                path: artifact.and_then(|a| self.path(a, base)),
                line: region.and_then(|r| r.start_line),
                message: result.message.as_ref().and_then(|m| self.text(m, rule)),
                suppressed: result.is_suppressed(),
            });
        }
        Ok(())
    }

    fn component(&self, wanted: Option<&ComponentRef>) -> Option<&Component> {
        let Some(wanted) = wanted else {
            return Some(&self.tool.driver);
        };
        if let Some(found) = at(&self.tool.extensions, wanted.index) {
            return Some(found);
        }
        let mut all = std::iter::once(&self.tool.driver).chain(&self.tool.extensions);
        all.find(|c| {
            (wanted.guid.is_some() && c.guid == wanted.guid)
                || (wanted.guid.is_none() && wanted.name.is_some() && c.name == wanted.name)
        })
    }

    fn rule(&self, wanted: &RuleRef) -> Option<&Rule> {
        let rules = &self.component(wanted.tool_component.as_ref())?.rules;
        if let Some(rule) = at(rules, wanted.index) {
            return Some(rule);
        }
        // `CA1000/2` is a special case of the rule `CA1000`.
        let mut id = wanted.id.as_deref()?;
        loop {
            let found = rules.iter().find(|r| r.id.as_deref() == Some(id));
            if found.is_some() {
                return found;
            }
            id = id.rsplit_once('/')?.0;
        }
    }

    fn rule_of(&self, result: &RawResult) -> Option<&Rule> {
        let by = result.rule.as_ref();
        let index = by.and_then(|r| r.index).filter(|index| *index >= 0);
        self.rule(&RuleRef {
            id: by.and_then(|r| r.id.clone()).or(result.rule_id.clone()),
            index: index.or(result.rule_index),
            tool_component: by.and_then(|r| r.tool_component.clone()),
        })
    }

    fn level(&self, result: &RawResult, rule: Option<&Rule>) -> Level {
        if result.kind.is_some_and(|kind| kind != Kind::Fail) {
            return Level::None;
        }
        if let Some(level) = result.level {
            return level;
        }
        let Some(rule) = rule else {
            return Level::Warning;
        };
        let index = result.provenance.as_ref().and_then(|p| p.invocation_index);
        let invocation = match self.invocations.as_slice() {
            [only] => Some(only),
            all => at(all, index),
        };
        let overrides = invocation
            .iter()
            .flat_map(|i| &i.rule_configuration_overrides);
        let mut ours = overrides.filter(|o| {
            let theirs = self.rule(&o.descriptor);
            theirs.is_some_and(|theirs| std::ptr::eq(theirs, rule))
        });
        let level = ours.find_map(|o| o.configuration.level);
        let default = rule.default_configuration.as_ref();
        level
            .or_else(|| default.and_then(|c| c.level))
            .unwrap_or(Level::Warning)
    }

    fn text(&self, message: &Message, rule: Option<&Rule>) -> Option<String> {
        let by_id = || {
            let id = message.id.as_ref()?;
            let text = rule.and_then(|r| r.message_strings.get(id));
            text.or_else(|| self.tool.driver.global_message_strings.get(id))?
                .text
                .as_ref()
        };
        let text = message.text.as_ref().or_else(by_id);
        let text = text.or(message.markdown.as_ref())?;
        Some(cut(&fill(text, &message.arguments)))
    }

    /// The file that `location` means, as rein writes paths.
    fn path(&self, location: &ArtifactLocation, base: &PathBase) -> Option<String> {
        let listed = at(&self.artifacts, location.index).and_then(|a| a.location.as_ref());
        let location = if location.uri.is_some() {
            location
        } else {
            listed?
        };
        let mut path = decoded(location.uri.as_ref()?);
        let mut next = location.uri_base_id.as_ref();
        // A base may be relative to another one, but not to itself.
        for _ in 0..=self.original_uri_base_ids.len() {
            if is_absolute(&path) {
                break;
            }
            let Some(known) = next.and_then(|id| self.original_uri_base_ids.get(id)) else {
                next = None;
                break;
            };
            let Some(uri) = &known.uri else {
                next = None;
                break;
            };
            path = format!("{}/{path}", decoded(uri).trim_end_matches('/'));
            next = known.uri_base_id.as_ref();
        }
        if !is_absolute(&path) && next.is_some() {
            // The bases go round in a circle.
            path = decoded(location.uri.as_ref()?);
        }
        if !is_absolute(&path) {
            let from = |folder: &Path| format!("{}/{path}", slashes(folder));
            let candidates = [from(base.cwd), from(base.root)];
            let there = candidates.iter().find(|p| Path::new(p).exists());
            path = there.unwrap_or(&candidates[0]).clone();
        }
        Some(relative(&path, base.root))
    }
}

impl RawResult {
    /// Not if anybody still has to agree, or did not.
    fn is_suppressed(&self) -> bool {
        let all = self.suppressions.as_deref().unwrap_or_default();
        let accepted = |s: &Suppression| matches!(s.status.as_deref(), None | Some("accepted"));
        !all.is_empty() && all.iter().all(accepted)
    }
}

/// `{0}` is the first argument, `{{` a brace.
fn fill(text: &str, arguments: &[String]) -> String {
    if arguments.is_empty() {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(['{', '}']) {
        out.push_str(&rest[..at]);
        let tail = &rest[at..];
        let argument = tail.strip_prefix('{').and_then(|t| t.split_once('}'));
        let argument =
            argument.and_then(|(n, after)| Some((arguments.get(n.parse::<usize>().ok()?)?, after)));
        if let Some((argument, after)) = argument {
            out.push_str(argument);
            rest = after;
        } else {
            out.push_str(&tail[..1]);
            let is_doubled = tail[1..].starts_with(&tail[..1]);
            rest = &tail[if is_doubled { 2 } else { 1 }..];
        }
    }
    out + rest
}

/// The path in `uri`, or `uri` itself if it is not about a file. Tools also
/// write plain paths, with the separators of their system.
fn decoded(uri: &str) -> String {
    let uri = uri.replace('\\', "/");
    let file = uri.split_once(':');
    let file = file.filter(|(scheme, _)| scheme.eq_ignore_ascii_case("file"));
    let path = match file.map(|(_, rest)| (rest, rest.strip_prefix("//"))) {
        Some((_, Some(rest))) => match rest.strip_prefix("localhost/") {
            Some(path) => format!("/{path}"),
            None if rest.starts_with('/') || has_drive(rest) => rest.to_string(),
            None => format!("//{rest}"),
        },
        Some((rest, None)) => rest.to_string(),
        None if uri.contains("://") => return uri,
        None => uri,
    };
    let mut bytes = Vec::with_capacity(path.len());
    let mut rest = path.as_bytes();
    while let [first, tail @ ..] = rest {
        let hex = tail.get(..2).filter(|_| *first == b'%');
        if let Some(byte) = hex.and_then(|h| hex::decode(h).ok()) {
            bytes.extend(byte);
            rest = &tail[2..];
        } else {
            bytes.push(*first);
            rest = tail;
        }
    }
    let path = String::from_utf8_lossy(&bytes).into_owned();
    // `/C:/x` is how a URI writes a drive.
    match path.strip_prefix('/') {
        Some(rest) if has_drive(rest) => rest.to_string(),
        _ => path,
    }
}

fn has_drive(path: &str) -> bool {
    matches!(path.as_bytes(), [letter, b':', b'/', ..] if letter.is_ascii_alphabetic())
}

fn is_absolute(path: &str) -> bool {
    path.starts_with('/') || has_drive(path) || path.contains("://")
}

/// As text with `/`, without the prefix that Windows gives to long paths.
fn slashes(path: &Path) -> String {
    let text = path.to_string_lossy();
    if cfg!(windows) {
        let text = text.replace('\\', "/");
        return text.strip_prefix("//?/").unwrap_or(&text).to_string();
    }
    text.into_owned()
}

/// Without `.` and `..`, and below `root` without `root`.
fn relative(path: &str, root: &Path) -> String {
    if path.contains("://") {
        return path.to_string();
    }
    let path = resolved(path);
    let canonical = root.canonicalize().ok();
    let roots = [Some(root), canonical.as_deref()];
    let roots = roots.into_iter().flatten().map(|r| resolved(&slashes(r)));
    let inside = roots.into_iter().find_map(|root| {
        let rest = path.strip_prefix(root.trim_end_matches('/'))?;
        rest.strip_prefix('/').map(str::to_string)
    });
    inside.unwrap_or(path)
}

fn resolved(path: &str) -> String {
    let start = path.len() - path.trim_start_matches('/').len();
    let mut parts: Vec<&str> = vec![];
    for part in path[start..].split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            _ => parts.push(part),
        }
    }
    let mut path = path[..start].to_string() + &parts.join("/");
    if has_drive(&path) {
        path[..1].make_ascii_uppercase();
    }
    path
}
