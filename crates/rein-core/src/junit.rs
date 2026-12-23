//! JUnit XML adapter: the report format, not the framework.
//!
//! Supported subset: `testsuites`/`testsuite` (nested), `testcase` with
//! `name`, `classname`, `file`, `line`, its `failure`, `error` and
//! `skipped` children, and its `rein-criterion` properties. Rerun and flaky elements never change a status.

use std::collections::HashMap;

use quick_xml::XmlVersion;
use quick_xml::events::{BytesStart, Event};
use quick_xml::reader::Reader;
use serde::{Deserialize, Serialize};

use crate::contract::normalize_id;

const MAX_MESSAGE_BYTES: usize = 4096;
const CRITERION_PROPERTY: &str = "rein-criterion";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TestStatus {
    Passed,
    Failed,
    Error,
    Skipped,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TestCase {
    pub suite: String,
    pub name: String,
    pub status: TestStatus,
    pub file: Option<String>,
    pub line: Option<u32>,
    pub message: Option<String>,
    /// Values of its `rein-criterion` properties, for tools whose test
    /// names cannot hold `<contract>::<criterion>`.
    pub criteria: Vec<String>,
}

#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub struct JunitError(pub String);

fn err(message: impl std::fmt::Display) -> JunitError {
    JunitError(message.to_string())
}

/// Passed, failed and errored tests; skipped tests did not run.
pub fn executed_count(tests: &[TestCase]) -> usize {
    tests
        .iter()
        .filter(|t| t.status != TestStatus::Skipped)
        .count()
}

#[derive(Default)]
struct Suite {
    name: String,
    /// Identifies this element; a name alone may repeat.
    id: usize,
    /// The element's own `failures`/`errors` counts say something failed.
    counts_failures: bool,
    /// A failing test was listed in it, retried or not.
    lists_failures: bool,
}

enum Node {
    Suite(Suite),
    Case(TestCase),
    /// `failure`/`error`/`skipped`: collects its text as the message.
    Outcome(String),
    /// The same directly in a suite: a failure outside any test.
    SuiteOutcome(TestCase, String),
    /// `properties` of a test: collects the criteria it names.
    Properties(Vec<String>),
    Ignored,
}

#[derive(Default)]
struct Parser {
    stack: Vec<Node>,
    /// With the id of the suite element, inside which a retry repeats a
    /// test. `None` for suite-level failures, which never repeat.
    cases: Vec<(Option<usize>, TestCase)>,
    suites: usize,
}

pub fn parse_junit(xml: &[u8]) -> Result<Vec<TestCase>, JunitError> {
    let text = std::str::from_utf8(xml).map_err(err)?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut reader = Reader::from_str(text);
    let mut parser = Parser::default();
    loop {
        match reader.read_event().map_err(err)? {
            Event::Start(e) => {
                let node = parser.open(&e)?;
                parser.stack.push(node);
            }
            Event::Empty(e) => {
                let node = parser.open(&e)?;
                parser.close(node)?;
            }
            Event::End(_) => {
                let node = parser.stack.pop();
                parser.close(node.ok_or_else(|| err("unexpected end tag"))?)?;
            }
            Event::Text(t) => parser.add_text(&t.xml10_content())?,
            Event::CData(t) => parser.add_text(&t.xml10_content())?,
            Event::GeneralRef(r) => {
                let resolved = match r.resolve_char_ref().map_err(err)? {
                    Some(c) => c.to_string(),
                    None => quick_xml::escape::unescape(&format!("&{};", r.xml10_content()))
                        .map_err(err)?
                        .into_owned(),
                };
                parser.add_text(&resolved)?;
            }
            Event::DocType(_) => return Err(err("DOCTYPE is not allowed")),
            Event::Eof => break,
            Event::Decl(_) | Event::PI(_) | Event::Comment(_) => {}
        }
    }
    if !parser.stack.is_empty() {
        return Err(err("unexpected end of file: unclosed element"));
    }
    if parser.suites == 0 {
        return Err(err("no testsuites or testsuite element"));
    }
    Ok(keep_last(parser.cases))
}

fn attr(e: &BytesStart, name: &str) -> Result<Option<String>, JunitError> {
    match e.try_get_attribute(name).map_err(err)? {
        None => Ok(None),
        Some(a) => Ok(Some(
            a.normalized_value(XmlVersion::Implicit1_0)
                .map_err(err)?
                .into_owned(),
        )),
    }
}

fn is_failing(status: TestStatus) -> bool {
    matches!(status, TestStatus::Failed | TestStatus::Error)
}

fn outcome_status(element: &str) -> TestStatus {
    match element {
        "failure" => TestStatus::Failed,
        "error" => TestStatus::Error,
        _ => TestStatus::Skipped,
    }
}

fn message_attr(e: &BytesStart) -> Result<Option<String>, JunitError> {
    let message = attr(e, "message")?.filter(|m| !m.trim().is_empty());
    Ok(message.map(|m| cut(&m)))
}

impl Parser {
    fn suite(&mut self, e: &BytesStart) -> Result<Node, JunitError> {
        let mut counts_failures = false;
        for name in ["failures", "errors"] {
            let count = attr(e, name)?.and_then(|n| n.trim().parse::<u64>().ok());
            counts_failures |= count.is_some_and(|n| n > 0);
        }
        self.suites += 1;
        Ok(Node::Suite(Suite {
            name: attr(e, "name")?.unwrap_or_default(),
            id: self.suites,
            counts_failures,
            lists_failures: false,
        }))
    }

    fn open(&mut self, e: &BytesStart) -> Result<Node, JunitError> {
        let name = e.name();
        let name: &str = name.as_ref();
        match (self.stack.last_mut(), name) {
            (None, _) if self.suites > 0 => Err(err("more than one root element")),
            (None, "testsuites" | "testsuite") => self.suite(e),
            (None, other) => Err(err(format!("root element is <{other}>, not a test suite"))),
            (Some(Node::Suite(_)), "testsuite") => self.suite(e),
            (Some(Node::Suite(suite)), "testcase") => Ok(Node::Case(TestCase {
                suite: match attr(e, "classname")? {
                    Some(classname) => classname,
                    None => suite.name.clone(),
                },
                name: attr(e, "name")?.ok_or_else(|| err("testcase without a name"))?,
                status: TestStatus::Passed,
                file: attr(e, "file")?,
                line: attr(e, "line")?.and_then(|l| l.trim().parse().ok()),
                message: None,
                criteria: vec![],
            })),
            (Some(Node::Suite(suite)), "failure" | "error") => {
                let case = TestCase {
                    suite: suite.name.clone(),
                    name: "(suite)".to_string(),
                    status: outcome_status(name),
                    file: None,
                    line: None,
                    message: message_attr(e)?,
                    criteria: vec![],
                };
                Ok(Node::SuiteOutcome(case, String::new()))
            }
            (Some(Node::Case(case)), "failure" | "error" | "skipped") => {
                let status = outcome_status(name);
                // Nothing written later may hide a failure.
                let outranks = case.status == TestStatus::Passed
                    || (is_failing(status) && !is_failing(case.status));
                if !outranks {
                    return Ok(Node::Ignored);
                }
                case.status = status;
                case.message = message_attr(e)?;
                Ok(Node::Outcome(String::new()))
            }
            (Some(Node::Case(_)), "properties") => Ok(Node::Properties(vec![])),
            (Some(Node::Properties(criteria)), "property") => {
                let name = attr(e, "name")?.unwrap_or_default();
                if normalize_id(&name) == CRITERION_PROPERTY {
                    criteria.extend(attr(e, "value")?);
                }
                Ok(Node::Ignored)
            }
            _ => Ok(Node::Ignored),
        }
    }

    /// Handles a finished element; its parent is on top of the stack.
    fn close(&mut self, node: Node) -> Result<(), JunitError> {
        let failed = match node {
            Node::Case(case) => {
                let failed = is_failing(case.status);
                let suite = match self.stack.last() {
                    Some(Node::Suite(suite)) => Some(suite.id),
                    _ => None,
                };
                self.cases.push((suite, case));
                failed
            }
            Node::SuiteOutcome(mut case, body) => {
                if case.message.is_none() && !body.trim().is_empty() {
                    case.message = Some(cut(body.trim()));
                }
                self.cases.push((None, case));
                true
            }
            Node::Outcome(body) => {
                if let Some(Node::Case(case)) = self.stack.last_mut()
                    && case.message.is_none()
                    && !body.trim().is_empty()
                {
                    case.message = Some(cut(body.trim()));
                }
                false
            }
            Node::Suite(suite) => {
                if suite.counts_failures && !suite.lists_failures {
                    return Err(err(format!(
                        "suite \"{}\" counts failures but lists no failing test",
                        suite.name
                    )));
                }
                suite.lists_failures
            }
            Node::Properties(criteria) => {
                if let Some(Node::Case(case)) = self.stack.last_mut() {
                    case.criteria.extend(criteria);
                }
                false
            }
            Node::Ignored => false,
        };
        if let (true, Some(Node::Suite(parent))) = (failed, self.stack.last_mut()) {
            parent.lists_failures = true;
        }
        Ok(())
    }

    fn add_text(&mut self, text: &str) -> Result<(), JunitError> {
        match self.stack.last_mut() {
            Some(Node::Outcome(body) | Node::SuiteOutcome(_, body)) => body.push_str(text),
            Some(_) => {}
            None if text.trim().is_empty() => {}
            None => return Err(err("text outside the root element")),
        }
        Ok(())
    }
}

pub(crate) fn cut(message: &str) -> String {
    let mut end = message.len().min(MAX_MESSAGE_BYTES);
    while !message.is_char_boundary(end) {
        end -= 1;
    }
    message[..end].to_string()
}

/// A retried test appears more than once in its group, such as a suite
/// element; its last result counts. The same name in another group is
/// another test, and one without a group never repeats.
pub(crate) fn keep_last(cases: Vec<(Option<usize>, TestCase)>) -> Vec<TestCase> {
    let mut index: HashMap<(usize, String, String), usize> = HashMap::new();
    let mut out: Vec<TestCase> = Vec::with_capacity(cases.len());
    for (suite, case) in cases {
        let key = suite.map(|id| (id, case.suite.clone(), case.name.clone()));
        if let Some(at) = key.as_ref().and_then(|k| index.get(k)) {
            out[*at] = case;
            continue;
        }
        if let Some(key) = key {
            index.insert(key, out.len());
        }
        out.push(case);
    }
    out
}
