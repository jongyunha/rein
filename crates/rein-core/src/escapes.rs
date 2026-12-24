//! `rein escapes`: what the checks are told not to look at, and the
//! baselines that new escapes are measured by. Not a verdict.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use jiff::civil::Date;
use serde::Serialize;

use crate::baseline::{BASELINE_FILE, Baseline, CheckTests};
use crate::config::{CheckDecl, CheckKind, Waiver, check_version};
use crate::escape_baseline::{ESCAPE_BASELINE_FILE, EscapeBaseline, escape_ids, lowered};
use crate::escape_ratchet::{Lines, suppressed};
use crate::markers::{read_sources, skip_markers};
use crate::outcome::{Finding, Outcome, foreign, listed};
use crate::policy::{Policy, PolicyRequest, PolicySource, is_policy_file, load_policy};
use crate::ratchet::{Escape, EscapeKind, EscapeState, MARKERS, is_measured, today};
use crate::redact::Redactor;
use crate::rules;
use crate::runner::{CheckContext, RunDir, run_check};
use crate::snapshot::take_snapshot;
use crate::status::{Current, Evidence, is_about, last_record};
use crate::summary::Summary;
use crate::verify::{
    VerifyRequest, prepare, reject_hidden_paths, reject_moved, resolve_base, snapshot_error,
    unwritable,
};

#[derive(Clone, Debug, Serialize)]
pub struct EscapesReport {
    /// Of the recorded run, like `notes`; empty without one.
    pub escapes: Vec<Escape>,
    pub notes: Vec<Finding>,
    /// Checks whose skipped tests or suppressed results the recorded run does
    /// not know.
    pub unmeasured: Vec<String>,
    /// The last run is about these files, but ended with an error.
    pub last_run_failed: bool,
    /// Of the policy, so they are known without a run.
    pub waivers: Vec<Waiver>,
    pub evidence: Option<Evidence>,
}

pub fn escapes_report(
    start_dir: &Path,
    base: Option<&str>,
    rein_version: &semver::Version,
) -> Result<EscapesReport, Finding> {
    let mut current = Current::read(start_dir, base, rein_version)?;
    let mut record = last_record(current.git.root());
    if let Some(record) = &record {
        // Which contracts were linked says nothing about escapes.
        current.now.contracts = record.contracts.clone();
    }
    record = record.filter(|r| is_about(r, &current.now));
    // A run that ended with an error may not have seen every test.
    let failed = |r: &mut Summary| r.exit_code == Outcome::Error.exit_code();
    let last_run_failed = record.take_if(failed).is_some();
    let redactor = Redactor::new(vec![]);
    let mut waivers = current.policy.config.waivers;
    for waiver in &mut waivers {
        let texts = [&mut waiver.reason, &mut waiver.approved_by].into_iter();
        for text in texts.chain(&mut waiver.tests).chain(&mut waiver.escapes) {
            *text = redactor.redact(text);
        }
    }
    let Some(record) = record else {
        return Ok(EscapesReport {
            escapes: vec![],
            notes: vec![],
            unmeasured: vec![],
            last_run_failed,
            waivers,
            evidence: None,
        });
    };
    // Debt and waivers are shown in full already.
    let is_note = |f: &Finding| f.effect == Outcome::Pass && f.rule_id != rules::NOTE_DEBT.id;
    let is_measured = |id: &String| {
        let mut runs = record.checks.iter();
        runs.any(|run| run.id == *id && is_measured(run.status, run.outcome))
    };
    let checks = current.policy.config.checks.into_iter();
    let with_escapes = checks.filter(can_escape).map(|c| c.id);
    let mut unmeasured: Vec<String> = with_escapes.filter(|id| !is_measured(id)).collect();
    let no_files = |f: &Finding| f.rule_id == rules::MARKERS_NO_FILES.id;
    if record.findings.iter().any(no_files) {
        unmeasured.push(MARKERS.to_string());
    }
    Ok(EscapesReport {
        escapes: as_of(today(), record.escapes, &waivers),
        unmeasured,
        last_run_failed,
        notes: record.findings.into_iter().filter(is_note).collect(),
        waivers,
        evidence: record.run_id.map(|run_id| Evidence {
            run_id,
            profile: record.profile,
        }),
    })
}

/// Whether its results can say that something was skipped or suppressed.
fn can_escape(check: &CheckDecl) -> bool {
    check.kind == CheckKind::Test || check.sarif.is_some()
}

