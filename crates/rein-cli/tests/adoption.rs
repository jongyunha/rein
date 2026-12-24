//! What somebody reads who brings rein into a repository.

mod common;

mod first_adoption {
    use std::collections::BTreeSet;
    use std::path::Path;

    use rein_cli::catalog::catalog_keys;
    use rein_cli::lang::Lang;

    use crate::common::{TestRepo, rein_root};

    fn says(r: &TestRepo, lang: &str) -> String {
        let out = r.rein(&["--lang", lang, "check", "self"]);
        assert_eq!(out.status.code(), Some(2));
        let text = [out.stdout, out.stderr].concat();
        String::from_utf8(text).unwrap()
    }

    #[test]
    fn ac_075_reasons_are_in_the_chosen_language() {
        let check = "[[check]]\nid = \"repo:test\"\nprogram = \"true\"\n";
        let glob = "kind = \"test\"\nresults = { junit = \"*/r.xml\" }\n";
        for (body, en, ko) in [
            (format!("{check}{glob}"), "a glob is", "와일드카드는"),
            (
                format!("{check}profile = []\n"),
                "must not be empty",
                "비워 둘 수 없음",
            ),
            (
                format!("{check}timeout = \"1d\"\n"),
                "at most 24h",
                "24h 까지임",
            ),
            (
                format!("{check}args = [\"{{nope}}\"]\n"),
                "unknown placeholder",
                "모르는 자리표시자",
            ),
            (
                "[ownership]\nhuman = [\"!a\"]\n".into(),
                "is not supported",
                "쓸 수 없는 글자",
            ),
            (
                "[rules]\nprefix = \"a\"\n".into(),
                "uppercase letters",
                "대문자로 시작하는",
            ),
        ] {
            let r = TestRepo::new();
            r.write_rein_toml(&body);
            let (english, korean) = (says(&r, "en"), says(&r, "ko"));
            assert!(english.contains(en), "{english}");
            assert!(korean.contains(ko) && !korean.contains(en), "{korean}");
        }
    }

    /// The parser speaks for itself, and what it says stays whole.
    #[test]
    fn ac_075_what_a_library_says_is_kept() {
        let r = TestRepo::new();
        r.write_rein_toml("surprise = 1\n");
        for lang in ["en", "ko"] {
            let text = says(&r, lang);
            assert!(text.contains("unknown field `surprise`"), "{text}");
            assert!(text.contains("surprise = 1\n"), "{text}");
        }
    }

    fn sources(folder: &Path) -> String {
        let files = std::fs::read_dir(folder)
            .unwrap()
            .map(|e| e.unwrap().path());
        let mut all = String::new();
        for file in files.filter(|f| f.extension().is_some_and(|e| e == "rs")) {
            let text = std::fs::read_to_string(file).unwrap();
            // Tests may write what they like.
            all += text.split("#[cfg(test)]").next().unwrap();
        }
        all
    }

    /// `foreign` only takes errors, so a sentence cannot get there. These are
    /// the other ways in.
    #[test]
    fn ac_076_no_reason_goes_around_the_catalog() {
        let core = sources(&rein_root().join("crates/rein-core/src"));
        let cli = sources(&rein_root().join("crates/rein-cli/src"));
        let around = regex::Regex::new(
            r#"tool_said\(\s*(&format!\(\s*)?"[^"{]*[a-z]{2}|\.param\(\s*"detail"|\bwhy\(\s*(&?format!|"[^"]* )"#,
        );
        let around = around.unwrap();
        for text in [&core, &cli] {
            let found: Vec<&str> = around.find_iter(text).map(|m| m.as_str()).collect();
            assert!(found.is_empty(), "{found:?}");
        }
        let key = regex::Regex::new(r#""(why-[a-z0-9-]+)""#).unwrap();
        let used = key.captures_iter(&core).map(|c| c[1].to_string());
        let used: BTreeSet<String> = used.collect();
        for lang in [Lang::En, Lang::Ko] {
            let known = catalog_keys(lang).into_iter();
            let known: BTreeSet<String> = known.filter(|k| k.starts_with("why-")).collect();
            assert_eq!(known, used, "{}", lang.tag());
        }
    }

    /// The check is a shell script.
    #[cfg(unix)]
    mod on_unix {
        use crate::common::{TestRepo, json, keys};

        const ADOPTED: &str = "[enforce]\nserver = false\n\
        [markers]\ntest_files = [\"t.sh\"]\nskip = ['^skip ']\n\
        [[check]]\nid = \"repo:test\"\nkind = \"test\"\nprogram = \"sh\"\n\
        args = [\"t.sh\"]\nresults = { junit = \"out/r.xml\" }\n";
        const SCRIPT: &str = "skip x\nmkdir -p out\n\
        echo '<testsuite name=\"s\"><testcase name=\"a\"/></testsuite>' > out/r.xml\n";

        #[test]
        fn ac_077_the_baseline_is_part_of_the_adopting_change() {
            let r = TestRepo::new();
            r.git(&["checkout", "-q", "-b", "feat"]);
            r.write_rein_toml(ADOPTED);
            r.write("t.sh", format!("skip() {{ :; }}\n{SCRIPT}").as_bytes());
            r.write(".gitignore", b"out/\n.rein/out/\n");
            let verify = ["verify", "full", "--base", "main"];
            let baselines = |v: &serde_json::Value| -> Vec<String> {
                let found = keys(v).into_iter().filter(|k| k.contains("baseline"));
                found.map(String::from).collect()
            };
            let before = json(&r.rein(&[&verify[..], &["--format", "json"]].concat()));
            assert_eq!(
                baselines(&before),
                ["note-no-baseline-yet", "note-no-escape-baseline-yet"]
            );
            for (lang, now, later) in [
                ("en", "on this branch", "base branch and"),
                ("ko", "이 브랜치에서", "base 브랜치에서"),
            ] {
                let out = r.rein(&[&["--lang", lang], &verify[..]].concat());
                let text = String::from_utf8(out.stdout).unwrap();
                assert!(text.contains(now) && !text.contains(later), "{text}");
            }
            let out = r.rein(&["escapes", "--update-baseline", "--base", "main"]);
            assert_eq!(out.status.code(), Some(0), "{out:?}");
            let text = String::from_utf8(out.stdout).unwrap();
            assert!(text.contains("together with rein.toml"), "{text}");
            let after = json(&r.rein(&[&verify[..], &["--format", "json"]].concat()));
            // People still look at what the first baseline accepts.
            assert_eq!(baselines(&after), ["note-escape-baseline-new"]);
            assert_eq!(after["exit_code"], 0);

            // A test that came after the baseline.
            let more = SCRIPT.replace("/></", "/><testcase name=\"b\"/></");
            r.write("t.sh", format!("skip() {{ :; }}\n{more}").as_bytes());
            let after = json(&r.rein(&[&verify[..], &["--format", "json"]].concat()));
            assert_eq!(
                baselines(&after),
                ["note-escape-baseline-new", "note-baseline-old-yet"]
            );
        }
    }
}
