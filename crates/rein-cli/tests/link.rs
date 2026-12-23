//! Which contracts a change set is linked to, and what they cover.

mod common;

use common::TestRepo;
use rein_core::git::Git;
use rein_core::link::{LinkMethod, LinkRequest, Links, link_contracts};
use rein_core::outcome::{Finding, Outcome};

fn feature(covers: &str) -> String {
    feature_with(covers, "active")
}

fn feature_with(covers: &str, status: &str) -> String {
    format!(
        "kind = \"feature\"\nstatus = \"{status}\"\ncovers = [\"{covers}\"]\n\
         [[criterion]]\nid = \"AC-001\"\nkind = \"ensures\"\ntext = \"works\"\n"
    )
}

/// `main` has these contracts and src/a.txt; HEAD is the new branch `feat`.
fn repo(contracts: &[(&str, &str)]) -> TestRepo {
    let r = TestRepo::new();
    r.write("src/a.txt", b"base\n");
    for (id, acceptance) in contracts {
        r.write_contract(id, acceptance);
    }
    r.commit_all("setup");
    r.git(&["checkout", "-q", "-b", "feat"]);
    r
}

fn try_link(r: &TestRepo, flags: &[&str]) -> Result<Links, Finding> {
    link_as(r, flags, true)
}

fn link_as(r: &TestRepo, flags: &[&str], contract_needed: bool) -> Result<Links, Finding> {
    let git = Git::discover(r.path()).unwrap();
    let base_sha = git.rev_parse("main").unwrap().unwrap();
    let merge_base = git.merge_base(&base_sha, "HEAD").unwrap().unwrap();
    let flags: Vec<String> = flags.iter().map(|f| f.to_string()).collect();
    link_contracts(&LinkRequest {
        git: &git,
        base_sha: &base_sha,
        merge_base: &merge_base,
        changes: &git.worktree_changes(&merge_base).unwrap(),
        flags: &flags,
        contract_needed,
    })
}

fn link(r: &TestRepo) -> Links {
    try_link(r, &[]).unwrap()
}

fn keys(l: &Links) -> Vec<&str> {
    l.findings.iter().map(|f| f.message_key.as_str()).collect()
}

fn linked(l: &Links) -> Vec<(&str, LinkMethod)> {
    let ids = l.linked.iter();
    ids.map(|c| (c.contract.id.as_str(), c.link)).collect()
}

fn uncovered(l: &Links) -> Vec<String> {
    l.uncovered.iter().map(|p| p.display()).collect()
}

/// No findings and nothing that needs a contract.
fn assert_no_work(l: &Links) {
    assert_eq!(keys(l), Vec::<&str>::new(), "{:?}", l.findings);
    assert!(!l.has_work && l.uncovered.is_empty());
}

#[test]
fn change_without_contract_lists_its_files() {
    let r = repo(&[("old", &feature("src/x/**"))]);
    r.write("src/a.txt", b"changed\n");
    let l = link(&r);
    assert_eq!(keys(&l), ["con-no-contract"]);
    assert_eq!(l.findings[0].rule_id, "CORE-CON-001");
    assert_eq!(l.findings[0].params["paths"], "src/a.txt");
    assert_eq!(l.findings[0].params["count"], "1");
    assert_eq!(linked(&l), []);
    assert!(l.has_work);
    assert_eq!(uncovered(&l), ["src/a.txt"]);
}

#[test]
fn new_contract_links_and_covers_its_change() {
    let r = repo(&[]);
    r.write("src/x/a.txt", b"new\n");
    r.write_contract("mine", &feature("src/x/**"));
    for committed in [false, true] {
        if committed {
            r.commit_all("feature");
        }
        let l = link(&r);
        assert_eq!(keys(&l), Vec::<&str>::new());
        assert_eq!(linked(&l), [("mine", LinkMethod::New)]);
        assert!(l.has_work && l.uncovered.is_empty());
        assert_eq!(l.known.len(), 1);
    }
}

