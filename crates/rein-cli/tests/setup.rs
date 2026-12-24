//! What a person sets up on their own computer: the hook, `rein doctor`.

mod common;

mod local_setup {
    use std::collections::BTreeMap;
    use std::path::{Path, PathBuf};
    use std::process::Output;

    use rein_core::init::split_command;

    use super::common::{TestRepo, edit, fake_tool, json, path_env, rein_root};

    const CASES: &str = "pass:a,pass:b";
    const CHORE: &str = "kind = \"chore\"\ncovers = [\"**\"]\n";
    /// What other tools have to call.
    const LINE: &str = "rein hook pre-push --head \"$@\" || exit 1";

    fn said(out: &Output) -> String {
        String::from_utf8([&out.stdout[..], &out.stderr].concat()).expect("UTF-8")
    }

    /// A judged project on the branch `work`, and an empty remote `origin`
    /// that knows `main`.
    fn project(more: &str) -> (TestRepo, tempfile::TempDir) {
        let r = TestRepo::new();
        let tool = fake_tool();
        r.write_rein_toml(&format!(
            "[[check]]\nid = \"t:test\"\nprogram = '{tool}'\n\
             args = [\"--junit\", \"{{junit_dir}}/a.xml\", \"--cases-from\", \"cases.txt\"]\n\
             kind = \"test\"\nresults = {{ junit = \"{{junit_dir}}/*.xml\" }}\n{more}"
        ));
        r.write("cases.txt", CASES.as_bytes());
        r.write(".gitignore", b"/.rein/out/\n");
        r.write_contract("tidy", CHORE);
        r.commit_all("start");
        let remote = tempfile::tempdir().unwrap();
        let url = remote.path().to_str().unwrap();
        r.git(&["init", "-q", "--bare", "-b", "main", url]);
        r.git(&["remote", "add", "origin", url]);
        r.git(&["push", "-q", "origin", "main"]);
        r.git(&["switch", "-q", "-c", "work"]);
        (r, remote)
    }

    fn setup(r: &TestRepo) {
        let out = r.rein(&["setup"]);
        assert_eq!(out.status.code(), Some(0), "{}", said(&out));
    }

    fn work(r: &TestRepo, cases: &str) {
        r.write("cases.txt", cases.as_bytes());
        r.commit_all("work\n\nRein-Contract: tidy");
    }

    fn remote_refs(r: &TestRepo) -> String {
        r.git(&["ls-remote", "origin"])
    }

    fn hook(r: &TestRepo) -> PathBuf {
        r.path().join(".git/hooks/pre-push")
    }

    fn append(r: &TestRepo, more: &str) {
        let path = r.path().join("rein.toml");
        let text = std::fs::read_to_string(&path).unwrap() + more;
        std::fs::write(path, text).unwrap();
    }

    #[test]
    fn ac_059_a_push_is_judged_first() {
        let (r, _remote) = project("");
        setup(&r);
        let text = std::fs::read(hook(&r)).unwrap();
        setup(&r);
        assert_eq!(std::fs::read(hook(&r)).unwrap(), text);

        work(&r, "pass:a,fail:b");
        let before = remote_refs(&r);
        let push = ["push", "origin", "work"];
        let out = r.git_with_hooks(&push, true);
        assert_ne!(out.status.code(), Some(0));
        assert!(said(&out).contains("verdict: 1"), "{}", said(&out));
        assert_eq!(remote_refs(&r), before);

        work(&r, "pass:a,pass:b,pass:c");
        // The commit is what is pushed, so a file beside it is in the way.
        r.write("cases.txt", b"pass:a");
        let out = r.git_with_hooks(&push, true);
        assert!(said(&out).contains("[CORE-GIT-002]"), "{}", said(&out));
        assert_eq!(remote_refs(&r), before);

        r.git(&["checkout", "-q", "cases.txt"]);
        let out = r.git_with_hooks(&push, true);
        assert_eq!(out.status.code(), Some(0), "{}", said(&out));
        assert!(remote_refs(&r).contains("refs/heads/work"));
    }

    #[test]
    fn without_rein_a_push_fails() {
        let (r, _remote) = project("");
        setup(&r);
        work(&r, "pass:a,pass:b,pass:c");
        let before = remote_refs(&r);
        let out = r.git_with_hooks(&["push", "origin", "work"], false);
        assert_ne!(out.status.code(), Some(0));
        assert!(said(&out).contains("rein"), "{}", said(&out));
        assert_eq!(remote_refs(&r), before);
    }

