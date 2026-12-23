//! Which policy judges a change. It is read from the base branch, so that a
//! change cannot loosen the rules it is judged by. Two kinds of change are
//! judged by the policy they bring: one that touches nothing else, or a
//! broken policy could never be repaired, and the one that introduces rein.

use std::io::ErrorKind;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::baseline::{BASELINE_FILE, Baseline};
use crate::codeowners::{CodeOwners, LOCATIONS};
use crate::config::{self, Config};
use crate::escape_baseline::{ESCAPE_BASELINE_FILE, EscapeBaseline};
use crate::git::{Change, Git, GitError, RepoPath};
use crate::outcome::{Finding, listed};
use crate::rules;

pub const CONFIG: &str = "rein.toml";
pub(crate) const RULES: &str = "rules.md";
const REIN_DIR: &str = ".rein";
const BASELINE_DIR: &str = ".rein/baseline";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PolicySource {
    /// The tip of the base branch.
    Base,
    /// The change itself: the base branch has no rein.toml yet.
    Bootstrap,
    /// The change itself: it consists of nothing but policy files.
    Change,
}

#[derive(Clone, Debug)]
pub struct Policy {
    pub source: PolicySource,
    pub config: Config,
    /// Where CODEOWNERS is and what it says. Not read if no server
    /// enforces it.
    pub owners: Option<(String, CodeOwners)>,
    /// The tests that this verdict expects.
    pub baseline: Option<Baseline>,
    /// What the change started from: the baseline of the merge base, or for
    /// a change judged by its own policy the one of the base branch. If that
    /// is broken, the last one that was not.
    pub baseline_before: Option<Baseline>,
    /// The suppressed results and skip markers that this verdict accepts.
    pub escapes: Option<EscapeBaseline>,
    /// To `escapes` what `baseline_before` is to `baseline`.
    pub escapes_before: Option<EscapeBaseline>,
    /// `sha256:<hex>` over the policy files that were read.
    pub hash: String,
    /// What the base branch has and a change judged by its own policy
    /// lacks: merged, the two might not pass.
    pub missing: Vec<RepoPath>,
}

impl Policy {
    /// The part of `changes` that contracts are about: a policy change
    /// needs none.
    pub fn work<'a>(&self, changes: &'a [Change]) -> &'a [Change] {
        match self.source {
            PolicySource::Base | PolicySource::Bootstrap => changes,
            PolicySource::Change => &[],
        }
    }

    /// Whoever introduces rein has no contracts yet.
    pub fn contract_needed(&self) -> bool {
        self.source != PolicySource::Bootstrap
    }
}

pub struct PolicyRequest<'a> {
    pub git: &'a Git,
    /// For messages only.
    pub base_ref: &'a str,
    pub base_sha: &'a str,
    pub merge_base: &'a str,
    /// Relative to `merge_base`.
    pub changes: &'a [Change],
}

/// The two folders are only ever listed if they are a link or a submodule.
pub fn is_policy_file(path: &RepoPath) -> bool {
    let bytes = path.as_bytes();
    let folders = [REIN_DIR, BASELINE_DIR];
    let others = [CONFIG, RULES, BASELINE_FILE, ESCAPE_BASELINE_FILE];
    let mut names = LOCATIONS.iter().chain(&folders).chain(&others);
    names.any(|name| name.as_bytes() == bytes)
}

/// Adds notes and violations to `findings`. An `Err` ends the verdict.
pub fn load_policy(req: &PolicyRequest, findings: &mut Vec<Finding>) -> Result<Policy, Finding> {
    let git_error = |e: GitError| e.to_finding();
    let open = req.git.unmerged(req.base_sha, req.merge_base, req.changes);
    let open = open.map_err(git_error)?;
    let (policy, others): (Vec<&Change>, Vec<&Change>) =
        open.into_iter().partition(|c| is_policy_file(&c.path));
    let names = |changes: &[&Change]| listed(changes.iter().map(|c| c.path.display()).collect());

    let from_base = |path: &str| req.git.read_optional(req.base_sha, path);
    // Something unreadable is there all the same.
    let is_bootstrap = matches!(from_base(CONFIG), Ok(None));
    if !is_bootstrap && (policy.is_empty() || !others.is_empty()) {
        if !policy.is_empty() {
            let finding = Finding::new(&rules::POL_MIXED, "pol-mixed")
                .param("policy", names(&policy))
                .param("count", others.len().to_string())
                .param("paths", names(&others));
            findings.push(finding);
        }
        let policy = committed_policy(req.git, req.base_sha);
        let mut policy = policy.map_err(|cause| {
            findings.push(cause);
            Finding::new(&rules::POL_BASE_BROKEN, "pol-base-broken").param("base", req.base_ref)
        })?;
        if req.merge_base == req.base_sha {
            policy.baseline_before = policy.baseline.clone();
            policy.escapes_before = policy.escapes.clone();
        } else {
            let (git, commit) = (req.git, req.merge_base);
            // Without one, tests that did not run are of unknown origin.
            policy.baseline_before = last_baseline(git, commit).unwrap_or_default();
            policy.escapes_before = last_escapes(git, commit).unwrap_or_default();
        }
        note_enforcement(&policy, findings);
        return Ok(policy);
    }

    let known = req.git.worktree_files().map_err(git_error)?;
    let read = |path: &str| read_from_worktree(req.git, &known, path);
    let (source, note) = if is_bootstrap {
        let note = Finding::new(&rules::NOTE_BOOTSTRAP, "note-bootstrap");
        (PolicySource::Bootstrap, note)
    } else {
        let note = Finding::new(&rules::NOTE_POLICY_CHANGE, "note-policy-change");
        (PolicySource::Change, note.param("policy", names(&policy)))
    };
    reject_irregular(req.git, &known)?;
    let mut policy = read_policy(source, read)?;
    let missing = req.git.missing_from_worktree(req.base_sha, req.merge_base);
    policy.missing = missing.map_err(git_error)?;
    if source == PolicySource::Change {
        policy.baseline_before = last_baseline(req.git, req.base_sha)?;
        policy.escapes_before = last_escapes(req.git, req.base_sha)?;
    }
    findings.push(note);
    note_enforcement(&policy, findings);
    Ok(policy)
}

