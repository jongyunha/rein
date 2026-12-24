//! Running one declared check with isolated outputs. Only results written by
//! this very run are read; everything recorded is redacted first.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::{OsStr, OsString};
use std::fs::DirEntry;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use globset::{Glob, GlobMatcher};
use serde::{Deserialize, Serialize};

use crate::config::{
    CheckDecl, CheckKind, ExitClass, Results, SarifRules, TestFormat, stays_inside,
};
use crate::git::Git;
use crate::junit::{TestCase, TestStatus, executed_count, parse_junit};
use crate::outcome::{
    Detail, Finding, Location, LogEnd, Outcome, combine_all, foreign, in_check, why,
};
use crate::pattern::PathPattern;
use crate::process::{self, Exit, Spawn, resolve_program};
use crate::redact::Redactor;
use crate::rules;
use crate::sarif::{Level, PathBase, SarifReport, SarifResult, parse_sarif};
use crate::test_results::parse_test_results;
use crate::text::{is_blank, plain, visible};

/// A linter that is new to a repository finds thousands.
const MAX_LISTED: usize = 100;
/// Of each log, below a check that failed. The log itself has everything.
const MAX_LOG_LINES: usize = 20;
const MAX_LOG_LINE_CHARS: usize = 400;

#[derive(Clone, Debug)]
pub struct RunDir {
    pub id: String,
    pub path: PathBuf,
}

impl RunDir {
    /// Creates `<out_root>/run-<id>`; `create_dir` makes concurrent runs safe.
    pub fn create(out_root: &Path) -> std::io::Result<RunDir> {
        std::fs::create_dir_all(out_root)?;
        let mut last = None;
        for attempt in 0..10u32 {
            let now = jiff::Timestamp::now();
            let salt = (now.subsec_nanosecond() as u32 / 1000).wrapping_add(attempt * 7919);
            let id = format!(
                "{}-{}-{:04x}",
                now.strftime("%Y%m%dT%H%M%SZ"),
                std::process::id(),
                salt & 0xffff
            );
            let path = out_root.join(format!("run-{id}"));
            match std::fs::create_dir(&path) {
                Ok(()) => return Ok(RunDir { id, path }),
                Err(e) if e.kind() == ErrorKind::AlreadyExists => last = Some(e),
                Err(e) => return Err(e),
            }
        }
        Err(last.expect("ten attempts were made"))
    }
}

/// Replaces `{name}`; `{{` and `}}` are literal braces. An unknown or
/// unclosed name is returned as the error.
pub fn expand(template: &str, vars: &BTreeMap<&str, String>) -> Result<String, String> {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(at) = rest.find(['{', '}']) {
        out.push_str(&rest[..at]);
        let brace = &rest[at..=at];
        let after = &rest[at + 1..];
        if let Some(tail) = after.strip_prefix(brace) {
            out.push_str(brace);
            rest = tail;
        } else if brace == "}" {
            out.push('}');
            rest = after;
        } else {
            let (name, tail) = after.split_once('}').ok_or_else(|| after.to_string())?;
            out.push_str(vars.get(name).ok_or_else(|| name.to_string())?);
            rest = tail;
        }
    }
    out.push_str(rest);
    Ok(out)
}

pub struct CheckContext<'a> {
    pub git: &'a Git,
    pub run_dir: &'a RunDir,
    pub changed_manifest: &'a Path,
    /// The commit that `changed_manifest` is relative to.
    pub merge_base: &'a str,
    pub redactor: &'a Redactor,
    pub path_env: Option<OsString>,
    pub interrupt: Option<&'static AtomicBool>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CheckStatus {
    Pass,
    Fail,
    /// A tool error, or a result that cannot be judged.
    Error,
    Skipped,
    Timeout,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CheckRun {
    pub id: String,
    pub program: String,
    /// As declared on the command line, after redaction.
    pub args: Vec<String>,
    pub cwd: String,
    pub exit_code: Option<i32>,
    pub duration_ms: u64,
    pub status: CheckStatus,
    pub skip_reason: Option<String>,
    pub result_files: Vec<String>,
    pub stdout_log: Option<String>,
    pub stderr_log: Option<String>,
    pub test_count: usize,
    #[serde(skip)]
    pub kind: CheckKind,
    /// Unredacted, for matching inside this process only.
    #[serde(skip)]
    pub tests: Vec<TestCase>,
    /// Likewise. `None` if the check declares none or did not get that far.
    #[serde(skip)]
    pub sarif: Option<SarifReport>,
    /// Recorded once, in the summary's own `findings`.
    #[serde(skip)]
    pub findings: Vec<Finding>,
    pub outcome: Outcome,
}

