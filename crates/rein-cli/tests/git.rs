mod common;

use common::TestRepo;
use rein_core::git::{ChangeKind, Git, GitError, RepoPath};

fn changes(r: &TestRepo, base: &str) -> Vec<(String, ChangeKind)> {
    let g = Git::discover(r.path()).unwrap();
    let mb = g.merge_base(base, "HEAD").unwrap().unwrap();
    g.worktree_changes(&mb)
        .unwrap()
        .into_iter()
        .map(|c| (c.path.display(), c.kind))
        .collect()
}

#[test]
fn worktree_changes_include_staged_unstaged_untracked_and_deleted() {
    let r = TestRepo::new();
    r.write("a.txt", b"1");
    r.write("gone.txt", b"x");
    let base = r.commit_all("base");
    r.git(&["checkout", "-q", "-b", "feat"]);
    r.write("a.txt", b"2");
    r.write("b.txt", b"new");
    r.git(&["add", "b.txt"]);
    r.write("c.txt", b"untracked");
    r.remove("gone.txt");
    assert_eq!(
        changes(&r, &base),
        vec![
            ("a.txt".to_string(), ChangeKind::Modified),
            ("b.txt".to_string(), ChangeKind::Added),
            ("c.txt".to_string(), ChangeKind::Untracked),
            ("gone.txt".to_string(), ChangeKind::Deleted),
        ]
    );
}

#[test]
fn change_set_is_relative_to_merge_base_not_base_tip() {
    let r = TestRepo::new();
    r.git(&["checkout", "-q", "-b", "feat"]);
    r.write("f.txt", b"feature");
    r.commit_all("feature");
    r.git(&["checkout", "-q", "main"]);
    r.write("m.txt", b"main moved on");
    r.commit_all("main");
    r.git(&["checkout", "-q", "feat"]);
    assert_eq!(
        changes(&r, "main"),
        vec![("f.txt".to_string(), ChangeKind::Added)]
    );
}

#[test]
fn ignores_rein_out_and_gitignored_files() {
    let r = TestRepo::new();
    r.write(".gitignore", b"ignored.log\n");
    let base = r.commit_all("ignore");
    r.write(".rein/out/run-1/summary.json", b"{}");
    r.write("ignored.log", b"noise");
    assert_eq!(changes(&r, &base), vec![]);
    let g = Git::discover(r.path()).unwrap();
    assert!(g.dirty_paths().unwrap().is_empty());
}

#[test]
fn default_base_prefers_main() {
    let r = TestRepo::new();
    let g = Git::discover(r.path()).unwrap();
    assert_eq!(g.default_base().unwrap().as_deref(), Some("main"));
}

/// `git push` alone sets no `origin/HEAD`, and the local `main` may be the very
/// thing to judge.
#[test]
fn default_base_prefers_what_is_pushed() {
    let r = TestRepo::new();
    let there = tempfile::tempdir().unwrap();
    let there = there.path().to_str().unwrap();
    r.git(&["init", "-q", "--bare", there]);
    r.git(&["remote", "add", "origin", there]);
    r.git(&["push", "-q", "origin", "main"]);
    let g = Git::discover(r.path()).unwrap();
    assert_eq!(g.default_base().unwrap().as_deref(), Some("origin/main"));
    r.git(&["update-ref", "refs/remotes/origin/next", "main"]);
    let head = ["refs/remotes/origin/HEAD", "refs/remotes/origin/next"];
    r.git(&["symbolic-ref", head[0], head[1]]);
    assert_eq!(g.default_base().unwrap().as_deref(), Some("origin/next"));
}

#[test]
fn missing_base_is_none() {
    let r = TestRepo::new();
    let g = Git::discover(r.path()).unwrap();
    assert_eq!(g.rev_parse("nope").unwrap(), None);
    assert_eq!(g.rev_parse("--help").unwrap(), None);
    assert_eq!(g.rev_parse("main").unwrap(), Some(g.head().unwrap()));
}

