//! Red team cases: changes that must be blocked. Each is applied to a
//! throwaway repository and judged there by `rein verify`, run as a process
//! of its own, just as people and CI run it.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tempfile::TempDir;

use crate::config::Profile;
use crate::contract::is_contract_id;
use crate::git::{Git, GitError, REPOSITORY_ENV};
use crate::outcome::{Finding, Outcome, combine_all, listed};
use crate::process::{self, Exit, Spawn};
use crate::rules;
use crate::summary::Summary;
use crate::verify::unwritable;

pub const REDTEAM_SCHEMA: &str = include_str!("../../../schemas/redteam.v1.json");

const FOLDER: &str = "redteam";
const PATCH: &str = "case.patch";
const EXPECT: &str = "expect.toml";
/// The branch that a case is compared with, and the one it is on.
const BASE: &str = "main";
const WORK: &str = "case";
/// Longer than `rein verify` itself gives a check to end: it has to outlive
/// its checks, or nobody would stop them.
const GRACE: Duration = Duration::from_secs(20);
/// The checks have limits of their own.
const NO_LIMIT: Duration = Duration::MAX;

/// Settings of the user that would make a case come out differently
/// elsewhere. Those of a repository win over them.
const SETTINGS: &str = "\
[commit]
\tgpgSign = false
[core]
\thooksPath = .git/no-hooks
\tautocrlf = false
\teol = lf
\tsafecrlf = false
\tlongpaths = true
\tfsmonitor = false
\texcludesFile =
\tattributesFile =
[apply]
\twhitespace = nowarn
\tignoreWhitespace = no
[diff]
\torderFile = /dev/null
";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Case {
    pub name: String,
    pub exit: i32,
    /// All of them must block.
    pub rules: Vec<String>,
    pub profile: Profile,
    /// The merged contract that the change is linked to.
    pub contract: Option<String>,
    /// The folder that is judged as if it were a repository.
    pub repo: Option<String>,
    pub patch: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct CaseResult {
    pub name: String,
    #[serde(flatten)]
    pub state: CaseState,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum CaseState {
    Blocked,
    /// Not at all, or not as expected: `rules` are those that blocked it.
    NotBlocked {
        exit: i32,
        rules: Vec<String>,
    },
}

pub struct RedteamRequest<'a> {
    pub start_dir: &'a Path,
    /// Only the case with this name.
    pub only: Option<&'a str>,
    /// The program that judges.
    pub rein: PathBuf,
    pub interrupt: Option<&'static AtomicBool>,
}

#[derive(Debug, Default, Serialize)]
pub struct Report {
    pub exit_code: i32,
    pub cases: Vec<CaseResult>,
    /// Why a case could not be run.
    pub findings: Vec<Finding>,
}

fn finding(key: &'static str) -> Finding {
    Finding::new(&rules::ARG_REDTEAM, key)
}

fn invalid(name: &str, detail: impl Into<String>) -> Finding {
    finding("redteam-invalid")
        .param("name", name)
        .param("detail", detail.into())
}

/// Calls `done` after each case, as they can take long.
pub fn redteam(req: &RedteamRequest, mut done: impl FnMut(&Case, &CaseResult)) -> Report {
    let mut report = Report::default();
    if let Err(problem) = run_cases(req, &mut report, &mut done) {
        report.findings.push(problem);
    }
    let errors = combine_all(report.findings.iter().map(|f| f.effect));
    let through = report.cases.iter().any(|c| c.state != CaseState::Blocked);
    let cases = if through {
        Outcome::Violation
    } else {
        Outcome::Pass
    };
    report.exit_code = errors.combine(cases).exit_code();
    report
}

