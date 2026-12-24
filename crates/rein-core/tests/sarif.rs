use std::path::Path;

use rein_core::sarif::{Level, PathBase, SarifReport, SarifResult, parse_sarif};
use serde_json::{Value, json};

fn parse_in(root: &Path, cwd: &Path, log: &Value) -> Result<SarifReport, String> {
    parse_sarif(log.to_string().as_bytes(), &PathBase { root, cwd }).map_err(|e| e.to_string())
}

fn try_parse(log: &Value) -> Result<SarifReport, String> {
    parse_in(Path::new("/repo"), Path::new("/repo"), log)
}

fn fixture(name: &str) -> SarifReport {
    let folder = env!("CARGO_MANIFEST_DIR");
    let bytes = std::fs::read(format!("{folder}/tests/fixtures/sarif/{name}.sarif")).unwrap();
    let root = Path::new("/repo");
    parse_sarif(&bytes, &PathBase { root, cwd: root }).unwrap()
}

/// A log of one run: `run` over an empty one.
fn log(run: Value) -> Value {
    let mut whole = json!({"tool": {"driver": {"name": "t"}}, "results": []});
    for (key, value) in run.as_object().unwrap() {
        whole[key] = value.clone();
    }
    json!({"version": "2.1.0", "runs": [whole]})
}

/// The only result of a run that has nothing but `result`.
fn one(result: Value) -> SarifResult {
    let mut report = try_parse(&log(json!({"results": [result]}))).unwrap();
    assert_eq!(report.results.len(), 1);
    report.results.remove(0)
}

fn brief(report: &SarifReport) -> Vec<(&str, Level, &str, u32, bool)> {
    let results = report.results.iter();
    results
        .map(|r| {
            let path = r.path.as_deref().unwrap();
            (
                r.rule.as_str(),
                r.level,
                path,
                r.line.unwrap(),
                r.suppressed,
            )
        })
        .collect()
}

#[test]
fn reads_what_real_tools_write() {
    use Level::{Error, Warning};
    // Leaves out what `# noqa` suppresses.
    let ruff = fixture("ruff");
    let a = "src/my app/a.py";
    let expected = [("F401", Error, a, 1, false), ("E711", Error, a, 6, false)];
    assert_eq!(brief(&ruff), expected);
    assert!(!ruff.knows_suppressions);
    let message = ruff.results[0].message.as_deref();
    assert_eq!(message, Some("`os` imported but unused"));
    // Only the suppressed result has `suppressions`, and no result a level.
    let semgrep = fixture("semgrep");
    let b = "src/b.py";
    let expected = [
        ("no-eval", Error, b, 2, false),
        ("no-eval", Error, b, 6, true),
    ];
    assert_eq!(brief(&semgrep), expected);
    assert!(semgrep.knows_suppressions);
    let eslint = fixture("eslint");
    let c = "src/c.js";
    let expected = [
        ("no-unused-vars", Warning, c, 1, false),
        ("no-undef", Error, c, 4, false),
        ("no-undef", Error, c, 3, true),
    ];
    assert_eq!(brief(&eslint), expected);
    assert!(eslint.knows_suppressions);
}

