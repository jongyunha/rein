//! Core rule table. IDs never change meaning and are never reused.

use crate::outcome::Outcome;

#[derive(Debug, PartialEq, Eq)]
pub struct RuleDef {
    pub id: &'static str,
    pub effect: Outcome,
    pub message_keys: &'static [&'static str],
}

macro_rules! rule {
    ($name:ident, $id:literal, $effect:expr, [$($key:literal),+ $(,)?]) => {
        pub const $name: RuleDef = RuleDef {
            id: $id,
            effect: $effect,
            message_keys: &[$($key),+],
        };
    };
}

rule!(
    CFG_INVALID,
    "CORE-CFG-001",
    Outcome::Error,
    ["cfg-missing", "cfg-invalid", "cfg-no-required-check"]
);
rule!(
    CFG_VERSION,
    "CORE-CFG-002",
    Outcome::Error,
    ["cfg-version-unmet", "cfg-version-inexact-ci"]
);
rule!(
    CFG_RULES,
    "CORE-CFG-003",
    Outcome::Error,
    [
        "rules-invalid",
        "rules-missing",
        "rules-none",
        "rules-unknown-check",
        "rules-check-not-named",
        "rules-unlisted"
    ]
);
rule!(
    GIT_FAILED,
    "CORE-GIT-001",
    Outcome::Error,
    [
        "git-not-found",
        "git-not-a-repo",
        "git-elsewhere",
        "git-failed"
    ]
);
rule!(
    GIT_DIRTY,
    "CORE-GIT-002",
    Outcome::Error,
    ["git-dirty-commit-mode"]
);
rule!(
    GIT_NO_BASE,
    "CORE-GIT-003",
    Outcome::Error,
    ["git-base-not-found", "git-no-merge-base"]
);
rule!(
    GIT_HIDDEN,
    "CORE-GIT-004",
    Outcome::Error,
    ["git-hidden-paths"]
);
rule!(
    RUN_TOOL_ERROR,
    "CORE-RUN-001",
    Outcome::Error,
    [
        "run-tool-error",
        "run-spawn-failed",
        "run-stale-results-undeletable",
        "run-interrupted",
        "run-output-unwritable"
    ]
);
rule!(
    RUN_TIMEOUT,
    "CORE-RUN-002",
    Outcome::Undecidable,
    ["run-timeout"]
);
rule!(
    RUN_NO_RESULTS,
    "CORE-RUN-003",
    Outcome::Undecidable,
    ["run-results-missing", "run-results-invalid"]
);
rule!(
    RUN_ZERO_TESTS,
    "CORE-RUN-004",
    Outcome::Undecidable,
    ["run-zero-tests"]
);
rule!(
    RUN_SOURCE_CHANGED,
    "CORE-RUN-005",
    Outcome::Undecidable,
    ["run-source-changed"]
);
rule!(
    RUN_PROGRAM_NOT_FOUND,
    "CORE-RUN-006",
    Outcome::Error,
    ["run-program-not-found"]
);
rule!(
    MARKERS_NO_FILES,
    "CORE-RUN-007",
    Outcome::Undecidable,
    ["markers-no-files"]
);
rule!(
    RUN_UNDECIDED,
    "CORE-RUN-008",
    Outcome::Undecidable,
    ["run-undecided"]
);
rule!(
    CHECK_FAILED,
    "CORE-CHECK-001",
    Outcome::Violation,
    ["check-failed", "check-failed-below"]
);
// Findings show the ID that the tool uses; this one is for those left out.
rule!(
    SARIF_RESULT,
    "CORE-SARIF-001",
    Outcome::Violation,
    ["sarif-result", "sarif-more"]
);
rule!(
    TEST_FAILED,
    "CORE-TEST-001",
    Outcome::Violation,
    ["test-failed"]
);
rule!(
    TEST_GONE,
    "CORE-TEST-002",
    Outcome::Violation,
    ["test-gone", "test-gone-chore"]
);
rule!(
    TEST_SKIPPED,
    "CORE-TEST-003",
    Outcome::Violation,
    ["test-skipped"]
);
rule!(
    BASELINE_RAISED,
    "CORE-TEST-004",
    Outcome::Violation,
    ["test-baseline-raised"]
);
rule!(
    TEST_UNKNOWN,
    "CORE-TEST-005",
    Outcome::Undecidable,
    ["test-gone-unknown"]
);
rule!(
    ESC_SUPPRESSED,
    "CORE-ESC-001",
    Outcome::Violation,
    ["escape-suppressed"]
);
rule!(
    ESC_SKIP_MARKER,
    "CORE-ESC-002",
    Outcome::Violation,
    ["escape-skip-marker"]
);
rule!(
    ESC_RAISED,
    "CORE-ESC-003",
    Outcome::Violation,
    ["escape-baseline-raised"]
);
rule!(
    WAIVER_EXPIRED,
    "CORE-WVR-001",
    Outcome::Violation,
    ["waiver-expired"]
);
rule!(
    CON_UNCOVERED,
    "CORE-CON-001",
    Outcome::Violation,
    ["con-no-contract", "con-uncovered"]
);
rule!(
    CON_MERGED_MIXED,
    "CORE-CON-002",
    Outcome::Violation,
    ["con-merged-mixed"]
);
rule!(
    EMPTY_TEST,
    "CORE-CON-003",
    Outcome::Violation,
    ["con-empty-test"]
);
rule!(
    CON_INVALID,
    "CORE-CON-004",
    Outcome::Violation,
    ["con-invalid"]
);
rule!(
    CON_BAD_LINK,
    "CORE-CON-005",
    Outcome::Violation,
    ["con-link-unknown", "con-link-closed"]
);
rule!(
    CON_OPEN,
    "CORE-CON-006",
    Outcome::Undecidable,
    ["con-criterion-open", "con-criterion-short-id"]
);
rule!(POL_MIXED, "CORE-POL-001", Outcome::Violation, ["pol-mixed"]);
rule!(
    POL_BASE_BROKEN,
    "CORE-POL-002",
    Outcome::Error,
    ["pol-base-broken"]
);
rule!(
    POL_BEHIND,
    "CORE-POL-003",
    Outcome::Undecidable,
    ["pol-behind-base"]
);
rule!(
    POL_UNREADABLE,
    "CORE-POL-004",
    Outcome::Error,
    ["pol-file-unreadable", "pol-baseline-shallow"]
);
rule!(
    OWN_MISSING,
    "CORE-OWN-001",
    Outcome::Violation,
    [
        "own-no-codeowners",
        "own-no-codeowners-yet",
        "own-unowned",
        "own-unowned-yet"
    ]
);
rule!(
    OWN_INVALID,
    "CORE-OWN-002",
    Outcome::Error,
    ["own-codeowners-invalid"]
);
rule!(
    ARG_CONTRACT,
    "CORE-ARG-001",
    Outcome::Error,
    [
        "arg-contract-unknown",
        "arg-contract-closed",
        "arg-contract-commit-mode",
        "arg-contract-id",
        "arg-contract-exists",
        "arg-unknown-rule"
    ]
);
rule!(
    ARG_BASELINE,
    "CORE-ARG-002",
    Outcome::Error,
    [
        "arg-baseline-not-at-base",
        "arg-baseline-check-failed",
        "arg-baseline-no-tests",
        "arg-baseline-ignored",
        "arg-baseline-interrupted",
        "arg-baseline-unwritable"
    ]
);
rule!(
    ARG_REDTEAM,
    "CORE-ARG-003",
    Outcome::Error,
    [
        "redteam-none",
        "redteam-unknown",
        "redteam-uncommitted",
        "redteam-invalid",
        "redteam-patch",
        "redteam-already",
        "redteam-no-verdict",
        "redteam-interrupted",
        "redteam-leftover"
    ]
);
rule!(
    ARG_START,
    "CORE-ARG-004",
    Outcome::Error,
    [
        "start-answer-missing",
        "start-answer-none",
        "start-no-check",
        "start-no-commit",
        "start-command-empty",
        "start-command-quote",
        "start-command-shell",
        "start-results",
        "start-results-taken",
        "start-results-tracked",
        "start-not-ignored",
        "start-file-ignored",
        "start-baseline-incomplete",
        "start-enforce-owner",
        "start-owner",
        "start-hook-foreign",
        "start-hook-disabled",
        "start-hooks-off",
        "start-hook-no-base",
        "start-unwritable"
    ]
);
rule!(
    ARG_ALL,
    "CORE-ARG-005",
    Outcome::Error,
    ["arg-all-not-merged", "arg-all-changed"]
);
rule!(
    NOTE_VERSION_RANGE,
    "CORE-NOTE-001",
    Outcome::Pass,
    ["note-version-range"]
);
rule!(
    NOTE_CHORE,
    "CORE-NOTE-002",
    Outcome::Pass,
    ["note-chore-contract"]
);
rule!(
    NOTE_BROAD_COVERS,
    "CORE-NOTE-003",
    Outcome::Pass,
    ["note-broad-covers"]
);
rule!(
    NOTE_MANUAL,
    "CORE-NOTE-004",
    Outcome::Pass,
    ["note-manual-criterion"]
);
rule!(
    NOTE_EMPTY_TESTS,
    "CORE-NOTE-005",
    Outcome::Pass,
    [
        "note-empty-test-unsupported",
        "note-empty-test-unlocated",
        "note-empty-test-beside"
    ]
);
rule!(
    NOTE_BOOTSTRAP,
    "CORE-NOTE-006",
    Outcome::Pass,
    ["note-bootstrap"]
);
rule!(
    NOTE_POLICY_CHANGE,
    "CORE-NOTE-007",
    Outcome::Pass,
    ["note-policy-change"]
);
rule!(
    NOTE_HUMAN_REVIEW,
    "CORE-NOTE-008",
    Outcome::Pass,
    ["note-human-review"]
);
rule!(
    NOTE_NOT_ENFORCED,
    "CORE-NOTE-009",
    Outcome::Pass,
    ["note-not-enforced"]
);
rule!(
    NOTE_TESTS_GONE,
    "CORE-NOTE-010",
    Outcome::Pass,
    [
        "note-tests-gone",
        "note-tests-behind",
        "note-check-gone",
        "note-escape-source-gone"
    ]
);
rule!(
    NOTE_NO_BASELINE,
    "CORE-NOTE-011",
    Outcome::Pass,
    [
        "note-no-baseline",
        "note-no-escape-baseline",
        "note-no-baseline-yet",
        "note-no-escape-baseline-yet"
    ]
);
rule!(
    NOTE_BASELINE_OLD,
    "CORE-NOTE-012",
    Outcome::Pass,
    ["note-baseline-old", "note-baseline-old-yet"]
);
rule!(
    NOTE_BASELINE_CHANGE,
    "CORE-NOTE-013",
    Outcome::Pass,
    [
        "note-baseline-change",
        "note-escape-baseline-new",
        "note-escape-baseline-renamed",
        "note-escape-baseline-gone"
    ]
);
rule!(
    NOTE_DEBT,
    "CORE-NOTE-014",
    Outcome::Pass,
    ["note-debt", "note-waived"]
);
rule!(
    NOTE_SARIF_BELOW,
    "CORE-NOTE-015",
    Outcome::Pass,
    ["note-sarif-below"]
);
rule!(
    NOTE_ESC_UNSUPPORTED,
    "CORE-NOTE-016",
    Outcome::Pass,
    [
        "note-suppression-unsupported",
        "note-skip-marker-unsupported"
    ]
);
rule!(
    NOTE_ESC_EDITED,
    "CORE-NOTE-017",
    Outcome::Pass,
    ["note-escape-edited"]
);
rule!(
    NOTE_NOTHING_CHANGED,
    "CORE-NOTE-018",
    Outcome::Pass,
    ["note-nothing-changed"]
);
rule!(
    NOTE_WHOLE_TREE,
    "CORE-NOTE-019",
    Outcome::Pass,
    ["note-whole-tree"]
);

