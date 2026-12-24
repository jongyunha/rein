//! Assembling the verdict: preconditions, snapshot, checks, snapshot again.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use jiff::Timestamp;

use crate::baseline::BASELINE_FILE;
use crate::config::{self, CheckDecl, Profile, check_version};
use crate::contract::ContractKind;
use crate::criteria::{criteria_findings, pair, reject_empty_tests};
use crate::escape_baseline::ESCAPE_BASELINE_FILE;
use crate::escape_ratchet::escape_change;
use crate::git::{Git, GitError, RepoPath};
use crate::link::{LinkRequest, LinkedContract, link_contracts};
use crate::markers::{TestSources, read_sources};
use crate::outcome::{Finding, Outcome, combine_all, foreign, in_check, listed, named};
use crate::ownership::ownership_findings;
use crate::pattern::PathPattern;
use crate::policy::{PolicyRequest, PolicySource, load_policy};
use crate::ratchet::{RatchetInput, baseline_change, ratchet, today};
use crate::redact::Redactor;
use crate::rules;
use crate::runner::{CheckContext, RunDir, locate, run_check, skipped_check};
use crate::self_check::rules_fit;
use crate::snapshot::{Mode, Snapshot, SnapshotError, changed_between, take_snapshot};
use crate::summary::{ContractRef, Summary, VerifyProfile};

pub struct VerifyRequest {
    pub start_dir: PathBuf,
    pub profile: VerifyProfile,
    pub mode: Mode,
    pub base: Option<String>,
    /// Contracts to link in worktree mode, before there is a commit whose
    /// trailer could.
    pub contracts: Vec<String>,
    /// Judge as if there were work even if nothing changed: every check runs,
    /// and linked contracts are held to their criteria.
    pub assume_work: bool,
    /// Judge a merged commit as a whole and not a change: every check runs on
    /// every file. Refused for anything that is not merged, because nothing
    /// asks it for a contract.
    pub whole_tree: bool,
    pub ci: bool,
    /// Called by git, whose variables name its own repository.
    pub in_hook: bool,
    pub rein_version: semver::Version,
    pub path_env: Option<OsString>,
    /// Reads the variables named by `[redact] env`.
    pub env_lookup: fn(&str) -> Option<String>,
    pub interrupt: Option<&'static AtomicBool>,
}

/// Returns the verdict and the path of `.rein/out/summary.json` if written.
pub fn verify(req: &VerifyRequest) -> (Summary, Option<PathBuf>) {
    let mut summary = Summary::new(req.mode, req.profile, &req.rein_version);
    summary.started_at = now();
    summary.base_ref = req.base.clone();
    let mut redactor = Redactor::new(vec![]);
    let output = match prepare(req) {
        Ok((git, out_root, run_dir)) => {
            summary.run_id = Some(run_dir.id.clone());
            if let Err(finding) = judge(req, &git, &run_dir, &mut summary, &mut redactor) {
                summary.findings.push(finding);
            }
            Some((out_root, run_dir))
        }
        Err(finding) => {
            summary.findings.push(finding);
            None
        }
    };
    for finding in &mut summary.findings {
        redactor.redact_finding(finding);
    }
    summary.finished_at = now();
    summary.exit_code = exit_code(&summary);

    let mut written = None;
    if let Some((out_root, run_dir)) = output
        && req.profile != VerifyProfile::Dev
    {
        match write_summary(&summary, &out_root, &run_dir) {
            Ok(path) => written = Some(path),
            Err(e) => {
                // No record, no evidence: this must not end as a pass.
                summary.findings.push(unwritable(&out_root, &e));
                summary.exit_code = exit_code(&summary);
            }
        }
    }
    (summary, written)
}

fn now() -> String {
    Timestamp::now().to_string()
}

fn exit_code(summary: &Summary) -> i32 {
    let outcome = combine_all(summary.findings.iter().map(|f| f.effect));
    // `dev` shows findings but only fails when rein could not do its job.
    if summary.profile == VerifyProfile::Dev && outcome != Outcome::Error {
        return 0;
    }
    outcome.exit_code()
}

pub(crate) fn unwritable(path: &Path, e: &std::io::Error) -> Finding {
    Finding::new(&rules::RUN_TOOL_ERROR, "run-output-unwritable")
        .param("path", path.to_string_lossy())
        .because(foreign(e))
}

