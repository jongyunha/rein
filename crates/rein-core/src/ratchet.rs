//! Tests may not get weaker: a run is compared with the baseline that the
//! policy brings.

use std::collections::BTreeSet;
use std::path::Path;

use jiff::Timestamp;
use jiff::civil::Date;
use jiff::tz::Offset;
use serde::{Deserialize, Serialize};

use crate::baseline::{Baseline, CheckTests, moves};
use crate::config::{CheckDecl, CheckKind, Waiver};
use crate::escape_ratchet::{markers, sources_gone, suppressions};
use crate::markers::Source;
use crate::outcome::{Finding, Location, Outcome, listed};
use crate::policy::{Policy, PolicySource};
use crate::rules::{self, RuleDef};
use crate::runner::{CheckRun, CheckStatus, reads_changed_files};

/// A change may lose fewer tests than this, or less than a tenth, without
/// being stopped.
const MAX_LOST: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EscapeState {
    /// In the baseline.
    Accepted,
    /// Under a waiver that has not expired.
    Waived,
    /// Neither.
    New,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum EscapeKind {
    /// A test that a check reports as skipped.
    SkippedTest,
    /// A lint result that is suppressed in the source.
    Suppression,
    /// A marker in the source that skips tests.
    SkipMarker,
}

impl EscapeKind {
    /// What a new one breaks, and what a waiver for it names.
    pub fn rule(self) -> &'static RuleDef {
        match self {
            EscapeKind::SkippedTest => &rules::TEST_SKIPPED,
            EscapeKind::Suppression => &rules::ESC_SUPPRESSED,
            EscapeKind::SkipMarker => &rules::ESC_SKIP_MARKER,
        }
    }
}

/// One way in which the verdict saw less than the code seems to promise.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Escape {
    pub kind: EscapeKind,
    /// `None` for skip markers, which belong to no check.
    pub check_id: Option<String>,
    /// As baselines and waivers name it.
    pub id: String,
    pub state: EscapeState,
    /// Where it is now. A test has no such place.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location: Option<Location>,
    /// The line of a marker, for people.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
}

/// Takes the place of a check ID where there is none.
pub const MARKERS: &str = "[markers]";

pub struct RatchetInput<'a> {
    pub policy: &'a Policy,
    pub checks: &'a [CheckRun],
    /// Linked to contracts, and all of them are chores.
    pub chore_only: bool,
    pub today: Date,
    /// Where the files are that were checked.
    pub root: &'a Path,
    /// The test files. `None` if the policy declares no markers, or if they
    /// match no file.
    pub sources: Option<&'a [Source]>,
}

pub fn ratchet(input: &RatchetInput) -> (Vec<Finding>, Vec<Escape>) {
    let waivers = &input.policy.config.waivers;
    let mut findings: Vec<Finding> = waivers
        .iter()
        .map(|w| waiver_finding(w, input.today))
        .collect();
    findings.extend(checks_gone(input.policy));
    findings.extend(sources_gone(input.policy));
    let mut escapes = vec![];
    for run in input.checks {
        if run.kind == CheckKind::Test && is_measured(run.status, run.outcome) {
            compare(input, run, &mut findings, &mut escapes);
        }
    }
    suppressions(input, &mut findings, &mut escapes);
    markers(input, &mut findings, &mut escapes);
    (findings, escapes)
}

/// Whether the results of a test check say which tests there are.
pub(crate) fn is_measured(status: CheckStatus, outcome: Outcome) -> bool {
    status != CheckStatus::Skipped && matches!(outcome, Outcome::Pass | Outcome::Violation)
}

/// Without its check, nothing compares the tests of a baseline any more.
fn checks_gone(policy: &Policy) -> Vec<Finding> {
    let entries = policy.baseline.iter().flat_map(|b| &b.checks);
    let checks = &policy.config.checks;
    let is_gone = |id: &String| {
        let is_it = |c: &CheckDecl| c.id == *id && c.kind == CheckKind::Test;
        !checks.iter().any(is_it)
    };
    entries
        .map(|(id, tests)| (id, tests.tests.union(&tests.skipped).count()))
        .filter(|(id, count)| is_gone(id) && *count > 0)
        .map(|(id, count)| {
            Finding::new(&rules::NOTE_TESTS_GONE, "note-check-gone")
                .param("check", id)
                .param("count", count.to_string())
                .check(id)
        })
        .collect()
}

/// Waivers expire by the date in UTC, the same everywhere.
pub fn today() -> Date {
    Offset::UTC.to_datetime(Timestamp::now()).date()
}

