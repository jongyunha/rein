//! What is hidden from the checks may not grow: suppressed lint results and
//! markers in the source that skip tests are compared with the escape baseline that the policy brings.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use crate::config::{CheckDecl, SarifRules, stays_inside};
use crate::escape_baseline::{EscapeBaseline, Occurrence, by_id, compare_escapes};
use crate::markers::skip_markers;
use crate::outcome::{Finding, Location, listed};
use crate::policy::{Policy, PolicySource};
use crate::ratchet::{Escape, EscapeKind, EscapeState, MARKERS, RatchetInput, all, is_measured};
use crate::rules;
use crate::runner::sarif_rule;
use crate::sarif::{SarifReport, SarifResult};
use crate::text::{decode, visible};

/// Suppressed results count whatever their level: nobody can see any more
/// what `fail_on` would have made of them.
pub(crate) fn suppressions(
    input: &RatchetInput,
    findings: &mut Vec<Finding>,
    escapes: &mut Vec<Escape>,
) {
    let mut lines = Lines::new(input.root);
    for run in input.checks {
        let mut checks = input.policy.config.checks.iter();
        let decl = checks.find(|c| c.id == run.id);
        let rules = decl.and_then(|c| c.sarif.as_ref());
        let (Some(report), Some(rules)) = (&run.sarif, rules) else {
            continue;
        };
        if !is_measured(run.status, run.outcome) {
            continue;
        }
        if !report.knows_suppressions {
            let key = "note-suppression-unsupported";
            let note = Finding::new(&rules::NOTE_ESC_UNSUPPORTED, key);
            findings.push(note.param("check", &run.id).check(&run.id));
            continue;
        }
        let found = suppressed(report, rules, &mut lines);
        let source = (EscapeKind::Suppression, Some(&*run.id));
        compare(input, source, &found, findings, escapes);
    }
}

pub(crate) fn suppressed(
    report: &SarifReport,
    rules: &SarifRules,
    lines: &mut Lines,
) -> Vec<Occurrence> {
    let results = report.results.iter().filter(|r| r.suppressed);
    let found = results.map(|result| Occurrence {
        path: result.path.clone().unwrap_or_else(|| "-".to_string()),
        rule: sarif_rule(rules, result),
        line_text: lines.of(result),
        line: result.line,
    });
    found.collect()
}

pub(crate) fn markers(
    input: &RatchetInput,
    findings: &mut Vec<Finding>,
    escapes: &mut Vec<Escape>,
) {
    let declared = input.policy.config.markers.as_ref();
    let Some(markers) = declared.filter(|m| !m.skip.is_empty()) else {
        let key = "note-skip-marker-unsupported";
        findings.push(Finding::new(&rules::NOTE_ESC_UNSUPPORTED, key));
        return;
    };
    if let Some(sources) = input.sources {
        let found = sources.iter().flat_map(|s| skip_markers(s, markers));
        let found: Vec<Occurrence> = found.collect();
        let source = (EscapeKind::SkipMarker, None);
        compare(input, source, &found, findings, escapes);
    }
}

/// The files that results point at.
pub(crate) struct Lines<'a> {
    root: &'a Path,
    files: BTreeMap<String, Vec<String>>,
}

impl Lines<'_> {
    pub(crate) fn new(root: &Path) -> Lines<'_> {
        Lines {
            root,
            files: BTreeMap::new(),
        }
    }

    /// Empty if there is no such line. Then only the number of results with
    /// the same rule tells whether there are more of them.
    fn of(&mut self, result: &SarifResult) -> String {
        let (Some(path), Some(line)) = (&result.path, result.line) else {
            return String::new();
        };
        let lines = self.files.entry(path.clone()).or_insert_with(|| {
            let file = self.root.join(path);
            // Reading a pipe would never end.
            if !stays_inside(path) || !file.is_file() {
                return vec![];
            }
            let bytes = std::fs::read(file).unwrap_or_default();
            decode(&bytes).lines().map(String::from).collect()
        });
        let line = (line as usize).checked_sub(1).and_then(|at| lines.get(at));
        line.cloned().unwrap_or_default()
    }
}

