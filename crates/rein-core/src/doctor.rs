//! `rein doctor`: all that keeps rein from working on this computer, at once.
//! Runs none of the checks.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::{OsStr, OsString};
#[cfg(unix)]
use std::io::Read;
use std::path::Path;

use semver::Version;
use serde::Serialize;

use crate::config::{Config, check_version};
use crate::escapes::missing_baseline;
use crate::git::{Git, GitError};
use crate::hook::{Installed, LINE, installed};
use crate::init::to_ignore;
use crate::outcome::{Finding, Outcome};
use crate::policy::{CONFIG, Policy, base_policy, worktree_policy};
use crate::process::{is_executable, other_program, resolve_program};
use crate::ratchet::today;
use crate::redact::Redactor;
use crate::rules;
use crate::runner::{locate, reject_taken};
use crate::self_check::{own_policy, self_check};
use crate::text::shown_version;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    Ok,
    /// rein works without it.
    Advice,
    Problem,
}

/// One thing that was looked at. Like a finding it holds no text of its own,
/// only `key` and `params`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Item {
    pub id: &'static str,
    pub state: State,
    pub key: String,
    pub params: BTreeMap<String, String>,
    /// The base, if it is the policy there that asks for this.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub on: Option<String>,
    /// What a verdict would say about it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub finding: Option<Finding>,
}

impl Item {
    fn new(id: &'static str, state: State, key: &str) -> Item {
        Item {
            id,
            state,
            key: key.to_string(),
            params: BTreeMap::new(),
            on: None,
            finding: None,
        }
    }

    fn param(mut self, name: &str, value: impl Into<String>) -> Item {
        self.params.insert(name.to_string(), value.into());
        self
    }

    pub fn problem(id: &'static str, mut finding: Finding) -> Item {
        Redactor::new(vec![]).redact_finding(&mut finding);
        Item {
            params: finding.params.clone(),
            finding: Some(finding.clone()),
            ..Item::new(id, State::Problem, &finding.message_key)
        }
    }
}

/// `Err` where there is nothing to look at: no repository, or no rein.toml.
pub fn diagnose(
    start_dir: &Path,
    base: Option<&str>,
    version: &Version,
    path_env: Option<OsString>,
) -> Result<Vec<Item>, Finding> {
    let git = Git::discover(start_dir).map_err(|e| e.to_finding())?;
    if git.root().join(CONFIG).symlink_metadata().is_err() {
        worktree_policy(&git)?;
    }
    let mut items = vec![];
    // What depends on a policy that cannot be read is left out.
    match own_policy(&git) {
        Ok(policy) => {
            let config = &policy.config;
            items.push(version_item(config, version));
            items.extend(policy_items(&git, &policy));
            items.extend(program_items(&git, config, path_env.as_deref()));
            items.extend(base_items(&git, base, version, path_env.as_deref())?);
            items.extend(result_items(&git, config).map_err(|e| e.to_finding())?);
            items.push(baseline_item(&policy));
        }
        Err(finding) => {
            items.push(Item::problem("policy", finding));
            items.extend(base_items(&git, base, version, path_env.as_deref())?);
        }
    }
    items.push(hook_item(&git, path_env.as_deref()).map_err(|e| e.to_finding())?);
    let other = other_program("rein", git.root(), path_env.as_deref());
    items.extend(other.map(|path| {
        let item = Item::new("hook", State::Advice, "setup-other-on-path");
        item.param("path", path.to_string_lossy())
    }));
    // The same trouble in both policies is one trouble.
    let own: Vec<Item> = items.iter().filter(|i| i.on.is_none()).cloned().collect();
    items.retain(|item| {
        let same = |o: &Item| (o.id, &o.key, &o.params) == (item.id, &item.key, &item.params);
        item.on.is_none() || !own.iter().any(same)
    });
    Ok(items)
}