pub(crate) fn prepare(req: &VerifyRequest) -> Result<(Git, PathBuf, RunDir), Finding> {
    let discover = if req.in_hook {
        Git::discover_in_hook
    } else {
        Git::discover
    };
    let git = discover(&req.start_dir).map_err(|e| e.to_finding())?;
    let out_root = git.root().join(".rein").join("out");
    let run_dir = RunDir::create(&out_root).map_err(|e| unwritable(&out_root, &e))?;
    Ok((git, out_root, run_dir))
}

/// Fills `summary`. An `Err` finding ends the verdict early.
fn judge(
    req: &VerifyRequest,
    git: &Git,
    run_dir: &RunDir,
    summary: &mut Summary,
    redactor: &mut Redactor,
) -> Result<(), Finding> {
    let git_error = |e: GitError| e.to_finding();
    let today = today();

    let head = git.head().map_err(git_error)?;
    summary.head_sha = Some(head.clone());
    let mut base = resolve_base(req.base.as_deref(), git, summary)?;
    if req.whole_tree {
        if base.merge_base != head {
            let name = summary.base_ref.clone().unwrap_or_default();
            return Err(Finding::new(&rules::ARG_ALL, "arg-all-not-merged").param("base", name));
        }
        // The policy and the baselines are part of what is judged, and the
        // base may have others by now.
        base.sha.clone_from(&head);
        summary.base_sha = Some(head.clone());
    }
    let merge_base = base.merge_base;
    reject_hidden_paths(git)?;
    if req.mode == Mode::Commit {
        let dirty = git.dirty_paths().map_err(git_error)?;
        if !dirty.is_empty() {
            let paths = dirty.iter().map(|p| p.display()).collect();
            return Err(Finding::new(&rules::GIT_DIRTY, "git-dirty-commit-mode")
                .param("paths", listed(paths)));
        }
    }

    let before = take_snapshot(git, &merge_base).map_err(snapshot_error)?;
    if req.whole_tree && !before.changes.is_empty() {
        let paths: Vec<String> = before.changes.iter().map(|c| c.path.display()).collect();
        return Err(Finding::new(&rules::ARG_ALL, "arg-all-changed")
            .param("count", paths.len().to_string())
            .param("paths", listed(paths)));
    }
    summary.content_hash = Some(before.content_hash.clone());
    // Informational only, so a failure here does not end the verdict.
    summary.patch_id = git.patch_id(&merge_base).ok().flatten();
    let policy = load_policy(
        &PolicyRequest {
            git,
            base_ref: summary.base_ref.as_deref().unwrap_or_default(),
            base_sha: &base.sha,
            merge_base: &merge_base,
            changes: &before.changes,
        },
        &mut summary.findings,
    )?;
    summary.policy_source = Some(policy.source);
    summary.policy_hash = Some(policy.hash.clone());
    let config = &policy.config;
    let secrets = config.redact.env.iter();
    *redactor = Redactor::new(secrets.filter_map(|n| (req.env_lookup)(n)).collect());
    let note = check_version(&config.rein, &config.rein_raw, &req.rein_version, req.ci)?;
    summary.findings.extend(note);
    if req.mode == Mode::Commit && !req.contracts.is_empty() {
        // A flag leaves no trace that a reviewer or CI could see.
        let key = "arg-contract-commit-mode";
        return Err(Finding::new(&rules::ARG_CONTRACT, key));
    }
    let profile = req.profile.checks();
    config.require_checks(profile)?;
    if policy.source != PolicySource::Base {
        // What the base did to it since is not this change's doing.
        let is_ours = |file: &str| {
            let is_it = |p: &RepoPath| p.as_bytes() == file.as_bytes();
            before.changes.iter().any(|c| is_it(&c.path)) && !policy.missing.iter().any(is_it)
        };
        if is_ours(BASELINE_FILE) {
            let (before, after) = (&policy.baseline_before, &policy.baseline);
            let change = baseline_change(before.as_ref(), after.as_ref());
            summary.findings.extend(change);
        }
        if is_ours(ESCAPE_BASELINE_FILE) {
            let (before, after) = (&policy.escapes_before, &policy.escapes);
            let change = escape_change(before.as_ref(), after.as_ref());
            summary.findings.extend(change);
        }
        // This policy becomes the base, and a server judges by `full`.
        config.require_checks(Profile::Full)?;
        summary.findings.extend(rules_fit(git, config));
    }
    let checks: Vec<(&CheckDecl, Vec<PathPattern>)> = config
        .checks_for(profile)
        .into_iter()
        .map(|c| Ok((c, path_filter(c)?)))
        .collect::<Result<_, Finding>>()?;

    summary
        .findings
        .extend(ownership_findings(git, &policy, &before.changes)?);
    let mut links = link_contracts(&LinkRequest {
        git,
        base_sha: &base.sha,
        merge_base: &merge_base,
        changes: policy.work(&before.changes),
        flags: &req.contracts,
        contract_needed: policy.contract_needed(),
    })?;
    links.has_work |= req.assume_work;
    summary.contracts = links.linked.iter().map(ContractRef::from).collect();
    summary.findings.extend(links.findings.iter().cloned());

    // The checks judge code, and there is none. With a base that fails its
    // own checks nobody could repair the policy otherwise.
    let checks = if policy.source == PolicySource::Change && req.profile != VerifyProfile::Dev {
        for (decl, _) in checks {
            let located = locate(decl, git.root(), req.path_env.as_deref());
            summary.findings.extend(located.err());
        }
        vec![]
    } else {
        checks
    };

    let changed: Vec<String> = if req.whole_tree {
        // A check that only looks at changed files would look at nothing.
        let files = git.worktree_files().map_err(git_error)?;
        files.iter().map(|path| path.display()).collect()
    } else {
        before.changes.iter().map(|c| c.path.display()).collect()
    };
    let manifest = run_dir.path.join("changed-files.txt");
    let lines: String = changed.iter().map(|p| format!("{p}\n")).collect();
    std::fs::write(&manifest, lines).map_err(|e| unwritable(&manifest, &e))?;

    let ctx = CheckContext {
        git,
        run_dir,
        changed_manifest: &manifest,
        merge_base: &merge_base,
        redactor,
        path_env: req.path_env.clone(),
        interrupt: req.interrupt,
    };
    let runs_all = req.assume_work || req.whole_tree;
    for (decl, filter) in checks {
        let touched = |f: &PathPattern| before.changes.iter().any(|c| f.matches(&c.path));
        let skip = !runs_all && !filter.is_empty() && !filter.iter().any(touched);
        let run = if skip {
            skipped_check(decl, "skip-reason-not-changed")
        } else {
            run_check(decl, &ctx)
        };
        let interrupted = run
            .findings
            .iter()
            .any(|f| f.message_key == "run-interrupted");
        summary.findings.extend(run.findings.iter().cloned());
        summary.checks.push(run);
        if interrupted {
            return Ok(());
        }
    }

    let markers = config.markers.as_ref();
    let sources = markers.and_then(|m| match read_sources(git, m) {
        Ok(sources) => Some(sources),
        Err(finding) => {
            summary.findings.push(finding);
            None
        }
    });
    let mut criteria = pair(&links, &summary.checks);
    let markers = markers.filter(|m| !m.assertion.is_empty());
    let findings = criteria_findings(&links, &summary.checks, &criteria, markers.is_some());
    summary.findings.extend(findings);
    if let (Some(markers), Some(sources)) = (markers, &sources) {
        let tests = summary.checks.iter().flat_map(|c| &c.tests);
        let names = tests.map(|t| t.name.clone()).collect();
        let mut sources = TestSources::new(sources, &names, markers);
        let findings = reject_empty_tests(&links, &mut criteria, &mut sources);
        summary.findings.extend(findings);
    }
    for test in criteria.iter_mut().flat_map(|c| &mut c.tests) {
        test.suite = redactor.redact(&test.suite);
        test.name = redactor.redact(&test.name);
    }
    summary.criteria = criteria;

    let is_chore = |l: &LinkedContract| l.contract.kind == ContractKind::Chore;
    let (mut findings, mut escapes) = ratchet(&RatchetInput {
        policy: &policy,
        checks: &summary.checks,
        chore_only: !links.linked.is_empty() && links.linked.iter().all(is_chore),
        today,
        root: git.root(),
        sources: sources.as_deref(),
    });
    if policy.source == PolicySource::Bootstrap {
        // Such a change can write the baselines itself.
        let notes = [rules::NOTE_NO_BASELINE.id, rules::NOTE_BASELINE_OLD.id];
        for note in findings.iter_mut().filter(|f| notes.contains(&&*f.rule_id)) {
            note.message_key += "-yet";
        }
    }
    summary.findings.extend(findings);
    for escape in &mut escapes {
        escape.id = redactor.redact(&escape.id);
        if let Some(place) = &mut escape.location {
            place.path = redactor.redact(&place.path);
        }
        escape.text = escape
            .text
            .as_deref()
            .map(|text| redactor.redact_line(text));
    }
    summary.escapes = escapes;

    if req.whole_tree {
        let note = Finding::new(&rules::NOTE_WHOLE_TREE, "note-whole-tree");
        summary.findings.push(note.param("commit", &head));
    }
    // Whoever committed on the base itself takes this for a pass.
    let passes = summary.findings.iter().all(|f| f.effect == Outcome::Pass);
    if before.changes.is_empty() && !runs_all && passes {
        let base = summary.base_ref.clone().unwrap_or_default();
        let note = Finding::new(&rules::NOTE_NOTHING_CHANGED, "note-nothing-changed");
        summary.findings.push(note.param("base", base));
    }

    reject_moved(git, &merge_base, &before, &head)
}