/// `check` is `None` for the markers.
fn accepted<'a>(
    baseline: &'a Option<EscapeBaseline>,
    check: Option<&str>,
) -> Option<&'a BTreeSet<String>> {
    let baseline = baseline.as_ref()?;
    match check {
        Some(id) => baseline.checks.get(id),
        None => baseline.markers.as_ref(),
    }
}

fn compare(
    input: &RatchetInput,
    (kind, check): (EscapeKind, Option<&str>),
    found: &[Occurrence],
    findings: &mut Vec<Finding>,
    escapes: &mut Vec<Escape>,
) {
    let policy = input.policy;
    let source = check.unwrap_or(MARKERS);
    let about = |finding: Finding| match check {
        Some(id) => finding.check(id),
        None => finding,
    };
    let places = by_id(found);
    let now: BTreeSet<String> = places.keys().cloned().collect();
    let baseline = accepted(&policy.escapes, check);
    // A branch behind the base is not to blame for what happened there.
    let before = match policy.source {
        PolicySource::Base => accepted(&policy.escapes_before, check),
        PolicySource::Bootstrap | PolicySource::Change => None,
    };
    let is_known = |id: &String| [baseline, before].iter().flatten().any(|b| b.contains(id));
    let is_waived = |id: &String| policy.config.is_waived(kind.rule(), check, id, input.today);
    // These need no accepted one to pair with.
    let (waived, rest): (BTreeSet<String>, BTreeSet<String>) = now
        .into_iter()
        .partition(|id| !is_known(id) && is_waived(id));
    let nothing = BTreeSet::new();
    let mut compared = compare_escapes(baseline.unwrap_or(&nothing), &rest);
    if let (Some(_), Some(before)) = (baseline, before) {
        let old = compare_escapes(before, &rest);
        compared.edited.extend(old.edited);
        compared.new.retain(|id| old.new.contains(id));
        let is_edited = |id: &String| !compared.accepted.contains(id) && !old.accepted.contains(id);
        compared.edited.retain(is_edited);
    }
    let state = |id: &String| match () {
        () if waived.contains(id) => EscapeState::Waived,
        () if compared.new.contains(id) => EscapeState::New,
        () => EscapeState::Accepted,
    };
    escapes.extend(waived.union(&rest).map(|id| {
        let found = places[id];
        // A line that a linter complains about may hold a secret.
        let is_marker = kind == EscapeKind::SkipMarker;
        Escape {
            kind,
            check_id: check.map(String::from),
            id: id.clone(),
            state: state(id),
            location: found.line.map(|line| Location {
                line: Some(line),
                ..Location::file(&found.path)
            }),
            text: is_marker.then(|| visible(found.line_text.trim())),
        }
    }));

    if baseline.is_none() {
        let note = Finding::new(&rules::NOTE_NO_BASELINE, "note-no-escape-baseline");
        findings.push(about(note.param("source", source)));
        return;
    }
    if !compared.edited.is_empty() {
        findings.push(about(edited_note(source, &compared.edited)));
    }
    if !compared.new.is_empty() {
        let violation = match check {
            Some(id) => Finding::new(kind.rule(), "escape-suppressed").param("check", id),
            None => Finding::new(kind.rule(), "escape-skip-marker"),
        };
        let violation = violation
            .param("count", compared.new.len().to_string())
            .param("escapes", all(&compared.new));
        findings.push(about(violation));
    }
}

fn edited_note(source: &str, edited: &BTreeSet<String>) -> Finding {
    Finding::new(&rules::NOTE_ESC_EDITED, "note-escape-edited")
        .param("source", source)
        .param("count", edited.len().to_string())
        .param("escapes", listed(edited.iter().cloned().collect()))
}

