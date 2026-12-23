use rein_core::junit::{TestCase, TestStatus::*, executed_count, parse_junit};

fn fixture(name: &str) -> Vec<TestCase> {
    let path = format!(
        "{}/tests/fixtures/junit/{name}.xml",
        env!("CARGO_MANIFEST_DIR")
    );
    parse_junit(&std::fs::read(path).unwrap()).unwrap()
}

fn parse(xml: &str) -> Vec<TestCase> {
    parse_junit(xml.as_bytes()).unwrap()
}

#[test]
fn parses_nextest_fixture() {
    let t = fixture("nextest");
    let got: Vec<_> = t.iter().map(|c| (c.name.as_str(), c.status)).collect();
    assert_eq!(
        got,
        [
            ("adds", Passed),
            ("flaky", Passed),
            ("subtracts", Failed),
            ("mul", Passed)
        ]
    );
    assert_eq!(t[2].suite, "demo::api");
    assert_eq!(
        t[2].message.as_deref(),
        Some("thread 'subtracts' panicked at tests/api.rs:9:5")
    );
}

#[test]
fn parses_pytest_fixture() {
    let t = fixture("pytest");
    let got: Vec<_> = t.iter().map(|c| c.status).collect();
    assert_eq!(got, [Passed, Skipped, Error]);
    assert_eq!(t[0].suite, "tests.test_api.TestLogin");
    assert_eq!(t[0].name, "test_ok[a-1]");
    assert_eq!(
        (t[0].file.as_deref(), t[0].line),
        (Some("tests/test_api.py"), Some(12))
    );
    assert_eq!((t[2].file.as_deref(), t[2].line), (None, None));
    assert_eq!(
        t[2].message.as_deref(),
        Some("failed on setup with \"OSError\"")
    );
}

#[test]
fn parses_surefire_fixture() {
    let t = fixture("surefire");
    let got: Vec<_> = t.iter().map(|c| c.status).collect();
    assert_eq!(got, [Passed, Passed, Failed]);
    // No message attribute: the body is used.
    assert_eq!(
        t[2].message.as_deref(),
        Some("expected <true> but was <false>")
    );
}

#[test]
fn parses_jest_fixture() {
    let t = fixture("jest");
    let got: Vec<_> = t.iter().map(|c| c.status).collect();
    assert_eq!(got, [Passed, Passed, Skipped]);
    assert_eq!(t[1].name, "login form 잠금 안내");
}

#[test]
fn nested_suites_use_innermost_name() {
    let t = parse(
        r#"<testsuites><testsuite name="outer"><testsuite name="inner"><testcase name="a"/></testsuite><testcase name="b"/></testsuite></testsuites>"#,
    );
    let got: Vec<_> = t
        .iter()
        .map(|c| (c.suite.as_str(), c.name.as_str()))
        .collect();
    assert_eq!(got, [("inner", "a"), ("outer", "b")]);
}

#[test]
fn duplicate_testcase_keeps_last() {
    let t = parse(
        r#"<testsuite name="s"><testcase name="a"><failure/></testcase><testcase name="b"/><testcase name="a"/></testsuite>"#,
    );
    let got: Vec<_> = t.iter().map(|c| (c.name.as_str(), c.status)).collect();
    assert_eq!(got, [("a", Passed), ("b", Passed)]);
}

#[test]
fn rejects_malformed_and_foreign_roots() {
    for bad in [
        "",
        "   ",
        "<testsuite>",
        "<testsuite><testcase name=\"a\"></testsuite>",
        "<html/>",
        "<!DOCTYPE x [<!ENTITY e \"v\">]><testsuite/>",
        "<testsuite><testcase/></testsuite>",
        "<testsuite/><testsuite/>",
        "<testsuite/>trailing",
    ] {
        assert!(parse_junit(bad.as_bytes()).is_err(), "accepted {bad:?}");
    }
    assert!(parse_junit(b"<testsuite name=\"\xff\"/>").is_err());
    assert!(parse("\u{feff}<testsuite/>").is_empty());
}