/// What was judged must still be there at the end.
pub(crate) fn reject_moved(
    git: &Git,
    merge_base: &str,
    before: &Snapshot,
    head: &str,
) -> Result<(), Finding> {
    reject_hidden_paths(git)?;
    let after = take_snapshot(git, merge_base).map_err(snapshot_error)?;
    let mut moved: Vec<String> = changed_between(before, &after)
        .iter()
        .map(|p| p.display())
        .collect();
    let new_head = git.head().map_err(|e| e.to_finding())?;
    if new_head != head {
        moved.insert(0, format!("HEAD {head} -> {new_head}"));
    }
    if !moved.is_empty() {
        return Err(
            Finding::new(&rules::RUN_SOURCE_CHANGED, "run-source-changed")
                .param("count", moved.len().to_string())
                .param("paths", listed(moved)),
        );
    }
    Ok(())
}

/// Edits that git does not report would be judged as if they did not exist.
pub(crate) fn reject_hidden_paths(git: &Git) -> Result<(), Finding> {
    let hidden = git.hidden_paths().map_err(|e| e.to_finding())?;
    if hidden.is_empty() {
        return Ok(());
    }
    Err(Finding::new(&rules::GIT_HIDDEN, "git-hidden-paths")
        .param("count", hidden.len().to_string())
        .param(
            "paths",
            listed(hidden.iter().map(|p| p.display()).collect()),
        ))
}

