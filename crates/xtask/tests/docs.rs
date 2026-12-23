mod two_languages {
    use std::path::Path;

    use tempfile::TempDir;
    use xtask::docs::{Problem, check, update};

    fn write(root: &TempDir, path: &str, text: &str) {
        let path = root.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    /// Two pages in both languages, in step with each other.
    fn docs() -> TempDir {
        let root = tempfile::tempdir().unwrap();
        for (path, text) in [
            ("docs/en/a/b.md", "one\ntwo\n"),
            ("docs/ko/a/b.md", "하나\n둘\n"),
            ("README.md", "read"),
            ("README.ko.md", "읽기"),
            // Has no second language and needs none.
            ("AGENTS.md", "x"),
        ] {
            write(&root, path, text);
        }
        // Of a new page, a person says that both texts match.
        let unknown = ["README.md", "docs/en/a/b.md"].map(|p| Problem::Unknown(p.into()));
        assert_eq!(check(root.path()).unwrap(), unknown);
        assert_eq!(update(root.path(), &[]).unwrap(), unknown);
        let fitting = ["README.md".into(), "docs/en/a/b.md".into()];
        assert_eq!(update(root.path(), &fitting).unwrap(), []);
        assert_eq!(check(root.path()).unwrap(), []);
        root
    }

    #[test]
    fn ac_066_translations_do_not_drift() {
        let missing = |path: &str| Problem::Missing(path.into());
        let behind = |path: &str| Problem::Behind(path.into());

        let root = docs();
        write(&root, "docs/en/new.md", "x");
        write(&root, "docs/ko/neu.md", "x");
        write(&root, "CONTRIBUTING.ko.md", "x");
        assert_eq!(
            check(root.path()).unwrap(),
            [
                missing("CONTRIBUTING.md"),
                missing("docs/en/neu.md"),
                missing("docs/ko/new.md"),
            ]
        );

        // Only the English text goes on: nobody has looked at the other one.
        let root = docs();
        write(&root, "docs/en/a/b.md", "one\n2\n");
        write(&root, "README.md", "read me");
        let both = [behind("README.md"), behind("docs/en/a/b.md")];
        assert_eq!(check(root.path()).unwrap(), both);
        assert_eq!(update(root.path(), &[]).unwrap(), both);
        assert_eq!(check(root.path()).unwrap(), both);
        // One gets its translation, and of the other a person says it fits.
        write(&root, "docs/ko/a/b.md", "하나\n2\n");
        assert_eq!(update(root.path(), &[]).unwrap(), [behind("README.md")]);
        assert_eq!(check(root.path()).unwrap(), [behind("README.md")]);
        assert!(
            update(root.path(), &["README.md".into()])
                .unwrap()
                .is_empty()
        );
        assert_eq!(check(root.path()).unwrap(), []);
        assert!(update(root.path(), &["REDME.md".into()]).is_err());

        // If nobody writes down that only the Korean text changed, a later
        // change of the English one looks like a change of both.
        let root = docs();
        write(&root, "README.ko.md", "읽어 보기");
        let unrecorded = Problem::Unrecorded("README.ko.md".into());
        assert_eq!(check(root.path()).unwrap(), [unrecorded]);
        assert!(update(root.path(), &[]).unwrap().is_empty());
        write(&root, "README.md", "read me");
        assert_eq!(update(root.path(), &[]).unwrap(), [behind("README.md")]);

        // A checkout with other line endings is no change, and a page that is
        // gone in both languages is none that is missing.
        let root = docs();
        write(&root, "docs/en/a/b.md", "one\r\ntwo\r\n");
        assert_eq!(check(root.path()).unwrap(), []);
        for lang in ["en", "ko"] {
            std::fs::remove_dir_all(root.path().join("docs").join(lang)).unwrap();
        }
        assert_eq!(check(root.path()).unwrap(), []);
        write(
            &root,
            "docs/i18n-manifest.toml",
            "[\"README.md\"]\nen = 1\n",
        );
        assert!(check(root.path()).is_err());
    }

    /// Whatever happens to the pages or to the manifest, `--update` alone never
    /// takes a Korean page as matching that nobody has touched.
    #[test]
    fn ac_066_a_stale_translation_stays_stale() {
        const EN: &str = "docs/en/a/b.md";
        const KO: &str = "docs/ko/a/b.md";
        let manifest = "docs/i18n-manifest.toml";
        let stale = || {
            let root = docs();
            write(&root, EN, "one\n2\n");
            root
        };
        let rename = |root: &TempDir, from: &str, to: &str| {
            std::fs::rename(root.path().join(from), root.path().join(to)).unwrap();
        };

        let root = stale();
        rename(&root, EN, "docs/en/c.md");
        rename(&root, KO, "docs/ko/c.md");
        let unknown = [Problem::Unknown("docs/en/c.md".into())];
        assert_eq!(update(root.path(), &[]).unwrap(), unknown);
        assert_eq!(update(root.path(), &[]).unwrap(), unknown);
        assert_eq!(check(root.path()).unwrap(), unknown);

        // The Korean page is away for a while.
        let root = stale();
        rename(&root, KO, "docs/away.md");
        let missing = [Problem::Missing(KO.into())];
        assert_eq!(update(root.path(), &[]).unwrap(), missing);
        rename(&root, "docs/away.md", KO);
        let behind = [Problem::Behind(EN.into())];
        assert_eq!(update(root.path(), &[]).unwrap(), behind);

        // The manifest is lost, and then written again for one page only.
        let root = stale();
        std::fs::remove_file(root.path().join(manifest)).unwrap();
        let unknown = [Problem::Unknown(EN.into())];
        assert_eq!(update(root.path(), &["README.md".into()]).unwrap(), unknown);
        assert_eq!(update(root.path(), &[]).unwrap(), unknown);

        // A page that only moved is known by both of its texts.
        let root = docs();
        rename(&root, EN, "docs/en/c.md");
        rename(&root, KO, "docs/ko/c.md");
        assert_eq!(update(root.path(), &[]).unwrap(), []);
        assert_eq!(check(root.path()).unwrap(), []);
    }

    #[test]
    fn ac_066_not_every_file_is_a_text() {
        let root = docs();
        let raw = |path: &str, bytes: &[u8]| {
            std::fs::write(root.path().join(path), bytes).unwrap();
        };
        // What Finder leaves behind.
        raw("docs/en/.DS_Store", b"\x00\xff");
        assert_eq!(check(root.path()).unwrap(), []);
        // A picture is compared as it is.
        raw("docs/en/p.png", b"\x89PNG\r\n\xff");
        raw("docs/ko/p.png", b"\x89PNG\r\n\xff");
        let fitting = ["docs/en/p.png".into()];
        assert_eq!(update(root.path(), &fitting).unwrap(), []);
        raw("docs/en/p.png", b"\x89PNG\n\xff");
        let behind = [Problem::Behind("docs/en/p.png".into())];
        assert_eq!(check(root.path()).unwrap(), behind);
        // A page that is no text is named.
        raw("docs/ko/a/b.md", b"\xff");
        let error = check(root.path()).unwrap_err().to_string();
        assert!(error.contains("docs/ko/a/b.md"), "{error}");
    }

    /// Only what blocks nothing is a warning, and only until a release.
    #[test]
    fn ac_066_a_release_waits_for_translations() {
        let behind = [Problem::Behind("README.md".into())];
        let missing = [Problem::Missing("README.ko.md".into())];
        assert_eq!(xtask::docs::exit_code(&[], true), 0);
        assert_eq!(xtask::docs::exit_code(&behind, false), 0);
        assert_eq!(xtask::docs::exit_code(&behind, true), 1);
        assert_eq!(xtask::docs::exit_code(&missing, false), 1);
        assert!(behind[0].to_string().contains("REIN-I18N-004"));
        assert!(missing[0].to_string().contains("REIN-I18N-003"));
        assert!(
            behind[0]
                .annotation(false)
                .starts_with("::warning file=README.md::")
        );
        assert!(
            behind[0]
                .annotation(true)
                .starts_with("::error file=README.md::")
        );
    }

    #[test]
    fn ac_066_the_pages_of_rein_are_complete() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let missing = |p: &Problem| matches!(p, Problem::Missing(_));
        let problems = check(&root).unwrap();
        assert!(!problems.iter().any(missing), "{problems:?}");
    }
}