#[test]
fn new_closed_contract_still_links() {
    let r = repo(&[]);
    r.write("src/x/a.txt", b"new\n");
    r.write_contract("once", &feature_with("src/x/**", "closed"));
    r.commit_all("feature\n\nRein-Contract: once");
    let l = try_link(&r, &["once"]).unwrap();
    assert_eq!(keys(&l), Vec::<&str>::new());
    assert_eq!(linked(&l), [("once", LinkMethod::New)]);
}

#[test]
fn uncovered_file_is_named_with_the_linked_contracts() {
    let r = repo(&[]);
    r.write("src/x/a.txt", b"in\n");
    r.write("other.txt", b"out\n");
    r.write_contract("b", &feature("src/x/**"));
    r.write_contract("a", &feature("src/y/**"));
    let l = link(&r);
    assert_eq!(keys(&l), ["con-uncovered"]);
    let params = &l.findings[0].params;
    assert_eq!(params["paths"], "other.txt");
    assert_eq!(params["contracts"], "a, b");
    assert_eq!(uncovered(&l), ["other.txt"]);
}

#[test]
fn trailer_links_a_merged_active_contract() {
    let r = repo(&[
        ("old", &feature("src/x/**")),
        ("idle", &feature("src/x/**")),
    ]);
    r.write("src/x/a.txt", b"new\n");
    r.commit_all("feature\n\nRein-Contract: old");
    let l = link(&r);
    assert_eq!(keys(&l), Vec::<&str>::new());
    assert_eq!(linked(&l), [("old", LinkMethod::Trailer)]);
    assert_eq!(l.known.len(), 2);
}

#[test]
fn trailer_to_unknown_or_closed_contract() {
    let r = repo(&[("done", &feature_with("src/x/**", "closed"))]);
    r.write("src/x/a.txt", b"new\n");
    r.commit_all("feature\n\nRein-Contract: done");
    let l = link(&r);
    assert_eq!(keys(&l), ["con-link-closed"]);
    assert_eq!(l.findings[0].params["contract"], "done");
    assert_eq!(uncovered(&l), ["src/x/a.txt"]);
    r.commit_all("more\n\nRein-Contract: nope");
    assert_eq!(keys(&link(&r)), ["con-link-closed", "con-link-unknown"]);
}

#[test]
fn contract_closed_on_base_after_branching_is_closed() {
    let r = repo(&[("old", &feature("src/x/**"))]);
    r.write("src/x/a.txt", b"new\n");
    r.commit_all("feature\n\nRein-Contract: old");
    r.git(&["checkout", "-q", "main"]);
    r.write_contract("old", &feature_with("src/x/**", "closed"));
    r.commit_all("close");
    r.git(&["checkout", "-q", "feat"]);
    assert_eq!(keys(&link(&r)), ["con-link-closed"]);
}

#[test]
fn flag_links_and_bad_flag_is_a_call_error() {
    let r = repo(&[
        ("old", &feature("src/x/**")),
        ("done", &feature_with("src/x/**", "closed")),
    ]);
    r.write("src/x/a.txt", b"new\n");
    let l = try_link(&r, &["old", "old"]).unwrap();
    assert_eq!(keys(&l), Vec::<&str>::new());
    assert_eq!(linked(&l), [("old", LinkMethod::Flag)]);
    for (flag, key) in [
        ("nope", "arg-contract-unknown"),
        ("done", "arg-contract-closed"),
    ] {
        let e = try_link(&r, &[flag]).err().unwrap();
        assert_eq!((e.message_key.as_str(), e.effect), (key, Outcome::Error));
        assert_eq!(e.params["contract"], flag);
    }
    r.link_contract("old");
    let l = try_link(&r, &["old"]).unwrap();
    assert_eq!(linked(&l), [("old", LinkMethod::Trailer)]);
}