impl CheckRun {
    fn new(decl: &CheckDecl, args: Vec<String>, status: CheckStatus) -> CheckRun {
        CheckRun {
            id: decl.id.clone(),
            program: decl.program.clone(),
            args,
            cwd: decl.cwd.clone().unwrap_or_else(|| ".".into()),
            exit_code: None,
            duration_ms: 0,
            status,
            skip_reason: None,
            result_files: vec![],
            stdout_log: None,
            stderr_log: None,
            test_count: 0,
            kind: decl.kind,
            tests: vec![],
            sarif: None,
            findings: vec![],
            outcome: Outcome::Pass,
        }
    }
}

pub fn skipped_check(decl: &CheckDecl, reason: &str) -> CheckRun {
    let mut run = CheckRun::new(decl, vec![], CheckStatus::Skipped);
    run.skip_reason = Some(reason.to_string());
    run
}

pub fn run_check(decl: &CheckDecl, ctx: &CheckContext) -> CheckRun {
    let redact = |s: &String| ctx.redactor.redact(s);
    let mut run = CheckRun::new(
        decl,
        decl.args.iter().map(redact).collect(),
        CheckStatus::Pass,
    );
    if let Err(mut finding) = execute(decl, ctx, &mut run) {
        finding.output = log_ends(&run, ctx);
        run.findings.push(finding);
    }
    for finding in &mut run.findings {
        finding.check_id = Some(decl.id.clone());
        ctx.redactor.redact_finding(finding);
    }
    run.program = redact(&run.program);
    run.outcome = combine_all(run.findings.iter().map(|f| f.effect));
    if run.status != CheckStatus::Timeout {
        run.status = match run.outcome {
            Outcome::Pass => CheckStatus::Pass,
            Outcome::Violation => CheckStatus::Fail,
            Outcome::Error | Outcome::Undecidable => CheckStatus::Error,
        };
    }
    run
}

/// Whether the placeholders and the result path of `decl` make sense, as far
/// as that can be told without running it.
pub(crate) fn check_templates(decl: &CheckDecl) -> Result<(), Detail> {
    // Only the shape matters, so any folder will do.
    let run_dir = Path::new("run");
    let vars = placeholders(&run_dir.join("checks").join("id"), &run_dir.join("changed"));
    expand_args(decl, &vars, "commit")?;
    for path in decl.results.iter().flat_map(Results::paths) {
        ResultPath::parse(path, &vars, run_dir, Path::new(""))?;
    }
    Ok(())
}

fn placeholders(out_dir: &Path, changed_manifest: &Path) -> BTreeMap<&'static str, String> {
    let text = |p: &Path| p.to_string_lossy().into_owned();
    BTreeMap::from([
        ("out_dir", text(out_dir)),
        ("junit_dir", text(&out_dir.join("junit"))),
        ("changed_files_manifest", text(changed_manifest)),
    ])
}

/// The merge base is for arguments only: results are the same files whatever
/// they are compared with.
fn expand_args(
    decl: &CheckDecl,
    vars: &BTreeMap<&str, String>,
    merge_base: &str,
) -> Result<Vec<String>, Detail> {
    let mut vars = vars.clone();
    vars.insert("merge_base", merge_base.to_string());
    let args = decl.args.iter().map(|a| expand(a, &vars));
    args.collect::<Result<_, _>>().map_err(unknown_placeholder)
}

/// Whether the change decides which files the check looks at. `{merge_base}`
/// does not count: a check may run all its tests and still want to know, and
/// then nobody would miss the lost ones.
pub(crate) fn reads_changed_files(decl: &CheckDecl) -> bool {
    let is_used = |arg: &String| arg.replace("{{", "").contains("{changed_files_manifest}");
    decl.args.iter().any(is_used)
}

