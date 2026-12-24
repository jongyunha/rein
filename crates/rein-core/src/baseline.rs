//! `.rein/baseline/tests.json`: which tests each check ran when the
//! baseline was last updated, and which skipped ones were accepted.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::marker::PhantomData;

use serde::de::{Error, MapAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize};

use crate::junit::{TestCase, TestStatus};
use crate::outcome::{Detail, foreign, why, wrong_format};
use crate::text::visible;

pub const BASELINE_FILE: &str = ".rein/baseline/tests.json";
const FORMAT: &str = "rein-test-baseline";
const VERSION: u32 = 1;
pub(crate) const SEPARATOR: &str = " :: ";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Baseline {
    pub checks: BTreeMap<String, CheckTests>,
}

/// Test IDs of one check. No ID is in both sets.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CheckTests {
    /// Accepted debt: these may stay skipped.
    pub skipped: BTreeSet<String>,
    pub tests: BTreeSet<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    format: String,
    version: u32,
    #[serde(deserialize_with = "unique_checks")]
    checks: BTreeMap<String, CheckTests>,
}

/// A bad merge can leave a check in the file twice; taking either one would
/// silently forget the tests of the other.
pub(crate) fn unique_checks<'de, D, T>(deserializer: D) -> Result<BTreeMap<String, T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    struct Checks<T>(PhantomData<T>);
    impl<'de, T: Deserialize<'de>> Visitor<'de> for Checks<T> {
        type Value = BTreeMap<String, T>;

        fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
            f.write_str("a map of checks")
        }

        fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
            let mut checks = BTreeMap::new();
            while let Some((id, listed)) = map.next_entry::<String, T>()? {
                if checks.contains_key(&id) {
                    return Err(A::Error::custom(format!("check `{id}` is listed twice")));
                }
                checks.insert(id, listed);
            }
            Ok(checks)
        }
    }
    deserializer.deserialize_map(Checks(PhantomData))
}

impl Baseline {
    pub fn parse(bytes: &[u8]) -> Result<Baseline, Detail> {
        let file: File = serde_json::from_slice(bytes).map_err(foreign)?;
        if file.format != FORMAT || file.version != VERSION {
            return Err(wrong_format(
                (FORMAT, VERSION),
                (&file.format, file.version),
            ));
        }
        for (id, check) in &file.checks {
            if let Some(test) = check.tests.intersection(&check.skipped).next() {
                return Err(why("why-run-and-skipped")
                    .with("check", id)
                    .with("test", test));
            }
        }
        Ok(Baseline {
            checks: file.checks,
        })
    }

    /// One test per line, sorted, so that diffs and merges stay readable.
    pub fn to_bytes(&self) -> Vec<u8> {
        let file = File {
            format: FORMAT.to_string(),
            version: VERSION,
            checks: self.checks.clone(),
        };
        let mut bytes = serde_json::to_vec_pretty(&file).expect("strings serialize");
        bytes.push(b'\n');
        bytes
    }
}

/// One line, whatever the tool put into the names: lists of tests have one
/// per line, and people copy them into waivers.
pub fn test_id(test: &TestCase) -> String {
    visible(&format!("{}{SEPARATOR}{}", test.suite, test.name))
}

/// Everything after the first separator: a longer name matches less.
fn name_of(id: &str) -> &str {
    id.split_once(SEPARATOR).map_or(id, |(_, name)| name)
}

pub struct Moves {
    pub gone: BTreeSet<String>,
    pub new: BTreeSet<String>,
}

/// What differs between two sets of tests, without those that only changed
/// their suite. Each one that is gone accounts for one new namesake.
pub fn moves(old: &BTreeSet<String>, now: &BTreeSet<String>) -> Moves {
    let mut gone: BTreeMap<&str, Vec<&String>> = BTreeMap::new();
    for id in old.difference(now) {
        gone.entry(name_of(id)).or_default().push(id);
    }
    let mut new = BTreeSet::new();
    for id in now.difference(old) {
        match gone.get_mut(name_of(id)) {
            Some(namesakes) if !namesakes.is_empty() => {
                namesakes.remove(0);
            }
            _ => {
                new.insert(id.clone());
            }
        }
    }
    let gone = gone.into_values().flatten().cloned().collect();
    Moves { gone, new }
}

pub struct Updated {
    pub tests: CheckTests,
    /// Skipped tests that were not accepted as debt.
    pub refused: BTreeSet<String>,
}

impl CheckTests {
    pub fn of_run(tests: &[TestCase]) -> CheckTests {
        let (skipped, ran): (Vec<_>, Vec<_>) =
            tests.iter().partition(|t| t.status == TestStatus::Skipped);
        let skipped: BTreeSet<String> = skipped.into_iter().map(test_id).collect();
        let mut tests: BTreeSet<String> = ran.into_iter().map(test_id).collect();
        tests.retain(|id| !skipped.contains(id));
        CheckTests { skipped, tests }
    }

    pub fn contains(&self, id: &str) -> bool {
        self.tests.contains(id) || self.skipped.contains(id)
    }

    /// Skipped in `run`, but not accepted here. Accepted debt may move to
    /// another suite, unless it is still where it was.
    pub fn newly_skipped(&self, run: &CheckTests) -> BTreeSet<String> {
        let left = |id: &&String| !run.contains(id);
        let left = self.skipped.iter().filter(left).cloned().collect();
        let (known, unknown): (BTreeSet<String>, BTreeSet<String>) = run
            .skipped
            .iter()
            .cloned()
            .partition(|id| self.contains(id));
        let mut newly = moves(&left, &unknown).new;
        newly.extend(known.into_iter().filter(|id| self.tests.contains(id)));
        newly
    }