#[test]
fn bot_change_is_linked_by_an_empty_commit() {
    let r = repo(&[("deps", "kind = \"chore\"\ncovers = [\"src/*.lock\"]\n")]);
    r.write("src/a.lock", b"bumped\n");
    r.commit_all("bump");
    assert_eq!(keys(&link(&r)), ["con-no-contract"]);
    r.link_contract("deps");
    assert_eq!(keys(&link(&r)), ["note-chore-contract"]);
}

#[test]
fn merged_contract_edit_mixed_with_code() {
    let weaker = feature("**/*.txt");
    let r = repo(&[("old", &feature("src/**/*.txt"))]);
    r.link_contract("old");
    r.write_contract("old", &weaker);
    r.write("src/a.txt", b"changed\n");
    let l = link(&r);
    assert_eq!(keys(&l), ["con-merged-mixed"]);
    let params = &l.findings[0].params;
    assert_eq!(params["contracts"], "old");
    assert_eq!(params["paths"], "src/a.txt");

    // Removing the contract, or touching only a baseline, is no way around.
    r.remove("contracts/old/acceptance.toml");
    r.remove("contracts/old/spec.md");
    assert_eq!(keys(&link(&r)), ["con-merged-mixed"]);
    r.git(&["checkout", "-q", "--", "."]);
    r.write_contract("old", &weaker);
    r.write(".rein/baseline/tests.json", b"{}");
    let l = link(&r);
    assert_eq!(keys(&l), ["con-merged-mixed"]);
    assert!(!l.has_work);
}

#[test]
fn contract_only_changes_have_no_work() {
    let old = feature("src/x/**");
    let r = repo(&[("old", &old)]);
    r.write_contract("new", &feature("src/y/**"));
    assert_no_work(&link(&r));
    r.write_contract("old", &feature_with("src/x/**", "closed"));
    assert_no_work(&link(&r));

    let r = repo(&[("old", &old)]);
    r.remove("contracts/old/acceptance.toml");
    r.remove("contracts/old/spec.md");
    let l = link(&r);
    assert_no_work(&l);
    // It is still known until the removal is merged.
    assert_eq!(l.known.len(), 1);
}

#[test]
fn contract_already_on_base_is_neither_new_nor_edited() {
    let r = repo(&[]);
    r.write("src/x/a.txt", b"one\n");
    r.write_contract("mine", &feature("src/x/**"));
    r.commit_all("part one");
    r.git(&["checkout", "-q", "main"]);
    r.git(&["merge", "-q", "--squash", "feat"]);
    r.commit_all("squashed");
    r.git(&["checkout", "-q", "feat"]);
    r.write("src/x/a.txt", b"two\n");
    r.commit_all("part two");
    let l = link(&r);
    assert_eq!(keys(&l), ["con-no-contract"]);
    assert_eq!(linked(&l), []);
    r.link_contract("mine");
    let l = link(&r);
    assert_eq!(keys(&l), Vec::<&str>::new());
    assert_eq!(linked(&l), [("mine", LinkMethod::Trailer)]);
}

#[test]
fn contract_added_on_base_by_others_is_ignored() {
    let r = repo(&[]);
    r.write("src/x/a.txt", b"new\n");
    r.write_contract("mine", &feature("src/x/**"));
    r.commit_all("feature");
    r.git(&["checkout", "-q", "main"]);
    r.write_contract("theirs", &feature("src/**"));
    r.commit_all("theirs");
    r.git(&["checkout", "-q", "feat"]);
    let l = link(&r);
    assert_eq!(keys(&l), Vec::<&str>::new());
    assert_eq!(linked(&l), [("mine", LinkMethod::New)]);
    // But it is known.
    assert_eq!(l.known.len(), 2);
}

#[test]
fn invalid_new_contract_reports_only_that() {
    let r = repo(&[]);
    r.write("src/x/a.txt", b"new\n");
    r.write_contract("mine", "kind = \"feature\"\ncovers = []\n");
    r.commit_all("feature\n\nRein-Contract: mine");
    let l = link(&r);
    assert_eq!(keys(&l), ["con-invalid"]);
    assert_eq!(l.findings[0].params["contract"], "mine");
    assert!(l.findings[0].params["detail"].contains("covers"));
    assert_eq!(uncovered(&l), ["src/x/a.txt"]);

    r.write_contract("mine", &feature("src/x/**"));
    r.remove("contracts/mine/spec.md");
    let l = link(&r);
    assert_eq!(keys(&l), ["con-invalid"]);
    assert!(l.findings[0].params["detail"].contains("spec.md"));
}