#[test]
fn long_messages_are_cut_at_a_character_boundary() {
    let body = "가".repeat(3000);
    let t = parse(&format!(
        "<testsuite><testcase name=\"a\"><failure>{body}</failure></testcase></testsuite>"
    ));
    let m = t[0].message.as_deref().unwrap();
    assert!(m.len() <= 4096 && m.len() > 4000, "{}", m.len());
}

#[test]
fn executed_count_ignores_skipped() {
    let t = parse(
        r#"<testsuite><testcase name="a"/><testcase name="b"><skipped/></testcase><testcase name="c"><failure/></testcase></testsuite>"#,
    );
    assert_eq!(executed_count(&t), 2);
}

#[test]
fn same_name_in_another_suite_does_not_hide_a_failure() {
    let t = parse(
        r#"<testsuites><testsuite name="chrome"><testcase classname="Login" name="a"><failure/></testcase></testsuite><testsuite name="firefox"><testcase classname="Login" name="a"/></testsuite></testsuites>"#,
    );
    let got: Vec<_> = t.iter().map(|c| c.status).collect();
    assert_eq!(got, [Failed, Passed]);
}

#[test]
fn failure_outranks_other_outcomes_of_the_same_testcase() {
    let t = parse(
        r#"<testsuite><testcase name="a"><failure message="boom"/><skipped message="later"/></testcase><testcase name="b"><skipped/><error message="crash"/></testcase></testsuite>"#,
    );
    let got: Vec<_> = t.iter().map(|c| (c.status, c.message.as_deref())).collect();
    assert_eq!(got, [(Failed, Some("boom")), (Error, Some("crash"))]);
}

#[test]
fn suite_level_error_is_a_failed_test() {
    let t = parse(
        r#"<testsuite name="s" errors="1"><error message="collection failed"/><testcase name="a"/></testsuite>"#,
    );
    let bad: Vec<_> = t.iter().filter(|c| c.status == Error).collect();
    assert_eq!(bad.len(), 1);
    assert_eq!(bad[0].suite, "s");
    assert_eq!(bad[0].message.as_deref(), Some("collection failed"));
}

#[test]
fn counted_failures_without_a_failing_testcase_are_rejected() {
    for bad in [
        r#"<testsuite name="s" failures="1"><testcase name="a"/></testsuite>"#,
        r#"<testsuites errors="2"><testsuite><testcase name="a"/></testsuite></testsuites>"#,
        r#"<testsuites><testsuite failures="1"/><testsuite><testcase name="a"><failure/></testcase></testsuite></testsuites>"#,
    ] {
        assert!(parse_junit(bad.as_bytes()).is_err(), "accepted {bad}");
    }
    // A failed first attempt that was retried still explains the count.
    let t = parse(
        r#"<testsuites failures="1"><testsuite failures="1"><testcase name="a"><failure/></testcase><testcase name="a"/></testsuite></testsuites>"#,
    );
    assert_eq!(t[0].status, Passed);
}

#[test]
fn reads_criterion_properties_of_a_testcase() {
    let t = parse(
        r#"<testsuites><testsuite name="s">
        <properties><property name="rein-criterion" value="suite::AC-9"/></properties>
        <testcase name="a"><properties>
            <property name="rein_criterion" value="login::AC-001"/>
            <property name="Rein-Criterion" value="login::AC-002"></property>
            <property name="other" value="login::AC-003"/>
            <property name="rein-criterion"/>
        </properties></testcase>
        <testcase name="b"><failure message="m"/>
            <properties><property name="rein-criterion" value="x"/></properties>
        </testcase>
        <testcase name="c"/></testsuite></testsuites>"#,
    );
    assert_eq!(t[0].criteria, ["login::AC-001", "login::AC-002"]);
    assert_eq!((t[1].status, t[1].criteria.len()), (Failed, 1));
    assert!(t[2].criteria.is_empty());
}