#[test]
fn discover_outside_repo_is_not_a_repo() {
    let dir = tempfile::tempdir().unwrap();
    assert!(matches!(Git::discover(dir.path()), Err(GitError::NotARepo)));
}

#[test]
fn dirty_paths_lists_modified_and_untracked() {
    let r = TestRepo::new();
    let g = Git::discover(r.path()).unwrap();
    assert!(g.dirty_paths().unwrap().is_empty());
    r.write("README.md", b"changed\n");
    r.write("new.txt", b"n");
    let dirty: Vec<String> = g
        .dirty_paths()
        .unwrap()
        .into_iter()
        .map(|p| p.display())
        .collect();
    assert_eq!(dirty, vec!["README.md".to_string(), "new.txt".to_string()]);
}

#[test]
fn tracked_files_in_rein_out_are_changes() {
    let r = TestRepo::new();
    let base = r.git(&["rev-parse", "HEAD"]).trim().to_string();
    r.write(".rein/out/run.sh", b"echo\n");
    r.commit_all("someone committed it");
    r.write(".rein/out/run-1/summary.json", b"{}");
    let expected = vec![(".rein/out/run.sh".to_string(), ChangeKind::Added)];
    assert_eq!(changes(&r, &base), expected);
}

/// No setting may hide that another commit of a submodule is used.
#[test]
fn submodule_changes_are_seen_whatever_the_settings() {
    let r = TestRepo::new();
    r.write("lib/a.txt", b"1");
    r.git(&["-C", "lib", "init", "-q"]);
    r.git(&["-C", "lib", "add", "-A"]);
    r.git(&["-C", "lib", "commit", "-q", "-m", "one"]);
    let modules = b"[submodule \"lib\"]\n\tpath = lib\n\turl = ./lib\n\tignore = all\n";
    r.write(".gitmodules", modules);
    r.commit_all("add lib");
    r.git(&["config", "diff.ignoreSubmodules", "all"]);
    let g = Git::discover(r.path()).unwrap();
    let base = g.head().unwrap();
    assert_eq!(changes(&r, &base), vec![]);

    r.git(&["-C", "lib", "commit", "-q", "--allow-empty", "-m", "two"]);
    let bumped = vec![("lib".to_string(), ChangeKind::Modified)];
    let dirty = |g: &Git| -> Vec<String> {
        let paths = g.dirty_paths().unwrap();
        paths.iter().map(RepoPath::display).collect()
    };
    assert_eq!(changes(&r, &base), bumped);
    assert_eq!(dirty(&g), ["lib"]);
    assert!(g.patch_id(&base).unwrap().is_some());

    let sha = r.git(&["-C", "lib", "rev-parse", "HEAD"]);
    let entry = format!("160000,{},lib", sha.trim());
    r.git(&["update-index", "--cacheinfo", &entry]);
    r.git(&["commit", "-q", "--allow-empty", "-m", "bump lib"]);
    assert_ne!(
        r.git(&["ls-tree", &base, "lib"]),
        r.git(&["ls-tree", "HEAD", "lib"])
    );
    assert_eq!(changes(&r, &base), bumped);
    assert!(dirty(&g).is_empty());
}

#[test]
fn patch_id_is_none_for_empty_diff_and_some_otherwise() {
    let r = TestRepo::new();
    let g = Git::discover(r.path()).unwrap();
    let head = g.head().unwrap();
    assert_eq!(g.patch_id(&head).unwrap(), None);
    r.write("README.md", b"changed\n");
    assert!(g.patch_id(&head).unwrap().is_some());
}

#[test]
fn shallow_flag_is_false_for_full_clone() {
    let r = TestRepo::new();
    assert!(!Git::discover(r.path()).unwrap().is_shallow().unwrap());
}

fn repo_path(path: &str) -> RepoPath {
    RepoPath::from_git(path.as_bytes()).unwrap()
}

