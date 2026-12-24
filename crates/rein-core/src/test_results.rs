//! rein's own test results, for tools that cannot write JUnit XML:
//! `rein schema test-results`.

use std::collections::HashMap;
use std::num::NonZeroU32;

use serde::Deserialize;

use crate::junit::{TestCase, TestStatus, cut, keep_last};
use crate::outcome::{Detail, foreign, why, wrong_format};
use crate::text::is_blank;

pub const TEST_RESULTS_SCHEMA: &str = include_str!("../../../schemas/test-results.v1.json");
const FORMAT: &str = "rein-test-results";
const VERSION: u32 = 1;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    format: String,
    version: u32,
    tests: Vec<Test>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Test {
    suite: String,
    name: String,
    status: TestStatus,
    file: Option<String>,
    line: Option<NonZeroU32>,
    message: Option<String>,
    #[serde(default)]
    criteria: Vec<String>,
}

pub fn parse_test_results(json: &[u8]) -> Result<Vec<TestCase>, Detail> {
    let json = json.strip_prefix("\u{feff}".as_bytes()).unwrap_or(json);
    let file: File = serde_json::from_slice(json).map_err(foreign)?;
    if file.format != FORMAT || file.version != VERSION {
        return Err(wrong_format(
            (FORMAT, VERSION),
            (&file.format, file.version),
        ));
    }
    let mut sources: HashMap<String, usize> = HashMap::new();
    let mut cases = Vec::with_capacity(file.tests.len());
    for test in file.tests {
        if is_blank(&test.name) {
            return Err(why("why-test-without-name").with("suite", &test.suite));
        }
        let next = sources.len();
        // Without a file, nobody knows whether a namesake is a retry.
        let file = test.file.clone();
        let source = file.map(|file| *sources.entry(file).or_insert(next));
        let case = TestCase {
            suite: test.suite,
            name: test.name,
            status: test.status,
            file: test.file,
            line: test.line.map(NonZeroU32::get),
            message: test.message.map(|m| cut(&m)),
            criteria: test.criteria,
        };
        cases.push((source, case));
    }
    Ok(keep_last(cases))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(tests: &str) -> Result<Vec<TestCase>, String> {
        let text = format!(r#"{{"format": "{FORMAT}", "version": {VERSION}, "tests": [{tests}]}}"#);
        parse_test_results(text.as_bytes()).map_err(|e| e.to_string())
    }

    #[test]
    fn parses_every_status() {
        let tests = parse(
            r#"{"suite": "s", "name": "a", "status": "passed"},
               {"suite": "s", "name": "b", "status": "failed", "file": "t/b.lua", "line": 7,
                "message": "boom", "criteria": ["login::AC-001"]},
               {"suite": "", "name": "c", "status": "error", "file": null, "line": null},
               {"suite": "s", "name": "d", "status": "skipped"}"#,
        )
        .unwrap();
        let statuses: Vec<TestStatus> = tests.iter().map(|t| t.status).collect();
        use TestStatus::{Error, Failed, Passed, Skipped};
        assert_eq!(statuses, [Passed, Failed, Error, Skipped]);
        assert_eq!(
            tests[1],
            TestCase {
                suite: "s".into(),
                name: "b".into(),
                status: Failed,
                file: Some("t/b.lua".into()),
                line: Some(7),
                message: Some("boom".into()),
                criteria: vec!["login::AC-001".into()],
            }
        );
        assert_eq!(parse("").unwrap(), []);
        let with_mark =
            "\u{feff}{\"format\": \"rein-test-results\", \"version\": 1, \"tests\": []}";
        assert_eq!(parse_test_results(with_mark.as_bytes()).unwrap(), []);
    }

    #[test]
    fn rejects_other_formats() {
        let whole = [
            r#"{"format": "ctrf", "version": 1, "tests": []}"#,
            r#"{"format": "rein-test-results", "version": 2, "tests": []}"#,
            r#"{"format": "rein-test-results", "version": 1}"#,
            r#"{"format": "rein-test-results", "version": 1, "tests": [], "total": 1}"#,
            r#"{"format": "rein-test-results", "version": 1, "tests": ["#,
            r#"[]"#,
            "",
        ];
        for text in whole {
            assert!(parse_test_results(text.as_bytes()).is_err(), "{text}");
        }
        for test in [
            r#"{"suite": "s", "name": "a", "status": "ok"}"#,
            r#"{"suite": "s", "name": "a"}"#,
            r#"{"name": "a", "status": "passed"}"#,
            r#"{"suite": "s", "name": " ", "status": "passed"}"#,
            r#"{"suite": "s", "name": "a", "status": "passed", "line": 0}"#,
            r#"{"suite": "s", "name": "a", "status": "passed", "time": 1}"#,
        ] {
            assert!(parse(test).is_err(), "{test}");
        }
    }

    /// Like a retry in JUnit. A namesake in another file is another test,
    /// and its success must not hide a failure.
    #[test]
    fn the_last_result_of_a_test_counts() {
        let case = |file: &str, status: &str| {
            format!(r#"{{"suite": "s", "name": "a", "file": "{file}", "status": "{status}"}}"#)
        };
        let statuses = |cases: [String; 2]| -> Vec<TestStatus> {
            let tests = parse(&cases.join(",")).unwrap();
            tests.iter().map(|t| t.status).collect()
        };
        use TestStatus::{Failed, Passed};
        let retried = [case("x", "failed"), case("x", "passed")];
        assert_eq!(statuses(retried), [Passed]);
        let others = [case("x", "failed"), case("y", "passed")];
        assert_eq!(statuses(others), [Failed, Passed]);
    }

    /// Nobody knows whether they are the same test.
    #[test]
    fn namesakes_without_a_file_do_not_hide_each_other() {
        let case = |status: &str| format!(r#"{{"suite": "", "name": "a", "status": "{status}"}}"#);
        let tests = parse(&[case("failed"), case("passed")].join(",")).unwrap();
        assert_eq!(tests.len(), 2);
        assert_eq!(tests[0].status, TestStatus::Failed);
    }
}