/// What `policy` declares but its baselines do not hold: checks, and
/// `[markers]`.
pub fn missing_baseline(policy: &Policy) -> Vec<String> {
    let tests = policy.baseline.as_ref();
    let escapes = policy.escapes.as_ref();
    let is_missing = |check: &&CheckDecl| {
        let has_tests = tests.is_some_and(|b| b.checks.contains_key(&check.id));
        let has_escapes = escapes.is_some_and(|b| b.checks.contains_key(&check.id));
        (check.kind == CheckKind::Test && !has_tests) || (check.sarif.is_some() && !has_escapes)
    };
    let checks = policy.config.checks.iter().filter(is_missing);
    let mut missing: Vec<String> = checks.map(|c| c.id.clone()).collect();
    let markers = policy.config.markers.as_ref();
    let has_markers = escapes.is_some_and(|b| b.markers.is_some());
    if markers.is_some_and(|m| !m.skip.is_empty()) && !has_markers {
        missing.push(MARKERS.to_string());
    }
    missing
}

/// A waiver may have expired since the run.
fn as_of(today: Date, mut escapes: Vec<Escape>, waivers: &[Waiver]) -> Vec<Escape> {
    for escape in &mut escapes {
        let check = escape.check_id.as_deref();
        let names = |w: &&Waiver| w.covers(escape.kind.rule(), check, &escape.id);
        let mut naming = waivers.iter().filter(names).peekable();
        // A name that was redacted finds no waiver; the run knew better.
        let is_over = naming.peek().is_some() && naming.all(|w| w.is_expired(today));
        if escape.state == EscapeState::Waived && is_over {
            escape.state = EscapeState::New;
        }
    }
    escapes
}

/// The checks notice an interrupt themselves, but not one that comes after
/// the last of them.
fn not_interrupted(flag: Option<&AtomicBool>) -> Result<(), Finding> {
    if flag.is_some_and(|f| f.load(Ordering::SeqCst)) {
        let finding = Finding::new(&rules::ARG_BASELINE, "arg-baseline-interrupted");
        return Err(finding.param("path", FILES.join(", ")));
    }
    Ok(())
}

pub const FILES: [&str; 2] = [BASELINE_FILE, ESCAPE_BASELINE_FILE];

/// What one check, or the markers, changed in one baseline.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SourceUpdate {
    pub file: &'static str,
    /// The ID of a check, or `[markers]`.
    pub source: String,
    pub added: usize,
    pub dropped: Vec<String>,
    /// There, but not accepted as debt: these need a waiver.
    pub refused: Vec<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Update {
    pub sources: Vec<SourceUpdate>,
    /// The base has no rein.toml yet, so the baselines come with it.
    pub adopts: bool,
}

/// Runs every check that can skip or suppress something, counts the markers
/// and rewrites both baselines. Leaves the files alone unless all checks
/// pass.
pub fn update_baseline(req: &VerifyRequest) -> Result<Update, Vec<Finding>> {
    redacted(req, false)
}

/// The same for a repository that starts with rein: every check has to pass,
/// or the first change would be blocked. Nothing to measure is no error.
pub fn first_baseline(req: &VerifyRequest) -> Result<Vec<SourceUpdate>, Vec<Finding>> {
    redacted(req, true).map(|update| update.sources)
}

fn redacted(req: &VerifyRequest, is_first: bool) -> Result<Update, Vec<Finding>> {
    let mut redactor = Redactor::new(vec![]);
    let result = update(req, is_first, &mut redactor);
    result.map_err(|mut findings| {
        for finding in &mut findings {
            redactor.redact_finding(finding);
        }
        findings
    })
}

