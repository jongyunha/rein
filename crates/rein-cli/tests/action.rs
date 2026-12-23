//! `action/judge.sh`, as `action.yml` calls it.

mod common;

mod github {
    use std::path::PathBuf;
    use std::process::{Command, Output};

    use sha2::{Digest, Sha256};
    use tempfile::TempDir;

    use super::common::release::{EXE, archive_name, pack, this_build};
    use super::common::{TestRepo, bash, path_env, rein_root};

    const VERSION: &str = env!("CARGO_PKG_VERSION");
    const CHORE: &str = "kind = \"chore\"\ncovers = [\"**\"]\n";

    /// A repository with a pull request, and releases to judge it with.
    struct Place {
        repo: TestRepo,
        base: String,
        rest: TempDir,
    }

    struct Said {
        code: Option<i32>,
        text: String,
        outputs: String,
        summary: String,
    }

    impl Place {
        /// On a new branch, with nothing committed there yet.
        fn new() -> Place {
            let repo = TestRepo::new();
            let git = "[[check]]\nid = \"t:git\"\nprogram = \"git\"\nargs = [\"--version\"]\n";
            repo.write_rein_toml(&format!("{git}kind = \"lint\"\n"));
            repo.write_contract("work", CHORE);
            let base = repo.commit_all("setup");
            repo.git(&["switch", "-q", "-c", "work"]);
            let rest = tempfile::tempdir().unwrap();
            for name in ["tmp", "home", "fake"] {
                std::fs::create_dir(rest.path().join(name)).unwrap();
            }
            let place = Place { repo, base, rest };
            place.publish(VERSION, &this_build());
            place
        }

        fn path(&self, name: &str) -> PathBuf {
            self.rest.path().join(name)
        }

        fn publish(&self, version: &str, program: &[u8]) {
            let archive = pack(EXE, program);
            let folder = self.path(&format!("releases/download/v{version}"));
            std::fs::create_dir_all(&folder).unwrap();
            let sum = hex::encode(Sha256::digest(&archive));
            let list = format!("{sum}  {}\n", archive_name());
            std::fs::write(folder.join(archive_name()), archive).unwrap();
            std::fs::write(folder.join("SHA256SUMS"), list).unwrap();
        }

        fn head(&self) -> String {
            self.repo.git(&["rev-parse", "HEAD"]).trim().to_string()
        }

        fn command(&self) -> Command {
            let releases = self.path("releases").to_str().unwrap().replace('\\', "/");
            let mut command = Command::new(bash());
            command
                .arg(rein_root().join("action/judge.sh"))
                .current_dir(self.repo.path())
                .env("PATH", path_env(false))
                .env("EVENT", "pull_request")
                .env("BASE_SHA", &self.base)
                .env("HEAD_SHA", self.head())
                .env("PROFILE", "full")
                .env("REIN_LANG", "en")
                .env("REIN_BIN_DIR", self.path("bin"))
                .env(
                    "REIN_BASE_URL",
                    format!("file:///{}", releases.trim_start_matches('/')),
                )
                .env("GITHUB_OUTPUT", self.path("outputs"))
                .env("GITHUB_STEP_SUMMARY", self.path("summary"))
                .env("CI", "true")
                .env("HOME", self.path("home"))
                .env("GIT_CONFIG_NOSYSTEM", "1")
                .env("GIT_CONFIG_GLOBAL", self.path("home/gitconfig"));
            for name in ["TMPDIR", "TMP", "TEMP"] {
                command.env(name, self.path("tmp"));
            }
            for name in ["REIN_VERSION", "REIN_INSTALL_DIR", "REIN_SIGNATURE"] {
                command.env_remove(name);
            }
            command
        }

        fn run(&self, change: impl FnOnce(&mut Command) -> &mut Command) -> Said {
            for name in ["outputs", "summary"] {
                std::fs::write(self.path(name), "").unwrap();
            }
            let mut command = self.command();
            change(&mut command);
            let out = command.output().unwrap();
            let read = |name: &str| std::fs::read_to_string(self.path(name)).unwrap();
            Said {
                code: out.status.code(),
                text: text(&out),
                outputs: read("outputs"),
                summary: read("summary"),
            }
        }

        /// Nothing was downloaded, let alone started.
        fn assert_not_judged(
            &self,
            change: impl FnOnce(&mut Command) -> &mut Command,
            what: &str,
        ) -> Said {
            let said = self.run(change);
            assert_eq!(said.code, Some(2), "{what}: {}", said.text);
            assert!(said.outputs.contains("exit-code=2\n"), "{what}");
            assert!(said.text.contains("::error"), "{what}: {}", said.text);
            assert!(!said.summary.is_empty(), "{what}");
            assert!(!self.path("bin").exists(), "{what}: {}", said.text);
            said
        }
    }