/// The base, and what the policy there asks of this computer: that one judges
/// every change but one of the policy itself.
fn base_items(
    git: &Git,
    base: Option<&str>,
    version: &Version,
    path_env: Option<&OsStr>,
) -> Result<Vec<Item>, Finding> {
    let (item, found) = base_item(git, base)?;
    let name = item.params.get("base").cloned();
    let mut items = vec![];
    if let Some((base_sha, merge_base)) = found {
        match base_policy(git, &base_sha, &merge_base) {
            Ok(None) => {}
            Ok(Some(policy)) => {
                items.push(version_item(&policy.config, version));
                items.extend(program_items(git, &policy.config, path_env));
            }
            Err(finding) => items.push(Item::problem("policy", finding)),
        }
    }
    items.retain(|item| item.state == State::Problem);
    for item in &mut items {
        item.on.clone_from(&name);
    }
    items.insert(0, item);
    Ok(items)
}

fn version_item(config: &Config, version: &Version) -> Item {
    match check_version(&config.rein, &config.rein_raw, version, false) {
        Ok(_) => Item::new("version", State::Ok, "doctor-version")
            .param("version", shown_version(&version.to_string())),
        Err(finding) => Item::problem("version", finding),
    }
}

fn policy_items(git: &Git, policy: &Policy) -> Vec<Item> {
    let findings = self_check(git, policy, today()).unwrap_or_else(|finding| vec![finding]);
    let is_problem = |f: &Finding| {
        // Programs have items of their own.
        f.effect != Outcome::Pass && f.rule_id != rules::RUN_PROGRAM_NOT_FOUND.id
    };
    let problems = findings.into_iter().filter(is_problem);
    or_fine(
        problems.map(|f| Item::problem("policy", f)).collect(),
        Item::new("policy", State::Ok, "doctor-policy"),
    )
}

fn or_fine(problems: Vec<Item>, fine: Item) -> Vec<Item> {
    if problems.is_empty() {
        vec![fine]
    } else {
        problems
    }
}

/// One for each program, whichever checks use it.
fn program_items(git: &Git, config: &Config, path_env: Option<&OsStr>) -> Vec<Item> {
    let mut seen = BTreeSet::new();
    let own = config.checks.iter();
    let own = own.filter(|decl| {
        // Only a path depends on the folder.
        let is_path = decl.program.contains(std::path::is_separator);
        seen.insert((&decl.program, decl.cwd.as_ref().filter(|_| is_path)))
    });
    own.filter_map(|decl| {
        match locate(decl, git.root(), path_env) {
            Ok((_, path)) if !is_executable(&path) => Some(
                Item::new("program", State::Problem, "doctor-program-not-executable")
                    .param("path", path.to_string_lossy()),
            ),
            Ok((_, path)) => {
                let item = match missing_interpreter(&path, git.root(), path_env) {
                    Some(interpreter) => {
                        let key = "doctor-program-no-interpreter";
                        Item::new("program", State::Problem, key).param("interpreter", interpreter)
                    }
                    None => Item::new("program", State::Ok, "doctor-program")
                        .param("program", &decl.program),
                };
                Some(item.param("path", path.to_string_lossy()))
            }
            Err(f) if f.rule_id == rules::RUN_PROGRAM_NOT_FOUND.id => {
                Some(Item::problem("program", f))
            }
            // Its folder is missing, which the policy is at fault for.
            Err(_) => None,
        }
    })
    .collect()
}

/// The program that a script asks for in its first line, if it is not here.
/// The system then says "not found" about the script itself.
#[cfg(unix)]
fn missing_interpreter(script: &Path, root: &Path, path_env: Option<&OsStr>) -> Option<String> {
    let mut start = vec![];
    let file = std::fs::File::open(script).ok()?;
    file.take(1024).read_to_end(&mut start).ok()?;
    let line = start.strip_prefix(b"#!")?.split(|b| *b == b'\n').next()?;
    let line = String::from_utf8_lossy(line);
    // A carriage return is part of the name, as it is for the system.
    let blank = [' ', '\t'];
    let line = line.trim_matches(blank);
    let (program, rest) = line.split_once(blank).unwrap_or((line, ""));
    let path = Path::new(program);
    if path.is_absolute() && !(path.is_file() && is_executable(path)) {
        return Some(program.to_string());
    }
    if !program.ends_with("/env") {
        return None;
    }
    let rest = rest.trim_start_matches(blank);
    let rest = rest.strip_prefix("-S").unwrap_or(rest);
    let mut words = rest.split(blank).filter(|word| !word.is_empty());
    let asked = words.find(|word| !word.contains('='))?;
    // Only what is certain: other options may take a value, quotes and
    // variables are for `env` to read, and a path depends on the folder.
    if asked.starts_with('-') || asked.contains(['"', '\'', '$', '\\', '#', '/']) {
        return None;
    }
    let is_missing = resolve_program(asked, root, path_env).is_none();
    is_missing.then(|| asked.to_string())
}