#[test]
fn contract_file_that_git_ignores_is_missing() {
    let r = repo(&[]);
    r.write(".git/info/exclude", b"acceptance.toml\n");
    r.write("src/x/a.txt", b"new\n");
    r.write_contract("mine", &feature("src/x/**"));
    let l = link(&r);
    assert_eq!(keys(&l), ["con-invalid"]);
    assert!(l.findings[0].params["detail"].contains("acceptance.toml"));
}

#[test]
fn broken_contract_on_base_cannot_be_linked() {
    let r = repo(&[("bad", "kind = 1\n")]);
    r.write("src/a.txt", b"changed\n");
    r.link_contract("bad");
    for flags in [&[][..], &["bad"]] {
        let l = try_link(&r, flags).unwrap();
        assert_eq!(keys(&l), ["con-invalid"]);
        assert!(l.known.is_empty());
    }
}

#[test]
fn file_directly_under_contracts_is_ordinary_work() {
    let r = repo(&[]);
    r.write("contracts/README.md", b"how to\n");
    let l = link(&r);
    assert_eq!(keys(&l), ["con-no-contract"]);
    assert_eq!(uncovered(&l), ["contracts/README.md"]);
}

/// Only `acceptance.toml` and `spec.md` are exempt from `covers`.
#[test]
fn other_files_in_a_contract_folder_are_ordinary_work() {
    let r = repo(&[("old", &feature("src/x/**"))]);
    r.write("contracts/old/impl.py", b"code\n");
    r.write("contracts/old/sub/acceptance.toml", b"\n");
    let stray = ["contracts/old/impl.py", "contracts/old/sub/acceptance.toml"];
    let l = link(&r);
    assert_eq!(keys(&l), ["con-no-contract"]);
    assert_eq!(uncovered(&l), stray);

    r.write_contract("new", &feature("src/x/**"));
    let l = link(&r);
    assert_eq!(keys(&l), ["con-uncovered"]);
    assert_eq!(uncovered(&l), stray);
    assert!(l.has_work);
    r.write_contract("new", &feature("contracts/old/**"));
    assert_eq!(keys(&link(&r)), Vec::<&str>::new());

    // Nor may they ride along with an edit of the contract itself.
    r.write_contract("old", &feature("src/y/**"));
    assert_eq!(keys(&link(&r)), ["con-merged-mixed"]);
}

/// Solidity and Pact repositories keep other things in `contracts/`.
#[test]
fn folder_without_contract_files_is_not_a_contract() {
    let r = TestRepo::new();
    r.write("contracts/token/Token.sol", b"one\n");
    r.commit_all("setup");
    r.git(&["checkout", "-q", "-b", "feat"]);
    r.write("contracts/token/Token.sol", b"two\n");
    for removed in [false, true] {
        if removed {
            r.remove("contracts/token/Token.sol");
        }
        let l = link(&r);
        assert_eq!(keys(&l), ["con-no-contract"]);
        assert_eq!(uncovered(&l), ["contracts/token/Token.sol"]);
    }
    r.write_contract("mine", &feature("contracts/token/**"));
    assert_eq!(keys(&link(&r)), Vec::<&str>::new());
}