fn update(
    req: &VerifyRequest,
    is_first: bool,
    redactor: &mut Redactor,
) -> Result<Update, Vec<Finding>> {
    let one = |finding: Finding| vec![finding];
    let (git, out_root, run_dir) = prepare(req).map_err(one)?;
    let head = git.head().map_err(|e| one(e.to_finding()))?;
    let mut summary = Summary::new(req.mode, req.profile, &req.rein_version);
    let base = resolve_base(req.base.as_deref(), &git, &mut summary).map_err(one)?;
    reject_hidden_paths(&git).map_err(one)?;
    let before = take_snapshot(&git, &base.merge_base).map_err(|e| one(snapshot_error(e)))?;
    let mut notes = vec![];
    let policy = load_policy(
        &PolicyRequest {
            git: &git,
            base_ref: summary.base_ref.as_deref().unwrap_or_default(),
            base_sha: &base.sha,
            merge_base: &base.merge_base,
            changes: &before.changes,
        },
        &mut notes,
    );
    let policy = policy.map_err(|finding| {
        notes.retain(|f| f.effect != Outcome::Pass);
        notes.push(finding);
        std::mem::take(&mut notes)
    })?;
    let config = &policy.config;
    let secrets = config.redact.env.iter();
    *redactor = Redactor::new(secrets.filter_map(|n| (req.env_lookup)(n)).collect());
    check_version(&config.rein, &config.rein_raw, &req.rein_version, req.ci).map_err(one)?;

    // Not relative to the merge base: a branch behind the base has no
    // changes of its own, and lacks tests all the same.
    let mut others = git
        .worktree_changes(&base.sha)
        .map_err(|e| one(e.to_finding()))?;
    others.retain(|c| !is_policy_file(&c.path));
    if policy.source != PolicySource::Bootstrap && !others.is_empty() {
        let paths = others.iter().map(|c| c.path.display()).collect();
        let finding = Finding::new(&rules::ARG_BASELINE, "arg-baseline-not-at-base")
            .param("count", others.len().to_string())
            .param("paths", listed(paths));
        return Err(one(finding));
    }
    for file in FILES {
        if git.is_ignored(file).map_err(|e| one(e.to_finding()))? {
            let finding = Finding::new(&rules::ARG_BASELINE, "arg-baseline-ignored");
            return Err(one(finding.param("path", file)));
        }
    }
    // What the base accepts, not what somebody wrote into the file since.
    let (old, old_escapes) = match policy.source {
        PolicySource::Base => (&policy.baseline, &policy.escapes),
        PolicySource::Change => (&policy.baseline_before, &policy.escapes_before),
        PolicySource::Bootstrap => (&None, &None),
    };
    let old = old.clone().unwrap_or_default();
    let old_escapes = old_escapes.clone().unwrap_or_default();

    // A check that only looks at changed files has to see all of them.
    let files = git.worktree_files().map_err(|e| one(e.to_finding()))?;
    let lines: String = files.iter().map(|p| p.display() + "\n").collect();
    let manifest = run_dir.path.join("changed-files.txt");
    std::fs::write(&manifest, lines).map_err(|e| one(unwritable(&manifest, &e)))?;
    let ctx = CheckContext {
        git: &git,
        run_dir: &run_dir,
        changed_manifest: &manifest,
        merge_base: &base.merge_base,
        redactor,
        path_env: req.path_env.clone(),
        interrupt: req.interrupt,
    };
    let mut runs: BTreeMap<String, CheckTests> = BTreeMap::new();
    let mut escapes = EscapeBaseline::default();
    let mut lines = Lines::new(git.root());
    for decl in config.checks.iter().filter(|c| is_first || can_escape(c)) {
        let run = run_check(decl, &ctx);
        if run.outcome != Outcome::Pass {
            let failed = Finding::new(&rules::ARG_BASELINE, "arg-baseline-check-failed");
            let mut findings = run.findings;
            findings.push(failed.param("check", &run.id).check(&run.id));
            return Err(findings);
        }
        if decl.kind == CheckKind::Test {
            runs.insert(run.id.clone(), CheckTests::of_run(&run.tests));
        }
        if let (Some(report), Some(rules)) = (&run.sarif, &decl.sarif) {
            // Even if the tool does not say what is suppressed: should it
            // start to, that is new. What it told before still counts.
            let is_silent = !report.knows_suppressions && !report.results.is_empty();
            let known = old_escapes.checks.get(&run.id).filter(|_| is_silent);
            let found = || escape_ids(&suppressed(report, rules, &mut lines));
            let found = known.cloned().unwrap_or_else(found);
            escapes.checks.insert(run.id.clone(), found);
        }
    }
    let markers = config.markers.as_ref().filter(|m| !m.skip.is_empty());
    if let Some(markers) = markers {
        let sources = read_sources(&git, markers).map_err(one)?;
        let found = sources.iter().flat_map(|s| skip_markers(s, markers));
        escapes.markers = Some(escape_ids(&found.collect::<Vec<_>>()));
    }
    // Without anything to measure an old baseline can only be emptied.
    let is_needed = [
        !runs.is_empty() || !old.checks.is_empty(),
        escapes != EscapeBaseline::default() || old_escapes != EscapeBaseline::default(),
    ];
    if is_needed == [false, false] && is_first {
        reject_moved(&git, &base.merge_base, &before, &head).map_err(one)?;
        return Ok(Update::default());
    }
    if is_needed == [false, false] {
        let finding = Finding::new(&rules::ARG_BASELINE, "arg-baseline-no-tests");
        return Err(one(finding));
    }
    reject_moved(&git, &base.merge_base, &before, &head).map_err(one)?;

    let (new, mut updates) = apply(&old, runs);
    let today = today();
    let is_waived = |check: Option<&str>, id: &str| {
        let kind = match check {
            Some(_) => EscapeKind::Suppression,
            None => EscapeKind::SkipMarker,
        };
        config.is_waived(kind.rule(), check, id, today)
    };
    let (new_escapes, more) = apply_escapes(&old_escapes, &escapes, &is_waived);
    updates.extend(more);
    let contents = [new.to_bytes(), new_escapes.to_bytes()];
    let files = FILES.into_iter().zip(contents).zip(is_needed);
    // A broken one has to be replaced, needed or not.
    let files = files.filter(|((file, _), is_needed)| *is_needed || git.root().join(file).exists());
    let files: Vec<(&str, Vec<u8>)> = files.map(|(file, _)| file).collect();
    not_interrupted(req.interrupt).map_err(one)?;
    write(&files, git.root(), &out_root, &run_dir).map_err(|failed| {
        let finding = Finding::new(&rules::ARG_BASELINE, "arg-baseline-unwritable")
            .param("path", failed.file)
            .because(foreign(&failed.error))
            .param("count", failed.replaced.len().to_string())
            .param("replaced", failed.replaced.join(", "));
        one(finding)
    })?;
    for update in &mut updates {
        for test in update.dropped.iter_mut().chain(&mut update.refused) {
            *test = redactor.redact(test);
        }
    }
    Ok(Update {
        sources: updates,
        adopts: policy.source == PolicySource::Bootstrap,
    })
}

