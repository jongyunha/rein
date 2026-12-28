//! The schemas of the files that people write say the same as the parsers.

mod common;

use std::collections::BTreeSet;

use common::TestRepo;
use rein_core::config::{CONFIG_SCHEMA, Config};
use rein_core::contract::{CONTRACT_SCHEMA, Contract};
use rein_core::redteam::{REDTEAM_SCHEMA, check_expect};
use serde_json::Value;

/// Every table of rein.toml, each with every field that can stand beside the
/// others.
const CONFIG: &str = r#"
rein = "=0.1.0"
lang = "ko"
[redact]
env = ["TOKEN"]
[ownership]
human = ["db/**"]
[enforce]
server = true
[rules]
prefix = "APP"
[markers]
test_files = ["tests/**/*.py"]
assertion = ['\bassert\b']
skip = ['@skip']
comment = ["//", "/*…*/"]
[[check]]
id = "api:test"
program = "pytest"
args = ["--junitxml={junit_dir}/a.xml"]
cwd = "services/api"
when_changed = ["services/**"]
profile = ["fast", "full"]
kind = "test"
rule = "APP-DB-001"
timeout = "10m"
[check.results]
junit = "{junit_dir}/a.xml"
[check.exit]
pass = [0]
fail = [1]
error = [2]
undecided = [3]
[[check]]
id = "lint"
program = "ruff"
[check.results]
sarif = "{out_dir}/a.sarif"
[check.sarif]
rule_prefix = "RUFF"
fail_on = ["error"]
[[waiver]]
rule = "CORE-TEST-003"
check = "api:test"
tests = ['s :: a']
reason = "r"
expires = "2027-01-31"
approved_by = "lead"
"#;

const CONTRACT: &str = r#"
kind = "feature"
status = "active"
covers = ["src/**"]
[[criterion]]
id = "AC-001"
kind = "ensures"
text = "works"
verify = "test"
"#;

fn config(text: &str) -> Result<(), String> {
    let parsed = Config::from_toml_str(text).map(|_| ());
    parsed.map_err(|f| {
        if f.detail.is_some() {
            f.why()
        } else {
            f.message_key
        }
    })
}

fn expect(text: &str) -> Result<(), String> {
    check_expect(text).map_err(|e| e.to_string())
}

fn contract(text: &str) -> Result<(), String> {
    let parsed = Contract::parse("work", text.as_bytes(), b"words");
    parsed.map(|_| ()).map_err(|e| e.to_string())
}

const REDTEAM: &str = r#"
exit = 1
rules = ["CORE-TEST-003", "SH-TODO"]
profile = "full"
contract = "login"
repo = "fixtures/shell"
"#;

type Parser = fn(&str) -> Result<(), String>;

/// `text` with one thing replaced. What is replaced has to be there.
fn with(text: &str, old: &str, new: &str) -> String {
    assert!(text.contains(old), "no {old} in {text}");
    text.replacen(old, new, 1)
}

fn accepts(schema: &str, text: &str) -> bool {
    let schema = serde_json::from_str(schema).unwrap();
    let file: toml::Table = text.parse().unwrap_or_else(|e| panic!("{e}: {text}"));
    let file = serde_json::to_value(file).unwrap();
    jsonschema::draft202012::is_valid(&schema, &file)
}

/// What a parser knows, from its own complaint about a field it does not.
fn known_fields(parse: Parser, text: &str, table: &str) -> BTreeSet<String> {
    let wrong = match table {
        "" => format!("zzz = 1\n{text}"),
        table => with(text, &format!("{table}\n"), &format!("{table}\nzzz = 1\n")),
    };
    let error = parse(&wrong).unwrap_err();
    let (_, expected) = error.split_once(", expected ").expect(&error);
    let names = expected.split('`').skip(1).step_by(2);
    names.map(String::from).collect()
}

/// The values that a parser knows, from its complaint about `\"zzz\"`.
fn known_values(parse: Parser, text: &str, old: &str, new: &str) -> BTreeSet<String> {
    let error = parse(&with(text, old, new)).unwrap_err();
    let (_, expected) = error.split_once(", expected ").expect(&error);
    let names = expected.split('`').skip(1).step_by(2);
    names.map(String::from).collect()
}