fn committed_policy(git: &Git, commit: &str) -> Result<Policy, Finding> {
    let irregular = git.irregular_files(commit, &[RULES, REIN_DIR]);
    let irregular = irregular.map_err(|e| e.to_finding())?;
    if let Some(path) = irregular.iter().find(|p| is_policy_file(p)) {
        return Err(unreadable(&path.display(), NOT_A_FILE));
    }
    let read = |path: &str| git.read_optional(commit, path).map_err(|e| e.to_string());
    read_policy(PolicySource::Base, read)
}

/// The policy of the base, if a verdict on the working tree goes by it; see
/// [`load_policy`].
pub(crate) fn base_policy(
    git: &Git,
    base_sha: &str,
    merge_base: &str,
) -> Result<Option<Policy>, Finding> {
    if matches!(git.read_optional(base_sha, CONFIG), Ok(None)) {
        return Ok(None);
    }
    let open = || -> Result<Vec<bool>, GitError> {
        let changes = git.worktree_changes(merge_base)?;
        let open = git.unmerged(base_sha, merge_base, &changes)?;
        Ok(open.iter().map(|c| is_policy_file(&c.path)).collect())
    };
    let open = open().map_err(|e| e.to_finding())?;
    if !open.is_empty() && open.iter().all(|is_policy| *is_policy) {
        return Ok(None);
    }
    committed_policy(git, base_sha).map(Some)
}

/// The policy as it is in the working tree, compared with nothing.
pub fn worktree_policy(git: &Git) -> Result<Policy, Finding> {
    let known = git.worktree_files().map_err(|e| e.to_finding())?;
    reject_irregular(git, &known)?;
    let read = |path: &str| read_from_worktree(git, &known, path);
    read_policy(PolicySource::Change, read)
}

/// Links and files that are not checked out.
fn reject_irregular(git: &Git, known: &[RepoPath]) -> Result<(), Finding> {
    // Whatever is merged now is the base that later changes are judged by,
    // even what nothing reads yet.
    let is_other = |p: &&RepoPath| {
        let mut read = LOCATIONS.iter().chain(&[CONFIG]);
        is_policy_file(p) && !read.any(|name| name.as_bytes() == p.as_bytes())
    };
    for path in known.iter().filter(is_other) {
        match path.to_fs_path(git.root()).symlink_metadata() {
            Ok(meta) if meta.is_file() => {}
            Ok(_) => return Err(unreadable(&path.display(), NOT_A_FILE)),
            Err(_) => return Err(unreadable(&path.display(), NOT_CHECKED_OUT)),
        }
    }
    Ok(())
}

fn last_baseline(git: &Git, commit: &str) -> Result<Option<Baseline>, Finding> {
    last_readable(git, commit, BASELINE_FILE, Baseline::parse)
}

fn last_escapes(git: &Git, commit: &str) -> Result<Option<EscapeBaseline>, Finding> {
    last_readable(git, commit, ESCAPE_BASELINE_FILE, EscapeBaseline::parse)
}