/// Checks that ran, then those that are no longer declared.
fn apply(old: &Baseline, runs: BTreeMap<String, CheckTests>) -> (Baseline, Vec<SourceUpdate>) {
    let mut new = Baseline::default();
    let mut updates = vec![];
    for (id, run) in runs {
        let before = old.checks.get(&id);
        let (tests, refused) = match before {
            Some(before) => {
                let updated = before.updated(&run);
                (updated.tests, updated.refused)
            }
            // Whoever starts to measure takes things as they are.
            None => (run, Default::default()),
        };
        let before = before.cloned().unwrap_or_default();
        let is_dropped = |t: &&String| !tests.contains(t);
        updates.push(SourceUpdate {
            added: tests.tests.difference(&before.tests).count(),
            dropped: before.tests.iter().filter(is_dropped).cloned().collect(),
            refused: refused.into_iter().collect(),
            file: BASELINE_FILE,
            source: id.clone(),
        });
        new.checks.insert(id, tests);
    }
    for (id, before) in &old.checks {
        if !new.checks.contains_key(id) {
            updates.push(SourceUpdate {
                file: BASELINE_FILE,
                source: id.clone(),
                added: 0,
                dropped: before.tests.iter().cloned().collect(),
                refused: vec![],
            });
        }
    }
    (new, updates)
}

/// The same for escapes: `now` is what is there.
fn apply_escapes(
    old: &EscapeBaseline,
    now: &EscapeBaseline,
    is_waived: &dyn Fn(Option<&str>, &str) -> bool,
) -> (EscapeBaseline, Vec<SourceUpdate>) {
    let mut updates = vec![];
    let mut lower =
        |source: &str, old: Option<&BTreeSet<String>>, now: Option<&BTreeSet<String>>| {
            let check = Some(source).filter(|source| *source != MARKERS);
            let is_known = |id: &String| old.is_some_and(|old| old.contains(id));
            // A waiver ends, so it makes no debt.
            let (waived, now): (BTreeSet<String>, Option<BTreeSet<String>>) = match now {
                Some(now) => {
                    let all = now.iter().cloned();
                    let (waived, rest) = all.partition(|id| !is_known(id) && is_waived(check, id));
                    (waived, Some(rest))
                }
                None => Default::default(),
            };
            let (kept, mut refused) = now.map(|now| lowered(old, &now)).unwrap_or_default();
            refused.extend(waived);
            let nothing = BTreeSet::new();
            let old = old.unwrap_or(&nothing);
            updates.push(SourceUpdate {
                file: ESCAPE_BASELINE_FILE,
                source: source.to_string(),
                added: kept.difference(old).count(),
                dropped: old.difference(&kept).cloned().collect(),
                refused: refused.into_iter().collect(),
            });
            kept
        };
    let mut new = EscapeBaseline::default();
    for (id, found) in &now.checks {
        let kept = lower(id, old.checks.get(id), Some(found));
        new.checks.insert(id.clone(), kept);
    }
    for (id, accepted) in &old.checks {
        if !now.checks.contains_key(id) {
            lower(id, Some(accepted), None);
        }
    }
    if now.markers.is_some() || old.markers.is_some() {
        let kept = lower(MARKERS, old.markers.as_ref(), now.markers.as_ref());
        new.markers = now.markers.as_ref().map(|_| kept);
    }
    (new, updates)
}

