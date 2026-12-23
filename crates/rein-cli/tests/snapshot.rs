mod common;

use common::TestRepo;
use rein_core::git::Git;
use rein_core::snapshot::{
    EntryKind, Mode, Snapshot, changed_between, default_mode, take_snapshot,
};

fn snap(r: &TestRepo) -> Snapshot {
    let g = Git::discover(r.path()).unwrap();
    let mb = g.merge_base("main", "HEAD").unwrap().unwrap();
    take_snapshot(&g, &mb).unwrap()
}

fn changed(a: &Snapshot, b: &Snapshot) -> Vec<String> {
    changed_between(a, b).iter().map(|p| p.display()).collect()
}

/// A repo on branch `feat` whose committed file a.txt is modified.
fn repo_with_change(content: &[u8]) -> TestRepo {
    let r = TestRepo::new();
    r.write("a.txt", b"base\n");
    r.commit_all("a");
    r.git(&["checkout", "-q", "-b", "feat"]);
    r.write("a.txt", content);
    r
}

#[test]
fn hash_is_stable_and_sensitive_to_content() {
    let r = repo_with_change(b"one\n");
    let first = snap(&r);
    assert_eq!(first.content_hash, snap(&r).content_hash);
    assert!(first.content_hash.starts_with("sha256:"));
    assert_eq!(first.content_hash.len(), 71);
    r.write("a.txt", b"onf\n");
    let second = snap(&r);
    assert_ne!(first.content_hash, second.content_hash);
    assert_eq!(changed(&first, &second), vec!["a.txt"]);
}

#[test]
fn whitespace_only_change_changes_hash() {
    let r = repo_with_change(b"x = 1\n");
    let first = snap(&r);
    r.write("a.txt", b"x  = 1\n");
    assert_ne!(first.content_hash, snap(&r).content_hash);
}

#[test]
fn committing_the_same_content_keeps_the_hash() {
    let r = repo_with_change(b"one\n");
    r.write("new.txt", b"n\n");
    let before = snap(&r);
    r.commit_all("commit it");
    assert_eq!(before.content_hash, snap(&r).content_hash);
}

#[test]
fn deleted_file_is_part_of_hash() {
    let r = repo_with_change(b"one\n");
    let first = snap(&r);
    r.remove("a.txt");
    let second = snap(&r);
    assert_ne!(first.content_hash, second.content_hash);
    let kinds: Vec<EntryKind> = second.entries.values().map(|(k, _)| *k).collect();
    assert_eq!(kinds, vec![EntryKind::Deleted]);
}

#[test]
fn new_untracked_file_after_start_is_detected() {
    let r = repo_with_change(b"one\n");
    let first = snap(&r);
    r.write("cache/tmp.db", b"");
    assert_eq!(changed(&first, &snap(&r)), vec!["cache/tmp.db"]);
}

#[test]
fn content_hash_handles_unusual_paths() {
    let r = repo_with_change(b"one\n");
    r.write("with space.txt", b"1");
    r.write("한글 파일.txt", b"2");
    let s = snap(&r);
    let names: Vec<String> = s.entries.keys().map(|p| p.display()).collect();
    assert!(names.contains(&"with space.txt".to_string()), "{names:?}");
    assert!(names.contains(&"한글 파일.txt".to_string()), "{names:?}");
    assert!(s.entries.values().all(|(k, _)| *k == EntryKind::File));

    #[cfg(target_os = "linux")]
    {
        use std::os::unix::ffi::OsStrExt;
        let raw = b"bad-\xff.txt";
        std::fs::write(r.path().join(std::ffi::OsStr::from_bytes(raw)), b"3").unwrap();
        let s2 = snap(&r);
        let (_, entry) = s2
            .entries
            .iter()
            .find(|(p, _)| p.as_bytes() == raw)
            .expect("raw path kept as bytes");
        assert_eq!(entry.0, EntryKind::File);
    }
}

#[cfg(unix)]
#[test]
fn exec_bit_changes_hash() {
    use std::os::unix::fs::PermissionsExt;
    let r = repo_with_change(b"one\n");
    let first = snap(&r);
    std::fs::set_permissions(
        r.path().join("a.txt"),
        std::fs::Permissions::from_mode(0o755),
    )
    .unwrap();
    assert_eq!(changed(&first, &snap(&r)), vec!["a.txt"]);
}

#[cfg(unix)]
#[test]
fn symlink_is_hashed_by_target_and_not_followed() {
    let r = repo_with_change(b"one\n");
    std::os::unix::fs::symlink("nowhere", r.path().join("link")).unwrap();
    let first = snap(&r);
    std::fs::remove_file(r.path().join("link")).unwrap();
    std::os::unix::fs::symlink("elsewhere", r.path().join("link")).unwrap();
    assert_eq!(changed(&first, &snap(&r)), vec!["link"]);
}

#[test]
fn default_mode_reads_ci_env() {
    assert_eq!(default_mode(Some("true")), Mode::Commit);
    assert_eq!(default_mode(Some("1")), Mode::Commit);
    for v in [None, Some(""), Some("false"), Some("0")] {
        assert_eq!(default_mode(v), Mode::Worktree);
    }
}