pub const ALL: &[&RuleDef] = &[
    &CFG_INVALID,
    &CFG_VERSION,
    &CFG_RULES,
    &GIT_FAILED,
    &GIT_DIRTY,
    &GIT_NO_BASE,
    &GIT_HIDDEN,
    &RUN_TOOL_ERROR,
    &RUN_TIMEOUT,
    &RUN_NO_RESULTS,
    &RUN_ZERO_TESTS,
    &RUN_SOURCE_CHANGED,
    &RUN_PROGRAM_NOT_FOUND,
    &MARKERS_NO_FILES,
    &RUN_UNDECIDED,
    &CHECK_FAILED,
    &SARIF_RESULT,
    &TEST_FAILED,
    &TEST_GONE,
    &TEST_SKIPPED,
    &BASELINE_RAISED,
    &TEST_UNKNOWN,
    &ESC_SUPPRESSED,
    &ESC_SKIP_MARKER,
    &ESC_RAISED,
    &WAIVER_EXPIRED,
    &CON_UNCOVERED,
    &CON_MERGED_MIXED,
    &EMPTY_TEST,
    &CON_INVALID,
    &CON_BAD_LINK,
    &CON_OPEN,
    &POL_MIXED,
    &POL_BASE_BROKEN,
    &POL_BEHIND,
    &POL_UNREADABLE,
    &OWN_MISSING,
    &OWN_INVALID,
    &ARG_CONTRACT,
    &ARG_BASELINE,
    &ARG_REDTEAM,
    &ARG_START,
    &ARG_ALL,
    &NOTE_VERSION_RANGE,
    &NOTE_CHORE,
    &NOTE_BROAD_COVERS,
    &NOTE_MANUAL,
    &NOTE_EMPTY_TESTS,
    &NOTE_BOOTSTRAP,
    &NOTE_POLICY_CHANGE,
    &NOTE_HUMAN_REVIEW,
    &NOTE_NOT_ENFORCED,
    &NOTE_TESTS_GONE,
    &NOTE_NO_BASELINE,
    &NOTE_BASELINE_OLD,
    &NOTE_BASELINE_CHANGE,
    &NOTE_DEBT,
    &NOTE_SARIF_BELOW,
    &NOTE_ESC_UNSUPPORTED,
    &NOTE_ESC_EDITED,
    &NOTE_NOTHING_CHANGED,
    &NOTE_WHOLE_TREE,
];