/// The baseline in `file` at `commit`. If it is broken there, the last one
/// before that could be read: broken must not mean that anything goes. `None`
/// if there never was one, and an error if the history that would tell is not
/// here.
fn last_readable<T>(
    git: &Git,
    commit: &str,
    file: &str,
    parse: impl Fn(&[u8]) -> Result<T, String>,
) -> Result<Option<T>, Finding> {
    let read = |commit: &str| match git.read_optional(commit, file) {
        Ok(None) => Ok(None),
        Ok(Some(bytes)) => parse(&bytes).map(Some).map_err(|_| ()),
        Err(_) => Err(()),
    };
    if let Ok(found) = read(commit) {
        return Ok(found);
    }
    let git_error = |e: GitError| e.to_finding();
    let earlier = git.commits_changing(commit, file).map_err(git_error)?;
    let found = earlier.iter().find_map(|c| read(c).ok().flatten());
    if found.is_none() && git.is_shallow().map_err(git_error)? {
        let finding = Finding::new(&rules::POL_UNREADABLE, "pol-baseline-shallow");
        return Err(finding.param("file", file));
    }
    Ok(found)
}

const NOT_A_FILE: &str = "is not a regular file";
const NOT_CHECKED_OUT: &str = "is left out of this sparse checkout";

fn unreadable(path: &str, detail: &str) -> Finding {
    Finding::new(&rules::POL_UNREADABLE, "pol-file-unreadable")
        .param("file", path)
        .param("detail", detail)
}

/// Comes first: without a server, everything else is only advice.
fn note_enforcement(policy: &Policy, findings: &mut Vec<Finding>) {
    if !policy.config.server {
        findings.insert(
            0,
            Finding::new(&rules::NOTE_NOT_ENFORCED, "note-not-enforced"),
        );
    }
}

/// `read` returns `None` for a file that does not exist.
fn read_policy(
    source: PolicySource,
    read: impl Fn(&str) -> Result<Option<Vec<u8>>, String>,
) -> Result<Policy, Finding> {
    let bytes = read(CONFIG)
        .map_err(config::invalid)?
        .ok_or_else(|| Finding::new(&rules::CFG_INVALID, "cfg-missing"))?;
    let text = std::str::from_utf8(&bytes).map_err(|e| config::invalid(e.to_string()))?;
    let config = Config::from_toml_str(text)?;

    let mut hasher = Sha256::new();
    let mut add = |part: &[u8]| {
        // The length keeps neighbors apart.
        hasher.update((part.len() as u64).to_le_bytes());
        hasher.update(part);
    };
    add(format!("{source:?}").as_bytes());
    add(&bytes);
    let mut owners = None;
    let locations: &[&str] = if config.server { &LOCATIONS } else { &[] };
    for location in locations {
        let invalid = |detail: String| {
            Finding::new(&rules::OWN_INVALID, "own-codeowners-invalid")
                .param("file", *location)
                .param("detail", detail)
        };
        if let Some(bytes) = read(location).map_err(invalid)? {
            let parsed = CodeOwners::parse(&bytes).map_err(invalid)?;
            add(location.as_bytes());
            add(&bytes);
            owners = Some((location.to_string(), parsed));
            break;
        }
    }
    let mut read_baseline = |file: &str| {
        let bytes = read(file).map_err(|detail| unreadable(file, &detail))?;
        if let Some(bytes) = &bytes {
            add(file.as_bytes());
            add(bytes);
        }
        Ok(bytes)
    };
    let baseline = read_baseline(BASELINE_FILE)?.map(|bytes| Baseline::parse(&bytes));
    let baseline = baseline.transpose();
    let baseline = baseline.map_err(|detail| unreadable(BASELINE_FILE, &detail))?;
    let escapes = read_baseline(ESCAPE_BASELINE_FILE)?.map(|bytes| EscapeBaseline::parse(&bytes));
    let escapes = escapes.transpose();
    let escapes = escapes.map_err(|detail| unreadable(ESCAPE_BASELINE_FILE, &detail))?;
    Ok(Policy {
        source,
        config,
        owners,
        baseline,
        baseline_before: None,
        escapes,
        escapes_before: None,
        hash: format!("sha256:{}", hex::encode(hasher.finalize())),
        missing: vec![],
    })
}

/// Only what everyone else would get as well: no links to elsewhere, and
/// nothing that git ignores.
pub(crate) fn read_from_worktree(
    git: &Git,
    known: &[RepoPath],
    path: &str,
) -> Result<Option<Vec<u8>>, String> {
    let file = git.root().join(path);
    let is_known = known.iter().any(|k| k.as_bytes() == path.as_bytes());
    match file.symlink_metadata() {
        Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => {
            return if is_known {
                Err(format!("{path} {NOT_CHECKED_OUT}"))
            } else {
                Ok(None)
            };
        }
        Err(e) => return Err(e.to_string()),
        Ok(meta) if !meta.is_file() => return Err(format!("{path} {NOT_A_FILE}")),
        Ok(_) => {}
    }
    if !is_known {
        return Err(format!("{path} is ignored by git"));
    }
    std::fs::read(&file).map(Some).map_err(|e| e.to_string())
}