/// Without what found them, nothing compares what a baseline accepts any more.
pub(crate) fn sources_gone(policy: &Policy) -> Vec<Finding> {
    let checks = &policy.config.checks;
    let is_gone = |id: &String| {
        let is_it = |c: &CheckDecl| c.id == *id && c.sarif.is_some();
        !checks.iter().any(is_it)
    };
    let note = |source: &str, accepted: &BTreeSet<String>| {
        Finding::new(&rules::NOTE_TESTS_GONE, "note-escape-source-gone")
            .param("source", source)
            .param("count", accepted.len().to_string())
    };
    let Some(baseline) = &policy.escapes else {
        return vec![];
    };
    let checks = baseline.checks.iter().filter(|(id, _)| is_gone(id));
    let checks = checks.filter(|(_, accepted)| !accepted.is_empty());
    let mut notes: Vec<Finding> = checks.map(|(id, a)| note(id, a).check(id)).collect();
    let has_skip = policy.config.markers.iter().any(|m| !m.skip.is_empty());
    let markers = baseline.markers.iter().filter(|a| !a.is_empty());
    notes.extend(markers.filter(|_| !has_skip).map(|a| note(MARKERS, a)));
    notes
}

/// What an edited baseline gives away. `after` becomes what later changes
/// are compared with, so it may not accept more than `before` did.
pub fn escape_change(
    before: Option<&EscapeBaseline>,
    after: Option<&EscapeBaseline>,
) -> Vec<Finding> {
    let (before, after) = (before.cloned(), after.cloned());
    let ids = [&before, &after].into_iter().flatten();
    let ids: BTreeSet<&String> = ids.flat_map(|b| b.checks.keys()).collect();
    let sources = ids.into_iter().map(|id| Some(id.as_str())).chain([None]);
    let sources: Vec<Option<&str>> = sources.collect();
    let is_gone = |check: &Option<&str>| {
        accepted(&before, *check).is_some() && accepted(&after, *check).is_none()
    };
    let gone = sources.iter().filter(|check| is_gone(check));
    let gone: Vec<&str> = gone.map(|check| check.unwrap_or(MARKERS)).collect();
    let mut findings = vec![];
    for check in sources {
        let source = check.unwrap_or(MARKERS);
        let mut push = |finding: Finding| {
            findings.push(match check {
                Some(id) => finding.check(id),
                None => finding,
            });
        };
        match (accepted(&before, check), accepted(&after, check)) {
            (None, None) => {}
            (Some(_), None) => {
                let key = "note-escape-baseline-gone";
                let note = Finding::new(&rules::NOTE_BASELINE_CHANGE, key);
                push(note.param("source", source));
            }
            (None, Some(new)) if new.is_empty() => {}
            (None, Some(new)) => {
                let mut note = if gone.is_empty() {
                    Finding::new(&rules::NOTE_BASELINE_CHANGE, "note-escape-baseline-new")
                } else {
                    // Under a new name, nothing would be compared.
                    let key = "note-escape-baseline-renamed";
                    let note = Finding::new(&rules::NOTE_BASELINE_CHANGE, key);
                    note.param("gone", gone.join(", "))
                };
                note = note
                    .param("source", source)
                    .param("count", new.len().to_string())
                    .param("escapes", listed(new.iter().cloned().collect()));
                push(note);
            }
            (Some(old), Some(new)) => {
                let compared = compare_escapes(old, new);
                if !compared.new.is_empty() {
                    let raised = Finding::new(&rules::ESC_RAISED, "escape-baseline-raised");
                    let raised = raised
                        .param("source", source)
                        .param("count", compared.new.len().to_string())
                        .param("escapes", all(&compared.new));
                    push(raised);
                }
                if !compared.edited.is_empty() {
                    push(edited_note(source, &compared.edited));
                }
            }
        }
    }
    findings
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::escape_baseline::{Occurrence, escape_ids};
    use crate::outcome::Outcome;
    use crate::policy::PolicySource;
    use crate::ratchet::{EscapeState, MARKERS, ratchet};
    use crate::runner::{CheckRun, CheckStatus, skipped_check};
    use crate::sarif::Level;
    use jiff::civil::date;

    const LINT: &str = r#"
rein = "=0.1.0"
[[check]]
id = "lint"
program = "tool"
results = { sarif = "out.sarif" }
sarif = { rule_prefix = "L", fail_on = ["error"] }
"#;

    /// Suppressions of `L-E1` on these lines of a.py.
    fn ids(lines: &[&str]) -> BTreeSet<String> {
        let at = |line: &&str| Occurrence {
            path: "a.py".into(),
            rule: "L-E1".into(),
            line_text: line.to_string(),
            line: None,
        };
        escape_ids(&lines.iter().map(at).collect::<Vec<_>>())
    }

    fn accepting(lines: &[&str]) -> Option<EscapeBaseline> {
        Some(EscapeBaseline {
            checks: [("lint".to_string(), ids(lines))].into(),
            markers: None,
        })
    }

    fn policy(toml: &str, now: Option<EscapeBaseline>, before: Option<EscapeBaseline>) -> Policy {
        Policy {
            source: PolicySource::Base,
            config: Config::from_toml_str(toml).unwrap(),
            owners: None,
            baseline: None,
            baseline_before: None,
            escapes: now,
            escapes_before: before,
            hash: String::new(),
            missing: vec![],
        }
    }

    fn at(path: Option<&str>, line: Option<u32>) -> SarifResult {
        SarifResult {
            rule: "E1".into(),
            level: Level::Note,
            path: path.map(String::from),
            line,
            message: None,
            suppressed: true,
        }
    }

    fn run_of(check: &CheckDecl, results: Vec<SarifResult>) -> CheckRun {
        let mut run = skipped_check(check, "x");
        run.status = CheckStatus::Pass;
        run.sarif = Some(SarifReport {
            results,
            knows_suppressions: true,
        });
        run
    }

    fn judge_run(policy: &Policy, run: CheckRun, a_py: &str) -> (Vec<Finding>, Vec<Escape>) {
        let folder = tempfile::tempdir().unwrap();
        std::fs::write(folder.path().join("a.py"), a_py).unwrap();
        ratchet(&RatchetInput {
            policy,
            checks: &[run],
            chore_only: false,
            today: date(2027, 1, 1),
            root: folder.path(),
            sources: None,
        })
    }

    /// Every line of a.py is suppressed, and these are the lines.
    fn judge(policy: &Policy, lines: &[&str]) -> (Vec<Finding>, Vec<Escape>) {
        let results = (1..=lines.len() as u32).map(|n| at(Some("a.py"), Some(n)));
        let run = run_of(&policy.config.checks[0], results.collect());
        judge_run(policy, run, &lines.join("\r\n"))
    }

    fn keys(findings: &[Finding]) -> Vec<&str> {
        let keys = findings.iter().map(|f| f.message_key.as_str());
        // This policy declares no markers.
        keys.filter(|k| *k != "note-skip-marker-unsupported")
            .collect()
    }

    fn joined(ids: BTreeSet<String>) -> String {
        ids.into_iter().collect::<Vec<_>>().join("\n")
    }

    #[test]
    fn a_new_suppression_is_named_in_full() {
        let policy = policy(LINT, accepting(&["one"]), accepting(&["one"]));
        assert_eq!(keys(&judge(&policy, &["one"]).0), [""; 0]);
        let more: Vec<String> = (0..40).map(|n| format!("other{n}")).collect();
        let mut lines = vec!["one"];
        lines.extend(more.iter().map(String::as_str));
        let (findings, escapes) = judge(&policy, &lines);
        assert_eq!(keys(&findings), ["escape-suppressed"]);
        assert_eq!(findings[0].params["count"], "40");
        assert_eq!(findings[0].params["escapes"], joined(ids(&lines[1..])));
        assert_eq!(findings[0].check_id.as_deref(), Some("lint"));
        let accepted = |e: &&Escape| e.state == EscapeState::Accepted;
        assert_eq!(escapes.iter().filter(accepted).count(), 1);
        assert_eq!(escapes.len(), 41);
    }

    /// The base took a suppression out; this branch split off before that.
    #[test]
    fn debt_paid_on_the_base_is_not_ours() {
        let both = accepting(&["one", "two"]);
        let policy = policy(LINT, accepting(&["one"]), both);
        assert_eq!(keys(&judge(&policy, &["one", "two"]).0), [""; 0]);
        let (findings, _) = judge(&policy, &["one", "two", "three"]);
        assert_eq!(keys(&findings), ["escape-suppressed"]);
        assert_eq!(findings[0].params["escapes"], joined(ids(&["three"])));
    }

    /// The base edited the line; this branch still has the old one.
    #[test]
    fn an_edit_on_the_base_is_not_ours() {
        let policy = policy(LINT, accepting(&["one"]), accepting(&["uno"]));
        assert_eq!(keys(&judge(&policy, &["uno"]).0), [""; 0]);
        assert_eq!(keys(&judge(&policy, &["one"]).0), [""; 0]);
        assert_eq!(keys(&judge(&policy, &["eins"]).0), ["note-escape-edited"]);
    }

    #[test]
    fn a_skipped_or_failed_check_is_not_compared() {
        let policy = policy(LINT, accepting(&[]), accepting(&[]));
        let mut run = run_of(&policy.config.checks[0], vec![at(Some("a.py"), Some(1))]);
        // Its other results are bad enough; the suppressed ones count too.
        run.outcome = Outcome::Violation;
        let found = |run: &CheckRun| judge_run(&policy, run.clone(), "one");
        assert_eq!(keys(&found(&run).0), ["escape-suppressed"]);
        let nothing = |(findings, escapes): (Vec<Finding>, Vec<Escape>)| {
            keys(&findings).is_empty() && escapes.is_empty()
        };
        for outcome in [Outcome::Error, Outcome::Undecidable] {
            run.outcome = outcome;
            assert!(nothing(found(&run)));
        }
        run.outcome = Outcome::Pass;
        run.status = CheckStatus::Skipped;
        assert!(nothing(found(&run)));
    }

    #[test]
    fn no_escape_baseline_is_a_note() {
        for baseline in [None, Some(EscapeBaseline::default())] {
            let policy = policy(LINT, baseline.clone(), baseline);
            let (findings, escapes) = judge(&policy, &["one"]);
            assert_eq!(keys(&findings), ["note-no-escape-baseline"]);
            assert_eq!(findings[0].params["source"], "lint");
            assert_eq!(escapes[0].state, EscapeState::New);
        }
    }

    #[test]
    fn a_tool_that_says_nothing_is_not_trusted() {
        let policy = policy(LINT, accepting(&[]), accepting(&[]));
        let mut run = run_of(&policy.config.checks[0], vec![]);
        assert_eq!(keys(&judge_run(&policy, run.clone(), "").0), [""; 0]);
        run.sarif.as_mut().unwrap().knows_suppressions = false;
        let (findings, _) = judge_run(&policy, run, "");
        assert_eq!(keys(&findings), ["note-suppression-unsupported"]);
    }

    /// Or a waiver for one line would cost the edit of another.
    #[test]
    fn a_waived_one_takes_no_accepted_place() {
        let id = joined(ids(&["a new one"]));
        let toml = format!(
            "{LINT}[[waiver]]\nrule = \"CORE-ESC-001\"\ncheck = \"lint\"\n\
             escapes = ['{id}']\nreason = \"r\"\nexpires = \"2027-01-01\"\n\
             approved_by = \"lead\"\n"
        );
        let policy = policy(&toml, accepting(&["one"]), accepting(&["one"]));
        for lines in [["a new one", "uno"], ["uno", "a new one"]] {
            let (findings, escapes) = judge(&policy, &lines);
            assert_eq!(keys(&findings), ["note-waived", "note-escape-edited"]);
            let waived = |e: &&Escape| e.state == EscapeState::Waived;
            let waived: Vec<&String> = escapes.iter().filter(waived).map(|e| &e.id).collect();
            assert_eq!(waived, [&id]);
        }
        let (findings, _) = judge(&policy, &["one", "a new one", "other"]);
        assert_eq!(keys(&findings), ["note-waived", "escape-suppressed"]);
    }

    /// Without a line to tell them apart, their number still counts.
    #[test]
    fn a_result_without_a_readable_line_still_counts() {
        let policy = policy(LINT, accepting(&[]), accepting(&[]));
        let outside = tempfile::NamedTempFile::new().unwrap();
        std::fs::write(outside.path(), "secret").unwrap();
        let outside = outside.path().to_str().unwrap();
        for (path, line, shown) in [
            (None, None, "-"),
            (Some("a.py"), None, "a.py"),
            (Some("a.py"), Some(9), "a.py"),
            (Some("gone.py"), Some(1), "gone.py"),
            (Some("../a.py"), Some(1), "../a.py"),
            (Some(outside), Some(1), outside),
        ] {
            let results = vec![at(path, line), at(path, line)];
            let run = run_of(&policy.config.checks[0], results);
            let (findings, escapes) = judge_run(&policy, run, "one");
            assert_eq!(keys(&findings), ["escape-suppressed"], "{path:?}");
            assert_eq!(findings[0].params["count"], "2");
            let nothing = Occurrence {
                path: shown.into(),
                rule: "L-E1".into(),
                line_text: String::new(),
                line: None,
            };
            let expected = escape_ids(&[nothing.clone(), nothing]);
            let found: BTreeSet<String> = escapes.into_iter().map(|e| e.id).collect();
            assert_eq!(found, expected);
        }
    }

    #[test]
    fn escapes_of_a_check_that_is_gone_are_pointed_out() {
        let toml = LINT.replace("results =", "#").replace("sarif =", "#");
        let renamed = LINT.replace("\"lint\"", "\"other\"");
        let gone = |toml: &str| sources_gone(&policy(toml, accepting(&["one"]), None));
        assert_eq!(gone(LINT), []);
        for toml in [&toml, &renamed] {
            assert_eq!(keys(&gone(toml)), ["note-escape-source-gone"]);
        }
        let empty = policy(&toml, accepting(&[]), None);
        assert_eq!(keys(&sources_gone(&empty)), [""; 0]);
    }

    /// Or a check could be renamed to get rid of its baseline unnoticed.
    #[test]
    fn a_renamed_check_says_which_entry_went() {
        let named = |ids: &[&str]| {
            let checks = ids.iter().map(|id| (id.to_string(), self::ids(&["one"])));
            Some(EscapeBaseline {
                checks: checks.collect(),
                markers: None,
            })
        };
        let change = |old, new| escape_change(named(old).as_ref(), named(new).as_ref());
        let found = change(&["a", "b", "same"], &["c", "same"]);
        assert_eq!(
            keys(&found),
            [
                "note-escape-baseline-gone",
                "note-escape-baseline-gone",
                "note-escape-baseline-renamed"
            ]
        );
        assert_eq!(found[2].params["source"], "c");
        assert_eq!(found[2].params["gone"], "a, b");
        assert_eq!(found[2].params["count"], "1");
        // Nothing went, so there is nothing to compare it with.
        assert_eq!(
            keys(&change(&["a"], &["a", "b"])),
            ["note-escape-baseline-new"]
        );
    }

    #[test]
    fn a_baseline_only_ever_accepts_fewer() {
        let change = |old: &Option<EscapeBaseline>, new: &Option<EscapeBaseline>| {
            escape_change(old.as_ref(), new.as_ref())
        };
        let (one, two) = (accepting(&["one"]), accepting(&["one", "two"]));
        assert_eq!(change(&two, &two), []);
        assert_eq!(change(&two, &one), []);
        let raised = change(&one, &two);
        assert_eq!(keys(&raised), ["escape-baseline-raised"]);
        assert_eq!(raised[0].params["escapes"], joined(ids(&["two"])));
        assert_eq!(raised[0].params["source"], "lint");
        let edited = change(&one, &accepting(&["uno"]));
        assert_eq!(keys(&edited), ["note-escape-edited"]);
        // Whoever starts to measure takes things as they are, visibly.
        assert_eq!(keys(&change(&None, &one)), ["note-escape-baseline-new"]);
        assert_eq!(change(&None, &accepting(&[])), []);
        // Then nothing would be compared any more, even if nothing was
        // accepted.
        for old in [&one, &accepting(&[])] {
            assert_eq!(keys(&change(old, &None)), ["note-escape-baseline-gone"]);
        }
        let markers = |lines: &[&str]| {
            Some(EscapeBaseline {
                markers: Some(ids(lines)),
                ..EscapeBaseline::default()
            })
        };
        let raised = change(&markers(&[]), &markers(&["one"]));
        assert_eq!(keys(&raised), ["escape-baseline-raised"]);
        assert_eq!(raised[0].params["source"], MARKERS);
        assert_eq!(raised[0].check_id, None);
    }
}