fn unknown_placeholder(name: String) -> Detail {
    why("why-placeholder").with("name", format!("{{{name}}}"))
}

/// The folder and the program that `decl` would run with.
pub(crate) fn locate(
    decl: &CheckDecl,
    root: &Path,
    path_env: Option<&OsStr>,
) -> Result<(PathBuf, PathBuf), Finding> {
    let dir = decl.cwd.as_deref().unwrap_or(".");
    let cwd = match &decl.cwd {
        Some(dir) => root.join(dir),
        None => root.to_path_buf(),
    };
    if !cwd.is_dir() {
        let finding = Finding::new(&rules::RUN_TOOL_ERROR, "run-spawn-failed")
            .param("check", &decl.id)
            .because(why("why-no-cwd").with("cwd", dir));
        return Err(finding);
    }
    let program = resolve_program(&decl.program, &cwd, path_env).ok_or_else(|| {
        Finding::new(&rules::RUN_PROGRAM_NOT_FOUND, "run-program-not-found")
            .param("check", &decl.id)
            .param("program", &decl.program)
    })?;
    Ok((cwd, program))
}

/// Runs the check and fills `run`. An `Err` finding ends the check early.
fn execute(decl: &CheckDecl, ctx: &CheckContext, run: &mut CheckRun) -> Result<(), Finding> {
    let spawn_failed = |detail: Detail| {
        Finding::new(&rules::RUN_TOOL_ERROR, "run-spawn-failed")
            .param("check", &decl.id)
            .because(detail)
    };
    let invalid = |detail: Detail| crate::config::invalid(in_check(&decl.id, detail));

    let (cwd, program) = locate(decl, ctx.git.root(), ctx.path_env.as_deref())?;

    let out_dir = ctx.run_dir.path.join("checks").join(safe_name(&decl.id));
    let junit_dir = out_dir.join("junit");
    std::fs::create_dir_all(&junit_dir).map_err(|e| spawn_failed(foreign(e)))?;
    let vars = placeholders(&out_dir, ctx.changed_manifest);
    let args = expand_args(decl, &vars, ctx.merge_base).map_err(invalid)?;
    run.args = args.iter().map(|a| ctx.redactor.redact(a)).collect();
    let declared = |path: &str| {
        ResultPath::parse(path, &vars, &ctx.run_dir.path, ctx.git.root()).map_err(invalid)
    };
    let results = decl.results.as_ref();
    let tests = results.and_then(|r| r.tests.as_ref());
    let tests = tests.map(|t| Ok((t, declared(t.path())?))).transpose()?;
    let sarif = results.and_then(|r| r.sarif.as_deref());
    let sarif = sarif.map(declared).transpose()?;

    let parse_tests = |format: &TestFormat| match format {
        TestFormat::Junit(_) => |bytes: &[u8]| parse_junit(bytes).map_err(|e| e.0),
        TestFormat::Rein(_) => parse_test_results,
    };
    let root = ctx.git.root();
    let base = PathBase { root, cwd: &cwd };
    let read_sarif = |bytes: &[u8]| parse_sarif(bytes, &base);
    let undeletable = |(path, detail): (PathBuf, Detail)| {
        Finding::new(&rules::RUN_TOOL_ERROR, "run-stale-results-undeletable")
            .param("check", &decl.id)
            .param("path", shown(&path, root))
            .because(detail)
    };
    // All of them are looked at before the first one goes.
    let mut stale = vec![];
    if let Some((format, path)) = &tests {
        let parse = parse_tests(format);
        stale.extend(
            path.stale(ctx.git, |b| parse(b).map(drop))
                .map_err(undeletable)?,
        );
    }
    if let Some(path) = &sarif {
        stale.extend(
            path.stale(ctx.git, |b| read_sarif(b).map(drop))
                .map_err(undeletable)?,
        );
    }
    for path in stale {
        std::fs::remove_file(&path).map_err(|e| undeletable((path, foreign(e))))?;
    }

    let stdout = out_dir.join("stdout.log");
    let stderr = out_dir.join("stderr.log");
    let spawned = process::run(&Spawn {
        program,
        args,
        cwd: cwd.clone(),
        stdout: stdout.clone(),
        stderr: stderr.clone(),
        timeout: decl.timeout,
        grace: process::GRACE,
        env_remove: ctx.git.env_remove(),
        interrupt: ctx.interrupt,
    });
    run.stdout_log = redacted_file(&stdout, ctx);
    run.stderr_log = redacted_file(&stderr, ctx);
    let result = spawned.map_err(|e| spawn_failed(foreign(e)))?;
    run.duration_ms = result.elapsed.as_millis() as u64;

    let tool_error = |code: String| {
        Finding::new(&rules::RUN_TOOL_ERROR, "run-tool-error")
            .param("check", &decl.id)
            .param("exit_code", code)
    };
    let code = match result.exit {
        Exit::Code(code) => code,
        Exit::Signal(signal) => {
            let signal = signal.map_or("signal".into(), |s| format!("signal {s}"));
            return Err(tool_error(signal));
        }
        Exit::TimedOut => {
            run.status = CheckStatus::Timeout;
            return Err(Finding::new(&rules::RUN_TIMEOUT, "run-timeout")
                .param("check", &decl.id)
                .param("timeout", show_duration(decl.timeout)));
        }
        Exit::Interrupted => {
            return Err(
                Finding::new(&rules::RUN_TOOL_ERROR, "run-interrupted").param("check", &decl.id)
            );
        }
    };
    run.exit_code = Some(code);
    let class = decl.exit.classify(code);
    match class {
        ExitClass::Pass | ExitClass::Fail => {}
        ExitClass::Error => return Err(tool_error(code.to_string())),
        ExitClass::Undecided => {
            return Err(Finding::new(&rules::RUN_UNDECIDED, "run-undecided")
                .param("check", &decl.id)
                .param("exit_code", code.to_string()));
        }
    }

    if let Some((format, path)) = &tests {
        for tests in read_results(decl, ctx, path, run, parse_tests(format))? {
            run.tests.extend(tests);
        }
        run.test_count = executed_count(&run.tests);
    }
    if let Some(path) = &sarif {
        let mut all = SarifReport::default();
        for report in read_results(decl, ctx, path, run, read_sarif)? {
            all.results.extend(report.results);
            all.knows_suppressions |= report.knows_suppressions;
        }
        run.sarif = Some(all);
    }
    if decl.kind == CheckKind::Test && run.test_count == 0 {
        return Err(Finding::new(&rules::RUN_ZERO_TESTS, "run-zero-tests").param("check", &decl.id));
    }
    let failed = |t: &&TestCase| matches!(t.status, TestStatus::Failed | TestStatus::Error);
    let mut violations: Vec<Finding> = run
        .tests
        .iter()
        .filter(failed)
        .map(|t| test_failed(decl, t, ctx.git.root()))
        .collect();
    let (from_sarif, below) = match (&run.sarif, &decl.sarif) {
        (Some(report), Some(rules)) => sarif_findings(decl, report, rules),
        _ => (vec![], 0),
    };
    if class == ExitClass::Fail && violations.is_empty() && from_sarif.is_empty() {
        let failed = if below == 0 {
            let mut failed = Finding::new(&rules::CHECK_FAILED, "check-failed");
            failed.output = log_ends(run, ctx);
            failed
        } else {
            Finding::new(&rules::CHECK_FAILED, "check-failed-below")
                .param("count", below.to_string())
        };
        violations.push(
            failed
                .param("check", &decl.id)
                .param("exit_code", code.to_string()),
        );
    }
    if let Some(rule) = &decl.rule {
        for v in &mut violations {
            v.rule_id = rule.clone();
        }
    }
    run.findings.extend(violations);
    run.findings.extend(from_sarif);
    if below > 0 {
        let note = Finding::new(&rules::NOTE_SARIF_BELOW, "note-sarif-below");
        let note = note.param("check", &decl.id);
        run.findings.push(note.param("count", below.to_string()));
    }
    Ok(())
}