    fn text(out: &Output) -> String {
        let bytes = [out.stdout.as_slice(), &out.stderr].concat();
        String::from_utf8_lossy(&bytes).into_owned()
    }

    #[test]
    fn ac_070_the_head_is_judged() {
        let place = Place::new();
        // No contract says what this is for.
        place.repo.write("a.txt", b"a\n");
        let blocked = place.repo.commit_all("change");
        let said = place.run(|c| c);
        assert_eq!(said.code, Some(1), "{}", said.text);
        for line in [
            "exit-code=1".to_string(),
            format!("base={}", place.base),
            format!("head={blocked}"),
        ] {
            assert!(said.outputs.lines().any(|l| l == line), "{}", said.outputs);
        }
        assert!(said.text.contains("CORE-CON-"), "{}", said.text);
        for part in ["CORE-CON-", &place.base, &blocked] {
            assert!(said.summary.contains(part), "{part}: {}", said.summary);
        }

        place.repo.link_contract("work");
        for (event, profile) in [("pull_request", "full"), ("merge_group", "fast")] {
            let said = place.run(|c| c.env("EVENT", event).env("PROFILE", profile));
            assert_eq!(said.code, Some(0), "{}", said.text);
            assert!(said.outputs.contains("exit-code=0\n"), "{}", said.outputs);
        }
        let said = place.run(|c| c.env("REIN_LANG", "ko"));
        assert_eq!(said.code, Some(0), "{}", said.text);
        assert!(said.summary.contains("통과"), "{}", said.summary);
    }

    #[test]
    fn ac_070_nothing_else_is_judged() {
        let place = Place::new();
        place.repo.write("a.txt", b"a\n");
        place.repo.commit_all("change\n\nRein-Contract: work");
        let head = place.head();
        for event in ["", "push", "pull_request_target", "workflow_dispatch"] {
            place.assert_not_judged(|c| c.env("EVENT", event), event);
        }
        for sha in ["", "HEAD", "work", "--help", &head[..12]] {
            place.assert_not_judged(|c| c.env("HEAD_SHA", sha), sha);
            place.assert_not_judged(|c| c.env("BASE_SHA", sha), sha);
        }
        // Compared with itself, anything passes.
        place.assert_not_judged(|c| c.env("BASE_SHA", &head), "base is head");
        for lang in ["fr", "ko\nx", "--help"] {
            place.assert_not_judged(|c| c.env("REIN_LANG", lang), lang);
        }
        // Not there, and there is no remote to get it from.
        let unknown = "1".repeat(40);
        place.assert_not_judged(|c| c.env("BASE_SHA", &unknown), "unknown base");
        for profile in ["", "--help", "full --help", "nightly"] {
            place.assert_not_judged(|c| c.env("PROFILE", profile), profile);
        }

        // What `actions/checkout` does by itself: a merge that nobody made,
        // and only the last commit.
        let git = |args: &[&str]| place.repo.git(args);
        git(&["switch", "-q", "-c", "merge", "main"]);
        git(&["merge", "-q", "--no-ff", "-m", "merge", "work"]);
        let said = place.assert_not_judged(|c| c.env("HEAD_SHA", &head), "merge");
        for line in [
            "ref: ${{ github.event.pull_request.head.sha || github.event.merge_group.head_sha }}",
            "fetch-depth: 0",
            "persist-credentials: false",
        ] {
            assert!(said.text.contains(line), "{}", said.text);
            assert!(said.summary.contains(line), "{}", said.summary);
        }
        git(&["switch", "-q", "work"]);
        std::fs::write(place.repo.path().join(".git/shallow"), format!("{head}\n")).unwrap();
        let said = place.assert_not_judged(|c| c, "shallow");
        assert!(said.text.contains("fetch-depth: 0"), "{}", said.text);
        std::fs::remove_file(place.repo.path().join(".git/shallow")).unwrap();

        // Other commits than the one that is there.
        git(&["switch", "-q", "--orphan", "other"]);
        place.repo.write("b.txt", b"b\n");
        place.repo.commit_all("no relation");
        place.assert_not_judged(|c| c, "no common commit");
    }

    #[test]
    fn ac_070_the_base_is_fetched() {
        let place = Place::new();
        place.repo.write("a.txt", b"a\n");
        place.repo.commit_all("change\n\nRein-Contract: work");
        let there = tempfile::tempdir().unwrap();
        let there = there.path().to_str().unwrap();
        place.repo.git(&["clone", "-q", "--bare", ".", there]);
        place.repo.git(&["remote", "add", "origin", there]);
        // The base branch went on after the checkout.
        let tree = format!("{}^{{tree}}", place.base);
        let args = [
            "-C",
            there,
            "commit-tree",
            "-p",
            &place.base,
            "-m",
            "x",
            &tree,
        ];
        let newer = place.repo.git(&args);
        let newer = newer.trim();
        place
            .repo
            .git(&["-C", there, "update-ref", "refs/heads/main", newer]);
        let said = place.run(|c| c.env("BASE_SHA", newer));
        assert_eq!(said.code, Some(0), "{}", said.text);
        assert!(said.outputs.contains(newer));
    }