mod rules {
    use super::*;

    #[test]
    fn ac_047_schemas_agree_with_the_parsers() {
        let configs: &[(&str, &str, bool)] = &[
            ("lang = \"ko\"\n", "", true),
            ("rein = \"=0.1.0\"\n", "", false),
            ("server = true", "server = \"yes\"", false),
            ("\"APP\"", "\"CORE\"", false),
            ("\"APP\"", "\"A\"", false),
            ("\"APP\"", "\"app\"", false),
            ("prefix = \"APP\"\n", "", false),
            ("\"db/**\"", "\"/db\"", false),
            ("\"db/**\"", "\"db/\"", false),
            ("\"db/**\"", "\"a/../b\"", false),
            ("\"db/**\"", "\"a**/b\"", false),
            ("\"db/**\"", "\"a/{b,c}\"", false),
            ("\"db/**\"", "\"**/.env*\"", true),
            ("\"db/**\"", "\"\"", false),
            ("\"tests/**/*.py\"", "", false),
            ("assertion = ['\\bassert\\b']\n", "", true),
            (
                "assertion = ['\\bassert\\b']\nskip = ['@skip']\n",
                "",
                false,
            ),
            (
                "assertion = ['\\bassert\\b']\nskip = ['@skip']\n",
                "skip = []\n",
                false,
            ),
            ("\"/*…*/\"", "\"/*…\"", false),
            ("\"/*…*/\"", "\"/* */\"", false),
            ("\"//\"", "\"<!--\"", false),
            ("\"//\"", "\"REM\"", true),
            ("\"api:test\"", "\"API\"", false),
            ("\"api:test\"", "\"a:b:c\"", false),
            ("program = \"pytest\"\n", "", false),
            ("program = \"pytest\"", "program = \" \"", false),
            ("cwd = \"services/api\"", "cwd = \"/tmp\"", false),
            ("cwd = \"services/api\"", "cwd = \"../x\"", false),
            ("cwd = \"services/api\"", "cwd = \".\"", true),
            ("cwd = \"services/api\"", "cwd = \"./..\"", false),
            ("cwd = \"services/api\"", "cwd = \".//./../x\"", false),
            ("cwd = \"services/api\"", "cwd = \"./x\"", true),
            ("profile = [\"fast\", \"full\"]", "profile = []", false),
            (
                "profile = [\"fast\", \"full\"]",
                "profile = [\"dev\"]",
                false,
            ),
            ("kind = \"test\"", "kind = \"tests\"", false),
            ("\"APP-DB-001\"", "\"db\"", false),
            ("\"10m\"", "\"10\"", false),
            ("\"10m\"", "\"0s\"", false),
            ("\"10m\"", "\"24h\"", true),
            ("\"10m\"", "\"25h\"", false),
            ("junit = \"{junit_dir}/a.xml\"", "", false),
            ("junit = \"", "test_results = \"", true),
            ("junit = \"", "test_results = \"b\"\njunit = \"", false),
            ("pass = [0]", "pass = []", false),
            ("pass = [0]\n", "", false),
            ("fail = [1]\nerror = [2]\n", "", true),
            ("rule_prefix = \"RUFF\"", "rule_prefix = \"REIN\"", false),
            ("rule_prefix = \"RUFF\"", "rule_prefix = \"ruff\"", false),
            ("fail_on = [\"error\"]", "fail_on = []", false),
            ("fail_on = [\"error\"]", "fail_on = [\"none\"]", false),
            (
                "[check.sarif]\nrule_prefix = \"RUFF\"\nfail_on = [\"error\"]\n",
                "",
                false,
            ),
            (
                "[check.results]\nsarif = \"{out_dir}/a.sarif\"\n",
                "",
                false,
            ),
            ("\"CORE-TEST-003\"", "\"CORE-TEST-002\"", true),
            ("\"CORE-TEST-003\"", "\"CORE-TEST-001\"", false),
            ("\"CORE-TEST-003\"", "\"CORE-ESC-001\"", false),
            ("tests = ['s :: a']", "tests = []", false),
            ("tests = ['s :: a']", "tests = ['a']", false),
            ("tests = ['s :: a']\n", "", false),
            ("check = \"api:test\"\n", "", false),
            ("reason = \"r\"", "reason = \" \"", false),
            ("reason = \"r\"", "reason = \"\\u0085\"", false),
            ("reason = \"r\"", "reason = \"\\uFEFF\"", false),
            ("reason = \"r\"", "reason = \"\\uFEFFr\"", true),
            ("program = \"pytest\"", "program = \"\\uFEFF\"", false),
            ("\"2027-01-31\"", "\"2027-1-31\"", false),
            ("approved_by = \"lead\"\n", "", false),
            (
                "rule = \"CORE-TEST-003\"\ncheck = \"api:test\"\ntests = ['s :: a']",
                "rule = \"CORE-ESC-001\"\ncheck = \"lint\"\nescapes = ['a.py :: RUFF-E1 0123456789ab#2']",
                true,
            ),
            (
                "rule = \"CORE-TEST-003\"\ncheck = \"api:test\"\ntests = ['s :: a']",
                "rule = \"CORE-ESC-002\"\nescapes = ['a.py :: skip 0123456789ab']",
                true,
            ),
            (
                "rule = \"CORE-TEST-003\"\ncheck = \"api:test\"\ntests = ['s :: a']",
                "rule = \"CORE-ESC-002\"\ncheck = \"lint\"\nescapes = ['a.py :: skip 0123456789ab']",
                false,
            ),
            (
                "rule = \"CORE-TEST-003\"\ncheck = \"api:test\"\ntests = ['s :: a']",
                "rule = \"CORE-ESC-002\"\nescapes = ['a.py :: skip 0123']",
                false,
            ),
            (
                "rule = \"CORE-TEST-003\"\ncheck = \"api:test\"\ntests = ['s :: a']",
                "rule = \"CORE-ESC-002\"\nescapes = ['a.py :: skip 0123456789ab#1']",
                false,
            ),
        ];
        let contracts: &[(&str, &str, bool)] = &[
            ("status = \"active\"\n", "", true),
            ("status = \"active\"", "status = \"open\"", false),
            ("kind = \"feature\"\n", "", false),
            ("covers = [\"src/**\"]\n", "", false),
            ("[\"src/**\"]", "[]", false),
            ("\"src/**\"", "\"src/\"", false),
            ("\"AC-001\"", "\"AC001\"", false),
            ("\"AC-001\"", "\"login_1\"", true),
            ("text = \"works\"", "text = \" \"", false),
            ("text = \"works\"", "text = \"\\uFEFF\"", false),
            ("text = \"works\"", "text = \"\\u0085\"", false),
            ("kind = \"ensures\"", "kind = \"must\"", false),
            ("verify = \"test\"", "verify = \"later\"", false),
            ("verify = \"test\"\n", "", true),
            (
                "[[criterion]]\nid = \"AC-001\"\nkind = \"ensures\"\ntext = \"works\"\nverify = \"test\"\n",
                "",
                false,
            ),
            (CONTRACT, "kind = \"chore\"\ncovers = [\"docs/**\"]\n", true),
        ];
        let config_tables = [
            ("", ""),
            ("check", "[[check]]"),
            ("results", "[check.results]"),
            ("exit", "[check.exit]"),
            ("sarif", "[check.sarif]"),
            ("redact", "[redact]"),
            ("ownership", "[ownership]"),
            ("enforce", "[enforce]"),
            ("rules", "[rules]"),
            ("markers", "[markers]"),
            ("waiver", "[[waiver]]"),
        ];
        type Case<'a> = (
            &'a str,
            &'a str,
            &'a str,
            Parser,
            &'a [(&'a str, &'a str, bool)],
            &'a [(&'a str, &'a str)],
        );
        let cases: [Case; 2] = [
            (
                "config",
                CONFIG_SCHEMA,
                CONFIG,
                config,
                configs,
                &config_tables,
            ),
            (
                "contract",
                CONTRACT_SCHEMA,
                CONTRACT,
                contract,
                contracts,
                &[("", ""), ("criterion", "[[criterion]]")],
            ),
        ];
        for (name, schema, good, parse, changes, tables) in cases {
            assert_eq!(parse(good), Ok(()));
            assert!(accepts(schema, good), "{name}");
            for (old, new, accepted) in changes {
                let text = with(good, old, new);
                assert_eq!(parse(&text).is_ok(), *accepted, "parser: {old} -> {new}");
                assert_eq!(accepts(schema, &text), *accepted, "schema: {old} -> {new}");
            }
            let shape: Value = serde_json::from_str(schema).unwrap();
            for (def, table) in tables {
                let place = if def.is_empty() {
                    &shape
                } else {
                    &shape["$defs"][def]
                };
                assert_eq!(place["additionalProperties"], false, "{name} {def}");
                let listed = place["properties"].as_object().unwrap().keys().cloned();
                let known = known_fields(parse, good, table);
                assert_eq!(listed.collect::<BTreeSet<_>>(), known, "{name} {def}");
            }
            let out = TestRepo::new().rein(&["schema", name]);
            assert_eq!(out.stdout, schema.as_bytes());
        }
    }

    #[test]
    fn schemas_list_every_value() {
        let check = "/$defs/check/properties";
        let criterion = "/$defs/criterion/properties";
        let configs = [
            (
                format!("{check}/profile/items"),
                "[\"fast\", \"full\"]",
                "[\"zzz\"]",
            ),
            (format!("{check}/kind"), "kind = \"test\"", "kind = \"zzz\""),
            (
                "/$defs/sarif/properties/fail_on/items".to_string(),
                "[\"error\"]",
                "[\"zzz\"]",
            ),
        ];
        let contracts = [
            ("/properties/status".to_string(), "\"active\"", "\"zzz\""),
            ("/properties/kind".to_string(), "\"feature\"", "\"zzz\""),
            (format!("{criterion}/kind"), "\"ensures\"", "\"zzz\""),
            (format!("{criterion}/verify"), "\"test\"", "\"zzz\""),
        ];
        type Field<'a> = (String, &'a str, &'a str);
        let cases: [(&str, &str, Parser, &[Field]); 2] = [
            (CONFIG_SCHEMA, CONFIG, config, &configs),
            (CONTRACT_SCHEMA, CONTRACT, contract, &contracts),
        ];
        for (schema, good, parse, fields) in cases {
            let schema: Value = serde_json::from_str(schema).unwrap();
            for (place, old, new) in fields {
                let field = schema.pointer(place).expect(place);
                let listed = field["enum"].as_array().unwrap().iter();
                let listed = listed.map(|v| v.as_str().unwrap().to_string());
                let known = known_values(parse, good, old, new);
                // SARIF has it, but nothing can fail on it.
                let known: BTreeSet<_> = known.into_iter().filter(|v| v != "none").collect();
                assert_eq!(listed.collect::<BTreeSet<_>>(), known, "{place}");
            }
        }
    }

    /// Editors do not find these; `rein check self` does.
    #[test]
    fn some_mistakes_are_beyond_a_schema() {
        for (old, new) in [
            ("id = \"lint\"", "id = \"api:test\""),
            // The waiver needs a check of this kind.
            ("kind = \"test\"\n", ""),
            ("check = \"api:test\"", "check = \"gone\""),
            ("\"APP\"", "\"RUFF\""),
            ("\"10m\"", "\"1441m\""),
            ("fail = [1]", "fail = [0]"),
            ("\"2027-01-31\"", "\"2027-02-30\""),
            ("'@skip'", "'('"),
            ("cwd = \"services/api\"", "cwd = \"a/../..\""),
            ("{junit_dir}/a.xml\"]", "{nowhere}/a.xml\"]"),
            ("\"=0.1.0\"", "\"newest\""),
        ] {
            let text = with(CONFIG, old, new);
            assert!(config(&text).is_err(), "{old} -> {new}");
            assert!(accepts(CONFIG_SCHEMA, &text), "{old} -> {new}");
        }
        let twice = format!("{CONTRACT}{}", &CONTRACT[CONTRACT.find("[[").unwrap()..]);
        assert!(contract(&twice).is_err());
        assert!(accepts(CONTRACT_SCHEMA, &twice));
    }
}