impl RuleDef {
    /// The key of its explanation in the catalogs. `part` is `title`, `why`
    /// or `fix`.
    pub fn text_key(&self, part: &str) -> String {
        format!("rule-{}-{part}", self.id.to_ascii_lowercase())
    }
}

/// Whatever the case of `id`.
pub fn find(id: &str) -> Option<&'static RuleDef> {
    ALL.iter().find(|r| r.id.eq_ignore_ascii_case(id)).copied()
}

pub fn all_message_keys() -> impl Iterator<Item = &'static str> {
    ALL.iter().flat_map(|r| r.message_keys.iter().copied())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn rule_ids_are_unique_and_well_formed() {
        let mut seen = BTreeSet::new();
        for rule in ALL {
            let parts: Vec<&str> = rule.id.split('-').collect();
            assert_eq!(parts.len(), 3, "{}", rule.id);
            assert_eq!(parts[0], "CORE", "{}", rule.id);
            assert!(
                !parts[1].is_empty() && parts[1].chars().all(|c| c.is_ascii_uppercase()),
                "{}",
                rule.id
            );
            assert!(
                parts[2].len() == 3 && parts[2].chars().all(|c| c.is_ascii_digit()),
                "{}",
                rule.id
            );
            assert!(seen.insert(rule.id), "duplicate {}", rule.id);
        }
        assert_eq!(ALL.len(), 62);
    }

    #[test]
    fn message_keys_are_unique() {
        let mut seen = BTreeSet::new();
        for key in all_message_keys() {
            assert!(seen.insert(key), "duplicate {key}");
        }
    }
}
