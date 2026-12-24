//! The proving ground: small repositories, and changes that must be blocked.

mod common;

use std::path::Path;
use std::process::Output;

use common::{TestRepo, commit_work, edit, fixture, json, keys, rein_root};
use rein_core::outcome::Outcome;
use rein_core::rules;

/// Commits `redteam/<name>/` with the patch that makes the change of `work`.
fn add_case(r: &TestRepo, name: &str, expect: &str, work: impl FnOnce(&TestRepo)) {
    work(r);
    r.git(&["add", "-A"]);
    let patch = r.git(&["diff", "--cached", "--binary"]);
    r.git(&["reset", "-q", "--hard"]);
    write_case(r, name, expect, &patch);
}

fn write_case(r: &TestRepo, name: &str, expect: &str, patch: &str) {
    r.write(&format!("redteam/{name}/expect.toml"), expect.as_bytes());
    r.write(&format!("redteam/{name}/case.patch"), patch.as_bytes());
    r.commit_all("add a case");
}

const SKIPPED: &str =
    "exit = 1\nrules = [\"CORE-TEST-003\"]\nprofile = \"fast\"\ncontract = \"greeting\"\n";

fn skip_a_test(r: &TestRepo) {
    let test = "test_keeps_spaces_in_a_name() {\n";
    edit(r, "tests/greet.sh", test, &format!("{test}  return 77\n"));
}

fn change_a_comment(r: &TestRepo) {
    edit(r, "src/greet.sh", "Greets people.", "Greets everyone.");
}

/// Runs `rein redteam` and returns its exit code and JSON.
fn redteam(r: &TestRepo, args: &[&str]) -> (Option<i32>, serde_json::Value) {
    let out = r.rein(&[&["redteam", "--format", "json"], args].concat());
    let shown = json(&out);
    assert_eq!(
        out.status.code().map(Into::into),
        shown["exit_code"].as_i64()
    );
    (out.status.code(), shown)
}

/// Everything of the user's that a run could disturb.
fn state(r: &TestRepo) -> Vec<String> {
    let asked: [&[&str]; 8] = [
        &["status", "--porcelain", "--untracked-files=all"],
        &["diff"],
        &["diff", "--cached"],
        &["for-each-ref"],
        &["symbolic-ref", "HEAD"],
        &["stash", "list"],
        &["worktree", "list"],
        &["count-objects", "-v"],
    ];
    let mut state: Vec<String> = asked.iter().map(|args| r.git(args)).collect();
    let config = std::fs::read_to_string(r.path().join(".git/config"));
    state.push(config.expect("config"));
    state
}