/// The violations among the results, and how many are below them. What is
/// suppressed is an escape, not a finding.
fn sarif_findings(
    decl: &CheckDecl,
    report: &SarifReport,
    rules: &SarifRules,
) -> (Vec<Finding>, usize) {
    let open = report.results.iter();
    let open = open.filter(|r| !r.suppressed && r.level != Level::None);
    let (failing, below): (Vec<&SarifResult>, Vec<_>) = open.partition(|r| rules.fails(r.level));
    let listed = failing.iter().take(MAX_LISTED);
    let mut findings: Vec<Finding> = listed
        .map(|result| {
            let mut finding = Finding::new(&rules::SARIF_RESULT, "sarif-result")
                .param("check", &decl.id)
                .param("level", result.level.name());
            finding.rule_id = sarif_rule(rules, result);
            if let Some(path) = &result.path {
                let mut location = Location::file(path);
                location.line = result.line;
                finding = finding.at(location);
            }
            finding.raw_message = result.message.clone();
            finding
        })
        .collect();
    let more = failing.len() - findings.len();
    if more > 0 {
        let finding = Finding::new(&rules::SARIF_RESULT, "sarif-more");
        let finding = finding.param("check", &decl.id);
        findings.push(finding.param("count", more.to_string()));
    }
    (findings, below.len())
}