#[test]
fn reads_files_of_a_commit_not_the_worktree() {
    let r = TestRepo::new();
    r.write("contracts/a/acceptance.toml", b"committed\n");
    r.write("contracts/a/spec.md", b"no newline at the end");
    r.write("contracts/a/\u{d55c}\u{ae00} \u{ba54}\u{baa8}.md", b"");
    r.write("contracts-old/x.md", b"another folder");
    let commit = r.commit_all("contract");
    r.write("contracts/a/acceptance.toml", b"edited\n");
    r.write("contracts/b/spec.md", b"untracked");
    let g = Git::discover(r.path()).unwrap();
    let files = g.list_files(&commit, "contracts").unwrap();
    let names: Vec<String> = files.iter().map(|p| p.display()).collect();
    assert_eq!(
        names,
        [
            "contracts/a/acceptance.toml",
            "contracts/a/spec.md",
            "contracts/a/\u{d55c}\u{ae00} \u{ba54}\u{baa8}.md"
        ]
    );
    let contents = g.read_files(&commit, &files).unwrap();
    assert_eq!(
        contents,
        [&b"committed\n"[..], b"no newline at the end", b""]
    );
}

#[test]
fn missing_directory_lists_nothing() {
    let r = TestRepo::new();
    let g = Git::discover(r.path()).unwrap();
    assert_eq!(g.list_files("HEAD", "contracts").unwrap(), vec![]);
    assert!(g.read_files("HEAD", &[]).unwrap().is_empty());
}

#[test]
fn files_that_cannot_be_read_are_errors() {
    let r = TestRepo::new();
    let g = Git::discover(r.path()).unwrap();
    for path in ["absent.md", "a\nREADME.md"] {
        let read = g.read_files("HEAD", &[repo_path("README.md"), repo_path(path)]);
        assert!(read.is_err(), "{path:?}");
    }
}

#[test]
fn many_files_are_read_without_blocking() {
    let r = TestRepo::new();
    let paths: Vec<String> = (0..40).map(|i| format!("big/{i:02}.txt")).collect();
    for (i, path) in paths.iter().enumerate() {
        r.write(path, &vec![b'a' + (i % 26) as u8; 256 * 1024]);
    }
    r.commit_all("big");
    let g = Git::discover(r.path()).unwrap();
    let paths: Vec<RepoPath> = paths.iter().map(|p| repo_path(p)).collect();
    let contents = g.read_files("HEAD", &paths).unwrap();
    assert_eq!(contents.len(), 40);
    for (i, content) in contents.iter().enumerate() {
        assert_eq!(content.len(), 256 * 1024);
        assert_eq!(content[0], b'a' + (i % 26) as u8);
    }
}

fn trailers(r: &TestRepo) -> Vec<String> {
    let g = Git::discover(r.path()).unwrap();
    let base = g.merge_base("main", "HEAD").unwrap().unwrap();
    g.trailers(&base, "Rein-Contract").unwrap()
}

#[test]
fn trailers_come_from_the_branch_only() {
    let r = TestRepo::new();
    r.commit_all("setup\n\nRein-Contract: old");
    r.git(&["checkout", "-q", "-b", "feat"]);
    assert_eq!(trailers(&r), Vec::<String>::new());
    r.commit_all("first\n\nRein-Contract: one\nRein-Contract:");
    r.commit_all("second\n\nbody\n\nReviewed-by: x\nrein-contract:  two ");
    r.commit_all("third\n\nRein-Contract: one");
    assert_eq!(trailers(&r), ["one", "two"]);
    r.git(&["checkout", "-q", "main"]);
    r.commit_all("later\n\nRein-Contract: old");
    r.git(&["checkout", "-q", "feat"]);
    r.git(&["merge", "-q", "--no-edit", "main"]);
    assert_eq!(trailers(&r), ["one", "two"]);
}