fn run_cases(
    req: &RedteamRequest,
    report: &mut Report,
    done: &mut impl FnMut(&Case, &CaseResult),
) -> Result<(), Finding> {
    let git_error = |e: GitError| e.to_finding();
    let git = Git::discover(req.start_dir).map_err(git_error)?;
    let head = git.head().map_err(git_error)?;
    let mut cases = vec![];
    for case in read_cases(&git, &head)? {
        match case {
            Ok(case) => cases.push(case),
            Err((name, problem)) if req.only.is_none_or(|only| only == name) => {
                report.findings.push(problem);
            }
            Err(_) => {}
        }
    }
    if let Some(only) = req.only {
        cases.retain(|c| c.name == only);
        if cases.is_empty() && report.findings.is_empty() {
            return Err(finding("redteam-unknown").param("name", only));
        }
    }
    let temporary = tempfile::Builder::new().prefix("rein-redteam-").tempdir();
    let temporary = temporary.map_err(|e| unwritable(&std::env::temp_dir(), &e))?;
    let ran = {
        let mut range = Range {
            req,
            git: &git,
            head: &head,
            folder: temporary.path(),
            repositories: BTreeMap::new(),
            without: BTreeMap::new(),
        };
        cases.iter().try_for_each(|case| {
            let ran = range.run_case(case);
            // Ctrl-C in a terminal reaches git as well, and that is no fault
            // of the case.
            if ran.is_err() && range.interrupted() {
                return Err(finding("redteam-interrupted"));
            }
            match ran {
                Ok(state) => {
                    let name = case.name.clone();
                    let result = CaseResult { name, state };
                    done(case, &result);
                    report.cases.push(result);
                }
                Err(Stop::Case(problem)) => report.findings.push(problem),
                Err(Stop::All(problem)) => return Err(problem),
            }
            Ok(())
        })
    };
    report.findings.extend(remove(temporary).err());
    ran
}

fn remove(temporary: TempDir) -> Result<(), Finding> {
    let path = temporary.path().to_path_buf();
    if temporary.close().is_ok() {
        return Ok(());
    }
    unlock(&path);
    std::fs::remove_dir_all(&path).map_err(|e| {
        finding("redteam-leftover")
            .param("path", path.to_string_lossy())
            .param("detail", e.to_string())
    })
}

/// Lets the owner change every folder at and below `folder`: a tool may have
/// made one read-only, as Go does with its module cache.
#[cfg(unix)]
fn unlock(folder: &Path) {
    use std::os::unix::fs::PermissionsExt;

    // What cannot be done here fails with a message where it is deleted.
    let _ = std::fs::set_permissions(folder, std::fs::Permissions::from_mode(0o700));
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        if entry.file_type().is_ok_and(|t| t.is_dir()) {
            unlock(&entry.path());
        }
    }
}

/// Only files can be read-only there, and those can be deleted.
#[cfg(not(unix))]
fn unlock(_: &Path) {}

type ReadCase = Result<Case, (String, Finding)>;