    /// Everything below `.git/hooks` and `folder`, with its bytes.
    fn files(folder: &Path) -> Vec<(PathBuf, Vec<u8>)> {
        let entries = std::fs::read_dir(folder).into_iter().flatten();
        let mut files: Vec<_> = entries
            .map(|entry| entry.unwrap().path())
            .map(|path| (path.clone(), std::fs::read(path).unwrap()))
            .collect();
        files.sort();
        files
    }

    #[test]
    fn ac_060_setup_keeps_other_hooks() {
        type Prepare = fn(&TestRepo);
        let cases: [(&str, Prepare); 4] = [
            ("pre-push", |r| {
                std::fs::create_dir_all(hook(r).parent().unwrap()).unwrap();
                std::fs::write(hook(r), "#!/bin/sh\necho mine\n").unwrap();
            }),
            ("pre-push", |r| {
                std::fs::create_dir_all(hook(r).parent().unwrap()).unwrap();
                // Nothing calls rein here.
                std::fs::write(hook(r), "#!/bin/sh\n# rein hook pre-push\n").unwrap();
            }),
            ("tools/hooks", |r| {
                r.git(&["config", "core.hooksPath", "tools/hooks"]);
            }),
            ("tools/hooks", |r| {
                r.git(&["config", "--global", "core.hooksPath", "tools/hooks"]);
            }),
        ];
        for (named, prepare) in cases {
            let (r, _remote) = project("");
            prepare(&r);
            let hooks = r.path().join(".git/hooks");
            let before = files(&hooks);
            let out = r.rein(&["setup"]);
            assert_eq!(out.status.code(), Some(2), "{}", said(&out));
            let said = said(&out);
            assert!(said.contains("[CORE-ARG-004]"), "{said}");
            assert!(said.contains(named) && said.contains(LINE), "{said}");
            assert_eq!(files(&hooks), before);
            assert!(!r.path().join("tools").exists());
        }
    }