/// Whatever git records between the two commits is either a contract file
/// or needs a contract. Nothing may drop out silently.
#[test]
fn no_committed_path_escapes() {
    let r = repo(&[("old", &feature("nothing/here"))]);
    r.write("src/gone.txt", b"x\n");
    r.git(&["checkout", "-q", "main"]);
    r.commit_all("more");
    r.git(&["checkout", "-q", "-B", "feat"]);

    r.remove("src/gone.txt");
    r.write("src/a.txt", b"changed\n");
    r.write("src/\u{d55c} \u{ae00}.txt", b"new\n");
    r.write(".gitignore", b"*.log\n");
    r.write("forced.log", b"x\n");
    r.write(".rein/out/run.sh", b"x\n");
    r.write(".rein/other", b"x\n");
    r.write("contracts/README.md", b"x\n");
    r.write("contracts/old/impl.py", b"x\n");
    r.write("contracts/none/a/b.txt", b"x\n");
    r.write_contract("new", &feature("nothing/here"));
    r.git(&["add", "-f", "forced.log", ".rein/out/run.sh"]);
    r.git(&["update-index", "--add", "--chmod=+x", "README.md"]);
    let head = r.git(&["rev-parse", "HEAD"]);
    std::fs::create_dir(r.path().join("lib")).unwrap();
    let gitlink = format!("160000,{},lib", head.trim());
    r.git(&["update-index", "--add", "--cacheinfo", &gitlink]);
    r.commit_all("everything");
    r.git(&["checkout", "-q", "--", "README.md"]);

    let listed = r.git(&["diff-tree", "-r", "-z", "--name-only", "main", "HEAD"]);
    let mut expected: Vec<&str> = listed.split('\0').filter(|p| !p.is_empty()).collect();
    expected.retain(|p| !p.starts_with("contracts/new/"));
    assert!(expected.len() >= 11, "{expected:?}");
    let l = link(&r);
    assert_eq!(uncovered(&l), expected);
    assert_eq!(keys(&l), ["con-uncovered"]);
}

#[test]
fn empty_change_set_needs_no_contract() {
    let l = link(&repo(&[("old", &feature("src/**"))]));
    assert_no_work(&l);
    assert_eq!(linked(&l), []);
}

#[test]
fn chore_and_broad_covers_are_noted() {
    let r = repo(&[]);
    r.write("src/a.txt", b"changed\n");
    r.write_contract("tidy", "kind = \"chore\"\ncovers = [\"src/**\", \"a/b\"]\n");
    let l = link(&r);
    assert_eq!(keys(&l), ["note-chore-contract", "note-broad-covers"]);
    assert_eq!(l.findings[1].params["pattern"], "src/**");
    assert!(l.findings.iter().all(|f| f.effect == Outcome::Pass));
}

#[cfg(unix)]
#[test]
fn symlinked_contract_file_is_invalid() {
    let r = repo(&[]);
    r.write_contract("mine", &feature("src/x/**"));
    r.write("elsewhere.toml", feature("**").as_bytes());
    let file = r.path().join("contracts/mine/acceptance.toml");
    std::fs::remove_file(&file).unwrap();
    std::os::unix::fs::symlink("../../elsewhere.toml", &file).unwrap();
    let l = link(&r);
    assert_eq!(keys(&l), ["con-invalid"]);
    assert!(l.findings[0].params["detail"].contains("symbolic link"));
}

#[test]
fn policy_files_need_no_contract() {
    let r = repo(&[]);
    r.write("rein.toml", b"rein = \"=0.1.0\"\n");
    r.write("CODEOWNERS", b"* @o\n");
    r.write(".rein/baseline/tests.json", b"{}");
    assert_no_work(&link(&r));
}

#[test]
fn bootstrap_needs_no_contract_but_checks_them() {
    let r = repo(&[]);
    r.write("src/a.txt", b"changed\n");
    assert_eq!(keys(&link(&r)), ["con-no-contract"]);
    assert_no_work(&link_as(&r, &[], false).unwrap());
    r.write_contract("mine", &feature("src/x/**"));
    let l = link_as(&r, &[], false).unwrap();
    assert_no_work(&l);
    assert_eq!(linked(&l), [("mine", LinkMethod::New)]);
    r.write_contract("mine", "kind = \"nonsense\"\n");
    let l = link_as(&r, &[], false).unwrap();
    assert_eq!(keys(&l), ["con-invalid"]);
}