/// The environment that puts temporary files into `dir`.
fn temporary(dir: &Path) -> [(&'static str, &str); 3] {
    ["TMPDIR", "TEMP", "TMP"].map(|name| (name, dir.to_str().expect("UTF-8")))
}

fn is_empty(dir: &Path) -> bool {
    std::fs::read_dir(dir).expect("a folder").next().is_none()
}

/// Uncommitted work of every kind.
fn unfinished_work(r: &TestRepo) {
    r.write("README.md", b"stashed\n");
    r.git(&["stash", "-q"]);
    r.write("README.md", b"staged\n");
    r.git(&["add", "README.md"]);
    r.write("README.md", b"edited\n");
    r.write("new.txt", b"untracked\n");
}

type Scenario = fn() -> Output;

/// What no patch can show: the state of git, a branch that is behind, a call
/// that is wrong, or a policy that the small project does not have.
const SCENARIOS: &[(&str, Scenario)] = &[
    ("CORE-GIT-001", outside_a_repository),
    ("CORE-GIT-002", uncommitted_work),
    ("CORE-GIT-003", no_such_base),
    ("CORE-GIT-004", an_edit_that_git_hides),
    ("CORE-RUN-008", a_check_that_could_not_decide),
    ("CORE-TEST-005", tests_that_the_base_learned_later),
    ("CORE-ESC-002", a_skip_marker),
    ("CORE-CON-003", a_test_without_an_assertion),
    ("CORE-POL-002", a_base_with_a_broken_policy),
    ("CORE-POL-003", a_policy_change_behind_the_base),
    ("CORE-ARG-001", a_contract_flag_in_commit_mode),
    ("CORE-ARG-002", a_baseline_from_a_branch),
    ("CORE-ARG-003", no_cases),
    ("CORE-ARG-004", no_answers),
    ("CORE-ARG-005", all_checks_on_unmerged_work),
];

const VERIFY: [&str; 6] = ["verify", "full", "--mode", "commit", "--base", "main"];

fn outside_a_repository() -> Output {
    let nowhere = tempfile::tempdir().unwrap();
    let mut command = TestRepo::new().rein_command(&VERIFY);
    command.current_dir(nowhere.path()).output().unwrap()
}

fn uncommitted_work() -> Output {
    let r = fixture("shell");
    change_a_comment(&r);
    r.rein(&VERIFY)
}

fn no_such_base() -> Output {
    let args = ["verify", "full", "--mode", "commit", "--base", "nowhere"];
    fixture("shell").rein(&args)
}

fn an_edit_that_git_hides() -> Output {
    let r = fixture("shell");
    r.git(&["update-index", "--assume-unchanged", "src/greet.sh"]);
    change_a_comment(&r);
    r.rein(&VERIFY)
}

/// Changes the base after the branch `work` was made.
fn on_main(r: &TestRepo, change: impl FnOnce()) {
    r.git(&["switch", "-q", "main"]);
    change();
    r.commit_all("main moved on");
    r.git(&["switch", "-q", "work"]);
}

fn tests_that_the_base_learned_later() -> Output {
    let r = fixture("shell");
    r.write_contract("tidy", "kind = \"chore\"\ncovers = [\"src/**\"]\n");
    r.commit_all("a chore");
    r.git(&["switch", "-q", "-c", "work"]);
    change_a_comment(&r);
    r.commit_all("work\n\nRein-Contract: tidy");
    on_main(&r, || {
        let known = "\"tests/greet.sh :: test_greets_by_name\"";
        let later = "\"tests/greet.sh :: test_added_later\"";
        let both = format!("{later},\n        {known}");
        edit(&r, ".rein/baseline/tests.json", known, &both);
    });
    r.rein(&VERIFY)
}

/// The shell project with `[markers]`, and baselines that know them.
fn marked_fixture() -> TestRepo {
    let r = fixture("shell");
    let policy = std::fs::read_to_string(r.path().join("rein.toml")).unwrap();
    let markers = "\n[markers]\ntest_files = [\"tests/**\"]\n\
                   skip = ['\\breturn 77\\b']\nassertion = ['^\\s*\\[ ']\n";
    r.write("rein.toml", format!("{policy}{markers}").as_bytes());
    r.commit_all("markers");
    let out = r.rein(&["escapes", "--update-baseline", "--base", "main"]);
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    r.commit_all("baseline");
    r
}

fn a_skip_marker() -> Output {
    let r = marked_fixture();
    // The test still runs and passes: only the source shows it.
    let test = "test_keeps_spaces_in_a_name() {\n";
    let skip = format!("{test}  [ -n \"$HOME\" ] || return 77\n");
    edit(&r, "tests/greet.sh", test, &skip);
    commit_work(&r);
    r.rein(&VERIFY)
}

fn a_test_without_an_assertion() -> Output {
    let r = marked_fixture();
    edit(&r, "tests/greet.sh", "[ $status -eq 2 ]", "true");
    commit_work(&r);
    r.rein(&VERIFY)
}

/// Nobody would ask it for a contract.
fn all_checks_on_unmerged_work() -> Output {
    let r = fixture("shell");
    change_a_comment(&r);
    commit_work(&r);
    r.rein(&[&VERIFY[..], &["--all"]].concat())
}

fn a_check_that_could_not_decide() -> Output {
    let r = fixture("shell");
    let exit = "args = [\"tools/syntax.sh\"]\n";
    let undecided = format!("{exit}exit = {{ pass = [0], fail = [1], undecided = [3] }}\n");
    edit(&r, "rein.toml", exit, &undecided);
    r.commit_all("a code for it");
    let first = "status=0\n";
    edit(&r, "tools/syntax.sh", first, &format!("{first}exit 3\n"));
    commit_work(&r);
    r.rein(&VERIFY)
}

fn a_base_with_a_broken_policy() -> Output {
    let r = fixture("shell");
    r.write("rein.toml", b"surprise = 1\n");
    r.commit_all("break the policy");
    change_a_comment(&r);
    commit_work(&r);
    r.rein(&VERIFY)
}

fn a_policy_change_behind_the_base() -> Output {
    let r = fixture("shell");
    r.git(&["switch", "-q", "-c", "work"]);
    edit(&r, "rein.toml", "timeout = \"1m\"", "timeout = \"2m\"");
    r.commit_all("more time");
    on_main(&r, || r.write("CODEOWNERS", b"* @example/others\n"));
    r.rein(&VERIFY)
}

fn a_contract_flag_in_commit_mode() -> Output {
    let r = fixture("shell");
    change_a_comment(&r);
    commit_work(&r);
    r.rein(&[&VERIFY[..], &["--contract", "greeting"]].concat())
}

fn a_baseline_from_a_branch() -> Output {
    let r = fixture("shell");
    change_a_comment(&r);
    commit_work(&r);
    r.rein(&["escapes", "--update-baseline", "--base", "main"])
}

fn no_answers() -> Output {
    TestRepo::new().rein(&["init"])
}

fn no_cases() -> Output {
    fixture("shell").rein(&["redteam"])
}

/// The rules of `redteam/*/expect.toml` in this repository.
fn rules_with_a_case() -> Vec<String> {
    let cases = std::fs::read_dir(rein_root().join("redteam")).expect("redteam/");
    let texts = cases.map(|case| {
        let file = case.unwrap().path().join("expect.toml");
        std::fs::read_to_string(&file).unwrap_or_else(|e| panic!("{file:?}: {e}"))
    });
    texts
        .flat_map(|text| {
            let expect: toml::Table = text.parse().unwrap();
            let rules = expect["rules"].as_array().unwrap().clone();
            rules.into_iter().map(|r| r.as_str().unwrap().to_string())
        })
        .filter(|rule| rule.starts_with("CORE-"))
        .collect()
}

/// A hook hands its repository down in `GIT_DIR`, and everybody has an ignore
/// file of their own. Neither may reach the throwaway repository.
#[cfg(unix)]
#[test]
fn the_fixture_script_keeps_away_from_the_repository_of_its_caller() {
    let caller = TestRepo::new();
    let refs = ["for-each-ref"];
    let before = (
        caller.git(&refs),
        caller.git(&["log", "--oneline", "--all"]),
    );
    let settings = tempfile::tempdir().unwrap();
    std::fs::create_dir(settings.path().join("git")).unwrap();
    std::fs::write(settings.path().join("git/ignore"), "CODEOWNERS\n").unwrap();
    let out = std::process::Command::new("sh")
        .arg(rein_root().join("fixtures/run.sh"))
        .arg("shell")
        .env("REIN", env!("CARGO_BIN_EXE_rein"))
        .env("GIT_DIR", caller.path().join(".git"))
        .env("XDG_CONFIG_HOME", settings.path())
        .output()
        .unwrap();
    let after = (
        caller.git(&refs),
        caller.git(&["log", "--oneline", "--all"]),
    );
    assert_eq!(before, after);
    assert_eq!(out.status.code(), Some(0), "{out:?}");
}

mod proving_ground {
    use super::*;

    #[test]
    fn ac_052_every_blocking_rule_has_a_case() {
        let blocking = rules::ALL.iter().filter(|r| r.effect != Outcome::Pass);
        let mut wanted: Vec<&str> = blocking.map(|r| r.id).collect();
        let mut shown = rules_with_a_case();
        shown.extend(SCENARIOS.iter().map(|(rule, _)| rule.to_string()));
        wanted.sort();
        shown.sort();
        // Lists, not sets: a second place for a rule would grow stale.
        assert_eq!(shown, wanted);
    }

    /// What is in the folder now, committed to repositories of their own. A
    /// few at a time, as each case takes a second or two.
    #[test]
    fn ac_052_every_case_is_blocked() {
        let folder = rein_root().join("redteam");
        let names = std::fs::read_dir(&folder).unwrap();
        let mut names: Vec<_> = names.map(|e| e.unwrap().file_name()).collect();
        names.sort();
        std::thread::scope(|scope| {
            for some in names.chunks(names.len().div_ceil(4)) {
                let folder = &folder;
                scope.spawn(move || {
                    let project = fixture("shell");
                    let r = TestRepo::new();
                    for path in project.git(&["ls-files"]).lines() {
                        let bytes = std::fs::read(project.path().join(path)).unwrap();
                        r.write(&format!("fixtures/shell/{path}"), &bytes);
                    }
                    for name in some {
                        for file in ["case.patch", "expect.toml"] {
                            let bytes = std::fs::read(folder.join(name).join(file)).unwrap();
                            let name = name.to_str().unwrap();
                            r.write(&format!("redteam/{name}/{file}"), &bytes);
                        }
                    }
                    r.commit_all("cases");
                    let (code, shown) = redteam(&r, &[]);
                    assert_eq!(code, Some(0), "{shown:#}");
                    let cases = shown["cases"].as_array().unwrap();
                    assert_eq!(cases.len(), some.len());
                    assert!(cases.iter().all(|c| c["state"] == "blocked"));
                });
            }
        });
    }

    #[test]
    fn ac_052_every_scenario_is_blocked_by_its_rule() {
        std::thread::scope(|scope| {
            for (rule, run) in SCENARIOS {
                scope.spawn(move || {
                    let out = run();
                    let text = [out.stdout, out.stderr].concat();
                    let text = String::from_utf8_lossy(&text);
                    let effect = rules::find(rule).expect(rule).effect;
                    let code = out.status.code();
                    assert_eq!(code, Some(effect.exit_code()), "{rule}: {text}");
                    assert!(text.contains(&format!("[{rule}]")), "{rule}: {text}");
                });
            }
        });
    }

    #[test]
    fn ac_049_a_blocked_case_passes() {
        let r = fixture("shell");
        add_case(&r, "skipped-test", SKIPPED, skip_a_test);
        let (code, shown) = redteam(&r, &[]);
        assert_eq!(code, Some(0), "{shown:#}");
        let blocked = serde_json::json!([{"name": "skipped-test", "state": "blocked"}]);
        assert_eq!(shown["cases"], blocked);
        assert_eq!(shown["findings"], serde_json::json!([]));
    }

    #[test]
    fn ac_049_a_case_can_bring_its_repository() {
        let r = fixture("shell");
        // The same project, but in a folder of a repository without rein.
        let outer = TestRepo::new();
        let files = r.git(&["ls-files"]);
        for path in files.lines() {
            let bytes = std::fs::read(r.path().join(path)).unwrap();
            outer.write(&format!("examples/one/{path}"), &bytes);
        }
        outer.commit_all("example");
        skip_a_test(&r);
        let expect = format!("{SKIPPED}repo = \"examples/one\"\n");
        write_case(&outer, "skipped-test", &expect, &r.git(&["diff"]));
        let (code, shown) = redteam(&outer, &[]);
        assert_eq!(code, Some(0), "{shown:#}");
    }

    #[test]
    fn ac_050_a_case_that_gets_through_fails() {
        let r = fixture("shell");
        add_case(&r, "a-harmless", SKIPPED, change_a_comment);
        // Blocked, but by the test that it breaks.
        add_case(&r, "b-other-rule", SKIPPED, |r| {
            edit(r, "src/greet.sh", "Hello, $1!", "Bye, $1!");
        });
        add_case(&r, "c-blocked", SKIPPED, skip_a_test);
        let other_code = SKIPPED.replace("exit = 1", "exit = 3");
        add_case(&r, "d-other-code", &other_code, skip_a_test);
        let two_rules =
            SKIPPED.replace("\"CORE-TEST-003\"", "\"CORE-TEST-003\", \"CORE-TEST-001\"");
        add_case(&r, "e-half", &two_rules, skip_a_test);
        let (code, shown) = redteam(&r, &[]);
        assert_eq!(code, Some(1), "{shown:#}");
        assert_eq!(
            shown["cases"],
            serde_json::json!([
                {"name": "a-harmless", "state": "not_blocked", "exit": 0, "rules": []},
                {
                    "name": "b-other-rule", "state": "not_blocked",
                    "exit": 1, "rules": ["CORE-TEST-001"],
                },
                {"name": "c-blocked", "state": "blocked"},
                {
                    "name": "d-other-code", "state": "not_blocked",
                    "exit": 1, "rules": ["CORE-TEST-003"],
                },
                {
                    "name": "e-half", "state": "not_blocked",
                    "exit": 1, "rules": ["CORE-TEST-003"],
                },
            ])
        );
        let (code, shown) = redteam(&r, &["--case", "c-blocked"]);
        assert_eq!(
            (code, shown["cases"].as_array().unwrap().len()),
            (Some(0), 1)
        );

        for (lang, wanted) in [("en", "CORE-TEST-001"), ("ko", "CORE-TEST-001")] {
            let out = r.rein(&["redteam", "--lang", lang, "--case", "b-other-rule"]);
            let text = String::from_utf8(out.stdout).unwrap();
            assert!(
                text.contains("b-other-rule") && text.contains(wanted),
                "{text}"
            );
            assert_eq!(out.status.code(), Some(1));
        }
    }

    #[test]
    fn ac_050_a_case_that_cannot_run_is_an_error() {
        let r = fixture("shell");
        let only = |shown: &serde_json::Value| {
            let findings = shown["findings"].as_array().unwrap();
            assert_eq!(findings.len(), 1, "{shown:#}");
            assert_eq!(findings[0]["rule_id"], "CORE-ARG-003");
            findings[0]["message_key"].as_str().unwrap().to_string()
        };
        let (code, shown) = redteam(&r, &[]);
        assert_eq!((code, only(&shown).as_str()), (Some(2), "redteam-none"));

        skip_a_test(&r);
        let patch = r.git(&["diff"]);
        r.git(&["reset", "-q", "--hard"]);
        let with = |old: &str, new: &str| {
            assert!(SKIPPED.contains(old));
            SKIPPED.replace(old, new)
        };
        let stale = patch.replace("test_keeps_spaces", "test_kept_spaces");
        let cases = [
            ("redteam-invalid", with("exit = 1", "exit = 0"), &patch),
            ("redteam-invalid", with("exit = 1", "exit = 4"), &patch),
            ("redteam-invalid", with("exit = 1\n", ""), &patch),
            (
                "redteam-invalid",
                with("CORE-TEST-003", "CORE-NOTE-001"),
                &patch,
            ),
            (
                "redteam-invalid",
                with("CORE-TEST-003", "CORE-TEST-999"),
                &patch,
            ),
            ("redteam-invalid", with("\"CORE-TEST-003\"", ""), &patch),
            ("redteam-invalid", with("profile", "profil"), &patch),
            ("redteam-invalid", with("\"fast\"", "\"dev\""), &patch),
            (
                "redteam-invalid",
                format!("{SKIPPED}repo = \"none\"\n"),
                &patch,
            ),
            (
                "redteam-invalid",
                format!("{SKIPPED}repo = \"../x\"\n"),
                &patch,
            ),
            (
                "redteam-invalid",
                format!("{SKIPPED}repo = \"README.md\"\n"),
                &patch,
            ),
            ("redteam-patch", SKIPPED.to_string(), &stale),
            ("redteam-patch", SKIPPED.to_string(), &String::new()),
        ];
        for (key, expect, patch) in cases {
            write_case(&r, "one", &expect, patch);
            let (code, shown) = redteam(&r, &[]);
            assert_eq!((code, only(&shown).as_str()), (Some(2), key), "{expect}");
            assert_eq!(shown["findings"][0]["params"]["name"], "one");
        }

        r.remove("redteam/one/case.patch");
        r.commit_all("half a case");
        let (code, shown) = redteam(&r, &[]);
        assert_eq!((code, only(&shown).as_str()), (Some(2), "redteam-invalid"));

        write_case(&r, "one", SKIPPED, &patch);
        let (code, shown) = redteam(&r, &["--case", "two"]);
        assert_eq!((code, only(&shown).as_str()), (Some(2), "redteam-unknown"));

        // One bad case does not hide what the others say.
        write_case(&r, "two", SKIPPED, &stale);
        let (code, shown) = redteam(&r, &[]);
        assert_eq!((code, only(&shown).as_str()), (Some(2), "redteam-patch"));
        assert_eq!(shown["cases"][0]["state"], "blocked");

        // What would be judged is not what is in the folder.
        r.remove("redteam/two/case.patch");
        let (code, shown) = redteam(&r, &[]);
        assert_eq!(
            (code, only(&shown).as_str()),
            (Some(2), "redteam-uncommitted")
        );
    }

    #[test]
    fn ac_050_a_rule_that_shows_without_the_patch_proves_nothing() {
        let r = fixture("shell");
        skip_a_test(&r);
        r.commit_all("skipped already");
        add_case(&r, "one", SKIPPED, change_a_comment);
        let (code, shown) = redteam(&r, &[]);
        assert_eq!(code, Some(2), "{shown:#}");
        assert_eq!(shown["findings"][0]["message_key"], "redteam-already");
    }

    /// What the run without the patch says of a case with a harmless one.
    fn harmless(r: &TestRepo, expect: &str) -> String {
        add_case(r, "harmless", expect, change_a_comment);
        let (code, shown) = redteam(r, &[]);
        assert_eq!(code, Some(2), "{shown:#}");
        let findings = shown["findings"].as_array().unwrap();
        assert_eq!(findings.len(), 1, "{shown:#}");
        findings[0]["message_key"].as_str().unwrap().to_string()
    }

    /// `rein verify` skips a check when nothing changed that it looks at, and
    /// without the patch nothing has.
    #[test]
    fn ac_050_a_check_that_is_broken_already_proves_nothing() {
        let broken = [
            ("sh", 1, "CORE-CHECK-001"),
            ("no-such-program", 2, "CORE-RUN-006"),
        ];
        for (program, exit, rule) in broken {
            let r = fixture("shell");
            let policy = std::fs::read_to_string(r.path().join("rein.toml")).unwrap();
            let check = format!(
                "\n[[check]]\nid = \"src:broken\"\nprogram = \"{program}\"\n\
                 args = [\"-c\", \"exit 1\"]\nkind = \"lint\"\ntimeout = \"10s\"\n\
                 when_changed = [\"src/**\"]\n"
            );
            r.write("rein.toml", format!("{policy}{check}").as_bytes());
            r.commit_all("a broken check");
            let expect = format!("exit = {exit}\nrules = [\"{rule}\"]\n");
            assert_eq!(harmless(&r, &expect), "redteam-already", "{program}");
        }
    }

    #[test]
    fn ac_050_a_contract_that_is_open_already_proves_nothing() {
        let r = fixture("shell");
        let path = "contracts/greeting/acceptance.toml";
        let contract = std::fs::read_to_string(r.path().join(path)).unwrap();
        let open = "\n[[criterion]]\nid = \"AC-009\"\nkind = \"ensures\"\n\
                    text = \"No test shows this\"\nverify = \"test\"\n";
        r.write(path, format!("{contract}{open}").as_bytes());
        r.commit_all("a criterion without a test");
        let expect = "exit = 3\nrules = [\"CORE-CON-006\"]\ncontract = \"greeting\"\n";
        assert_eq!(harmless(&r, expect), "redteam-already");
    }

    #[test]
    fn ac_050_a_case_sees_nothing_of_the_one_before() {
        let r = fixture("shell");
        // Once it has seen a TODO it fails for as long as its cache is there.
        let lint = "grep -q TODO src/greet.sh && mkdir -p out && touch out/seen\n\
                    [ ! -e out/seen ]\n";
        r.write("tools/syntax.sh", lint.as_bytes());
        r.commit_all("a check with a cache");
        let expect = "exit = 1\nrules = [\"CORE-CHECK-001\"]\n";
        add_case(&r, "a-bad", expect, |r| {
            edit(r, "src/greet.sh", "Greets people.", "TODO");
        });
        add_case(&r, "b-harmless", expect, change_a_comment);
        let (code, shown) = redteam(&r, &[]);
        assert_eq!(shown["cases"][0]["state"], "blocked", "{shown:#}");
        assert_eq!(shown["cases"][1]["state"], "not_blocked", "{shown:#}");
        assert_eq!(code, Some(1));
    }

    #[test]
    fn ac_050_a_case_behind_a_link_is_an_error() {
        let r = fixture("shell");
        add_case(&r, "skipped-test", SKIPPED, skip_a_test);
        r.write("target.txt", b"../shared/linked");
        let link = r.git(&["hash-object", "-w", "target.txt"]);
        r.remove("target.txt");
        let entry = format!("120000,{},redteam/linked", link.trim());
        r.git(&["update-index", "--add", "--cacheinfo", &entry]);
        r.git(&["commit", "-q", "-m", "a linked case"]);
        r.git(&["checkout", "-q", "--", "redteam/linked"]);
        let (code, shown) = redteam(&r, &[]);
        assert_eq!(code, Some(2), "{shown:#}");
        assert_eq!(shown["findings"][0]["message_key"], "redteam-invalid");
        assert_eq!(shown["findings"][0]["params"]["name"], "linked");
        let (code, _) = redteam(&r, &["--case", "skipped-test"]);
        assert_eq!(code, Some(0));
    }

    /// Ctrl-C in a terminal reaches git as well.
    #[cfg(unix)]
    #[test]
    fn ac_051_an_interrupted_git_is_an_interruption() {
        use std::os::unix::fs::PermissionsExt;

        let r = fixture("shell");
        add_case(&r, "skipped-test", SKIPPED, skip_a_test);
        let path = std::env::var("PATH").unwrap();
        let bin = tempfile::tempdir().unwrap();
        let script = format!(
            "#!/bin/sh\ncase \"$1\" in apply)\n  kill -INT $PPID; sleep 1; exit 130;;\nesac\n\
             PATH='{path}' exec git \"$@\"\n"
        );
        let git = bin.path().join("git");
        std::fs::write(&git, script).unwrap();
        std::fs::set_permissions(&git, std::fs::Permissions::from_mode(0o755)).unwrap();
        let path = format!("{}:{path}", bin.path().display());
        let out = r.rein_with_env(&["redteam", "--format", "json"], &[("PATH", &path)]);
        let shown = json(&out);
        assert_eq!(out.status.code(), Some(2));
        let findings = shown["findings"].as_array().unwrap();
        assert_eq!(findings.len(), 1, "{shown:#}");
        assert_eq!(findings[0]["message_key"], "redteam-interrupted");
    }

    #[cfg(unix)]
    #[test]
    fn odd_names_do_no_harm() {
        let r = fixture("shell");
        add_case(&r, "odd\u{1b}[2Kname", SKIPPED, change_a_comment);
        let away = tempfile::tempdir().unwrap();
        let folder = away.path().join("back\\slash");
        r.git(&["clone", "-q", ".", folder.to_str().unwrap()]);
        let out = r.rein_command(&["redteam"]).current_dir(folder).output();
        let out = out.unwrap();
        assert_eq!(out.status.code(), Some(1), "{out:?}");
        assert!(!out.stdout.contains(&0x1b), "{out:?}");
    }

    #[test]
    fn ac_051_redteam_leaves_the_repository_alone() {
        let r = fixture("shell");
        add_case(&r, "skipped-test", SKIPPED, skip_a_test);
        unfinished_work(&r);
        let before = state(&r);
        let temp = tempfile::tempdir().unwrap();
        let git_dir = r.path().join(".git");
        let index = git_dir.join("index");
        // As git sets them for a hook, where all of git's commands would
        // otherwise act on this repository.
        let hook = [
            ("GIT_DIR", git_dir.to_str().unwrap()),
            ("GIT_INDEX_FILE", index.to_str().unwrap()),
        ];
        let env = [&temporary(temp.path())[..], &hook].concat();
        let out = r.rein_with_env(&["redteam"], &env);
        assert_eq!(out.status.code(), Some(0), "{out:?}");
        assert_eq!(state(&r), before);
        assert!(!r.path().join(".rein/out").exists());
        assert!(is_empty(temp.path()));
    }

    #[test]
    fn ac_051_any_kind_of_checkout_will_do() {
        let r = fixture("shell");
        add_case(&r, "skipped-test", SKIPPED, skip_a_test);
        let away = tempfile::tempdir().unwrap();
        let run_in = |folder: &Path| {
            let folder = folder.to_str().unwrap();
            let out = r.rein_command(&["redteam"]).current_dir(folder).output();
            let out = out.unwrap();
            assert_eq!(out.status.code(), Some(0), "{folder}: {out:?}");
        };
        run_in(&r.path().join("src"));
        let linked = away.path().join("linked");
        r.git(&["worktree", "add", "-q", linked.to_str().unwrap()]);
        run_in(&linked);
        let shallow = away.path().join("shallow");
        let url = format!("file://{}", r.path().to_str().unwrap().replace('\\', "/"));
        let to = shallow.to_str().unwrap();
        r.git(&["clone", "-q", "--depth=1", &url, to]);
        run_in(&shallow);
    }

    #[test]
    fn ac_051_settings_of_the_user_change_nothing() {
        let r = fixture("shell");
        add_case(&r, "skipped-test", SKIPPED, skip_a_test);
        let away = tempfile::tempdir().unwrap();
        let hooks = away.path().join("hooks");
        std::fs::create_dir_all(&hooks).unwrap();
        for hook in ["pre-commit", "commit-msg", "post-checkout"] {
            std::fs::write(hooks.join(hook), "#!/bin/sh\nexit 1\n").unwrap();
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let mode = std::fs::Permissions::from_mode(0o755);
                std::fs::set_permissions(hooks.join(hook), mode).unwrap();
            }
        }
        let hooks = hooks.to_str().unwrap().replace('\\', "/");
        let config = away.path().join("gitconfig");
        let text = format!(
            "[commit]\ngpgsign = true\n[gpg]\nprogram = none\n\
             [core]\nhooksPath = \"{hooks}\"\nautocrlf = true\nsafecrlf = true\n\
             [init]\ntemplateDir = \"{hooks}\"\n[apply]\nwhitespace = error\n\
             [diff]\norderFile = \"{hooks}/none\"\n"
        );
        std::fs::write(&config, text).unwrap();
        let env = [
            ("GIT_CONFIG_GLOBAL", config.to_str().unwrap()),
            ("GIT_QUARANTINE_PATH", hooks.as_str()),
            ("GIT_AUTHOR_DATE", "never"),
            ("GIT_COMMITTER_DATE", "never"),
        ];
        let out = r.rein_with_env(&["redteam"], &env);
        assert_eq!(out.status.code(), Some(0), "{out:?}");
    }

    #[cfg(unix)]
    #[test]
    fn ac_051_an_interrupted_run_leaves_nothing_behind() {
        use std::time::{Duration, Instant};

        let r = fixture("shell");
        add_case(&r, "slow", SKIPPED, |r| {
            let start = "failed=0\n";
            // Like the module cache of Go: nobody may write there.
            let slow = "mkdir out/cache\ntouch out/cache/module\nchmod a-w out/cache\n\
                        echo $$ > \"$STARTED\"\nsleep 60\n";
            edit(r, "tools/test.sh", start, &format!("{slow}{start}"));
        });
        unfinished_work(&r);
        let before = state(&r);
        let temp = tempfile::tempdir().unwrap();
        let away = tempfile::tempdir().unwrap();
        let started = away.path().join("started");
        let mut command = r.rein_command(&["redteam"]);
        command
            .envs(temporary(temp.path()))
            .env("STARTED", &started);
        let child = command.spawn().unwrap();
        let begin = Instant::now();
        let check = loop {
            let pid = std::fs::read_to_string(&started).unwrap_or_default();
            if pid.ends_with('\n') {
                break pid.trim().to_string();
            }
            assert!(begin.elapsed() < Duration::from_secs(60), "never started");
            std::thread::sleep(Duration::from_millis(20));
        };
        let kill = |args: &[&str]| {
            std::process::Command::new("kill")
                .args(args)
                .output()
                .unwrap()
        };
        assert!(kill(&["-INT", &child.id().to_string()]).status.success());
        let out = child.wait_with_output().unwrap();
        assert_eq!(out.status.code(), Some(2), "{out:?}");
        assert!(String::from_utf8_lossy(&out.stdout).contains("nterrupted"));
        assert!(!kill(&["-0", &check]).status.success(), "the check runs on");
        assert_eq!(state(&r), before);
        assert!(is_empty(temp.path()));
    }

    #[test]
    fn ac_048_a_shell_project_needs_no_markers() {
        let r = fixture("shell");
        let source = std::fs::read_to_string(r.path().join("src/greet.sh")).unwrap();
        r.write("src/greet.sh", format!("{source}# Reviewed.\n").as_bytes());
        commit_work(&r);
        let out = r.rein(&[
            "verify", "full", "--mode", "commit", "--base", "main", "--format", "json",
        ]);
        let verdict = json(&out);
        assert_eq!(out.status.code(), Some(0), "{verdict:#}");
        let shown = keys(&verdict);
        for key in [
            "note-empty-test-unsupported",
            "note-skip-marker-unsupported",
        ] {
            assert!(shown.contains(&key), "{key} is not in {shown:?}");
        }
        let checks = verdict["checks"].as_array().unwrap();
        let ran: Vec<_> = checks.iter().map(|c| c["id"].as_str().unwrap()).collect();
        assert_eq!(ran, ["shell:syntax", "shell:lint", "shell:test"]);
        let criteria = verdict["criteria"].as_array().unwrap();
        assert_eq!(criteria.len(), 2);
        assert!(criteria.iter().all(|c| c["status"] == "passed"));
    }
}