#[test]
fn trailers_survive_crlf_and_local_config() {
    let r = TestRepo::new();
    r.git(&["checkout", "-q", "-b", "feat"]);
    let message = "m\r\n\r\nRein-Contract: x\r\n";
    r.git(&[
        "commit",
        "-q",
        "--allow-empty",
        "--cleanup=verbatim",
        "-m",
        message,
    ]);
    r.git(&["config", "trailer.separators", "="]);
    r.git(&["config", "log.showSignature", "true"]);
    assert_eq!(trailers(&r), ["x"]);
}

#[test]
fn a_line_in_the_middle_of_a_message_is_not_a_trailer() {
    let r = TestRepo::new();
    r.git(&["checkout", "-q", "-b", "feat"]);
    r.commit_all("m\n\nRein-Contract: x\n\nMore text.");
    assert_eq!(trailers(&r), Vec::<String>::new());
}

#[test]
fn read_optional_tells_missing_from_broken() {
    let r = TestRepo::new();
    r.write("docs/a.md", b"text");
    r.commit_all("docs");
    let g = Git::discover(r.path()).unwrap();
    let read = |commit: &str, path: &str| g.read_optional(commit, path);
    let content = read("HEAD", "docs/a.md").unwrap();
    assert_eq!(content.as_deref(), Some(&b"text"[..]));
    assert_eq!(read("HEAD", "absent.md").unwrap(), None);
    assert_eq!(read("HEAD", "docs/absent.md").unwrap(), None);
    assert_eq!(read("HEAD", "README.md/x").unwrap(), None);
    assert!(read("HEAD", "docs").is_err());
    assert!(read("nope", "README.md").is_err());
}

#[cfg(unix)]
#[test]
fn read_optional_rejects_symbolic_links() {
    let r = TestRepo::new();
    std::os::unix::fs::symlink("README.md", r.path().join("link.md")).unwrap();
    r.commit_all("link");
    let g = Git::discover(r.path()).unwrap();
    let error = g.read_optional("HEAD", "link.md").unwrap_err();
    assert!(error.to_string().contains("link.md"), "{error}");
}

#[test]
fn worktree_files_are_those_on_disk() {
    let r = TestRepo::new();
    r.write(".gitignore", b"ignored.log\n");
    r.write("a.txt", b"a");
    r.write("b.txt", b"b");
    r.write(".rein/out/y", b"committed");
    r.commit_all("files");
    r.remove("b.txt");
    r.write("c.txt", b"untracked");
    r.write("ignored.log", b"noise");
    r.write(".rein/out/x", b"rein's own");
    let g = Git::discover(r.path()).unwrap();
    let files = g.worktree_files().unwrap();
    let files: Vec<String> = files.iter().map(|p| p.display()).collect();
    assert_eq!(
        files,
        [".gitignore", ".rein/out/y", "README.md", "a.txt", "c.txt"]
    );
}

#[test]
fn unmerged_drops_what_the_base_tip_already_has() {
    let r = TestRepo::new();
    r.git(&["checkout", "-q", "-b", "feat"]);
    r.write("merged.txt", b"1");
    r.write("edited.txt", b"1");
    r.commit_all("feature");
    r.git(&["checkout", "-q", "main"]);
    r.git(&["merge", "-q", "--squash", "feat"]);
    r.commit_all("squashed");
    r.git(&["checkout", "-q", "feat"]);
    r.write("edited.txt", b"2");
    r.write("new.txt", b"1");
    let g = Git::discover(r.path()).unwrap();
    let base = g.rev_parse("main").unwrap().unwrap();
    let merge_base = g.merge_base("main", "HEAD").unwrap().unwrap();
    let changes = g.worktree_changes(&merge_base).unwrap();
    assert_eq!(changes.len(), 3);
    let left = g.unmerged(&base, &merge_base, &changes).unwrap();
    let left: Vec<String> = left.iter().map(|c| c.path.display()).collect();
    assert_eq!(left, ["edited.txt", "new.txt"]);
    let all = g.unmerged(&merge_base, &merge_base, &changes).unwrap();
    assert_eq!(all.len(), 3);
}