    /// The baseline after `run`. It never accepts more debt.
    pub fn updated(&self, run: &CheckTests) -> Updated {
        let refused = self.newly_skipped(run);
        let mut tests = run.tests.clone();
        // Still expected to run, so skipping them stays a violation.
        tests.extend(self.tests.intersection(&run.skipped).cloned());
        let skipped = run.skipped.difference(&refused).cloned().collect();
        Updated {
            tests: CheckTests { skipped, tests },
            refused,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::junit::TestStatus;

    const EXAMPLE: &str = r#"{
  "format": "rein-test-baseline",
  "version": 1,
  "checks": {
    "api:test": {
      "skipped": [],
      "tests": [
        "login :: locks after five failures"
      ]
    }
  }
}
"#;

    fn ids(list: &[&str]) -> BTreeSet<String> {
        list.iter().map(|id| id.to_string()).collect()
    }

    fn check(tests: &[&str], skipped: &[&str]) -> CheckTests {
        CheckTests {
            tests: ids(tests),
            skipped: ids(skipped),
        }
    }

    fn case(name: &str, status: TestStatus) -> TestCase {
        TestCase {
            suite: "s".to_string(),
            name: name.to_string(),
            status,
            file: None,
            line: None,
            message: None,
            criteria: vec![],
        }
    }

    #[test]
    fn round_trip_is_stable() {
        let mut baseline = Baseline::default();
        let tests = check(&["login :: locks after five failures"], &[]);
        baseline.checks.insert("api:test".to_string(), tests);
        assert_eq!(String::from_utf8(baseline.to_bytes()).unwrap(), EXAMPLE);
        assert_eq!(Baseline::parse(EXAMPLE.as_bytes()).unwrap(), baseline);
        let empty = Baseline::default();
        assert_eq!(Baseline::parse(&empty.to_bytes()).unwrap(), empty);
    }

    #[test]
    fn malformed_baselines_are_rejected() {
        let in_both = r#""skipped": ["login :: locks after five failures"]"#;
        let twice = r#""checks": { "api:test": { "skipped": [], "tests": [] },"#;
        let broken = [
            EXAMPLE.replace(r#""version": 1"#, r#""version": 2"#),
            EXAMPLE.replace("rein-test-baseline", "other"),
            EXAMPLE.replace(r#""version": 1,"#, r#""version": 1, "extra": 1,"#),
            EXAMPLE.replace(r#""skipped": [],"#, r#""skipped": [], "gone": [],"#),
            EXAMPLE.replace(r#""skipped": []"#, in_both),
            EXAMPLE.replace(r#""checks": {"#, twice),
            EXAMPLE.replace("      \"tests\"", "<<<<<<< HEAD\n      \"tests\""),
            String::new(),
        ];
        for text in broken {
            assert_ne!(text, EXAMPLE);
            assert!(Baseline::parse(text.as_bytes()).is_err(), "{text}");
        }
    }

    #[test]
    fn a_test_is_skipped_if_any_of_its_results_is() {
        use TestStatus::{Passed, Skipped};
        for order in [[Passed, Skipped], [Skipped, Passed]] {
            let run = CheckTests::of_run(&order.map(|status| case("x", status)));
            assert_eq!(run, check(&[], &["s :: x"]));
        }
    }

    #[test]
    fn failed_tests_did_run() {
        let run = [case("x", TestStatus::Failed), case("y", TestStatus::Error)];
        let run = CheckTests::of_run(&run);
        assert_eq!(run, check(&["s :: x", "s :: y"], &[]));
    }

    #[test]
    fn moved_tests_are_neither_gone_nor_new() {
        let found = moves(&ids(&["a :: x", "a :: y"]), &ids(&["b :: x", "a :: z"]));
        assert_eq!(found.gone, ids(&["a :: y"]));
        assert_eq!(found.new, ids(&["a :: z"]));
        let found = moves(&ids(&["a :: x"]), &ids(&["b :: x", "c :: x"]));
        assert_eq!(found.gone, ids(&[]));
        assert_eq!(found.new, ids(&["c :: x"]));
        // What stayed in place did not move.
        let found = moves(&ids(&["a :: x"]), &ids(&["a :: x", "b :: x"]));
        assert_eq!(found.new, ids(&["b :: x"]));
    }

    #[test]
    fn update_adds_and_drops_tests() {
        let old = check(&["s :: x", "s :: gone"], &["s :: dropped"]);
        let updated = old.updated(&check(&["s :: x", "s :: new"], &[]));
        assert_eq!(updated.tests, check(&["s :: new", "s :: x"], &[]));
        assert_eq!(updated.refused, ids(&[]));
    }

    #[test]
    fn update_never_adds_debt() {
        let old = check(&["s :: x"], &[]);
        let updated = old.updated(&check(&[], &["s :: x", "s :: y"]));
        assert_eq!(updated.tests, check(&["s :: x"], &[]));
        assert_eq!(updated.refused, ids(&["s :: x", "s :: y"]));

        let old = check(&[], &["a :: s"]);
        let updated = old.updated(&check(&["a :: s"], &[]));
        assert_eq!(updated.tests, check(&["a :: s"], &[]));
        let updated = old.updated(&check(&[], &["b :: s"]));
        assert_eq!(updated.tests, check(&[], &["b :: s"]));
        assert_eq!(updated.refused, ids(&[]));
    }

    #[test]
    fn a_revived_test_makes_no_room_for_its_namesake() {
        let old = check(&["b :: s"], &["a :: s"]);
        let run = check(&["a :: s"], &["b :: s"]);
        assert_eq!(old.newly_skipped(&run), ids(&["b :: s"]));
        let old = check(&[], &["a :: s"]);
        assert_eq!(old.newly_skipped(&run), ids(&["b :: s"]));
    }
}