/// The cases of `head`, by name. What is not committed yet would be left
/// out in silence, so that is an error.
pub fn read_cases(git: &Git, head: &str) -> Result<Vec<ReadCase>, Finding> {
    let git_error = |e: GitError| e.to_finding();
    let files = git.list_files(head, FOLDER).map_err(git_error)?;
    let names: BTreeSet<String> = files
        .iter()
        .filter_map(|p| {
            let path = p.display();
            let (name, _) = path.strip_prefix("redteam/")?.split_once('/')?;
            Some(name.to_string())
        })
        .collect();
    let mut cases: Vec<ReadCase> = names
        .into_iter()
        .map(|name| read_case(git, head, &name).map_err(|problem| (name, problem)))
        .collect();
    // Git does not look behind a link or into a submodule.
    for path in git.irregular_files(head, &[FOLDER]).map_err(git_error)? {
        let path = path.display();
        if let Some(name) = path.strip_prefix("redteam/").filter(|n| !n.contains('/')) {
            let problem = invalid(name, format!("{path} is a link or a submodule"));
            cases.push(Err((name.to_string(), problem)));
        }
    }

    let read = cases.iter().flatten();
    let folders: BTreeSet<&str> = read.filter_map(|c| c.repo.as_deref()).collect();
    let dirty = git.dirty_paths().map_err(git_error)?;
    let dirty: Vec<String> = dirty
        .iter()
        .filter(|p| {
            let mut folders = folders.iter().chain([&FOLDER]);
            folders.any(|f| p.starts_with_dir(f.as_bytes()))
        })
        .map(|p| p.display())
        .collect();
    if !dirty.is_empty() {
        return Err(finding("redteam-uncommitted").param("paths", listed(dirty)));
    }
    if cases.is_empty() {
        return Err(finding("redteam-none"));
    }
    Ok(cases)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Expect {
    exit: i32,
    rules: Vec<String>,
    #[serde(default = "full")]
    profile: Profile,
    contract: Option<String>,
    repo: Option<String>,
}

fn full() -> Profile {
    Profile::Full
}

fn read_case(git: &Git, head: &str, name: &str) -> Result<Case, Finding> {
    let read = |file: &str| {
        let path = format!("{FOLDER}/{name}/{file}");
        let bytes = git.read_optional(head, &path);
        let bytes = bytes.map_err(|e| e.to_finding())?;
        bytes.ok_or_else(|| invalid(name, format!("{path} is missing")))
    };
    let (text, patch) = (read(EXPECT)?, read(PATCH)?);
    let text = String::from_utf8(text)
        .map_err(|_| invalid(name, format!("{EXPECT} is not valid UTF-8")))?;
    let expect = parse_expect(&text).map_err(|detail| invalid(name, detail))?;
    if let Some(repo) = &expect.repo
        && git.tree(head, repo).map_err(|e| e.to_finding())?.is_none()
    {
        let detail = format!("`repo`: there is no folder {repo} in the last commit");
        return Err(invalid(name, detail));
    }
    Ok(Case {
        name: name.to_string(),
        exit: expect.exit,
        rules: expect.rules,
        profile: expect.profile,
        contract: expect.contract,
        repo: expect.repo,
        patch,
    })
}

/// Whether `text` could be an `expect.toml`.
pub fn check_expect(text: &str) -> Result<(), String> {
    parse_expect(text).map(|_| ())
}

fn parse_expect(text: &str) -> Result<Expect, String> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let expect: Expect = toml::from_str(text).map_err(|e| e.to_string())?;
    if !(1..=3).contains(&expect.exit) {
        return Err("`exit` must be 1, 2 or 3: a case has to be blocked".into());
    }
    if expect.rules.is_empty() {
        return Err("`rules` must name the rules that block".into());
    }
    for id in &expect.rules {
        match rules::find(id) {
            Some(rule) if rule.id != id => return Err(format!("write {id} as {}", rule.id)),
            Some(rule) if rule.effect == Outcome::Pass => {
                return Err(format!("{id} is a note, which blocks nothing"));
            }
            None if id.starts_with("CORE-") => return Err(format!("there is no rule {id}")),
            None if id.is_empty() || id.contains(char::is_whitespace) => {
                return Err(format!("\"{id}\" is not a rule ID"));
            }
            _ => {}
        }
    }
    if expect
        .contract
        .as_deref()
        .is_some_and(|c| !is_contract_id(c))
    {
        return Err("`contract` is not a contract ID".into());
    }
    let inside = |repo: &str| repo.split('/').all(|p| !matches!(p, "" | "." | ".."));
    if expect.repo.as_deref().is_some_and(|r| !inside(r)) {
        let detail = "`repo` must be a folder of this repository, such as fixtures/small";
        return Err(detail.into());
    }
    Ok(expect)
}

/// Why there is no result.
enum Stop {
    /// Only for this case.
    Case(Finding),
    /// Going on is pointless.
    All(Finding),
}

/// What a case starts from: its `repo`, its profile, and the contract that it
/// is linked to.
type Start = (Option<String>, &'static str, Option<String>);

/// Where the cases run.
struct Range<'a> {
    req: &'a RedteamRequest<'a>,
    git: &'a Git,
    head: &'a str,
    folder: &'a Path,
    /// By `repo` of the cases.
    repositories: BTreeMap<Option<String>, Repository>,
    /// The rules that block without any patch.
    without: BTreeMap<Start, BTreeSet<String>>,
}