#[test]
fn levels_follow_the_standard() {
    let level = |result: Value, invocations: Value| {
        let rules = json!([
            {"id": "A", "defaultConfiguration": {"level": "error"}},
            {"id": "B"},
            {"id": "C", "defaultConfiguration": {"level": "note"}},
        ]);
        let more = json!([{"name": "x", "rules": [
            {"id": "X", "defaultConfiguration": {"level": "error"}}]}]);
        let tool = json!({"driver": {"name": "t", "rules": rules}, "extensions": more});
        let run = json!({"tool": tool, "invocations": invocations, "results": [result]});
        try_parse(&log(run)).unwrap().results[0].level
    };
    let overrides = json!([{"executionSuccessful": true, "ruleConfigurationOverrides": [
        {"descriptor": {"id": "A"}, "configuration": {"level": "note"}},
        {"descriptor": {"index": 1}, "configuration": {"level": "error"}},
    ]}]);
    for (result, expected) in [
        (json!({"ruleId": "A", "level": "note"}), Level::Note),
        (json!({"ruleId": "A"}), Level::Error),
        (json!({"ruleId": "A/sub"}), Level::Error),
        (json!({"ruleIndex": 2}), Level::Note),
        (json!({"rule": {"index": 0}}), Level::Error),
        (
            json!({"rule": {"index": 0, "toolComponent": {"index": 0}}}),
            Level::Error,
        ),
        (
            json!({"rule": {"id": "X", "toolComponent": {"name": "x"}}}),
            Level::Error,
        ),
        (json!({"ruleId": "B"}), Level::Warning),
        (json!({"ruleId": "unknown"}), Level::Warning),
        (json!({"ruleId": "A", "kind": "fail"}), Level::Error),
        (json!({"ruleId": "A", "kind": "pass"}), Level::None),
        (
            json!({"ruleId": "A", "kind": "review", "level": "error"}),
            Level::None,
        ),
    ] {
        assert_eq!(level(result.clone(), json!([])), expected, "{result}");
    }
    assert_eq!(
        level(json!({"ruleId": "A"}), overrides.clone()),
        Level::Note
    );
    assert_eq!(
        level(json!({"ruleId": "B"}), overrides.clone()),
        Level::Error
    );
    let explicit = json!({"ruleId": "A", "level": "warning"});
    assert_eq!(level(explicit, overrides), Level::Warning);
}

#[test]
fn rule_ids_come_from_three_places() {
    let rule = |result: Value| {
        let tool = json!({"driver": {"name": "t", "rules": [{"id": "A"}]}});
        let report = try_parse(&log(json!({"tool": tool, "results": [result]})));
        report.map(|r| r.results[0].rule.clone())
    };
    assert_eq!(rule(json!({"ruleId": "B", "ruleIndex": 0})).unwrap(), "B");
    assert_eq!(rule(json!({"rule": {"id": "C"}})).unwrap(), "C");
    assert_eq!(rule(json!({"ruleIndex": 0})).unwrap(), "A");
    for nameless in [json!({}), json!({"ruleIndex": -1}), json!({"ruleIndex": 7})] {
        let detail = rule(nameless).unwrap_err();
        assert!(detail.contains("rule"), "{detail}");
    }
    // Nobody has to name the rule of what is not a problem.
    let kind = json!({"kind": "pass"});
    assert!(
        try_parse(&log(json!({"results": [kind]})))
            .unwrap()
            .results
            .is_empty()
    );
}

#[test]
fn suppressed_unless_open_or_rejected() {
    let parse = |suppressions: Value| {
        let result = json!({"ruleId": "A", "suppressions": suppressions});
        let report = try_parse(&log(json!({"results": [result]}))).unwrap();
        (report.results[0].suppressed, report.knows_suppressions)
    };
    let with = |status: &str| json!({"kind": "external", "status": status});
    let plain = json!({"kind": "inSource"});
    assert_eq!(parse(Value::Null), (false, false));
    assert_eq!(parse(json!([])), (false, true));
    assert_eq!(parse(json!([plain])), (true, true));
    assert_eq!(parse(json!([with("accepted")])), (true, true));
    for open in ["underReview", "rejected"] {
        assert_eq!(parse(json!([plain, with(open)])), (false, true), "{open}");
    }
}