/// The rule ID of rein for a rule of the tool, on one line.
pub(crate) fn sarif_rule(rules: &SarifRules, result: &SarifResult) -> String {
    visible(&format!("{}-{}", rules.rule_prefix, result.rule))
}

/// Every file that `results` names, parsed; at least one.
fn read_results<T>(
    decl: &CheckDecl,
    ctx: &CheckContext,
    results: &ResultPath,
    run: &mut CheckRun,
    parse: impl Fn(&[u8]) -> Result<T, Detail>,
) -> Result<Vec<T>, Finding> {
    let unreadable = |path: &Path, detail: Detail| {
        Finding::new(&rules::RUN_NO_RESULTS, "run-results-invalid")
            .param("check", &decl.id)
            .param("path", shown(path, ctx.git.root()))
            .because(detail)
    };
    let files = results
        .matches()
        .map_err(|(path, e)| unreadable(&path, foreign(e)))?;
    if files.is_empty() {
        return Err(Finding::new(&rules::RUN_NO_RESULTS, "run-results-missing")
            .param("check", &decl.id)
            .param("path", shown(&results.display(), ctx.git.root())));
    }
    let mut all = Vec::with_capacity(files.len());
    for file in &files {
        let parsed = std::fs::read(file)
            .map_err(foreign)
            .and_then(|bytes| parse(&bytes));
        // Reports kept in the run directory may be uploaded by CI.
        if file.starts_with(&ctx.run_dir.path) {
            redacted_file(file, ctx);
        }
        run.result_files.push(shown(file, ctx.git.root()));
        all.push(parsed.map_err(|detail| unreadable(file, detail))?);
    }
    Ok(all)
}

fn test_failed(decl: &CheckDecl, test: &TestCase, root: &Path) -> Finding {
    let mut finding = Finding::new(&rules::TEST_FAILED, "test-failed")
        .param("check", &decl.id)
        .param("suite", &test.suite)
        .param("name", &test.name);
    if let Some(file) = &test.file {
        let mut location = Location::file(shown(Path::new(file), root));
        location.line = test.line;
        finding = finding.at(location);
    }
    finding.raw_message = test.message.clone();
    finding
}

/// A declared result path: one file or a glob over files, in one folder or in
/// all that a pattern matches.
struct ResultPath {
    /// The part of the folder that is written out.
    dir: PathBuf,
    /// The rest of it, name by name.
    below: Vec<Below>,
    name: String,
    glob: Option<GlobMatcher>,
}

enum Below {
    /// `**`: any number of folders.
    Any,
    One {
        text: String,
        glob: GlobMatcher,
    },
}

