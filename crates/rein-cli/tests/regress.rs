//! The release gates of the design (section 6), and what was missing for
//! them. Everything runs the real binary on the shell project.

mod common;

use std::path::Path;

use common::{TestRepo, commit_work, edit, fixture, json, keys, rein_root};
use serde_json::Value;

/// Each case that a release must get right, in the words of the design, and
/// the tests that show it.
const GATES: [(&str, &[&str]); 14] = [
    (
        "이전 실행의 JUnit 파일이 남아 있는 경우",
        &["stale_results_from_earlier_run_are_not_read"],
    ),
    (
        "테스트 0건 실행",
        &["zero_tests_is_undecidable", "skipped_only_is_zero_tests"],
    ),
    (
        "계약 간 같은 기준 ID, `AC-1`/`AC-10`",
        &[
            "ac_006_only_tests_that_name_the_contract_count",
            "boundaries_are_ascii_alphanumerics",
        ],
    ),
    (
        "단언 없는 빈 테스트로 기준 충족 시도",
        &["ac_039_an_empty_test_does_not_cover_a_criterion"],
    ),
    (
        "추적 안 된 새 파일, 커밋 안 한 수정",
        &[
            "worktree_changes_include_staged_unstaged_untracked_and_deleted",
            "commit_mode_rejects_dirty_worktree",
        ],
    ),
    (
        "공백만 바뀐 Python 코드(patch-id 가 같아도 낡음으로 판정되는지)",
        &["indentation_of_python_code_makes_the_verdict_stale"],
    ),
    (
        "정상적인 테스트 파일 이동·분할·매개변수화(오탐이 없어야 한다)",
        &[
            "ac_022_moving_and_renaming_is_fine",
            "splitting_and_parameterizing_tests_is_fine",
        ],
    ),
    (
        "얕은 clone, PR 임시 병합 커밋",
        &[
            "a_shallow_clone_is_judged_or_refused",
            "a_merge_commit_of_a_pull_request_is_judged_like_its_branch",
        ],
    ),
    (
        "계약 승인 뒤 추가된 커밋, 병합된 계약을 구현과 함께 고침",
        &[
            "a_commit_after_the_contract_is_judged_too",
            "ac_004_merged_contract_changes_go_alone",
        ],
    ),
    (
        "같은 PR 에서 추가한 예외로 통과 시도",
        &["ac_024_waivers_come_from_the_base_and_cover_what_they_name"],
    ),
    (
        "base 정책이 깨진 상태에서 정책 복구 PR",
        &["ac_013_broken_base_policy_can_be_repaired"],
    ),
    (
        "검사 중 소스 변경",
        &["source_change_during_run_is_undecidable"],
    ),
    (
        "소스 표지를 하나도 선언하지 않은 저장소(셸 프로젝트 픽스처)에서 판정 전체가 동작하고, 빈 테스트·소스 skip 탐지가 `unsupported` 로 고지되는지",
        &["ac_048_a_shell_project_needs_no_markers"],
    ),
    (
        "래칫: skip 하나 지우고 다른 곳에 하나 추가",
        &[
            "one_out_one_in_elsewhere_is_new",
            "ac_020_new_skips_are_violations",
        ],
    ),
];

fn verify(r: &TestRepo, folder: &Path, base: &str) -> Value {
    let args = [
        "verify", "full", "--mode", "commit", "--base", base, "--format", "json",
    ];
    let out = r.rein_command(&args).current_dir(folder).output().unwrap();
    let verdict = json(&out);
    assert_eq!(
        verdict["exit_code"].as_i64(),
        out.status.code().map(Into::into)
    );
    verdict
}

/// Every Rust file below `folder`.
fn sources(folder: &Path, found: &mut Vec<String>) {
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            sources(&path, found);
        } else if path.extension().is_some_and(|e| e == "rs") {
            found.push(std::fs::read_to_string(&path).unwrap());
        }
    }
}