/// Every waiver is shown every time: one that expires stops everybody.
pub fn waiver_finding(waiver: &Waiver, today: Date) -> Finding {
    let covers = waiver.tests.iter().chain(&waiver.escapes);
    let finding = if waiver.is_expired(today) {
        Finding::new(&rules::WAIVER_EXPIRED, "waiver-expired")
    } else {
        Finding::new(&rules::NOTE_DEBT, "note-waived").param("reason", &waiver.reason)
    };
    finding
        .param("rule", &waiver.rule)
        .param("check", waiver.check.as_deref().unwrap_or(MARKERS))
        .param("expires", waiver.expires.to_string())
        .param("approved_by", &waiver.approved_by)
        .param("covers", listed(covers.cloned().collect()))
}

fn compare(
    input: &RatchetInput,
    run: &CheckRun,
    findings: &mut Vec<Finding>,
    escapes: &mut Vec<Escape>,
) {
    let policy = input.policy;
    let ran = CheckTests::of_run(&run.tests);
    let finding = |rule: &RuleDef, key: &str| {
        Finding::new(rule, key)
            .param("check", &run.id)
            .check(&run.id)
    };
    let is_waived = |rule: &RuleDef, test: &String| {
        let config = &policy.config;
        config.is_waived(rule, Some(&run.id), test, input.today)
    };
    let in_baseline =
        |b: &Option<Baseline>| b.as_ref().and_then(|b| b.checks.get(&run.id)).cloned();
    let baseline = in_baseline(&policy.baseline);
    // A branch behind the base is not to blame for what happened there.
    let before = match policy.source {
        PolicySource::Base => in_baseline(&policy.baseline_before),
        PolicySource::Bootstrap | PolicySource::Change => baseline.clone(),
    };

    let mut newly = match &baseline {
        Some(baseline) => baseline.newly_skipped(&ran),
        None => ran.skipped.clone(),
    };
    if let (Some(_), Some(before)) = (&baseline, &before) {
        let also = before.newly_skipped(&ran);
        newly.retain(|test| also.contains(test));
    }
    let (waived, newly): (BTreeSet<String>, BTreeSet<String>) = newly
        .into_iter()
        .partition(|test| is_waived(&rules::TEST_SKIPPED, test));
    escapes.extend(ran.skipped.iter().map(|test| Escape {
        kind: EscapeKind::SkippedTest,
        check_id: Some(run.id.clone()),
        id: test.clone(),
        state: if newly.contains(test) {
            EscapeState::New
        } else if waived.contains(test) {
            EscapeState::Waived
        } else {
            EscapeState::Accepted
        },
        location: None,
        text: None,
    }));

    let Some(baseline) = baseline else {
        let note = finding(&rules::NOTE_NO_BASELINE, "note-no-baseline");
        findings.push(note.param("skipped", ran.skipped.len().to_string()));
        return;
    };
    let accepted = ran.skipped.len() - newly.len() - waived.len();
    if accepted > 0 {
        let note = finding(&rules::NOTE_DEBT, "note-debt");
        findings.push(note.param("count", accepted.to_string()));
    }
    if !newly.is_empty() {
        let violation = finding(&rules::TEST_SKIPPED, "test-skipped");
        findings.push(
            violation
                .param("count", newly.len().to_string())
                .param("tests", all(&newly)),
        );
    }

    // A failed check may have stopped early, and a check that only runs
    // what a change touches runs something else every time.
    let decl = policy.config.checks.iter().find(|c| c.id == run.id);
    if run.outcome != Outcome::Pass || decl.is_some_and(reads_changed_files) {
        return;
    }
    let before = before.unwrap_or_default();
    // Debt that is still there, skipped or not, neither came nor went.
    let now = ran.tests.union(&ran.skipped);
    let unaccepted = baseline.newly_skipped(&ran);
    let is_debt = |t: &String| {
        baseline.skipped.contains(t) || (ran.skipped.contains(t) && !unaccepted.contains(t))
    };
    let now = now.filter(|t| !is_debt(t)).cloned();
    let mut moved = moves(&baseline.tests, &now.collect());
    moved
        .gone
        .retain(|test| !is_waived(&rules::TEST_GONE, test));
    let is_new = |t: &&String| ran.tests.contains(*t) && !before.contains(t);
    let new = moved.new.iter().filter(is_new).count();
    let (lost, behind): (BTreeSet<String>, BTreeSet<String>) = moved
        .gone
        .into_iter()
        .partition(|test| before.tests.contains(test));
    let net = lost.len().saturating_sub(new);
    let total = baseline.tests.len();
    let too_many = |net: usize| {
        if input.chore_only {
            net > 0
        } else {
            net >= MAX_LOST && net * 10 >= total
        }
    };
    if input.chore_only && net > 0 {
        let violation = finding(&rules::TEST_GONE, "test-gone-chore");
        findings.push(
            violation
                .param("count", net.to_string())
                .param("tests", all(&lost)),
        );
    } else if too_many(net) {
        let violation = finding(&rules::TEST_GONE, "test-gone");
        findings.push(
            violation
                .param("count", net.to_string())
                .param("total", total.to_string())
                .param("tests", all(&lost)),
        );
    } else if !lost.is_empty() {
        findings.push(gone_note(finding, "note-tests-gone", &lost));
    }
    let at_worst = (lost.len() + behind.len()).saturating_sub(new);
    if !behind.is_empty() && too_many(at_worst) && !too_many(net) {
        // They came to the base later, or they were deleted here before the
        // baseline knew them.
        let undecidable = finding(&rules::TEST_UNKNOWN, "test-gone-unknown");
        findings.push(
            undecidable
                .param("count", behind.len().to_string())
                .param("tests", listed(behind.into_iter().collect())),
        );
    } else if !behind.is_empty() {
        findings.push(gone_note(finding, "note-tests-behind", &behind));
    }
    if new > 0 && new * 10 >= total {
        let note = finding(&rules::NOTE_BASELINE_OLD, "note-baseline-old");
        findings.push(note.param("count", new.to_string()));
    }
}