    /// Without rein, and with a rein that says no more than its version.
    #[test]
    fn ac_070_without_rein_nothing_passes() {
        let place = Place::new();
        place.repo.commit_all("empty");
        std::fs::remove_dir_all(place.path("releases")).unwrap();
        let said = place.run(|c| c);
        assert_eq!(said.code, Some(2), "{}", said.text);
        assert!(said.outputs.contains("exit-code=2\n"));
    }

    /// Says which one it is, and how it was called.
    #[cfg(unix)]
    fn stub(version: &str, code: i32) -> Vec<u8> {
        let text = format!(
            "#!/bin/sh\n[ \"$1\" = --version ] && echo rein {version} && exit\n\
             echo \"stub {version}: $*, token ${{GH_TOKEN-none}}\"\nexit {code}\n"
        );
        text.into_bytes()
    }

    #[cfg(unix)]
    #[test]
    fn ac_070_only_a_verdict_of_rein_counts() {
        let place = Place::new();
        place.repo.commit_all("empty");
        for (code, seen) in [(0, 0), (1, 1), (2, 2), (3, 3), (4, 2), (101, 2), (137, 2)] {
            place.publish(VERSION, &stub(VERSION, code));
            let said = place.run(|c| c);
            assert_eq!(said.code, Some(seen), "{code}: {}", said.text);
            assert!(said.outputs.contains(&format!("exit-code={seen}\n")));
        }
    }

    #[cfg(unix)]
    #[test]
    fn ac_071_the_version_comes_from_the_policy() {
        let place = Place::new();
        for version in [VERSION, "7.2.0", "7.3.0-rc.1"] {
            place.publish(version, &stub(version, 0));
        }
        let policy = |line: &str| place.repo.write("rein.toml", line.as_bytes());
        let judged_by = |version: &str, what: &str| {
            let said = place.run(|c| c.env("GH_TOKEN", "secret"));
            assert_eq!(said.code, Some(0), "{what}: {}", said.text);
            // The checks are the code of the pull request.
            let call = format!(
                "stub {version}: verify full --mode commit --base {}, token none",
                place.base
            );
            assert!(said.text.contains(&call), "{what}: {}", said.text);
        };
        place.repo.write("a.txt", b"a\n");
        place.repo.commit_all("change");
        judged_by(VERSION, "base");
        for (line, version) in [
            ("rein = \"=7.2.0\"\n", "7.2.0"),
            (
                "# rein = \"=9.9.9\"\r\n  rein='= 7.3.0-rc.1' # \"why\"\r\n",
                "7.3.0-rc.1",
            ),
            ("\"rein\" = \"=7.2.0\"\n[x]\nrein = \"=9.9.9\"\n", "7.2.0"),
        ] {
            policy(line);
            place.repo.commit_all("policy");
            judged_by(version, line);
        }
        for line in [
            "rein = \"^0.1\"\n",
            "rein = \"0.1.0\"\n",
            "rein = \"=0.1\"\n",
            "rein = \"=0.1.0, <1\"\n",
            "rein = \"=0.1.0/../v7.2.0\"\n",
            "rein = \"=0.1.0\"\nrein = \"=7.2.0\"\n",
            "[x]\nrein = \"=0.1.0\"\n",
            "",
        ] {
            policy(line);
            place.repo.commit_all("policy");
            std::fs::remove_dir_all(place.path("bin")).unwrap_or_default();
            place.assert_not_judged(|c| c, line);
        }
        place.repo.remove("rein.toml");
        place.repo.commit_all("no policy");
        place.assert_not_judged(|c| c, "deleted");
    }

    /// The base branch may have moved on to another version.
    #[cfg(unix)]
    #[test]
    fn ac_071_an_old_branch_does_not_choose_the_version() {
        let mut place = Place::new();
        for version in [VERSION, "7.2.0"] {
            place.publish(version, &stub(version, 0));
        }
        place.repo.write("a.txt", b"a\n");
        place.repo.commit_all("change");
        place.repo.git(&["switch", "-q", "main"]);
        place.repo.write("rein.toml", b"rein = \"=7.2.0\"\n");
        place.base = place.repo.commit_all("policy");
        place.repo.git(&["switch", "-q", "work"]);
        let said = place.run(|c| c);
        assert!(said.text.contains("stub 7.2.0: verify"), "{}", said.text);
    }

