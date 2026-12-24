//! What rein says about itself, in both languages.

mod common;

mod two_languages {
    use std::collections::BTreeSet;
    use std::path::PathBuf;
    use std::process::Output;

    use clap::Command;
    use rein_cli::catalog::{Catalog, catalog_sources};
    use rein_cli::help;
    use rein_cli::lang::Lang;

    use super::common::TestRepo;

    const LANGS: [Lang; 2] = [Lang::En, Lang::Ko];

    /// Every command, as the words that call it. Also the hidden one: whoever
    /// finds it in a git hook asks what it is.
    fn commands() -> Vec<Vec<String>> {
        fn walk(command: &Command, path: &[String], found: &mut Vec<Vec<String>>) {
            found.push(path.to_vec());
            let children = command.get_subcommands();
            for child in children.filter(|c| c.get_name() != "help") {
                walk(
                    child,
                    &[path, &[child.get_name().to_string()]].concat(),
                    found,
                );
            }
        }
        let mut found = vec![];
        walk(&help::command(&Catalog::new(Lang::En)), &[], &mut found);
        found
    }

    fn rein(r: &TestRepo, lang: Lang, args: &[&str]) -> Output {
        r.rein(&[&["--lang", lang.tag()], args].concat())
    }

    fn text(bytes: &[u8]) -> String {
        String::from_utf8(bytes.to_vec())
            .unwrap()
            .replace("\r\n", "\n")
    }

    fn help_of(r: &TestRepo, lang: Lang, path: &[String], flag: &str) -> String {
        let mut args: Vec<&str> = path.iter().map(String::as_str).collect();
        args.push(flag);
        let out = rein(r, lang, &args);
        assert_eq!(
            out.status.code(),
            Some(0),
            "{path:?}: {}",
            text(&out.stderr)
        );
        assert!(out.stderr.is_empty());
        text(&out.stdout)
    }

    /// Commands, options and values, which are the same in every language.
    fn names(help: &str) -> BTreeSet<String> {
        let is_name =
            regex::Regex::new(r"--[a-z-]+|<[A-Z@_-]+>|^  [a-z-]+ |^ +- [a-z-]+:").unwrap();
        let lines = help.lines();
        let found =
            lines.flat_map(|line| is_name.find_iter(line).map(|m| m.as_str().trim().into()));
        found.collect()
    }

    fn is_korean(text: &str) -> bool {
        text.chars().any(|c| ('가'..='힣').contains(&c))
    }

    #[test]
    fn ac_063_help_is_in_both_languages() {
        let r = TestRepo::new();
        let all = commands();
        assert!(all.len() > 14, "{all:?}");
        for path in &all {
            let en = help_of(&r, Lang::En, path, "--help");
            let ko = help_of(&r, Lang::Ko, path, "--help");
            assert_eq!(names(&en), names(&ko), "{path:?}");
            assert!(!is_korean(&en), "{en}");
            assert!(
                !en.contains("help-") && !ko.contains("help-"),
                "{path:?}: {ko}"
            );
            // What clap would say by itself.
            for word in [
                "Usage",
                "Options",
                "Commands",
                "Arguments",
                "default",
                "Print",
                "possible",
            ] {
                assert!(!ko.contains(word), "{path:?} {word}: {ko}");
            }
            for line in ko.lines().filter(|line| line.starts_with("  ")) {
                assert!(is_korean(line), "{path:?}: {line}");
            }
            assert_eq!(en, help_of(&r, Lang::En, path, "-h"));
            assert_eq!(en, {
                let mut words: Vec<&str> = vec!["help"];
                words.extend(path.iter().map(String::as_str));
                text(&rein(&r, Lang::En, &words).stdout)
            });
        }
    }

    #[test]
    fn ac_063_no_help_text_is_left_over() {
        for lang in LANGS {
            let used = help::keys();
            let sources = catalog_sources(lang).concat();
            let keys = sources.lines().filter_map(|line| line.split_once(" = "));
            let keys: BTreeSet<String> = keys
                .map(|(key, _)| key.to_string())
                .filter(|key| key.starts_with("help-"))
                .collect();
            assert_eq!(keys, used);
        }
    }

    /// The call, and what the answer has to name.
    const WRONG: [(&[&str], &[&str]); 21] = [
        (&["verfy"], &["verfy", "verify"]),
        (&["verify"], &["<PROFILE>", "rein verify --help"]),
        (
            &["verify", "slow"],
            &["slow", "<PROFILE>", "dev, fast, full", "rein verify --help"],
        ),
        (&["verify", "fst"], &["fst", "fast"]),
        (&["verify", "fast", "--mod", "commit"], &["--mod", "--mode"]),
        (
            &["verify", "fast", "--mode"],
            &["--mode <MODE>", "worktree, commit"],
        ),
        (
            &["verify", "fast", "--mode", "x"],
            &["x", "--mode <MODE>", "worktree, commit"],
        ),
        (&["verify", "fast", "full"], &["full"]),
        (
            &["verify", "fast", "--base", "a", "--base", "b"],
            &["--base <REF>"],
        ),
        (&["contract"], &["new", "status"]),
        (
            &["contract", "x"],
            &["x", "new, status", "rein contract --help"],
        ),
        (&["render"], &["<PATH>"]),
        (&["schema", "--bogus"], &["--bogus", "rein schema --help"]),
        (&["--lnag", "ko", "verify"], &["--lnag", "--lang"]),
        (&["setup", "--format=yaml"], &["yaml", "human, json"]),
        (&[], &["verify, ", "contract", "rein --help"]),
        (
            &["contract", "new", "x", "--chore=yes"],
            &["--chore", "rein contract new --help"],
        ),
        (&["escapes", "--update-baseline=x"], &["--update-baseline"]),
        (&["verify", "--help=x"], &["--help"]),
        (&["help", "verify", "x"], &["x"]),
        // Not the hidden command, which is only for git.
        (&["hok"], &["hok", "verify, "]),
    ];