fn gone_note(
    finding: impl Fn(&RuleDef, &str) -> Finding,
    key: &str,
    tests: &BTreeSet<String>,
) -> Finding {
    finding(&rules::NOTE_TESTS_GONE, key)
        .param("count", tests.len().to_string())
        .param("tests", listed(tests.iter().cloned().collect()))
}

/// What an edited baseline gives away. `after` becomes what later changes
/// are compared with, so it may not accept more than `before` did.
pub fn baseline_change(before: Option<&Baseline>, after: Option<&Baseline>) -> Vec<Finding> {
    let (before, after) = (before.cloned(), after.cloned());
    let before = before.unwrap_or_default().checks;
    let after = after.unwrap_or_default().checks;
    let mut findings = vec![];
    let ids: BTreeSet<&String> = before.keys().chain(after.keys()).collect();
    for id in ids {
        let new = after.get(id).cloned().unwrap_or_default();
        let mut accepted = BTreeSet::new();
        let mut dropped = BTreeSet::new();
        if let Some(old) = before.get(id) {
            let raised = old.newly_skipped(&new);
            if !raised.is_empty() {
                let finding = Finding::new(&rules::BASELINE_RAISED, "test-baseline-raised")
                    .param("check", id)
                    .param("count", raised.len().to_string())
                    .param("tests", all(&raised));
                findings.push(finding.check(id));
            }
            let listed = new.tests.union(&new.skipped).cloned().collect();
            dropped = moves(&old.tests, &listed).gone;
        } else {
            accepted = new.skipped;
        }
        if !dropped.is_empty() || !accepted.is_empty() {
            let tests = dropped.iter().chain(&accepted).cloned().collect();
            let note = Finding::new(&rules::NOTE_BASELINE_CHANGE, "note-baseline-change")
                .param("check", id)
                .param("dropped", dropped.len().to_string())
                .param("skipped", accepted.len().to_string())
                .param("tests", listed(tests));
            findings.push(note.check(id));
        }
    }
    findings
}