    /// The first pull request brings rein along.
    #[cfg(unix)]
    #[test]
    fn ac_071_a_base_without_a_policy() {
        let mut place = Place::new();
        place.publish("7.2.0", &stub("7.2.0", 0));
        let root = place.repo.git(&["rev-parse", "main~1"]);
        place.base = root.trim().to_string();
        place.repo.write("rein.toml", b"rein = \"=7.2.0\"\n");
        place.repo.commit_all("start");
        let said = place.run(|c| c);
        assert_eq!(said.code, Some(0), "{}", said.text);
        assert!(said.text.contains("stub 7.2.0: verify"), "{}", said.text);
    }

    /// With `curl` and `gh` that stand for GitHub.
    #[cfg(unix)]
    #[test]
    fn ac_071_only_a_signed_file_is_run() {
        use std::os::unix::fs::PermissionsExt;
        let place = Place::new();
        place.repo.commit_all("empty");
        // The file tells whether it was started, if only for its version.
        let trace = place.path("started");
        let program = format!(
            "#!/bin/sh\necho x >> '{}'\n[ \"$1\" = --version ] && echo rein {VERSION}\nexit 0\n",
            trace.display()
        );
        place.publish(VERSION, program.as_bytes());
        let fake = |name: &str, text: &str| {
            let path = place.path("fake").join(name);
            std::fs::write(&path, text).unwrap();
            std::fs::set_permissions(&path, PermissionsExt::from_mode(0o755)).unwrap();
        };
        let releases = place.path("releases");
        fake(
            "curl",
            &format!(
                "#!/bin/sh\nwhile [ $# -gt 0 ]; do\n  [ \"$1\" = --output ] && to=$2 && shift\n  \
                 from=$1\n  shift\ndone\n\
                 exec cp \"{}/${{from#https://github.com/jongyunha/rein/releases/}}\" \"$to\"\n",
                releases.display()
            ),
        );
        let path = format!("{}:{}", place.path("fake").display(), path_env(false));
        let with_gh = |code: i32| {
            fake(
                "gh",
                &format!("#!/bin/sh\necho \"gh: $*, token $GH_TOKEN\"\nexit {code}\n"),
            );
            place.run(|c| {
                c.env("PATH", &path)
                    .env("GH_TOKEN", "secret")
                    .env_remove("REIN_BASE_URL")
            })
        };
        let said = with_gh(1);
        assert_eq!(said.code, Some(2), "{}", said.text);
        assert!(!trace.exists(), "{}", said.text);
        assert!(!place.path("bin").join(EXE).exists());

        let said = with_gh(0);
        assert_eq!(said.code, Some(0), "{}", said.text);
        assert!(trace.exists());
        let call = said.text.lines().find(|l| l.starts_with("gh: ")).unwrap();
        assert!(call.starts_with("gh: attestation verify "), "{call}");
        assert!(call.contains(&archive_name()), "{call}");
        for option in [
            "--repo jongyunha/rein",
            "--signer-workflow jongyunha/rein/.github/workflows/release.yml",
            &format!("--source-ref refs/tags/v{VERSION}"),
            "--deny-self-hosted-runners",
            "token secret",
        ] {
            assert!(call.contains(option), "{option}: {call}");
        }

        // A mirror has no signature to look for, which is said aloud.
        let said = place.run(|c| c);
        assert_eq!(said.code, Some(0), "{}", said.text);
        assert!(said.text.contains("::warning"), "{}", said.text);
        assert!(said.summary.contains("REIN_BASE_URL"), "{}", said.summary);
    }

    /// What the script reads is what `action.yml` gives it.
    #[test]
    fn the_action_calls_the_script() {
        let action = std::fs::read_to_string(rein_root().join("action.yml")).unwrap();
        let script = std::fs::read_to_string(rein_root().join("action/judge.sh")).unwrap();
        assert!(action.contains("run: bash \"$GITHUB_ACTION_PATH/action/judge.sh\"\n"));
        // A wrong base would pass nearly everything.
        for (name, value) in [
            ("EVENT", "github.event_name"),
            (
                "BASE_SHA",
                "github.event.pull_request.base.sha || github.event.merge_group.base_sha",
            ),
            (
                "HEAD_SHA",
                "github.event.pull_request.head.sha || github.event.merge_group.head_sha",
            ),
            ("PROFILE", "inputs.profile"),
            ("REIN_LANG", "inputs.lang"),
            ("REIN_BIN_DIR", "runner.temp"),
            // Also when it is empty, so that no step before can set it.
            ("REIN_BASE_URL", "inputs.base-url"),
            ("GH_TOKEN", "github.token"),
        ] {
            let line = format!("        {name}: ${{{{ {value} }}}}");
            assert!(action.contains(&line), "{line}");
            assert!(script.contains(name), "{name}");
        }
        for output in ["exit-code", "base", "head"] {
            let value = format!("value: ${{{{ steps.judge.outputs.{output} }}}}");
            assert!(action.contains(&value), "{output}");
        }
    }
}