mod proving_ground {
    use super::*;

    #[test]
    fn ac_050_the_schema_of_a_case_agrees_with_the_parser() {
        let changes = [
            ("profile = \"full\"\n", "", true),
            ("contract = \"login\"\n", "", true),
            ("repo = \"fixtures/shell\"\n", "", true),
            ("exit = 1", "exit = 3", true),
            ("exit = 1", "exit = 0", false),
            ("exit = 1", "exit = 4", false),
            ("exit = 1", "exit = \"1\"", false),
            ("exit = 1\n", "", false),
            ("\"CORE-TEST-003\", \"SH-TODO\"", "", false),
            ("CORE-TEST-003", "CORE-NOTE-001", false),
            ("SH-TODO", "", false),
            ("SH-TODO", "SH TODO", false),
            ("\"login\"", "\"Login\"", false),
            ("fixtures/shell", "fixtures", true),
            ("fixtures/shell", "fixtures/.shell", true),
            ("fixtures/shell", "fixtures/../shell", false),
            ("fixtures/shell", "./shell", false),
            ("fixtures/shell", "/shell", false),
            ("fixtures/shell", "shell/", false),
            ("fixtures/shell", "", false),
        ];
        assert_eq!(check_expect(REDTEAM), Ok(()));
        for (old, new, accepted) in changes {
            let text = with(REDTEAM, old, new);
            assert_eq!(check_expect(&text).is_ok(), accepted, "{old} -> {new}");
            assert_eq!(accepts(REDTEAM_SCHEMA, &text), accepted, "{old} -> {new}");
        }
        let shape: Value = serde_json::from_str(REDTEAM_SCHEMA).unwrap();
        assert_eq!(shape["additionalProperties"], false);
        let listed = shape["properties"].as_object().unwrap().keys().cloned();
        let known = known_fields(expect, REDTEAM, "");
        assert_eq!(listed.collect::<BTreeSet<_>>(), known);
        let listed = shape["properties"]["profile"]["enum"].as_array().unwrap();
        let listed = listed.iter().map(|v| v.as_str().unwrap().to_string());
        let known = known_values(expect, REDTEAM, "\"full\"", "\"zzz\"");
        assert_eq!(listed.collect::<BTreeSet<_>>(), known);
        let out = TestRepo::new().rein(&["schema", "redteam"]);
        assert_eq!(out.stdout, REDTEAM_SCHEMA.as_bytes());
    }
}

mod scoped_markers {
    use super::*;

    #[test]
    fn ac_104_marker_typos_point_to_the_original_key() {
        for header in ["[markers]", "[[markers]]"] {
            let text =
                format!("rein = '=0.1.0'\n{header}\ntest_files = ['tests/**']\nasertion = ['x']\n");
            let error = config(&text).unwrap_err();
            assert!(error.contains("line 4, column 1"), "{error}");
            assert!(error.contains("asertion = ['x']"), "{error}");
        }
    }

    #[test]
    fn ac_101_schema_and_parser_agree_on_groups() {
        let groups = CONFIG.replace("[markers]", "[[markers]]");
        let two = format!("{groups}\n[[markers]]\ntest_files = ['web/**']\nskip = ['skip']\n");
        let empty = r#"rein = "=0.1.0"
markers = []
[[check]]
id = "lint"
program = "ruff"
"#;
        for (text, valid) in [
            (CONFIG, true),
            (&two, true),
            (&two.replace("skip = ['skip']", "skip = []"), false),
            (empty, false),
        ] {
            assert_eq!(config(text).is_ok(), valid);
            assert_eq!(accepts(CONFIG_SCHEMA, text), valid);
        }
    }
}