#[test]
fn a_run_without_results_is_not_clean() {
    let mut no_results = log(json!({}));
    no_results["runs"][0]
        .as_object_mut()
        .unwrap()
        .remove("results");
    let mut other_version = log(json!({}));
    other_version["version"] = json!("1.0.0");
    let failed = json!([{"executionSuccessful": true}, {"executionSuccessful": false}]);
    let elsewhere = json!({"results": [{"location": {"uri": "r.json"}, "itemCount": 3}]});
    for broken in [
        json!({"version": "2.1.0", "runs": []}),
        json!({"version": "2.1.0", "runs": null}),
        json!({"version": "2.1.0"}),
        json!({"runs": []}),
        no_results,
        log(json!({"results": null})),
        log(json!({"invocations": failed})),
        log(json!({"externalPropertyFileReferences": elsewhere})),
        other_version,
        json!([]),
    ] {
        assert!(try_parse(&broken).is_err(), "{broken}");
    }
    assert!(try_parse(&log(json!({}))).unwrap().results.is_empty());
    let marked = format!("\u{feff}{}", log(json!({})));
    let repo = Path::new("/repo");
    let base = PathBase {
        root: repo,
        cwd: repo,
    };
    assert!(parse_sarif(marked.as_bytes(), &base).is_ok());
    let half = &marked.as_bytes()[..marked.len() / 2];
    assert!(parse_sarif(half, &base).is_err());
}

#[test]
fn paths_are_relative_to_the_repository() {
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path();
    let cwd = root.join("svc");
    std::fs::create_dir_all(cwd.join("src")).unwrap();
    std::fs::write(cwd.join("src/a.py"), "x").unwrap();
    std::fs::write(root.join("top.py"), "x").unwrap();
    let encoded = root
        .to_string_lossy()
        .replace('\\', "/")
        .replace(' ', "%20");
    let slash = if encoded.starts_with('/') { "" } else { "/" };
    let absolute = |rel: &str| format!("file://{slash}{encoded}/{rel}");
    let bases = json!({
        "ROOT": {"uri": absolute("")},
        "SRC": {"uri": "svc/src/", "uriBaseId": "ROOT"},
        "LOOP": {"uri": "x/", "uriBaseId": "LOOP"},
        "OPEN": {"description": {"text": "not given"}},
    });
    let path = |location: Value| {
        let location = json!({"physicalLocation": {"artifactLocation": location}});
        let result = json!({"ruleId": "A", "locations": [location]});
        let artifacts = json!([{"location": {"uri": "top.py"}}]);
        let run = json!({"originalUriBaseIds": bases, "artifacts": artifacts, "results": [result]});
        let report = parse_in(root, &cwd, &log(run)).unwrap();
        report.results[0].path.clone().unwrap()
    };
    for (location, expected) in [
        (json!({"uri": absolute("svc/src/a.py")}), "svc/src/a.py"),
        (
            json!({"uri": absolute("a%20b/%ED%95%9C%EA%B8%80.py")}),
            "a b/한글.py",
        ),
        (
            json!({"uri": format!("{encoded}/svc/./x/../a.py")}),
            "svc/a.py",
        ),
        (json!({"uri": "src/a.py"}), "svc/src/a.py"),
        (json!({"uri": "src\\a.py"}), "svc/src/a.py"),
        (
            json!({"uri": "./src/a.py", "uriBaseId": "UNKNOWN"}),
            "svc/src/a.py",
        ),
        (
            json!({"uri": "src/a.py", "uriBaseId": "OPEN"}),
            "svc/src/a.py",
        ),
        (json!({"uri": "top.py"}), "top.py"),
        (json!({"uri": "../top.py"}), "top.py"),
        (json!({"uri": "gone.py"}), "svc/gone.py"),
        (json!({"uri": "a.py", "uriBaseId": "SRC"}), "svc/src/a.py"),
        (json!({"uri": "a.py", "uriBaseId": "ROOT"}), "a.py"),
        (json!({"uri": "a.py", "uriBaseId": "LOOP"}), "svc/a.py"),
        (json!({"index": 0}), "top.py"),
        (json!({"uri": "file:///elsewhere/a.py"}), "/elsewhere/a.py"),
        (
            json!({"uri": "https://example.com/a.py"}),
            "https://example.com/a.py",
        ),
        (json!({"uri": "100%.py"}), "svc/100%.py"),
    ] {
        assert_eq!(path(location.clone()), expected, "{location}");
    }
}