/// Whether the first run would delete a file that only has the name of a
/// result. Later ones may find what the run before them has written.
pub(crate) fn reject_taken(git: &Git, template: &str) -> Result<(), Finding> {
    let taken = |key: &str, path: &Path| {
        let finding = Finding::new(&rules::ARG_START, key);
        Err(finding.param("path", shown(path, git.root())))
    };
    let vars = placeholders(Path::new("out"), Path::new("files"));
    // Whoever reads rein.toml says what is wrong with the path itself.
    let Ok(results) = ResultPath::parse(template, &vars, Path::new("out"), git.root()) else {
        return Ok(());
    };
    let files = match results.matches() {
        _ if template.starts_with('{') => return Ok(()),
        Ok(files) => files,
        Err((path, _)) => return taken("start-results-taken", &path),
    };
    let tracked = git.first_tracked(&files).map_err(|e| e.to_finding())?;
    if let Some(path) = tracked {
        return taken("start-results-tracked", &path.to_fs_path(git.root()));
    }
    let is_result = |path: &PathBuf| {
        let bytes = std::fs::read(path).unwrap_or_default();
        parse_junit(&bytes).is_ok() || parse_test_results(&bytes).is_ok()
    };
    match files.iter().find(|path| !is_result(path)) {
        Some(path) => taken("start-results-taken", path),
        None => Ok(()),
    }
}

type PathError = (PathBuf, std::io::Error);

impl ResultPath {
    fn parse(
        template: &str,
        vars: &BTreeMap<&str, String>,
        run_dir: &Path,
        root: &Path,
    ) -> Result<ResultPath, Detail> {
        let is_glob = |s: &str| s.contains(['*', '?', '[']);
        let (dir, name) = match template.rfind(['/', '\\']) {
            Some(at) => (&template[..=at], &template[at + 1..]),
            None => ("", template),
        };
        // From the first name with a glob on, the folder is a pattern.
        let glob_at = dir.find(['*', '?', '[']).unwrap_or(dir.len());
        let below_at = dir[..glob_at].rfind(['/', '\\']).map_or(0, |at| at + 1);
        let (dir, below) = dir.split_at(below_at);
        let about = |detail| why("why-results").with("path", template).about(detail);
        let below = Below::parse(below.strip_suffix('/').unwrap_or(below)).map_err(about)?;
        let expanded_dir = PathBuf::from(expand(dir, vars).map_err(unknown_placeholder)?);
        let expanded_name = expand(name, vars).map_err(unknown_placeholder)?;
        // rein deletes what this matches, so it must never point elsewhere.
        let inside = match expanded_dir.strip_prefix(run_dir) {
            Ok(rel) => stays_inside(&rel.to_string_lossy()),
            Err(_) => stays_inside(&expanded_dir.to_string_lossy()),
        };
        if !inside || Path::new(&expanded_name).components().count() != 1 {
            return Err(why("why-results-outside").with("path", template));
        }
        let is_git = |b: &Below| matches!(b, Below::One { text, .. } if is_git_data(text.as_ref()));
        if is_git_data(&expanded_dir.join(&expanded_name)) || below.iter().any(is_git) {
            return Err(why("why-results-git").with("path", template));
        }
        let glob = is_glob(name)
            .then(|| Glob::new(&expanded_name).map(|g| g.compile_matcher()))
            .transpose()
            .map_err(|e| about(foreign(e)))?;
        Ok(ResultPath {
            dir: root.join(expanded_dir),
            below,
            name: expanded_name,
            glob,
        })
    }

    fn display(&self) -> PathBuf {
        let below = self.below.iter().map(|below| match below {
            Below::Any => "**",
            Below::One { text, .. } => text,
        });
        self.dir.join(below.collect::<PathBuf>()).join(&self.name)
    }

    /// Existing files this path names, sorted.
    fn matches(&self) -> Result<Vec<PathBuf>, PathError> {
        let mut files = vec![];
        for folder in self.folders()? {
            files.extend(self.matches_in(&folder)?);
        }
        files.sort();
        Ok(files)
    }