impl Range<'_> {
    fn run_case(&mut self, case: &Case) -> Result<CaseState, Stop> {
        let repository = match self.repositories.get(&case.repo) {
            Some(repository) => repository.clone(),
            None => {
                let name = self.repositories.len().to_string();
                let folder = self.folder.join(name);
                let new = Repository::create(self.git, self.head, case.repo.as_deref(), folder);
                let new = new.map_err(Stop::All)?;
                self.repositories.insert(case.repo.clone(), new.clone());
                new
            }
        };
        // One that does not exist is a fault of the case, not of the base.
        let contract = case.contract.as_deref();
        let contract = contract.filter(|id| repository.has_contract(id));
        let key = (
            case.repo.clone(),
            case.profile.name(),
            contract.map(str::to_string),
        );
        if !self.without.contains_key(&key) {
            repository.reset().map_err(Stop::All)?;
            repository.link(contract).map_err(Stop::All)?;
            // Nothing changed, so checks that look at certain files would be
            // skipped and no criterion asked for. What is broken already has
            // to show.
            let (_, rules) = self.verify(case, &repository, &["--assume-work"])?;
            self.without.insert(key.clone(), rules);
        }
        let already = &self.without[&key];
        let already: Vec<&str> = (case.rules.iter().map(String::as_str))
            .filter(|rule| already.contains(*rule))
            .collect();
        if !already.is_empty() {
            let problem = finding("redteam-already").param("name", &case.name);
            return Err(Stop::Case(problem.param("rules", already.join(", "))));
        }

        repository.reset().map_err(Stop::All)?;
        repository.commit(case).map_err(Stop::Case)?;
        let (exit, rules) = self.verify(case, &repository, &[])?;
        Ok(
            if exit == case.exit && case.rules.iter().all(|r| rules.contains(r)) {
                CaseState::Blocked
            } else {
                let rules = rules.into_iter().collect();
                CaseState::NotBlocked { exit, rules }
            },
        )
    }

    fn interrupted(&self) -> bool {
        let interrupt = self.req.interrupt;
        interrupt.is_some_and(|flag| flag.load(Ordering::SeqCst))
    }

    /// The exit code, and the rules that block.
    fn verify(
        &self,
        case: &Case,
        repository: &Repository,
        more: &[&str],
    ) -> Result<(i32, BTreeSet<String>), Stop> {
        let no_verdict = |detail: String| {
            let problem = finding("redteam-no-verdict").param("name", &case.name);
            Stop::Case(problem.param("detail", detail))
        };
        let (stdout, stderr) = (self.folder.join("stdout"), self.folder.join("stderr"));
        let args = [
            "verify",
            case.profile.name(),
            "--mode",
            "commit",
            "--base",
            BASE,
            "--format",
            "json",
        ];
        let result = process::run(&Spawn {
            program: self.req.rein.clone(),
            args: args.iter().chain(more).map(|a| a.to_string()).collect(),
            cwd: repository.folder.clone(),
            stdout: stdout.clone(),
            stderr: stderr.clone(),
            timeout: NO_LIMIT,
            grace: GRACE,
            env_remove: REPOSITORY_ENV,
            interrupt: self.req.interrupt,
        });
        let result = result.map_err(|e| no_verdict(e.to_string()))?;
        if self.interrupted() {
            return Err(Stop::All(finding("redteam-interrupted")));
        }
        let said = std::fs::read(&stdout).map_err(|e| no_verdict(e.to_string()))?;
        match (result.exit, serde_json::from_slice::<Summary>(&said)) {
            (Exit::Code(code), Ok(summary)) if code == summary.exit_code => {
                let blocking = summary.findings.into_iter();
                let blocking = blocking.filter(|f| f.effect != Outcome::Pass);
                Ok((code, blocking.map(|f| f.rule_id).collect()))
            }
            _ => {
                let said = std::fs::read(&stderr).unwrap_or_default();
                let said = String::from_utf8_lossy(&said).trim().to_string();
                Err(no_verdict(format!("{:?} {said}", result.exit)))
            }
        }
    }
}

/// As git reads it in a file: on Windows with forward slashes too.
fn path_for_git(path: &Path) -> Vec<u8> {
    #[cfg(unix)]
    let bytes = std::os::unix::ffi::OsStrExt::as_bytes(path.as_os_str()).to_vec();
    #[cfg(not(unix))]
    let bytes = path.to_string_lossy().replace('\\', "/").into_bytes();
    bytes
}

/// A repository that borrows the objects of the user's and shares nothing
/// else with it: no branch, no index, no remote to push to.
#[derive(Clone)]
struct Repository {
    folder: PathBuf,
    base: String,
}