/// Windows starts no scripts by their first line.
#[cfg(not(unix))]
fn missing_interpreter(_: &Path, _: &Path, _: Option<&OsStr>) -> Option<String> {
    None
}

/// With the tip of the base and the merge-base.
type Found = Option<(String, String)>;

fn base_item(git: &Git, base: Option<&str>) -> Result<(Item, Found), Finding> {
    let problem = |key: &str| Item::new("base", State::Problem, key);
    let look = || -> Result<(Item, Found), GitError> {
        let base = match base {
            Some(base) => base.to_string(),
            None => match git.default_base()? {
                Some(base) => base,
                None => return Ok((problem("doctor-base-none"), None)),
            },
        };
        let Some(sha) = git.rev_parse(&base)? else {
            return Ok((problem("doctor-base-unknown").param("base", base), None));
        };
        if git.rev_parse("HEAD")?.is_none() {
            return Ok((problem("doctor-no-commit"), None));
        }
        let Some(merge_base) = git.merge_base(&sha, "HEAD")? else {
            let finding = Finding::new(&rules::GIT_NO_BASE, "git-no-merge-base")
                .param("base", base)
                .param("shallow", git.is_shallow()?.to_string());
            return Ok((Item::problem("base", finding), None));
        };
        let item = Item::new("base", State::Ok, "doctor-base").param("base", base);
        Ok((item, Some((sha, merge_base))))
    };
    look().map_err(|e| e.to_finding())
}

fn result_items(git: &Git, config: &Config) -> Result<Vec<Item>, GitError> {
    let declared = config.checks.iter().filter_map(|c| c.results.as_ref());
    let paths = declared.flat_map(|r| r.paths().map(String::from));
    let paths: BTreeSet<String> = paths.collect();
    let paths: Vec<String> = paths.into_iter().collect();
    let mut problems = vec![];
    for path in &paths {
        // Of a file that is there but holds no results, the check itself says
        // enough.
        let taken = reject_taken(git, path).err();
        let tracked = taken.filter(|f| f.message_key == "start-results-tracked");
        problems.extend(tracked.map(|f| Item::problem("results", f)));
    }
    for (path, line) in to_ignore(&paths) {
        if !git.has_ignore_rule(&path)? {
            let item = Item::new("results", State::Problem, "doctor-results-seen");
            problems.push(item.param("line", line));
        }
    }
    let fine = Item::new("results", State::Ok, "doctor-results");
    Ok(or_fine(problems, fine))
}

fn baseline_item(policy: &Policy) -> Item {
    let missing = missing_baseline(policy);
    if missing.is_empty() {
        return Item::new("baseline", State::Ok, "doctor-baseline");
    }
    Item::new("baseline", State::Advice, "doctor-baseline-incomplete")
        .param("checks", missing.join(", "))
}

fn hook_item(git: &Git, path_env: Option<&OsStr>) -> Result<Item, GitError> {
    let advice = |key: &str| Item::new("hook", State::Advice, key);
    Ok(match installed(git)? {
        Installed::Yes(_) if resolve_program("rein", git.root(), path_env).is_none() => {
            Item::new("hook", State::Problem, "setup-not-on-path")
        }
        Installed::Off => advice("start-hooks-off"),
        Installed::Disabled(path) => {
            advice("start-hook-disabled").param("path", path.to_string_lossy())
        }
        Installed::Yes(path) => {
            Item::new("hook", State::Ok, "doctor-hook").param("path", path.to_string_lossy())
        }
        Installed::No(_) => advice("doctor-hook-none"),
        Installed::Other(path) => advice("doctor-hook-other")
            .param("path", path.to_string_lossy())
            .param("line", LINE),
    })
}
