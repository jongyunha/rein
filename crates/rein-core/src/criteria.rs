//! Pairing the criteria of linked contracts with the tests of this run.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::config::CheckKind;
use crate::contract::{Contract, Criterion, CriterionKind, VerifyBy, normalize_id};
use crate::junit::{TestCase, TestStatus};
use crate::link::Links;
use crate::markers::{Asserts, TestSources};
use crate::outcome::{Finding, Outcome, listed};
use crate::rules;
use crate::runner::CheckRun;
use crate::text::visible;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CriterionStatus {
    Passed,
    Failed,
    /// No paired test passed, or those that did assert nothing.
    Open,
    /// Left to a person.
    Manual,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairedTest {
    pub check_id: String,
    pub suite: String,
    pub name: String,
    pub status: TestStatus,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CriterionResult {
    pub contract: String,
    pub criterion: String,
    pub kind: CriterionKind,
    pub verify: VerifyBy,
    pub status: CriterionStatus,
    pub tests: Vec<PairedTest>,
}

/// Whether `id` stands on its own in `text`. Case, `-` and `_` do not
/// matter; the neighbours must not be ASCII letters or digits, so `AC-1`
/// is not in `AC-10` but is in `AC-1은`.
pub fn mentions(text: &str, id: &str) -> bool {
    let (text, id) = (normalize_id(text), normalize_id(id));
    let full = id.contains("::");
    text.match_indices(&id).any(|(at, _)| {
        let before = text[..at].chars().next_back();
        let after = text[at + id.len()..].chars().next();
        let glued = |c: Option<char>| c.is_some_and(|c| c.is_ascii_alphanumeric());
        // `lockout::AC-1` must not be found in `login-lockout::AC-1`.
        !glued(before) && !glued(after) && !(full && before == Some('-'))
    })
}

fn names(test: &TestCase, id: &str) -> bool {
    mentions(&test.name, id) || test.criteria.iter().any(|c| mentions(c, id))
}

fn full_id(contract: &str, criterion: &str) -> String {
    format!("{contract}::{criterion}")
}

fn linked_criteria(links: &Links) -> impl Iterator<Item = (&Contract, &Criterion)> {
    let contracts = links.linked.iter().map(|l| &l.contract);
    contracts.flat_map(|c| c.criteria.iter().map(move |criterion| (c, criterion)))
}

/// Every criterion of the linked contracts, in contract and declared order.
/// A test counts only if it names the contract too: a bare `AC-001` may be
/// left over from another contract, even from one that is gone.
pub fn pair(links: &Links, checks: &[CheckRun]) -> Vec<CriterionResult> {
    linked_criteria(links)
        .map(|(contract, criterion)| {
            let full = full_id(&contract.id, &criterion.id);
            let mut tests = vec![];
            for check in checks {
                for test in &check.tests {
                    if names(test, &full) {
                        tests.push(PairedTest {
                            check_id: check.id.clone(),
                            suite: test.suite.clone(),
                            name: test.name.clone(),
                            status: test.status,
                        });
                    }
                }
            }
            CriterionResult {
                contract: contract.id.clone(),
                criterion: criterion.id.clone(),
                kind: criterion.kind,
                verify: criterion.verify,
                status: status(criterion.verify, &tests),
                tests,
            }
        })
        .collect()
}

fn status(verify: VerifyBy, tests: &[PairedTest]) -> CriterionStatus {
    let any = |wanted: &[TestStatus]| tests.iter().any(|t| wanted.contains(&t.status));
    if verify == VerifyBy::Manual {
        CriterionStatus::Manual
    } else if any(&[TestStatus::Failed, TestStatus::Error]) {
        CriterionStatus::Failed
    } else if any(&[TestStatus::Passed]) {
        CriterionStatus::Passed
    } else {
        CriterionStatus::Open
    }
}

/// `results` come from [`pair`] with the same `links` and `checks`.
/// `knows_assertions`: the policy says what an assertion looks like.
pub fn criteria_findings(
    links: &Links,
    checks: &[CheckRun],
    results: &[CriterionResult],
    knows_assertions: bool,
) -> Vec<Finding> {
    let mut findings = vec![];
    // Contracts alone may be merged before anything implements them.
    if !links.has_work {
        return findings;
    }
    // Then the missing results are the check's fault, not the tests'.
    let tests_broke = checks.iter().any(|c| {
        c.kind == CheckKind::Test && matches!(c.outcome, Outcome::Error | Outcome::Undecidable)
    });
    for ((contract, criterion), result) in linked_criteria(links).zip(results) {
        let finding = match result.status {
            CriterionStatus::Open if !tests_broke => open(links, checks, contract, criterion),
            CriterionStatus::Manual => Finding::new(&rules::NOTE_MANUAL, "note-manual-criterion"),
            // A failed test is a violation of its own (CORE-TEST-001).
            _ => continue,
        };
        findings.push(
            finding
                .param("contract", &contract.id)
                .param("criterion", &criterion.id)
                .raw(&criterion.text),
        );
    }
    let any_passed = results.iter().any(|r| r.status == CriterionStatus::Passed);
    if any_passed && !knows_assertions {
        let key = "note-empty-test-unsupported";
        findings.push(Finding::new(&rules::NOTE_EMPTY_TESTS, key));
    }
    findings
}

/// Opens the criteria again whose passed tests assert nothing. `results` come
/// from [`pair`] with the same `links`.
pub fn reject_empty_tests(
    links: &Links,
    results: &mut [CriterionResult],
    sources: &mut TestSources,
) -> Vec<Finding> {
    let mut findings = vec![];
    let mut unlocated = BTreeSet::new();
    let mut empty = BTreeSet::new();
    if !links.has_work {
        return findings;
    }
    for ((_, criterion), result) in linked_criteria(links).zip(results) {
        if result.status != CriterionStatus::Passed {
            continue;
        }
        let passed = result
            .tests
            .iter()
            .filter(|t| t.status == TestStatus::Passed);
        let judged: Vec<_> = passed.map(|t| (t, sources.asserts(&t.name))).collect();
        let named = |wanted: Asserts| judged.iter().filter(move |(_, a)| *a == wanted);
        if named(Asserts::Yes).next().is_some() {
            continue;
        }
        let mut not_found = named(Asserts::NotFound)
            .map(|(t, _)| visible(&t.name))
            .peekable();
        if not_found.peek().is_some() {
            unlocated.extend(not_found);
            empty.extend(named(Asserts::No).map(|(t, _)| visible(&t.name)));
            continue;
        }
        let Some((test, _)) = judged.first() else {
            continue;
        };
        let finding = Finding::new(&rules::EMPTY_TEST, "con-empty-test")
            .param("contract", &result.contract)
            .param("criterion", &result.criterion)
            .param("test", &test.name)
            .check(&test.check_id)
            .raw(&criterion.text);
        findings.push(finding);
        result.status = CriterionStatus::Open;
    }
    for (key, tests) in [
        ("note-empty-test-unlocated", unlocated),
        ("note-empty-test-beside", empty),
    ] {
        if !tests.is_empty() {
            let note = Finding::new(&rules::NOTE_EMPTY_TESTS, key);
            findings.push(note.param("tests", listed(tests.into_iter().collect())));
        }
    }
    findings
}

fn open(links: &Links, checks: &[CheckRun], contract: &Contract, criterion: &Criterion) -> Finding {
    let expected = full_id(&contract.id, &criterion.id);
    // A passing test with this criterion's ID, not of another known contract.
    let claimed = |t: &TestCase| {
        let mut ids = links.known.iter().map(|c| full_id(&c.id, &criterion.id));
        ids.any(|id| names(t, &id))
    };
    let near_miss = checks
        .iter()
        .flat_map(|c| &c.tests)
        .find(|t| t.status == TestStatus::Passed && names(t, &criterion.id) && !claimed(t));
    match near_miss {
        Some(test) => {
            Finding::new(&rules::CON_OPEN, "con-criterion-short-id").param("test", &test.name)
        }
        None => Finding::new(&rules::CON_OPEN, "con-criterion-open"),
    }
    .param("expected", expected)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::link::{LinkMethod, LinkedContract};
    use crate::markers::{LinePattern, MarkerGroups, Markers, Source};
    use crate::outcome::Outcome;

    #[test]
    fn boundaries_are_ascii_alphanumerics() {
        for (text, id, expected) in [
            ("ac_1_locks", "AC-1", true),
            ("AC-10", "AC-1", false),
            ("MAC-1", "AC-1", false),
            ("AC-001은 잠근다", "AC-001", true),
            ("잠금AC-001", "AC-001", true),
            ("AC-10 and AC-1", "AC-1", true),
            (
                "verify::login_lockout::ac_001_x",
                "login-lockout::AC-001",
                true,
            ),
            ("login-lockout::AC-1", "lockout::AC-1", false),
            ("login_lockout::AC-1", "lockout::AC-1", false),
            ("", "AC-1", false),
        ] {
            assert_eq!(mentions(text, id), expected, "{id} in {text:?}");
        }
    }

    fn contract(id: &str, criteria: &[(&str, &str)]) -> Contract {
        let mut text = "kind = \"feature\"\ncovers = [\"src/a/**\"]\n".to_string();
        for (criterion, verify) in criteria {
            text += &format!(
                "[[criterion]]\nid = \"{criterion}\"\nkind = \"ensures\"\n\
                 text = \"does {criterion}\"\nverify = \"{verify}\"\n"
            );
        }
        Contract::parse(id, text.as_bytes(), b"words").unwrap()
    }

    /// Links `linked`; `others` are known but not linked.
    fn links(linked: &[Contract], others: &[Contract]) -> Links {
        Links {
            linked: linked
                .iter()
                .map(|c| LinkedContract {
                    contract: c.clone(),
                    link: LinkMethod::New,
                })
                .collect(),
            known: linked.iter().chain(others).cloned().collect(),
            has_work: true,
            ..Links::default()
        }
    }

    fn test(name: &str, status: TestStatus) -> TestCase {
        TestCase {
            suite: "s".into(),
            name: name.into(),
            status,
            file: None,
            line: None,
            message: None,
            criteria: vec![],
        }
    }

    fn passed(name: &str) -> TestCase {
        test(name, TestStatus::Passed)
    }

    fn run(outcome: Outcome, tests: Vec<TestCase>) -> CheckRun {
        let mut run: CheckRun = serde_json::from_value(serde_json::json!({
            "id": "unit", "program": "p", "args": [], "cwd": ".", "exit_code": 0,
            "duration_ms": 0, "status": "pass", "skip_reason": null, "result_files": [],
            "stdout_log": null, "stderr_log": null, "test_count": tests.len(),
            "outcome": outcome,
        }))
        .unwrap();
        run.kind = CheckKind::Test;
        run.tests = tests;
        run
    }

    struct Judged {
        results: Vec<CriterionResult>,
        findings: Vec<Finding>,
    }

    fn judge(links: &Links, tests: Vec<TestCase>) -> Judged {
        let checks = [run(Outcome::Pass, tests)];
        let results = pair(links, &checks);
        let findings = criteria_findings(links, &checks, &results, false);
        Judged { results, findings }
    }

    impl Judged {
        fn statuses(&self) -> Vec<CriterionStatus> {
            self.results.iter().map(|r| r.status).collect()
        }

        /// Without the note that every pass brings.
        fn keys(&self) -> Vec<&str> {
            let keys = self.findings.iter().map(|f| f.message_key.as_str());
            keys.filter(|k| *k != "note-empty-test-unsupported")
                .collect()
        }
    }

    const AC1: &[(&str, &str)] = &[("AC-001", "test")];
    const NONE: [&str; 0] = [];

    #[test]
    fn only_the_full_id_pairs() {
        let l = links(&[contract("new", AC1)], &[]);
        let tests = ["ac_001_x", "old::ac_001", "gone::ac_001", "new::ac_001_y"];
        let j = judge(&l, tests.map(passed).to_vec());
        assert_eq!(j.statuses(), [CriterionStatus::Passed]);
        let paired: Vec<&str> = j.results[0].tests.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(paired, ["new::ac_001_y"]);
        assert_eq!(j.results[0].tests[0].check_id, "unit");
        assert_eq!(j.keys(), NONE);
    }

    #[test]
    fn test_without_the_contract_is_a_near_miss() {
        let l = links(&[contract("new", AC1)], &[]);
        for test in ["ac_001_x", "gone::ac_001"] {
            let j = judge(&l, vec![passed(test)]);
            assert_eq!(j.statuses(), [CriterionStatus::Open]);
            assert_eq!(j.keys(), ["con-criterion-short-id"]);
            let f = &j.findings[0];
            assert_eq!(
                (f.rule_id.as_str(), f.effect),
                ("CORE-CON-006", Outcome::Undecidable)
            );
            assert_eq!(f.params["contract"], "new");
            assert_eq!(f.params["criterion"], "AC-001");
            assert_eq!(f.params["expected"], "new::AC-001");
            assert_eq!(f.params["test"], test);
            assert_eq!(f.raw_message.as_deref(), Some("does AC-001"));
        }
        // One that names another contract belongs there.
        let l = links(&[contract("new", AC1)], &[contract("old", AC1)]);
        let j = judge(&l, vec![passed("old::ac_001")]);
        assert_eq!(j.keys(), ["con-criterion-open"]);
    }

    #[test]
    fn property_value_pairs() {
        let l = links(&[contract("new", AC1)], &[contract("old", AC1)]);
        let mut t = passed("locks after five failures");
        t.criteria = vec!["new::AC-001".into()];
        assert_eq!(judge(&l, vec![t]).statuses(), [CriterionStatus::Passed]);
    }

    #[test]
    fn suite_names_do_not_pair() {
        let l = links(&[contract("new", AC1)], &[]);
        let mut t = passed("works");
        t.suite = "new::ac_001".into();
        assert_eq!(judge(&l, vec![t]).statuses(), [CriterionStatus::Open]);
    }

    #[test]
    fn one_failure_among_passes_is_failed() {
        let l = links(&[contract("new", AC1)], &[]);
        for bad in [TestStatus::Failed, TestStatus::Error] {
            let j = judge(
                &l,
                vec![passed("new::ac_001_a"), test("new::ac_001_b", bad)],
            );
            assert_eq!(j.statuses(), [CriterionStatus::Failed]);
            assert_eq!(j.results[0].tests.len(), 2);
            // The failing test itself is already a violation.
            assert_eq!(j.keys(), NONE);
        }
    }

    #[test]
    fn skipped_only_is_open() {
        let l = links(&[contract("new", AC1)], &[]);
        let j = judge(&l, vec![test("new::ac_001", TestStatus::Skipped)]);
        assert_eq!(j.statuses(), [CriterionStatus::Open]);
        assert_eq!(j.keys(), ["con-criterion-open"]);
        assert_eq!(j.findings[0].params["expected"], "new::AC-001");
        let j = judge(
            &l,
            vec![
                test("new::ac_001", TestStatus::Skipped),
                passed("new::ac_001_b"),
            ],
        );
        assert_eq!(j.statuses(), [CriterionStatus::Passed]);
    }

    #[test]
    fn no_findings_without_work() {
        let l = Links {
            has_work: false,
            ..links(
                &[contract("new", &[("AC-1", "test"), ("AC-2", "manual")])],
                &[],
            )
        };
        let j = judge(&l, vec![]);
        assert_eq!(
            j.statuses(),
            [CriterionStatus::Open, CriterionStatus::Manual]
        );
        assert!(j.findings.is_empty());
    }

    #[test]
    fn no_open_findings_when_a_test_check_broke() {
        let l = links(&[contract("new", AC1)], &[]);
        for (outcome, kind, expected) in [
            (Outcome::Error, CheckKind::Test, 0),
            (Outcome::Undecidable, CheckKind::Test, 0),
            (Outcome::Violation, CheckKind::Test, 1),
            (Outcome::Error, CheckKind::Lint, 1),
        ] {
            let mut check = run(outcome, vec![]);
            check.kind = kind;
            let checks = [check, run(Outcome::Pass, vec![passed("other")])];
            let results = pair(&l, &checks);
            assert_eq!(results[0].status, CriterionStatus::Open);
            let findings = criteria_findings(&l, &checks, &results, false);
            assert_eq!(findings.len(), expected, "{outcome:?} {kind:?}");
        }
    }

    #[test]
    fn manual_and_empty_test_notes() {
        let l = links(
            &[contract("new", &[("AC-1", "test"), ("AC-2", "manual")])],
            &[],
        );
        let j = judge(&l, vec![passed("new::ac_1"), passed("new::ac_2")]);
        assert_eq!(
            j.statuses(),
            [CriterionStatus::Passed, CriterionStatus::Manual]
        );
        let keys: Vec<&str> = j.findings.iter().map(|f| f.message_key.as_str()).collect();
        assert_eq!(
            keys,
            ["note-manual-criterion", "note-empty-test-unsupported"]
        );
        assert_eq!(j.findings[0].raw_message.as_deref(), Some("does AC-2"));
        assert!(j.findings.iter().all(|f| f.effect == Outcome::Pass));
    }

    /// Only the test that rein did not find might still cover the criterion.
    #[test]
    fn an_empty_test_is_named_beside_an_unlocated_one() {
        let l = links(&[contract("new", AC1)], &[]);
        let tests = ["new::ac_001_empty", "new::ac_001_generated"].map(passed);
        let mut results = pair(&l, &[run(Outcome::Pass, tests.to_vec())]);
        let markers = Markers {
            test_files: vec![],
            assertion: vec![LinePattern::parse("assert").unwrap()],
            skip: vec![],
            comment: vec![],
        };
        let markers = MarkerGroups {
            groups: vec![markers],
        };
        let source = Source {
            groups: vec![0],
            path: "t".into(),
            readings: vec!["fn ac_001_empty() {}".into()],
        };
        let names = tests.iter().map(|t| t.name.clone()).collect();
        let mut sources = TestSources::new(&[source], &names, &markers);
        let findings = reject_empty_tests(&l, &mut results, &mut sources);
        let found = findings.iter();
        let found: Vec<_> = found
            .map(|f| (f.message_key.as_str(), f.params["tests"].as_str()))
            .collect();
        assert_eq!(
            found,
            [
                ("note-empty-test-unlocated", "new::ac_001_generated"),
                ("note-empty-test-beside", "new::ac_001_empty"),
            ]
        );
        assert_eq!(results[0].status, CriterionStatus::Passed);
    }
}