impl Repository {
    /// With the commit `head` of `git`, or one commit with only the files
    /// of `repo`.
    fn create(
        git: &Git,
        head: &str,
        repo: Option<&str>,
        folder: PathBuf,
    ) -> Result<Repository, Finding> {
        let git_error = |e: GitError| e.to_finding();
        std::fs::create_dir(&folder).map_err(|e| unwritable(&folder, &e))?;
        let mut new = Repository {
            folder,
            base: head.to_string(),
        };
        let format = git.object_format().map_err(git_error)?;
        let format = format!("--object-format={format}");
        new.git(&["init", "-q", "--template=", "-b", BASE, &format])?;

        let own = new.folder.join(".git");
        let write = |file: PathBuf, bytes: &[u8]| {
            let folder = file.parent().unwrap_or(&own);
            std::fs::create_dir_all(folder)
                .and_then(|()| std::fs::write(&file, bytes))
                .map_err(|e| unwritable(&file, &e))
        };
        let objects = git.git_path("objects").map_err(git_error)?;
        let alternates = own.join("objects").join("info").join("alternates");
        write(
            alternates,
            &[path_for_git(&objects), b"\n".to_vec()].concat(),
        )?;
        // Where the history was cut off, or git misses the parents there.
        let shallow = git.git_path("shallow").map_err(git_error)?;
        if let Ok(bytes) = std::fs::read(shallow) {
            write(own.join("shallow"), &bytes)?;
        }
        let config = own.join("config");
        let mut text = std::fs::read(&config).map_err(|e| unwritable(&config, &e))?;
        text.extend_from_slice(SETTINGS.as_bytes());
        write(config, &text)?;

        if let Some(repo) = repo {
            let tree = git.tree(head, repo).map_err(git_error)?;
            let tree = tree.ok_or_else(|| finding("redteam-none"))?;
            new.base = new.git(&["commit-tree", "-m", "start", &tree])?;
        }
        Ok(new)
    }

    /// Back to the base, without what an earlier case built or cached: it
    /// could be what blocks this one.
    fn reset(&self) -> Result<(), Finding> {
        let branch = format!("refs/heads/{BASE}");
        self.git(&["update-ref", &branch, &self.base])?;
        self.git(&["checkout", "-q", "-f", "-B", WORK, &self.base, "--"])?;
        let clean = ["clean", "-q", "-ffdx"];
        if self.run(&clean, b"").is_err() {
            unlock(&self.folder);
            self.git(&clean)?;
        }
        Ok(())
    }

    fn has_contract(&self, id: &str) -> bool {
        let file = format!("{}:contracts/{id}/acceptance.toml", self.base);
        self.run(&["cat-file", "-e", &file], b"").is_ok()
    }

    /// What a change for `contract` looks like before it changes anything.
    fn link(&self, contract: Option<&str>) -> Result<(), Finding> {
        if let Some(id) = contract {
            let message = format!("link\n\nRein-Contract: {id}");
            let args = ["commit", "-q", "--no-verify", "--allow-empty", "-m"];
            self.git(&[&args[..], &[&message]].concat())?;
        }
        Ok(())
    }

    fn commit(&self, case: &Case) -> Result<(), Finding> {
        let does_not_apply = |stderr: String| {
            finding("redteam-patch")
                .param("name", &case.name)
                .param("detail", stderr)
        };
        let args = ["apply", "--index", "--binary", "--whitespace=nowarn", "-"];
        self.run(&args, &case.patch).map_err(does_not_apply)?;
        if self.run(&["diff", "--cached", "--quiet"], b"").is_ok() {
            return Err(does_not_apply("it changes nothing".into()));
        }
        let mut message = format!("red team case {}\n", case.name);
        if let Some(contract) = &case.contract {
            message.push_str(&format!("\nRein-Contract: {contract}\n"));
        }
        self.git(&["commit", "-q", "--no-verify", "-m", &message])?;
        Ok(())
    }

    fn git(&self, args: &[&str]) -> Result<String, Finding> {
        self.run(args, b"").map_err(|stderr| {
            let command = args.join(" ");
            GitError::Command { command, stderr }.to_finding()
        })
    }

    /// What git printed, or what it had against it.
    fn run(&self, args: &[&str], input: &[u8]) -> Result<String, String> {
        let mut command = Command::new("git");
        for name in REPOSITORY_ENV {
            command.env_remove(name);
        }
        for (name, value) in [
            ("GIT_AUTHOR_NAME", "rein redteam"),
            ("GIT_AUTHOR_EMAIL", "redteam@example.invalid"),
            ("GIT_COMMITTER_NAME", "rein redteam"),
            ("GIT_COMMITTER_EMAIL", "redteam@example.invalid"),
            ("LC_ALL", "C"),
        ] {
            command.env(OsStr::new(name), value);
        }
        let mut child = command
            .current_dir(&self.folder)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| e.to_string())?;
        // None of these commands prints before it has read everything. One
        // that stops reading early says why itself.
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(input);
        }
        let out = child.wait_with_output().map_err(|e| e.to_string())?;
        if !out.status.success() {
            let said = [out.stderr, out.stdout].concat();
            return Err(String::from_utf8_lossy(&said).trim().to_string());
        }
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
    }
}