/// Not cut short: a waiver has to name each of them.
pub(crate) fn all(ids: &BTreeSet<String>) -> String {
    let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
    ids.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::junit::{TestCase, TestStatus};
    use crate::policy::PolicySource;
    use jiff::civil::date;

    const CHECK: &str = r#"
rein = "=0.1.0"
[[check]]
id = "t"
program = "tool"
kind = "test"
results = { junit = "out.xml" }
"#;

    fn waiver(rule: &str, tests: &[&str], expires: &str) -> String {
        format!(
            "[[waiver]]\nrule = \"{rule}\"\ncheck = \"t\"\ntests = {tests:?}\n\
             reason = \"r\"\nexpires = \"{expires}\"\napproved_by = \"lead\"\n"
        )
    }

    /// `n` test names starting at `from`.
    fn names(from: usize, n: usize) -> Vec<String> {
        (from..from + n).map(|i| format!("t{i:03}")).collect()
    }

    fn ids(names: &[String]) -> BTreeSet<String> {
        names.iter().map(|n| format!("s :: {n}")).collect()
    }

    fn baseline(tests: &[String], skipped: &[String]) -> Option<Baseline> {
        let tests = CheckTests {
            tests: ids(tests),
            skipped: ids(skipped),
        };
        Some(Baseline {
            checks: [("t".to_string(), tests)].into(),
        })
    }

    fn policy(toml: &str, now: Option<Baseline>, before: Option<Baseline>) -> Policy {
        Policy {
            source: PolicySource::Base,
            config: Config::from_toml_str(toml).unwrap(),
            owners: None,
            baseline: now,
            baseline_before: before,
            escapes: None,
            escapes_before: None,
            hash: String::new(),
            missing: vec![],
        }
    }

    fn run(policy: &Policy, ran: &[String], skipped: &[String]) -> CheckRun {
        let case = |name: &String, status| TestCase {
            suite: "s".to_string(),
            name: name.clone(),
            status,
            file: None,
            line: None,
            message: None,
            criteria: vec![],
        };
        let mut run = crate::runner::skipped_check(&policy.config.checks[0], "x");
        run.status = CheckStatus::Pass;
        let ran = ran.iter().map(|n| case(n, TestStatus::Passed));
        let skipped = skipped.iter().map(|n| case(n, TestStatus::Skipped));
        run.tests = ran.chain(skipped).collect();
        run
    }

    fn judge(policy: &Policy, run: CheckRun) -> Vec<Finding> {
        let input = RatchetInput {
            policy,
            checks: &[run],
            chore_only: false,
            today: date(2027, 1, 1),
            root: Path::new("."),
            sources: None,
        };
        ratchet(&input).0
    }

    fn keys(findings: &[Finding]) -> Vec<&str> {
        let keys = findings.iter().map(|f| f.message_key.as_str());
        // This policy declares no markers.
        keys.filter(|k| *k != "note-skip-marker-unsupported")
            .collect()
    }

    /// The keys for a run of `ran`, with the same baseline before and now.
    fn judged(tests: &[String], ran: &[String]) -> Vec<String> {
        let policy = policy(CHECK, baseline(tests, &[]), baseline(tests, &[]));
        let findings = judge(&policy, run(&policy, ran, &[]));
        keys(&findings).iter().map(|k| k.to_string()).collect()
    }

    #[test]
    fn loss_needs_three_tests_and_a_tenth() {
        for (total, lost, key) in [
            (20, 2, "note-tests-gone"),
            (20, 3, "test-gone"),
            (30, 3, "test-gone"),
            (40, 3, "note-tests-gone"),
            (40, 4, "test-gone"),
            (2, 2, "note-tests-gone"),
        ] {
            let found = judged(&names(0, total), &names(lost, total - lost));
            assert_eq!(found, [key], "{lost} of {total}");
        }
    }

    #[test]
    fn new_tests_make_up_for_lost_ones() {
        let old = names(0, 20);
        let with = |new: usize| [names(5, 15), names(100, new)].concat();
        let found = judged(&old, &with(3));
        assert_eq!(found, ["note-tests-gone", "note-baseline-old"]);
        let found = judged(&old, &with(2));
        assert_eq!(found, ["test-gone", "note-baseline-old"]);
    }

    #[test]
    fn skipped_new_tests_make_up_for_nothing() {
        let old = names(0, 20);
        let policy = policy(CHECK, baseline(&old, &[]), baseline(&old, &[]));
        let run = run(&policy, &names(5, 15), &names(100, 5));
        assert_eq!(keys(&judge(&policy, run)), ["test-skipped", "test-gone"]);
    }

    #[test]
    fn tests_added_on_the_base_are_not_our_loss() {
        let (now, before) = (names(0, 20), names(2, 18));
        let policy = policy(CHECK, baseline(&now, &[]), baseline(&before, &[]));
        let findings = judge(&policy, run(&policy, &before, &[]));
        assert_eq!(keys(&findings), ["note-tests-behind"]);
        assert_eq!(findings[0].params["count"], "2");
    }

    /// Nobody can tell whether they came later or were deleted here.
    #[test]
    fn many_tests_of_unknown_origin_are_undecidable() {
        let now = names(0, 20);
        for before in [baseline(&names(5, 15), &[]), None] {
            let policy = policy(CHECK, baseline(&now, &[]), before);
            let findings = judge(&policy, run(&policy, &names(5, 15), &[]));
            assert_eq!(keys(&findings), ["test-gone-unknown"]);
            assert_eq!(findings[0].effect, Outcome::Undecidable);
        }
        // Certain loss outranks what is unknown.
        let policy = policy(CHECK, baseline(&now, &[]), baseline(&names(5, 15), &[]));
        let findings = judge(&policy, run(&policy, &names(10, 10), &[]));
        assert_eq!(keys(&findings), ["test-gone", "note-tests-behind"]);
    }

    #[test]
    fn moved_debt_hides_no_deleted_namesake() {
        let old = CheckTests {
            tests: ["s2 :: a".to_string(), "s :: b".to_string()].into(),
            skipped: ["s1 :: a".to_string()].into(),
        };
        let old = Some(Baseline {
            checks: [("t".to_string(), old)].into(),
        });
        let policy = policy(CHECK, old.clone(), old);
        let run = run(&policy, &["b".to_string()], &["a".to_string()]);
        let findings = judge(&policy, run);
        assert_eq!(keys(&findings), ["note-debt", "note-tests-gone"]);
        assert_eq!(findings[1].params["tests"], "s2 :: a");
    }

    #[test]
    fn tests_removed_on_the_base_make_up_for_nothing() {
        // The base dropped t000-t004 for good reasons; this branch still has
        // them, and lost five others.
        let (now, before) = (names(5, 15), names(0, 20));
        let policy = policy(CHECK, baseline(&now, &[]), baseline(&before, &[]));
        let findings = judge(&policy, run(&policy, &names(0, 15), &[]));
        assert_eq!(keys(&findings), ["test-gone"]);
    }

    #[test]
    fn a_skip_removed_on_the_base_is_not_ours() {
        let (one, rest) = (names(0, 1), names(1, 19));
        let now = baseline(&names(0, 20), &[]);
        let policy = policy(CHECK, now, baseline(&rest, &one));
        let findings = judge(&policy, run(&policy, &rest, &one));
        assert_eq!(keys(&findings), ["note-debt"]);
    }

    #[test]
    fn a_failed_check_loses_no_tests() {
        let old = names(0, 20);
        let policy = policy(CHECK, baseline(&old, &[]), baseline(&old, &[]));
        let mut run = run(&policy, &names(10, 5), &names(0, 1));
        run.outcome = Outcome::Violation;
        assert_eq!(keys(&judge(&policy, run.clone())), ["test-skipped"]);
        // It did not say anything about its tests.
        run.outcome = Outcome::Error;
        assert_eq!(keys(&judge(&policy, run)), [""; 0]);
    }

    #[test]
    fn partial_runs_lose_no_tests() {
        let old = names(0, 20);
        for (arg, expected) in [
            ("{changed_files_manifest}", &["test-skipped"][..]),
            ("{{changed_files_manifest}}", &["test-skipped", "test-gone"]),
        ] {
            let toml = format!("{CHECK}args = [\"--only={arg}\"]\n");
            let policy = policy(&toml, baseline(&old, &[]), baseline(&old, &[]));
            let run = run(&policy, &names(10, 5), &names(0, 1));
            assert_eq!(keys(&judge(&policy, run)), expected, "{arg}");
        }
    }

    #[test]
    fn old_baselines_are_pointed_out() {
        assert_eq!(judged(&names(0, 10), &names(0, 11)), ["note-baseline-old"]);
        assert_eq!(judged(&names(0, 11), &names(0, 12)), [""; 0]);
    }

    #[test]
    fn debt_that_runs_again_is_not_a_new_test() {
        let (old, debt) = (names(5, 20), names(0, 5));
        let policy = policy(CHECK, baseline(&old, &debt), baseline(&old, &debt));
        // Five revived, five lost.
        let findings = judge(&policy, run(&policy, &names(0, 20), &[]));
        assert_eq!(keys(&findings), ["test-gone"]);
    }

    #[test]
    fn waived_tests_do_not_count_as_lost() {
        let old = names(0, 20);
        let gone = waiver("CORE-TEST-002", &["s :: t000"], "2027-01-01");
        let toml = format!("{CHECK}{gone}");
        let policy = policy(&toml, baseline(&old, &[]), baseline(&old, &[]));
        let findings = judge(&policy, run(&policy, &names(3, 17), &[]));
        assert_eq!(keys(&findings), ["note-waived", "note-tests-gone"]);
        assert_eq!(findings[1].params["tests"], "s :: t001\ns :: t002");
    }

    #[test]
    fn a_violation_names_every_test() {
        let old = names(0, 50);
        let policy = policy(CHECK, baseline(&old, &[]), baseline(&old, &[]));
        let findings = judge(&policy, run(&policy, &[], &old));
        assert_eq!(findings[0].params["tests"].lines().count(), 50);
    }
}