    #[test]
    fn a_hook_that_calls_rein_is_enough() {
        let (r, _remote) = project("");
        let folder = r.path().join(".git/their-hooks");
        std::fs::create_dir_all(&folder).unwrap();
        let theirs = folder.join("pre-push");
        std::fs::write(&theirs, format!("#!/bin/sh\n{LINE}\ncat >/dev/null\n")).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&theirs, PermissionsExt::from_mode(0o755)).unwrap();
        }
        r.git(&["config", "core.hooksPath", ".git/their-hooks"]);
        setup(&r);

        // The line leaves alone what git tells the hook, so rein cannot know
        // what is pushed. It judges then.
        work(&r, "pass:a,fail:b");
        let before = remote_refs(&r);
        let out = r.git_with_hooks(&["push", "origin", "work"], true);
        assert_ne!(out.status.code(), Some(0));
        assert!(said(&out).contains("verdict: 1"), "{}", said(&out));
        assert!(said(&out).contains("whatever is pushed"), "{}", said(&out));
        assert_eq!(remote_refs(&r), before);
    }

    #[test]
    fn a_hook_keeps_away_from_the_repository_of_its_caller() {
        let away = tempfile::tempdir().unwrap();
        let inner = away.path().join("inner");
        let inner = inner.to_str().unwrap().replace('\\', "/");
        // As a test does that needs a repository of its own.
        let more = format!(
            "[[check]]\nid = \"t:1\"\nprogram = \"git\"\nkind = \"lint\"\n\
             args = [\"init\", \"-q\", '{inner}']\n\
             [[check]]\nid = \"t:2\"\nprogram = \"git\"\nkind = \"lint\"\n\
             args = [\"-C\", '{inner}', \"-c\", \"user.name=t\", \"-c\", \"user.email=t@example.invalid\", \
             \"commit\", \"-q\", \"--allow-empty\", \"-m\", \"from a test\"]\n"
        );
        let (r, _remote) = project(&more);
        setup(&r);
        r.git(&["switch", "-q", "main"]);
        // Only there git names its repository to a hook.
        let linked = away.path().join("linked");
        let linked = linked.to_str().unwrap();
        r.git(&["worktree", "add", "-q", linked, "work"]);
        std::fs::write(away.path().join("linked/cases.txt"), "pass:a,pass:b,pass:c").unwrap();
        r.git(&[
            "-C",
            linked,
            "commit",
            "-qam",
            "work\n\nRein-Contract: tidy",
        ]);
        let before = r.git(&["for-each-ref", "refs/heads"]);
        let out = r.git_with_hooks(&["-C", linked, "push", "origin", "work"], true);
        assert_eq!(out.status.code(), Some(0), "{}", said(&out));
        assert_eq!(r.git(&["for-each-ref", "refs/heads"]), before);
        let made = r.git(&["-C", &inner, "log", "--format=%s"]);
        assert_eq!(made, "from a test\n");
    }

    #[test]
    fn only_what_is_pushed_is_judged() {
        let (r, _remote) = project("");
        setup(&r);
        work(&r, "pass:a,pass:b,pass:c");
        r.git(&["branch", "other"]);
        r.git(&["tag", "-a", "v1", "-m", "v1"]);
        work(&r, "pass:a,fail:b");
        let has = |name: &str| remote_refs(&r).contains(name);

        for name in ["refs/heads/other", "refs/tags/v1"] {
            let out = r.git_with_hooks(&["push", "origin", name], true);
            assert_eq!(out.status.code(), Some(0), "{}", said(&out));
            assert!(said(&out).contains(name), "{}", said(&out));
            assert!(said(&out).contains("not judged"), "{}", said(&out));
            assert!(!said(&out).contains("verdict"), "{}", said(&out));
            assert!(has(name));
        }
        let out = r.git_with_hooks(&["push", "origin", "--delete", "other"], true);
        assert_eq!(out.status.code(), Some(0), "{}", said(&out));
        assert!(!said(&out).contains("verdict"), "{}", said(&out));
        assert!(!has("refs/heads/other"));

        // Together with HEAD they do not pass in its place.
        let out = r.git_with_hooks(&["push", "origin", "other", "work"], true);
        assert_ne!(out.status.code(), Some(0));
        assert!(said(&out).contains("verdict: 1"), "{}", said(&out));
        assert!(said(&out).contains("refs/heads/other"), "{}", said(&out));
        assert!(!has("refs/heads/work") && !has("refs/heads/other"));

        // A tag of its own kind names HEAD all the same.
        r.git(&["tag", "-a", "v2", "-m", "v2"]);
        let out = r.git_with_hooks(&["push", "origin", "v2"], true);
        assert!(said(&out).contains("verdict: 1"), "{}", said(&out));
        assert!(!has("refs/tags/v2"));

        // Nothing is pushed here, so nothing can be wrong with it.
        let out = r.git_with_hooks(&["push", "origin", "v1"], true);
        assert_eq!(out.status.code(), Some(0), "{}", said(&out));
        assert!(!said(&out).contains("verdict"), "{}", said(&out));
    }

    #[test]
    fn a_push_of_main_is_compared_with_the_remote() {
        let (r, _remote) = project("");
        setup(&r);
        r.git(&["switch", "-q", "main"]);
        r.write("code.rs", b"fn main() {}\n");
        r.commit_all("no contract");
        let before = remote_refs(&r);
        let out = r.git_with_hooks(&["push", "origin", "main"], true);
        assert_ne!(out.status.code(), Some(0));
        assert!(said(&out).contains("[CORE-CON-001]"), "{}", said(&out));
        assert_eq!(remote_refs(&r), before);

        // The first push of all has nothing to be compared with.
        let fresh = tempfile::tempdir().unwrap();
        let url = fresh.path().to_str().unwrap();
        r.git(&["init", "-q", "--bare", url]);
        let out = r.git_with_hooks(&["push", url, "main"], true);
        assert!(said(&out).contains("[CORE-CON-001]"), "{}", said(&out));
        r.git(&["update-ref", "-d", "refs/remotes/origin/main"]);
        let out = r.git_with_hooks(&["push", url, "main"], true);
        assert_eq!(out.status.code(), Some(0), "{}", said(&out));
        assert!(said(&out).contains("nothing to compare"), "{}", said(&out));
    }

    #[test]
    fn a_push_from_elsewhere_stops() {
        let (here, _own) = project("");
        let (other, _remote) = project("");
        setup(&other);
        work(&other, "pass:a,fail:b");
        let before = remote_refs(&other);
        let git_dir = other.path().join(".git");
        let args = [
            "--git-dir",
            git_dir.to_str().unwrap(),
            "push",
            "origin",
            "work",
        ];
        let out = here.git_with_hooks(&args, true);
        assert_ne!(out.status.code(), Some(0), "{}", said(&out));
        assert!(said(&out).contains("--git-dir"), "{}", said(&out));
        assert_eq!(remote_refs(&other), before);
    }

    #[cfg(unix)]
    #[test]
    fn setup_looks_at_permissions_and_links() {
        use std::os::unix::fs::PermissionsExt;
        let mode = |r: &TestRepo, mode: u32| {
            std::fs::set_permissions(hook(r), PermissionsExt::from_mode(mode)).unwrap();
        };
        let (r, _remote) = project("");
        setup(&r);
        mode(&r, 0o644);
        setup(&r);
        let is_executable = hook(&r).metadata().unwrap().permissions().mode() & 0o111 != 0;
        assert!(is_executable);

        std::fs::write(hook(&r), format!("#!/bin/sh\n{LINE}\n")).unwrap();
        mode(&r, 0o644);
        let out = r.rein(&["setup"]);
        assert_eq!(out.status.code(), Some(2), "{}", said(&out));
        assert!(said(&out).contains("chmod +x"), "{}", said(&out));
        assert!(said(&r.rein(&["doctor"])).contains("chmod +x"));

        let shared = tempfile::tempdir().unwrap();
        let hooks = r.path().join(".git/hooks");
        std::fs::remove_dir_all(&hooks).unwrap();
        std::os::unix::fs::symlink(shared.path(), &hooks).unwrap();
        let out = r.rein(&["setup"]);
        assert_eq!(out.status.code(), Some(2), "{}", said(&out));
        assert!(files(shared.path()).is_empty());
    }

    #[test]
    fn setup_understands_the_own_hooks_folder() {
        let (r, _remote) = project("");
        let absolute = r.path().join(".git/hooks");
        for own in [".git/hooks", ".git/hooks/", absolute.to_str().unwrap()] {
            r.git(&["config", "core.hooksPath", own]);
            setup(&r);
            assert!(hook(&r).is_file(), "{own}");
            std::fs::remove_file(hook(&r)).unwrap();
        }
        // git runs no hook at all then.
        r.git(&["config", "core.hooksPath", ""]);
        let out = r.rein(&["setup"]);
        assert_eq!(out.status.code(), Some(2), "{}", said(&out));
        assert!(said(&out).contains("--show-origin"), "{}", said(&out));
        assert!(!hook(&r).exists());
        assert!(said(&r.rein(&["doctor"])).contains("--show-origin"));
    }

    #[cfg(unix)]
    #[test]
    fn doctor_sees_a_missing_interpreter() {
        use std::os::unix::fs::PermissionsExt;
        let (r, _remote) = healthy();
        append(
            &r,
            "\n[[check]]\nid = \"t:script\"\nkind = \"lint\"\nprogram = \"./x.sh\"\n",
        );
        let cases: [(&[u8], Option<&str>); 22] = [
            (b"#!/bin/sh\n", None),
            (b"#! /bin/sh -e\n", None),
            (b"#!/usr/bin/env git\n", None),
            (b"#!/usr/bin/env -S A=1 git log\n", None),
            (b"no script", None),
            (b"\x7fELF\xff\n", None),
            (b"#!/no/such/sh -e\n", Some("/no/such/sh")),
            (b"#!/bin/sh\r\n", Some("/bin/sh")),
            (b"#!/usr/bin/env no-such-program\n", Some("no-such-program")),
            (
                b"#!/usr/bin/env -Sno-such-program -x\n",
                Some("no-such-program"),
            ),
            // There, but nothing that starts.
            (b"#!/bin\n", Some("/bin")),
            (b"#!/etc/hosts\n", Some("/etc/hosts")),
            // All of these run, or only `env` can tell.
            (b"#!/usr/bin/env -Sgit no-such-command\n", None),
            (b"#!/usr/bin/env -S\tgit log\n", None),
            (b"#!/usr/bin/env -u FOO sh\n", None),
            (b"#!/usr/bin/env -S -u FOO sh\n", None),
            (b"#!/usr/bin/env -S-u FOO sh\n", None),
            (b"#!/usr/bin/env -P /bin sh\n", None),
            (b"#!/usr/bin/env -S \"sh\" -e\n", None),
            (b"#!/usr/bin/env -S ${SHELL} -e\n", None),
            (b"#!/usr/bin/env ./no-such-program\n", None),
            (b"#!/usr/bin/env\n", None),
        ];
        for (text, missing) in cases {
            r.write("x.sh", text);
            let path = r.path().join("x.sh");
            std::fs::set_permissions(&path, PermissionsExt::from_mode(0o755)).unwrap();
            let shown = json(&r.rein(&["doctor", "--format", "json"]));
            let items = shown["items"].as_array().unwrap().iter();
            let found: Vec<&str> = items
                .filter(|i| i["key"] == "doctor-program-no-interpreter")
                .map(|i| i["params"]["interpreter"].as_str().unwrap().trim_end())
                .collect();
            let expected: Vec<&str> = missing.into_iter().collect();
            assert_eq!(found, expected, "{}", String::from_utf8_lossy(text));
        }
    }

    #[test]
    fn rein_has_to_be_on_path() {
        let (r, _remote) = healthy();
        let run = |command: &str, has_rein: bool| {
            let path = path_env(has_rein);
            r.rein_with_env(&[command, "--format", "json"], &[("PATH", &path)])
        };
        assert_eq!(json(&run("setup", true))["is_on_path"], true);
        assert_eq!(json(&run("setup", false))["is_on_path"], false);
        assert_eq!(run("doctor", true).status.code(), Some(0));
        let out = run("doctor", false);
        assert_eq!(out.status.code(), Some(1), "{}", said(&out));
        assert!(said(&out).contains("setup-not-on-path"), "{}", said(&out));
    }

    /// The hook calls whatever `rein` comes first.
    #[test]
    fn another_rein_on_path_is_named() {
        let (r, _remote) = healthy();
        let folder = tempfile::tempdir().unwrap();
        let name = if cfg!(windows) { "rein.exe" } else { "rein" };
        let other = folder.path().join(name);
        // A copy of any program that runs, but not of this one.
        std::fs::copy(fake_tool(), &other).unwrap();
        let run = |command: &str, args: &[&str]| {
            let own = path_env(true);
            let folders = std::env::split_paths(&own);
            let all = [folder.path().to_path_buf()].into_iter().chain(folders);
            let path = std::env::join_paths(all).unwrap();
            let args = [&[command], args].concat();
            r.rein_with_env(&args, &[("PATH", path.to_str().unwrap())])
        };
        let is_named = |text: &str| text.contains(folder.path().to_str().unwrap());
        for command in ["setup", "doctor"] {
            let out = run(command, &[]);
            assert_eq!(out.status.code(), Some(0), "{}", said(&out));
            assert!(is_named(&said(&out)), "{}", said(&out));
        }
        let shown = json(&run("setup", &["--format", "json"]));
        assert!(is_named(shown["other_on_path"].as_str().unwrap()));
        assert_eq!(shown["is_on_path"], true);

        // The same program in another place is no other one.
        std::fs::copy(env!("CARGO_BIN_EXE_rein"), &other).unwrap();
        for command in ["setup", "doctor"] {
            assert!(!is_named(&said(&run(command, &[]))), "{command}");
        }
        let shown = json(&run("setup", &["--format", "json"]));
        assert!(shown["other_on_path"].is_null());
    }

    #[test]
    fn a_result_that_is_no_longer_tracked_is_no_change() {
        let (r, _remote) = project("");
        edit(&r, "rein.toml", "\"{junit_dir}/a.xml\"", "\"out/a.xml\"");
        edit(&r, "rein.toml", "\"{junit_dir}/*.xml\"", "\"out/a.xml\"");
        r.write("out/a.xml", b"<testsuites/>");
        r.commit_all("a tracked result");
        r.git(&["branch", "-f", "main"]);
        r.git(&["rm", "-q", "out/a.xml"]);
        r.write(".gitignore", b"/.rein/out/\n/out/\n");
        r.commit_all("not tracked\n\nRein-Contract: tidy");
        let out = r.rein(&["verify", "full", "--mode", "commit", "--base", "main"]);
        assert_eq!(out.status.code(), Some(0), "{}", said(&out));
    }

    #[test]
    fn setup_needs_a_policy_and_a_base() {
        let r = TestRepo::new();
        let out = r.rein(&["setup"]);
        assert_eq!(out.status.code(), Some(2), "{}", said(&out));
        assert!(!hook(&r).exists());

        let (r, _remote) = project("");
        r.git(&["branch", "-D", "main"]);
        r.git(&["update-ref", "-d", "refs/remotes/origin/main"]);
        let out = r.rein(&["setup"]);
        assert_eq!(out.status.code(), Some(2), "{}", said(&out));
        assert!(said(&out).contains("set-head"), "{}", said(&out));
        assert!(!hook(&r).exists());
    }

    #[test]
    fn setup_speaks_json() {
        let (r, _remote) = project("");
        let first = json(&r.rein(&["setup", "--format", "json"]));
        assert_eq!(first["created"], true);
        assert!(first["hook"].as_str().unwrap().ends_with("pre-push"));
        let second = json(&r.rein(&["setup", "--format", "json"]));
        assert_eq!(second["created"], false);
    }

    /// Nothing is missing here. Each run of its checks leaves a trace.
    fn healthy() -> (TestRepo, tempfile::TempDir) {
        let (r, away) = project("");
        let trace = away.path().join("trace");
        let trace = trace.to_str().unwrap().replace('\\', "/");
        let args = "args = [\"--junit\"";
        edit(
            &r,
            "rein.toml",
            args,
            &format!("args = [\"--touch\", '{trace}', \"--junit\""),
        );
        r.commit_all("leave a trace");
        r.git(&["branch", "-f", "main"]);
        let out = r.rein(&["escapes", "--update-baseline"]);
        assert_eq!(out.status.code(), Some(0), "{}", said(&out));
        r.commit_all("baseline");
        r.git(&["branch", "-f", "main"]);
        setup(&r);
        std::fs::remove_file(away.path().join("trace")).unwrap();
        (r, away)
    }

    /// The exit code, and what is not as it should be.
    fn doctor(r: &TestRepo) -> (i64, Vec<(String, String)>) {
        let path = path_env(true);
        let out = r.rein_with_env(&["doctor", "--format", "json"], &[("PATH", &path)]);
        let shown = json(&out);
        let code = shown["exit_code"].as_i64().unwrap();
        assert_eq!(out.status.code().map(i64::from), Some(code), "{shown}");
        let items = shown["items"].as_array().unwrap().iter();
        let text = |item: &serde_json::Value, key: &str| item[key].as_str().unwrap().to_string();
        let items = items.map(|item| (text(item, "id"), text(item, "state")));
        (code, items.filter(|(_, state)| state != "ok").collect())
    }

    #[test]
    fn ac_061_doctor_names_what_is_missing() {
        type Break = fn(&TestRepo);
        const MISSING: &str = "\n[[check]]\nid = \"t:no\"\nkind = \"lint\"\nprogram = ";
        /// `main` goes on, and the branch has work of its own.
        fn on_main(r: &TestRepo, change: impl Fn()) {
            r.git(&["switch", "-q", "main"]);
            change();
            r.commit_all("main goes on");
            r.git(&["update-ref", "refs/remotes/origin/main", "main"]);
            r.git(&["switch", "-q", "work"]);
            r.write("cases.txt", b"pass:a,pass:b,pass:c");
        }
        let cases: [(&str, &[&str], Break); 18] = [
            ("main wants another version", &["version"], |r| {
                let own = format!("\"={}\"", env!("CARGO_PKG_VERSION"));
                on_main(r, || edit(r, "rein.toml", &own, "\"=9.9.9\""));
            }),
            ("main has a new program", &["program"], |r| {
                on_main(r, || append(r, &format!("{MISSING}\"no-such-program\"\n")));
            }),
            ("main is broken", &["policy"], |r| {
                on_main(r, || append(r, "\n[no_such_part]\n"));
            }),
            ("a repair of main", &[], |r| {
                on_main(r, || append(r, "\n[no_such_part]\n"));
                r.git(&["checkout", "-q", "cases.txt"]);
                append(r, "\n");
            }),
            ("a result that git tracks", &["results"], |r| {
                edit(r, "rein.toml", "\"{junit_dir}/*.xml\"", "\"out/*.xml\"");
                r.write(".gitignore", b"/.rein/out/\n/out/*.xml\n");
                r.write("out/a.xml", b"<testsuites/>");
                r.git(&["add", "-f", "out/a.xml"]);
            }),
            ("no commit", &["base"], |r| {
                r.git(&["update-ref", "-d", "HEAD"]);
            }),
            ("no baseline", &["baseline"], |r| {
                r.remove(".rein/baseline/tests.json");
            }),
            ("nothing", &[], |_| {}),
            ("another version", &["version"], |r| {
                let own = format!("\"={}\"", env!("CARGO_PKG_VERSION"));
                edit(r, "rein.toml", &own, "\"=9.9.9\"");
            }),
            ("a policy that nobody can read", &["policy"], |r| {
                append(r, "\n[no_such_part]\n");
            }),
            ("no owners", &["policy"], |r| r.remove("CODEOWNERS")),
            ("two programs", &["program", "program"], |r| {
                append(r, &format!("{MISSING}\"no-such-program\"\n"));
                let second = MISSING.replace("t:no", "t:no2");
                append(r, &format!("{second}\"./no/such/script\"\n"));
            }),
            ("no base", &["base"], |r| {
                r.git(&["branch", "-D", "main"]);
                r.git(&["update-ref", "-d", "refs/remotes/origin/main"]);
            }),
            ("no common commit", &["base"], |r| {
                r.git(&["switch", "-q", "--orphan", "alone"]);
                r.git(&["checkout", "-q", "main", "--", "."]);
                r.commit_all("alone");
            }),
            ("results that git sees", &["results"], |r| {
                edit(r, "rein.toml", "\"{junit_dir}/*.xml\"", "\"out/a.xml\"");
            }),
            ("records that git sees", &["results"], |r| {
                r.write(".gitignore", b"");
            }),
            ("no hook", &["hook"], |r| {
                std::fs::remove_file(hook(r)).unwrap();
            }),
            ("another hook", &["hook"], |r| {
                std::fs::write(hook(r), "#!/bin/sh\necho mine\n").unwrap();
            }),
        ];
        std::thread::scope(|scope| {
            for (what, expected, prepare) in cases {
                scope.spawn(move || {
                    let (r, away) = healthy();
                    prepare(&r);
                    let (code, items) = doctor(&r);
                    let ids: Vec<&str> = items.iter().map(|(id, _)| id.as_str()).collect();
                    assert_eq!(ids, expected, "{what}");
                    let is_advice = expected.iter().all(|id| ["hook", "baseline"].contains(id));
                    let state = if is_advice { "advice" } else { "problem" };
                    assert!(items.iter().all(|(_, s)| s == state), "{what}: {items:?}");
                    assert_eq!(code, i64::from(!is_advice), "{what}");
                    assert!(!away.path().join("trace").exists(), "{what}: a check ran");
                });
            }
        });
    }

    #[test]
    fn doctor_names_everything_at_once() {
        let (r, _remote) = project("");
        edit(
            &r,
            "rein.toml",
            &format!("\"={}\"", env!("CARGO_PKG_VERSION")),
            "\"=9.9.9\"",
        );
        r.remove("CODEOWNERS");
        r.write(".gitignore", b"");
        let (code, items) = doctor(&r);
        let ids: Vec<&str> = items.iter().map(|(id, _)| id.as_str()).collect();
        let expected = ["version", "policy", "results", "baseline", "hook"];
        assert_eq!((code, &ids[..]), (1, &expected[..]));

        let shown = |lang: &str| {
            let out = r.rein(&["doctor", "--lang", lang]);
            assert_eq!(out.status.code(), Some(1));
            said(&out)
        };
        let en = shown("en");
        for named in ["9.9.9", "CODEOWNERS", ".rein/out", "t:test", "rein setup"] {
            assert!(en.contains(named), "{named}: {en}");
        }
        assert_ne!(en, shown("ko"));
        let raw = |lang: &str| {
            r.rein(&["doctor", "--format", "json", "--lang", lang])
                .stdout
        };
        assert_eq!(raw("en"), raw("ko"));
    }

    #[test]
    fn doctor_needs_a_repository_with_rein() {
        let r = TestRepo::new();
        let out = r.rein(&["doctor"]);
        assert_eq!(out.status.code(), Some(2), "{}", said(&out));
        assert!(said(&out).contains("rein init"), "{}", said(&out));
        let shown = json(&r.rein(&["doctor", "--format", "json"]));
        assert_eq!(shown["exit_code"], 2);
        assert_eq!(shown["items"][0]["finding"]["message_key"], "cfg-missing");
        assert_eq!(shown["schema_version"], 1);
        let nowhere = tempfile::tempdir().unwrap();
        let mut command = r.rein_command(&["doctor"]);
        let out = command.current_dir(nowhere.path()).output().unwrap();
        assert_eq!(out.status.code(), Some(2), "{}", said(&out));
    }

    #[test]
    fn doctor_takes_another_base() {
        let (r, _remote) = healthy();
        r.git(&["branch", "-m", "main", "trunk"]);
        r.git(&["update-ref", "-d", "refs/remotes/origin/main"]);
        assert_eq!(doctor(&r).0, 1);
        let path = path_env(true);
        let out = r.rein_with_env(&["doctor", "--base", "trunk"], &[("PATH", &path)]);
        assert_eq!(out.status.code(), Some(0), "{}", said(&out));
        let out = r.rein(&["doctor", "--base", "no-such"]);
        assert_eq!(out.status.code(), Some(1), "{}", said(&out));
        assert!(said(&out).contains("no-such"), "{}", said(&out));
    }

    /// The blocks of code, each with its language, and the headings by depth.
    fn parts(text: &str) -> (Vec<(String, String)>, Vec<usize>) {
        let (mut blocks, mut depths) = (vec![], vec![]);
        let mut open: Option<(String, String)> = None;
        for line in text.lines() {
            match (&mut open, line.strip_prefix("```")) {
                (None, Some(language)) => open = Some((language.to_string(), String::new())),
                (Some(_), Some(_)) => blocks.extend(open.take()),
                (Some((_, block)), None) => *block += &format!("{line}\n"),
                (None, None) if line.starts_with('#') => {
                    depths.push(line.split(' ').next().unwrap().len());
                }
                (None, None) => {}
            }
        }
        assert_eq!(open, None, "a block is never closed");
        (blocks, depths)
    }

    fn recipes(lang: &str) -> BTreeMap<String, String> {
        let folder = rein_root().join("docs").join(lang).join("recipes");
        let entries = std::fs::read_dir(folder).unwrap();
        let read = |path: PathBuf| {
            let name = path.file_stem().unwrap().to_str().unwrap().to_string();
            // git may have written the line ends of Windows.
            let text = std::fs::read_to_string(path).unwrap().replace("\r\n", "\n");
            (name, text)
        };
        entries.map(|entry| read(entry.unwrap().path())).collect()
    }

    #[test]
    fn ac_062_recipes_are_what_ci_runs() {
        let (en, ko) = (recipes("en"), recipes("ko"));
        let names: Vec<&str> = en.keys().map(String::as_str).collect();
        assert_eq!(names, ["gradle", "nextest", "pytest"]);
        assert!(en.keys().eq(ko.keys()));
        let workflow = rein_root().join(".github/workflows/ci.yml");
        let workflow = std::fs::read_to_string(workflow).unwrap();
        for (name, text) in &en {
            let (blocks, depths) = parts(text);
            assert_eq!(
                (&blocks, &depths),
                (&parts(&ko[name]).0, &parts(&ko[name]).1)
            );
            let matrix = workflow
                .lines()
                .find(|l| l.trim_start().starts_with("fixture: ["));
            assert!(matrix.unwrap().contains(name), "CI does not judge {name}");

            let fixture = rein_root().join("fixtures").join(name);
            let read = |file: &str| {
                let text = std::fs::read_to_string(fixture.join(file)).unwrap();
                text.replace("\r\n", "\n")
            };
            let mut files = vec![read("rein.toml")];
            if name == "nextest" {
                files.insert(0, read(".config/nextest.toml"));
            }
            let shown = blocks.iter().filter(|(language, _)| language == "toml");
            let shown: Vec<&String> = shown.map(|(_, block)| block).collect();
            assert_eq!(shown, files.iter().collect::<Vec<_>>(), "{name}");

            let commands = blocks.iter().filter(|(language, _)| language == "sh");
            let commands = commands.flat_map(|(_, block)| block.lines());
            let inits: Vec<&str> = commands.filter(|l| l.starts_with("rein init")).collect();
            assert!(!inits.is_empty(), "{name}");
            for line in inits {
                let words = split_command(line).unwrap_or_else(|e| panic!("{line}: {e:?}"));
                let words: Vec<&str> = words[1..].iter().map(String::as_str).collect();
                // The options are read before rein looks for a repository.
                let nowhere = tempfile::tempdir().unwrap();
                let mut command = TestRepo::new().rein_command(&words);
                let out = command.current_dir(nowhere.path()).output().unwrap();
                assert!(
                    said(&out).contains("[CORE-GIT-001]"),
                    "{line}: {}",
                    said(&out)
                );
            }
        }
    }

    #[test]
    fn init_points_to_pages_that_exist() {
        const ROOT: &str = env!("CARGO_PKG_REPOSITORY");
        for lang in ["en", "ko"] {
            let r = TestRepo::new();
            let args = [
                "init",
                "--lint",
                "git version",
                "--owner",
                "@me",
                "--lang",
                lang,
            ];
            let out = r.rein(&args);
            assert_eq!(out.status.code(), Some(0), "{}", said(&out));
            assert!(said(&out).contains("`rein setup`"), "{}", said(&out));
            let config = std::fs::read_to_string(r.path().join("rein.toml")).unwrap();
            let recipes = format!("/tree/main/docs/{lang}/recipes");
            let contracts = format!("/blob/main/docs/{lang}/contracts.md");
            for (text, there) in [(said(&out), contracts), (config, recipes)] {
                let at = text
                    .find(ROOT)
                    .unwrap_or_else(|| panic!("no link in {text}"));
                let link = text[at + ROOT.len()..].split_whitespace().next().unwrap();
                assert_eq!(link, there);
                let (_, path) = link.split_once("/main/").unwrap();
                assert!(rein_root().join(path).exists(), "{link}");
            }
        }
    }

    #[test]
    fn doctor_shows_a_program_once() {
        let (r, _remote) = healthy();
        let check = |id: &str, folder: &str, program: &str| {
            format!(
                "\n[[check]]\nid = \"{id}\"\nkind = \"lint\"\ncwd = \"{folder}\"\nprogram = \"{program}\"\n"
            )
        };
        let more = [
            check("t:1", "a", "git"),
            check("t:2", "b", "git"),
            check("t:3", "a", "./x.sh"),
        ]
        .concat();
        r.write("a/x.sh", b"#!/bin/sh\n");
        r.write("b/y", b"");
        let path = r.path().join("rein.toml");
        std::fs::write(&path, std::fs::read_to_string(&path).unwrap() + &more).unwrap();
        let shown = json(&r.rein(&["doctor", "--format", "json"]));
        let items = shown["items"].as_array().unwrap().iter();
        let programs = items.filter(|i| i["params"]["program"] == "git");
        assert_eq!(programs.count(), 1, "{shown}");
        // git and the system would start the script only with permission.
        #[cfg(unix)]
        assert!(
            shown.to_string().contains("doctor-program-not-executable"),
            "{shown}"
        );
    }
}