struct WriteFailed<'a> {
    /// What could not be written: a baseline, or its copy in `out_root`.
    file: String,
    error: std::io::Error,
    /// These are new already.
    replaced: Vec<&'a str>,
}

/// Replaces no file before the new content of all of them is on disk.
fn write<'a>(
    files: &[(&'a str, Vec<u8>)],
    root: &Path,
    out_root: &Path,
    run_dir: &RunDir,
) -> Result<(), WriteFailed<'a>> {
    let is_changed = |file: &str, bytes: &[u8]| {
        let old = std::fs::read(root.join(file));
        !old.is_ok_and(|old| old == bytes)
    };
    let changed = files.iter().filter(|(file, bytes)| is_changed(file, bytes));
    let changed = changed.enumerate().map(|(i, (file, bytes))| {
        let temporary = out_root.join(format!(".baseline-{}-{i}.tmp", run_dir.id));
        (*file, bytes, temporary)
    });
    let changed: Vec<_> = changed.collect();
    let prepare = |(file, bytes, temporary): &(&'a str, &Vec<u8>, PathBuf)| {
        let folder = root.join(file);
        let folder = folder.parent().unwrap_or(root);
        std::fs::create_dir_all(folder).map_err(|e| (file.to_string(), e))?;
        std::fs::write(temporary, bytes).map_err(|e| (temporary.display().to_string(), e))
    };
    let mut replaced = vec![];
    let mut replace = |(file, _, temporary): &(&'a str, &Vec<u8>, PathBuf)| {
        std::fs::rename(temporary, root.join(file)).map_err(|e| (file.to_string(), e))?;
        replaced.push(*file);
        Ok(())
    };
    let written = changed.iter().try_for_each(prepare);
    let written = written.and_then(|()| changed.iter().try_for_each(&mut replace));
    if written.is_err() {
        for (_, _, temporary) in &changed {
            let _ = std::fs::remove_file(temporary);
        }
    }
    written.map_err(|(file, error)| WriteFailed {
        file,
        error,
        replaced,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ratchet::EscapeKind;
    use jiff::civil::date;

    #[test]
    fn a_failed_copy_is_what_the_message_names() {
        let folder = tempfile::tempdir().unwrap();
        let run_dir = RunDir::create(&folder.path().join("out")).unwrap();
        let gone = folder.path().join("gone");
        let files = [("a.json", b"{}".to_vec())];
        let failed = write(&files, folder.path(), &gone, &run_dir).err().unwrap();
        assert!(failed.file.contains("gone"), "{}", failed.file);
        assert!(failed.replaced.is_empty() && !folder.path().join("a.json").exists());
    }

    #[test]
    fn an_escape_is_not_waived_any_longer_than_its_waiver() {
        let waiver = |test: &str, expires: Date| Waiver {
            rule: rules::TEST_SKIPPED.id.to_string(),
            check: Some("t".into()),
            tests: vec![test.to_string()],
            escapes: vec![],
            reason: "r".into(),
            expires,
            approved_by: "lead".into(),
        };
        let escape = |test: &str, state: EscapeState| Escape {
            kind: EscapeKind::SkippedTest,
            check_id: Some("t".into()),
            id: test.into(),
            state,
            location: None,
            text: None,
        };
        let waivers = [
            waiver("a", date(2027, 1, 31)),
            waiver("b", date(2027, 1, 31)),
            waiver("b", date(2027, 2, 28)),
            waiver("c", date(2027, 1, 31)),
        ];
        let escapes = vec![
            escape("a", EscapeState::Waived),
            escape("b", EscapeState::Waived),
            escape("c", EscapeState::Accepted),
        ];
        let states = |today: Date| -> Vec<EscapeState> {
            let escapes = as_of(today, escapes.clone(), &waivers);
            escapes.into_iter().map(|e| e.state).collect()
        };
        use EscapeState::{Accepted, New, Waived};
        assert_eq!(states(date(2027, 1, 31)), [Waived, Waived, Accepted]);
        assert_eq!(states(date(2027, 2, 1)), [New, Waived, Accepted]);
    }

    #[test]
    fn an_interrupted_update_stops_before_it_writes() {
        assert!(not_interrupted(None).is_ok());
        assert!(not_interrupted(Some(&AtomicBool::new(false))).is_ok());
        let finding = not_interrupted(Some(&AtomicBool::new(true))).unwrap_err();
        assert_eq!(finding.message_key, "arg-baseline-interrupted");
    }
}
