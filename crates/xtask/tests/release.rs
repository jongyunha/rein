mod install {
    use std::collections::BTreeSet;
    use std::path::{Path, PathBuf};
    use std::process::Command;

    use tempfile::TempDir;
    use xtask::{docs, release};

    fn root() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
    }

    fn read(path: &str) -> String {
        std::fs::read_to_string(root().join(path)).unwrap()
    }

    fn git(repo: &TempDir, args: &[&str]) {
        let mut command = Command::new("git");
        // A hook hands its repository down.
        for name in ["GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE"] {
            command.env_remove(name);
        }
        command.current_dir(repo.path()).args([
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@example.invalid",
            "-c",
            "commit.gpgsign=false",
        ]);
        let out = command.args(args).output().unwrap();
        let said = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "{args:?}: {said}");
    }

    fn write(repo: &TempDir, path: &str, text: &str) {
        std::fs::create_dir_all(repo.path().join("docs/en")).unwrap();
        std::fs::write(repo.path().join(path), text).unwrap();
    }

    /// Version 1.2.3, on `main` here and on the remote.
    fn project() -> TempDir {
        let repo = tempfile::tempdir().unwrap();
        write(
            &repo,
            "Cargo.toml",
            "[workspace.package]\nversion = \"1.2.3\"\n",
        );
        write(&repo, "rein.toml", "rein = \"=1.2.3\"\n");
        write(&repo, "README.md", "read");
        write(&repo, "README.ko.md", "읽기");
        docs::update(repo.path(), &["README.md".into()]).unwrap();
        git(&repo, &["init", "-q", "-b", "main"]);
        git(&repo, &["add", "-A"]);
        git(&repo, &["commit", "-q", "-m", "x"]);
        git(&repo, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
        repo
    }

    fn problems(repo: &TempDir, tag: &str) -> Vec<String> {
        release::check(repo.path(), tag).unwrap()
    }

    #[test]
    fn ac_068_a_release_is_what_main_says() {
        let repo = project();
        assert_eq!(problems(&repo, "v1.2.3"), Vec::<String>::new());
        for tag in ["1.2.3", "v1.2.4", "v1.2.3-rc.1", ""] {
            assert_eq!(problems(&repo, tag).len(), 1, "{tag}");
        }
        // An older commit of main is fine.
        git(&repo, &["commit", "-q", "--allow-empty", "-m", "newer"]);
        git(&repo, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
        git(&repo, &["switch", "-q", "--detach", "HEAD^"]);
        assert_eq!(problems(&repo, "v1.2.3"), Vec::<String>::new());

        // All that is wrong is said at once.
        write(&repo, "rein.toml", "rein = \"^1.2\"\n");
        write(&repo, "README.md", "read me");
        git(&repo, &["commit", "-qam", "beside main"]);
        let found = problems(&repo, "v2.0.0");
        assert_eq!(found.len(), 4, "{found:?}");
        for part in ["v1.2.3", "=1.2.3", "README.md", "origin/main"] {
            assert!(found.iter().any(|p| p.contains(part)), "{part}: {found:?}");
        }

        // Where nobody can tell, it is an error and not a yes.
        git(&repo, &["update-ref", "-d", "refs/remotes/origin/main"]);
        assert!(release::check(repo.path(), "v1.2.3").is_err());
    }

    /// `(name, text)` of each job.
    fn jobs(workflow: &str) -> Vec<(String, String)> {
        let (_, jobs) = workflow.split_once("\njobs:\n").unwrap();
        let mut found: Vec<(String, String)> = vec![];
        for line in jobs.lines() {
            let name = line.strip_prefix("  ").and_then(|l| l.strip_suffix(':'));
            match name.filter(|n| !n.starts_with([' ', '#'])) {
                Some(name) => found.push((name.to_string(), String::new())),
                None => {
                    if let Some((_, text)) = found.last_mut() {
                        text.push_str(line);
                        text.push('\n');
                    }
                }
            }
        }
        found
    }

    fn indent(line: &str) -> usize {
        line.len() - line.trim_start_matches([' ', '-']).len()
    }

    /// What the shells of a workflow run, with the lines that follow `run: |`.
    fn commands(workflow: &str) -> Vec<String> {
        let lines: Vec<&str> = workflow.lines().collect();
        let mut found = vec![];
        for (at, line) in lines.iter().enumerate() {
            let key = line.trim_start_matches([' ', '-']);
            if let Some(first) = key.strip_prefix("run:") {
                let rest = lines[at + 1..].iter();
                let more = rest.take_while(|l| l.trim().is_empty() || indent(l) > indent(line));
                let more: Vec<&str> = more.copied().collect();
                let first = first.trim().trim_start_matches('|');
                found.push(format!("{first}\n{}", more.join("\n")));
            }
        }
        found
    }

    /// What the job that may write calls. None of it comes from this repository
    /// or was built from it.
    const DRAFT: [&str; 17] = [
        "cd",
        "test",
        "mkdir",
        "for",
        "done",
        "tar",
        "unzip",
        "sha256sum",
        "cat",
        "gh",
        "if",
        "fi",
        "echo",
        "exit",
        "case",
        "names=$(gh",
        "pre=false",
    ];

    #[test]
    fn ac_069_the_release_job_is_narrow() {
        let folder = std::fs::read_dir(root().join(".github/workflows")).unwrap();
        let names = folder.map(|e| e.unwrap().file_name().into_string().unwrap());
        let names: BTreeSet<String> = names.collect();
        assert!(names.contains("ci.yml") && names.contains("release.yml"));
        for name in names {
            let text = read(&format!(".github/workflows/{name}"));
            let uses = text.lines().filter_map(|line| line.split_once("uses: "));
            let uses: Vec<&str> = uses.map(|(_, used)| used).collect();
            for used in uses.iter().filter(|used| !used.starts_with("./")) {
                let commit = used.split_once('@').unwrap().1;
                let commit = commit.split(' ').next().unwrap();
                let is_sha = commit.len() == 40 && commit.chars().all(|c| c.is_ascii_hexdigit());
                assert!(is_sha, "{name}: {used}");
            }
            for command in commands(&text) {
                assert!(!command.contains("${{"), "{name}: {command}");
            }
            let (top, _) = text.split_once("\njobs:\n").unwrap();
            assert!(
                top.contains("\npermissions:\n  contents: read\n\n"),
                "{name}"
            );
            assert!(!top.contains("write"), "{name}");
            for (job, text) in jobs(&text) {
                let may_write = text.contains(": write") || text.contains("write-all");
                let is_draft = name == "release.yml" && job == "draft";
                assert_eq!(may_write, is_draft, "{name}: {job}");
            }
        }
    }

    #[test]
    fn ac_069_a_draft_is_what_was_checked() {
        let jobs = jobs(&read(".github/workflows/release.yml"));
        let names: Vec<&str> = jobs.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(names, ["check", "ci", "build", "draft"]);
        let (check, draft) = (&jobs[0].1, &jobs[3].1);
        // Only a tag that was pushed, and never a run by hand.
        let only = "    if: github.event_name == 'push' && startsWith(github.ref, 'refs/tags/v')\n";
        assert!(check.contains(only) && draft.contains(only));
        assert!(draft.contains("    needs: [check, ci, build]\n"));
        let gate = "cargo xtask release-check \"$TAG\"";
        assert!(commands(check).iter().any(|c| c.trim() == gate));
        assert!(!check.contains("continue-on-error"));

        assert!(!draft.contains("actions/checkout"));
        let draft = commands(draft);
        for line in draft.iter().flat_map(|c| c.lines()) {
            let word = line.split_whitespace().next();
            let is_known = |w: &str| w == "#" || w == "--title" || DRAFT.contains(&w);
            assert!(word.is_none_or(is_known), "{line}");
        }
        // The tag has not moved, and nobody has made a release of it.
        let make = draft.last().unwrap();
        let at = |part: &str| make.find(part).unwrap_or_else(|| panic!("{part}: {make}"));
        let create = at("gh release create \"$TAG\" --draft --verify-tag");
        assert!(at("= \"$GITHUB_SHA\"") < create);
        assert!(at("gh release list") < create);
        assert!(at("--prerelease=\"$pre\"") > create);
    }

    #[test]
    fn ac_069_the_scripts_know_what_is_built() {
        let release = read(".github/workflows/release.yml");
        let targets = release.lines().filter_map(|l| l.split_once("target: "));
        let built: BTreeSet<String> = targets.map(|(_, target)| target.to_string()).collect();
        assert_eq!(built.len(), 5, "{built:?}");
        let known = |script: &str| -> BTreeSet<String> {
            let text = read(script);
            let words = text.split(|c: char| !(c.is_ascii_alphanumeric() || "-_.".contains(c)));
            let names = words.filter_map(|word| {
                let name = word.strip_prefix("rein-")?;
                let name = name.strip_suffix(".tar.gz").or(name.strip_suffix(".zip"))?;
                Some(name.to_string())
            });
            names.collect()
        };
        assert_eq!(known("install.sh"), built);
        assert_eq!(
            known("install.ps1"),
            ["x86_64-pc-windows-msvc".to_string()].into()
        );
    }
}