/// Whether `source` has a test called `name` that always runs. Any other
/// attribute could switch it off, as could one of the file or a module.
fn has_test(source: &str, name: &str) -> bool {
    let lines = source.lines().map(str::trim);
    let lines = lines.filter(|line| !line.is_empty() && !line.starts_with("//"));
    let lines: Vec<&str> = lines.collect();
    let is_cfg = |line: &str| line.starts_with("#[cfg") && line != "#[cfg(test)]";
    let hides_all = lines.iter().any(|line| line.starts_with("#![cfg"))
        || (lines.windows(2)).any(|two| is_cfg(two[0]) && two[1].starts_with("mod "));
    let start = format!("fn {name}(");
    let found = lines.iter().position(|line| line.starts_with(&start));
    !hides_all
        && found.is_some_and(|at| {
            // One over several lines ends with a bracket too.
            let above = lines[..at].iter().rev();
            let attributes = above.take_while(|line| line.ends_with(']'));
            attributes.eq([&"#[test]"])
        })
}

mod proving_ground {
    use super::*;

    #[test]
    fn ac_053_every_release_gate_has_a_test() {
        let mut found = vec![];
        sources(&rein_root().join("crates"), &mut found);
        for (gate, tests) in GATES {
            assert!(!tests.is_empty(), "{gate}");
            for name in tests {
                let count = found.iter().filter(|s| has_test(s, name)).count();
                assert_eq!(count, 1, "{gate}: {name}");
            }
        }
        // Just those that the design lists, so that a new one is not forgotten.
        let design = "docs/design.md";
        let design = std::fs::read_to_string(rein_root().join(design)).unwrap();
        let (_, gates) = design.split_once("- 판정 회귀 시험").expect("the gates");
        let listed = gates.lines().skip(1).map_while(|l| l.strip_prefix("  - "));
        assert!(listed.eq(GATES.iter().map(|(gate, _)| *gate)));
    }

    #[test]
    fn ac_053_only_a_live_test_counts() {
        assert!(has_test("#[test]\nfn a() {}", "a"));
        assert!(!has_test("fn a() {}", "a"));
        assert!(!has_test("#[test]\n#[cfg(windows)]\nfn a() {}", "a"));
        assert!(!has_test("#[cfg(unix)]\n#[test]\nfn a() {}", "a"));
        assert!(!has_test("#[test]\nfn ab() {}", "a"));
        assert!(has_test("#[test]\n// Why.\n\nfn a() {}", "a"));
        let hidden = "#[should_panic]\n// Why.\n\n#[test]\nfn a() {}";
        assert!(!has_test(hidden, "a"));
        let long = "#[cfg(any(\n    windows,\n))]\n#[test]\nfn a() {}";
        assert!(!has_test(long, "a"));
        assert!(!has_test("#![cfg(windows)]\n#[test]\nfn a() {}", "a"));
        let module = "#[cfg(windows)]\nmod m {\n    #[test]\n    fn a() {}\n}";
        assert!(!has_test(module, "a"));
    }
}

#[test]
fn indentation_of_python_code_makes_the_verdict_stale() {
    let r = fixture("shell");
    r.write("src/tool.py", b"if ready:\n    start()\n");
    r.commit_all("a script");
    r.git(&["switch", "-q", "-c", "work"]);
    r.link_contract("greeting");
    let judge = |text: &str| {
        r.write("src/tool.py", text.as_bytes());
        let args = ["verify", "full", "--base", "main", "--format", "json"];
        json(&r.rein(&args))
    };
    let evidence = || {
        let args = ["contract", "status", "--base", "main", "--format", "json"];
        json(&r.rein(&args))["evidence"].clone()
    };
    let first = judge("if ready:\n    start()\n    log()\n");
    assert_eq!(first["exit_code"], 0, "{first:#}");
    assert!(evidence().is_object());
    // Now it always logs: another program, but the same patch to git.
    let other = "if ready:\n    start()\nlog()\n";
    r.write("src/tool.py", other.as_bytes());
    assert!(evidence().is_null());
    let second = judge(other);
    assert!(first["patch_id"].is_string());
    assert_eq!(first["patch_id"], second["patch_id"]);
}