    #[test]
    fn ac_064_wrong_calls_are_explained_in_both_languages() {
        let r = TestRepo::new();
        for (args, named) in WRONG {
            for lang in LANGS {
                let out = rein(&r, lang, args);
                let said = text(&out.stderr);
                assert_eq!(out.status.code(), Some(2), "{args:?}: {said}");
                assert!(out.stdout.is_empty(), "{args:?}");
                assert_eq!(is_korean(&said), lang == Lang::Ko, "{args:?}: {said}");
                for name in named {
                    assert!(said.contains(name), "{args:?} {name}: {said}");
                }
                for word in ["error:", "tip:", "For more", "the argument", "hook"] {
                    assert!(!said.contains(word), "{args:?}: {said}");
                }
                assert!(!said.contains(": \n"), "{args:?}: {said}");
                // The text for what rein did not foresee.
                let unforeseen = ["This call is wrong", "잘못된 호출"];
                assert!(!unforeseen.iter().any(|t| said.contains(t)), "{said}");
            }
        }
    }

    /// The language is known although the rest of the call is wrong.
    #[test]
    fn the_language_of_a_wrong_call_is_found() {
        let r = TestRepo::new();
        let korean = |args: &[&str]| is_korean(&text(&r.rein(args).stderr));
        assert!(korean(&["verify", "--bogus", "--lang", "ko"]));
        assert!(korean(&["--bogus", "--lang=ko", "verify"]));
        assert!(!korean(&["verify", "--bogus", "--", "--lang", "ko"]));
        assert!(!korean(&["verify", "--bogus", "--lang"]));
        let out = r.rein_with_env(&["verfy"], &[("REIN_LANG", "ko")]);
        assert!(is_korean(&text(&out.stderr)));

        let out = r.rein(&["--lang", "xx", "--help"]);
        assert_eq!(out.status.code(), Some(0));
        assert_eq!(text(&out.stdout), help_of(&r, Lang::En, &[], "--help"));
        assert_eq!(text(&out.stderr).lines().count(), 1);
        // A name from outside does not control the terminal.
        let out = r.rein(&["ver\u{1b}[31mfy"]);
        assert!(!text(&out.stderr).contains('\u{1b}'));
    }

    #[test]
    fn ac_065_output_changes_are_seen() {
        let update = std::env::var_os("REIN_UPDATE_SNAPSHOTS").is_some();
        assert!(
            !update || std::env::var_os("CI").is_none(),
            "CI only compares"
        );
        let r = TestRepo::new();
        r.commit_all("empty");
        let broken = TestRepo::new();
        broken.write("rein.toml", b"rein = \"=0.1.0\"\nlang = 1\n");
        broken.commit_all("broken");
        // The ID of the run, the version, and the hash of a commit.
        let changing = r"\d{8}T\d{6}Z[0-9a-f-]*|\b[0-9a-f]{7}\b(-dirty)?";
        let changing = regex::Regex::new(changing).unwrap();
        for lang in LANGS {
            let show = |r: &TestRepo, args: &[&str]| {
                let out = rein(r, lang, args);
                let code = out.status.code().unwrap();
                let said = text(&out.stdout) + &text(&out.stderr);
                let said = said.replace(concat!("rein=", env!("CARGO_PKG_VERSION")), "rein=…");
                let said = changing.replace_all(&said, "…");
                format!("$ rein {}\n{said}[{code}]\n\n", args.join(" "))
            };
            let help: String = commands()
                .iter()
                .map(|path| {
                    let path = path.iter().map(String::as_str);
                    show(&r, &path.chain(["--help"]).collect::<Vec<_>>())
                })
                .collect();
            let wrong: String = WRONG.iter().map(|(args, _)| show(&r, args)).collect();
            let start = [
                show(&broken, &["verify", "fast"]),
                show(&r, &["verify", "fast"]),
                show(&r, &["init"]),
                show(&r, &["init", "--test", "make test | tee log"]),
            ];
            for (name, now) in [
                ("help", help),
                ("wrong-calls", wrong),
                ("start", start.concat()),
            ] {
                let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/snapshots");
                let path = folder.join(lang.tag()).join(format!("{name}.txt"));
                if update {
                    std::fs::write(&path, &now).unwrap();
                }
                let known = text(&std::fs::read(&path).unwrap_or_default());
                assert!(
                    known == now,
                    "{} is not what rein says now. If that is right, set \
                     REIN_UPDATE_SNAPSHOTS=1 and look at the difference.\n{now}",
                    path.display()
                );
            }
        }
    }
}