    /// The folders that may hold such files. Links, git's and rein's own data
    /// and other repositories are not entered: what is in there is not ours.
    fn folders(&self) -> Result<Vec<PathBuf>, PathError> {
        if self.below.is_empty() {
            return Ok(vec![self.dir.clone()]);
        }
        let mut found = vec![];
        // Each folder with the parts of the pattern that may come next.
        let mut open = vec![(self.dir.clone(), self.with_empty_any(BTreeSet::from([0])))];
        while let Some((dir, next)) = open.pop() {
            let fail = |e| (dir.clone(), e);
            for entry in entries(&dir).map_err(fail)? {
                let name = entry.file_name();
                let mut after = BTreeSet::new();
                for at in &next {
                    match self.below.get(*at) {
                        Some(Below::Any) => drop(after.insert(*at)),
                        Some(Below::One { glob, .. }) if glob.is_match(Path::new(&name)) => {
                            after.insert(at + 1);
                        }
                        _ => {}
                    }
                }
                let is_own = [".git", ".rein"]
                    .iter()
                    .any(|o| name.eq_ignore_ascii_case(o));
                if after.is_empty() || is_own || !entry.file_type().map_err(fail)?.is_dir() {
                    continue;
                }
                let folder = entry.path();
                if folder.join(".git").symlink_metadata().is_err() {
                    open.push((folder, self.with_empty_any(after)));
                }
            }
            if next.contains(&self.below.len()) {
                found.push(dir);
            }
        }
        Ok(found)
    }

    /// `**` may stand for no folder at all.
    fn with_empty_any(&self, mut next: BTreeSet<usize>) -> BTreeSet<usize> {
        for (at, below) in self.below.iter().enumerate() {
            if matches!(below, Below::Any) && next.contains(&at) {
                next.insert(at + 1);
            }
        }
        next
    }

    fn matches_in(&self, folder: &Path) -> Result<Vec<PathBuf>, PathError> {
        let Some(glob) = &self.glob else {
            let path = folder.join(&self.name);
            return match std::fs::symlink_metadata(&path) {
                Ok(_) => Ok(vec![path]),
                Err(e) if is_absent(&e) => Ok(vec![]),
                Err(e) => Err((path, e)),
            };
        };
        let fail = |e| (folder.to_path_buf(), e);
        let mut files = vec![];
        for entry in entries(folder).map_err(fail)? {
            let is_dir = entry.file_type().map_err(fail)?.is_dir();
            if !is_dir && glob.is_match(Path::new(&entry.file_name())) {
                files.push(entry.path());
            }
        }
        Ok(files)
    }

    /// Earlier results, to be deleted. Tracked files and git's own data are
    /// never results, whatever the declaration says. A pattern for folders may
    /// reach further than people think, so there `parse` has to agree.
    fn stale(
        &self,
        git: &Git,
        parse: impl Fn(&[u8]) -> Result<(), Detail>,
    ) -> Result<Vec<PathBuf>, (PathBuf, Detail)> {
        let files = self.matches().map_err(|(p, e)| (p, foreign(e)))?;
        if files.is_empty() {
            return Ok(files);
        }
        // The folder may be reached through a link.
        let here = |e: std::io::Error| (self.dir.clone(), foreign(e));
        let root = git.root().canonicalize().map_err(here)?;
        let dir = self.dir.canonicalize().map_err(here)?;
        let inside = dir.strip_prefix(&root).ok();
        if is_git_data(inside.unwrap_or(&dir)) {
            return Err((self.dir.clone(), why("why-in-git")));
        }
        if let Some(dir) = inside {
            let below = files.iter().filter_map(|f| f.strip_prefix(&self.dir).ok());
            let relative: Vec<PathBuf> = below.map(|path| dir.join(path)).collect();
            let tracked = git
                .first_tracked(&relative)
                .map_err(|e| (self.dir.clone(), foreign(e)))?;
            if let Some(path) = tracked {
                return Err((path.to_fs_path(git.root()), why("why-tracked")));
            }
        }
        for path in files.iter().filter(|_| !self.below.is_empty()) {
            let parsed = std::fs::read(path).map_err(foreign);
            parsed
                .and_then(|bytes| parse(&bytes))
                .map_err(|e| (path.clone(), why("why-no-result").about(e)))?;
        }
        Ok(files)
    }
}

impl Below {
    fn parse(pattern: &str) -> Result<Vec<Below>, Detail> {
        if pattern.is_empty() {
            return Ok(vec![]);
        }
        PathPattern::parse(pattern)?;
        let names = pattern.split('/').map(|name| match name {
            "**" => Ok(Below::Any),
            name => Ok(Below::One {
                text: name.to_string(),
                glob: Glob::new(name).map_err(foreign)?.compile_matcher(),
            }),
        });
        names.collect()
    }
}