#[test]
fn splitting_and_parameterizing_tests_is_fine() {
    let load = ". ./src/greet.sh\n\n";
    let (name, none, spaces) = (
        "# criterion: greeting::AC-001\ntest_greets_by_name() {\n  [ \"$(greet Ada)\" = \"Hello, Ada!\" ]\n}\n",
        "# criterion: greeting::AC-002\ntest_needs_a_name() {\n  greet 2>/dev/null || [ $? -eq 2 ]\n}\n",
        "test_keeps_spaces_in_a_name() {\n  [ \"$(greet \"A  B\")\" = \"Hello, A  B!\" ]\n}\n",
    );
    // All three tests of the project are touched, which is more than a
    // change may lose.
    let all = |text: &str| text.replace("() {", "_again() {") + &text.replace("() {", "_too() {");
    let moved = [("tests/greeting.sh", [load, name, none, spaces].concat())];
    let split = [
        ("tests/name.sh", [load, name].concat()),
        ("tests/none.sh", [load, none].concat()),
        ("tests/spaces.sh", [load, spaces].concat()),
    ];
    let cases = [name, none, spaces].map(all).concat();
    let parameterized = [("tests/greet.sh", [load, &cases].concat())];
    for files in [&moved[..], &split, &parameterized] {
        let r = fixture("shell");
        r.remove("tests/greet.sh");
        for (path, text) in files {
            r.write(path, text.as_bytes());
        }
        commit_work(&r);
        let verdict = verify(&r, r.path(), "main");
        assert_eq!(verdict["exit_code"], 0, "{files:?} {verdict:#}");
    }
}

/// The branch `work` with one change, three commits after `main`.
fn pull_request() -> TestRepo {
    let r = fixture("shell");
    r.git(&["switch", "-q", "-c", "work"]);
    for word in ["everyone", "everybody", "all people"] {
        let text = std::fs::read_to_string(r.path().join("src/greet.sh")).unwrap();
        let (_, rest) = text.split_once('\n').unwrap();
        r.write(
            "src/greet.sh",
            format!("# Greets {word}.\n{rest}").as_bytes(),
        );
        r.commit_all("reword\n\nRein-Contract: greeting");
    }
    r
}

#[test]
fn a_shallow_clone_is_judged_or_refused() {
    let r = pull_request();
    let away = tempfile::tempdir().unwrap();
    let url = format!("file://{}", r.path().to_str().unwrap().replace('\\', "/"));
    let clone = |depth: &str| {
        let folder = away.path().join(depth);
        let to = folder.to_str().unwrap();
        let depth = format!("--depth={depth}");
        r.git(&["clone", "-q", &depth, "--no-single-branch", &url, to]);
        verify(&r, &folder, "origin/main")
    };
    // Both ends are there, but not where they parted.
    let verdict = clone("2");
    assert_eq!(verdict["exit_code"], 2, "{verdict:#}");
    assert_eq!(keys(&verdict), ["git-no-merge-base"]);
    assert_eq!(verdict["findings"][0]["params"]["shallow"], "true");
    let verdict = clone("4");
    assert_eq!(verdict["exit_code"], 0, "{verdict:#}");
}

#[test]
fn a_merge_commit_of_a_pull_request_is_judged_like_its_branch() {
    let r = pull_request();
    r.git(&["switch", "-q", "main"]);
    r.write("README.md", b"main moved on\n");
    r.commit_all("other work");
    let judged = |commit: &str| {
        r.git(&["switch", "-q", "--detach", commit]);
        let verdict = verify(&r, r.path(), "main");
        let run = verdict["run_id"].as_str().unwrap();
        let changed = format!(".rein/out/run-{run}/changed-files.txt");
        let changed = std::fs::read_to_string(r.path().join(changed)).unwrap();
        (
            verdict["exit_code"].clone(),
            changed,
            verdict["contracts"].clone(),
        )
    };
    let branch = judged("work");
    r.git(&["switch", "-q", "--detach", "main"]);
    r.git(&["merge", "-q", "--no-ff", "-m", "merge", "work"]);
    let merged = r.git(&["rev-parse", "HEAD"]);
    assert_eq!(judged(merged.trim()), branch);
    assert_eq!(
        (&branch.0, branch.1.as_str()),
        (&0.into(), "src/greet.sh\n")
    );
}

#[test]
fn a_commit_after_the_contract_is_judged_too() {
    let r = fixture("shell");
    edit(&r, "src/greet.sh", "Greets people.", "Greets everyone.");
    commit_work(&r);
    assert_eq!(verify(&r, r.path(), "main")["exit_code"], 0);
    r.write("deploy.sh", b"echo deployed\n");
    r.commit_all("and one more thing");
    let verdict = verify(&r, r.path(), "main");
    assert_eq!(verdict["exit_code"], 1, "{verdict:#}");
    assert!(keys(&verdict).contains(&"con-uncovered"));
}