#[test]
fn windows_drives_are_the_same_drive() {
    let parse = |uri: &str| {
        let location = json!({"physicalLocation": {"artifactLocation": {"uri": uri}}});
        let run = json!({"results": [{"ruleId": "A", "locations": [location]}]});
        let root = Path::new("C:/repo");
        parse_in(root, root, &log(run))
            .unwrap()
            .results
            .remove(0)
            .path
    };
    for uri in [
        "file:///C:/repo/a.cs",
        "file:///c%3A/repo/a.cs",
        "C:\\repo\\a.cs",
    ] {
        assert_eq!(parse(uri).as_deref(), Some("a.cs"), "{uri}");
    }
    assert_eq!(
        parse("file:///D:/repo/a.cs").as_deref(),
        Some("D:/repo/a.cs")
    );
}

#[test]
fn messages_and_missing_places() {
    let result = one(json!({"ruleId": "A", "message": {"text": "plain"}}));
    assert_eq!(result.message.as_deref(), Some("plain"));
    assert_eq!((result.path, result.line), (None, None));
    let rules = json!([{"id": "A", "messageStrings": {"m": {"text": "no {0} in {1} {{x}}"}}}]);
    let run = json!({
        "tool": {"driver": {"name": "t", "rules": rules}},
        "results": [{"ruleId": "A", "message": {"id": "m", "arguments": ["b", "{0}"]}}],
    });
    let report = try_parse(&log(run)).unwrap();
    let message = report.results[0].message.as_deref();
    assert_eq!(message, Some("no b in {0} {x}"));
}

#[test]
fn results_that_are_gone_do_not_count() {
    let with = |state: &str| json!({"ruleId": state, "baselineState": state});
    let results = json!([with("absent"), with("unchanged"), with("new")]);
    let report = try_parse(&log(json!({"results": results}))).unwrap();
    let rules: Vec<&str> = report.results.iter().map(|r| r.rule.as_str()).collect();
    assert_eq!(rules, ["unchanged", "new"]);
}

#[test]
fn a_tool_that_reports_its_own_error_did_not_finish() {
    for key in [
        "toolExecutionNotifications",
        "toolConfigurationNotifications",
    ] {
        let run = |level: Value| {
            let note = json!({"level": level, "message": {"text": "syntax error, file skipped"}});
            try_parse(&log(
                json!({"invocations": [{"executionSuccessful": true, key: [note]}]}),
            ))
        };
        assert!(run(json!("error")).is_err(), "{key}");
        assert!(run(json!("warning")).is_ok(), "{key}");
    }
}

#[test]
fn a_rule_of_an_extension_is_not_looked_up_in_the_driver() {
    let rule = |id: &str, level: &str| json!({"id": id, "defaultConfiguration": {"level": level}});
    let tool = json!({
        "driver": {"name": "t", "rules": [rule("D", "note")]},
        "extensions": [{"name": "x", "rules": [rule("X", "error")]}],
    });
    let level = |component: Value| {
        let result = json!({"ruleId": "X", "ruleIndex": 0, "rule": {"toolComponent": component}});
        let run = json!({"tool": tool, "results": [result]});
        try_parse(&log(run)).unwrap().results[0].level
    };
    assert_eq!(level(json!({"index": 0})), Level::Error);
    // Unknown: the standard's default, not that of another rule.
    assert_eq!(level(json!({"name": "gone"})), Level::Warning);
}

#[test]
fn other_spellings_of_a_file_uri() {
    let path = |root: &str, uri: &str| {
        let place = json!({"physicalLocation": {"artifactLocation": {"uri": uri}}});
        let run = log(json!({"results": [{"ruleId": "A", "locations": [place]}]}));
        let root = Path::new(root);
        parse_in(root, root, &run).unwrap().results[0].path.clone()
    };
    assert_eq!(
        path("/repo", "file:/repo/src/a.py").as_deref(),
        Some("src/a.py")
    );
    assert_eq!(
        path("C:/repo", "file://C:/repo/a.cs").as_deref(),
        Some("a.cs")
    );
}

#[test]
fn an_unknown_kind_is_not_dropped() {
    let run = log(json!({"results": [{"ruleId": "A", "kind": "Fail", "level": "error"}]}));
    assert!(try_parse(&run).is_err());
}