/// What is in a folder; nothing if there is none.
fn entries(folder: &Path) -> std::io::Result<Vec<DirEntry>> {
    match std::fs::read_dir(folder) {
        Ok(entries) => entries.collect(),
        Err(e) if is_absent(&e) => Ok(vec![]),
        Err(e) => Err(e),
    }
}

fn is_git_data(path: &Path) -> bool {
    path.iter().any(|c| c.eq_ignore_ascii_case(".git"))
}

fn is_absent(e: &std::io::Error) -> bool {
    matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory)
}

/// Redacts a file in place and returns its path for the record. A file that
/// cannot be redacted is removed rather than kept with its secrets.
fn redacted_file(path: &Path, ctx: &CheckContext) -> Option<String> {
    if ctx.redactor.redact_file(path).is_err() {
        let _ = std::fs::remove_file(path);
        return None;
    }
    Some(shown(path, ctx.git.root()))
}

/// What the check said last. Many tools warn on one stream and give the
/// reason on the other, so it is both.
fn log_ends(run: &CheckRun, ctx: &CheckContext) -> Vec<LogEnd> {
    let logs = [&run.stderr_log, &run.stdout_log].into_iter().flatten();
    logs.filter_map(|log| log_end(log, ctx)).collect()
}

fn log_end(log: &str, ctx: &CheckContext) -> Option<LogEnd> {
    let bytes = std::fs::read(ctx.git.root().join(log)).ok()?;
    // The log is redacted, but a secret with a color code in it is whole only
    // now. Lines are cut last: the rest of a secret might not be known as one.
    let text = ctx
        .redactor
        .redact(&plain(&String::from_utf8_lossy(&bytes)));
    let lines: Vec<&str> = text.lines().map(str::trim_end).collect();
    let first = lines.iter().position(|l| !is_blank(l))?;
    let last = lines.iter().rposition(|l| !is_blank(l))?;
    let start = first.max((last + 1).saturating_sub(MAX_LOG_LINES));
    let cut = |line: &&str| match line.char_indices().nth(MAX_LOG_LINE_CHARS) {
        Some((end, _)) => format!("{}…", &line[..end]),
        None => line.to_string(),
    };
    let shown: Vec<String> = lines[start..=last].iter().map(cut).collect();
    Some(LogEnd {
        log: log.to_string(),
        skipped_lines: start - first,
        text: shown.join("\n"),
    })
}

/// Relative to the repository with `/` separators when possible.
fn shown(path: &Path, root: &Path) -> String {
    match path.strip_prefix(root) {
        Ok(rel) => {
            let parts: Vec<_> = rel.iter().map(|c| c.to_string_lossy()).collect();
            parts.join("/")
        }
        Err(_) => path.to_string_lossy().into_owned(),
    }
}

fn safe_name(id: &str) -> String {
    let keep = |c: char| c.is_ascii_alphanumeric() || "._-".contains(c);
    id.chars().map(|c| if keep(c) { c } else { '_' }).collect()
}

fn show_duration(d: Duration) -> String {
    let secs = d.as_secs();
    match secs {
        s if s > 0 && s % 3600 == 0 => format!("{}h", s / 3600),
        s if s > 0 && s % 60 == 0 => format!("{}m", s / 60),
        s => format!("{s}s"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn vars() -> BTreeMap<&'static str, String> {
        BTreeMap::from([("out_dir", "/o".to_string())])
    }

    #[test]
    fn expands_known_and_escapes_braces() {
        let e = |t: &str| expand(t, &vars()).unwrap();
        assert_eq!(e("--out={out_dir}/r.xml"), "--out=/o/r.xml");
        assert_eq!(e("{{out_dir}} {{\"a\": 1}}"), "{out_dir} {\"a\": 1}");
        assert_eq!(e("한글 {out_dir}"), "한글 /o");
    }

    #[test]
    fn rejects_unknown_placeholder() {
        assert_eq!(expand("{nope}/x", &vars()), Err("nope".to_string()));
        assert_eq!(expand("{out_dir", &vars()), Err("out_dir".to_string()));
    }
}