/// Empty when the check always runs.
fn path_filter(decl: &CheckDecl) -> Result<Vec<PathPattern>, Finding> {
    decl.when_changed
        .iter()
        .map(|text| {
            PathPattern::parse(text)
                .map_err(|e| config::invalid(in_check(&decl.id, named("when_changed", e))))
        })
        .collect()
}

pub(crate) struct Base {
    /// The tip of the base branch.
    pub sha: String,
    pub merge_base: String,
}

/// Also records the base in `summary`, as far as it could be found.
pub(crate) fn resolve_base(
    base: Option<&str>,
    git: &Git,
    summary: &mut Summary,
) -> Result<Base, Finding> {
    let git_error = |e: GitError| e.to_finding();
    let not_found =
        |base: &str| Finding::new(&rules::GIT_NO_BASE, "git-base-not-found").param("base", base);
    let base = match base {
        Some(base) => base.to_string(),
        None => git
            .default_base()
            .map_err(git_error)?
            .ok_or_else(|| not_found("origin/HEAD, main, master"))?,
    };
    summary.base_ref = Some(base.clone());
    let sha = git
        .rev_parse(&base)
        .map_err(git_error)?
        .ok_or_else(|| not_found(&base))?;
    summary.base_sha = Some(sha.clone());
    let Some(merge_base) = git.merge_base(&sha, "HEAD").map_err(git_error)? else {
        let shallow = git.is_shallow().map_err(git_error)?;
        return Err(Finding::new(&rules::GIT_NO_BASE, "git-no-merge-base")
            .param("base", base)
            .param("shallow", shallow.to_string()));
    };
    summary.merge_base_sha = Some(merge_base.clone());
    Ok(Base { sha, merge_base })
}

pub(crate) fn snapshot_error(e: SnapshotError) -> Finding {
    match e {
        SnapshotError::Git(e) => e.to_finding(),
        SnapshotError::Io { path, error } => Finding::new(&rules::GIT_FAILED, "git-failed")
            .param("command", format!("read {path}"))
            .param("stderr", error),
    }
}

/// Writes the run's own record, then replaces the latest one atomically.
fn write_summary(summary: &Summary, out_root: &Path, run_dir: &RunDir) -> std::io::Result<PathBuf> {
    let mut json = serde_json::to_vec_pretty(summary)?;
    json.push(b'\n');
    std::fs::write(run_dir.path.join("summary.json"), &json)?;
    let temporary = out_root.join(format!(".summary-{}.tmp", run_dir.id));
    let latest = out_root.join("summary.json");
    let replaced =
        std::fs::write(&temporary, &json).and_then(|()| std::fs::rename(&temporary, &latest));
    if let Err(e) = replaced {
        let _ = std::fs::remove_file(&temporary);
        return Err(e);
    }
    Ok(latest)
}
