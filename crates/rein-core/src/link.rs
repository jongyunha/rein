//! Which contracts this change set is judged by, and whether they cover it.

use std::collections::{BTreeMap, BTreeSet};
use std::io::ErrorKind;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::contract::{CONTRACTS_DIR, Contract, ContractKind, ContractStatus, is_contract_id};
use crate::git::{Change, Git, GitError, RepoPath};
use crate::outcome::{Finding, listed};
use crate::policy::is_policy_file;
use crate::rules;

const TRAILER: &str = "Rein-Contract";
const ACCEPTANCE: &str = "acceptance.toml";
const SPEC: &str = "spec.md";

pub struct LinkRequest<'a> {
    pub git: &'a Git,
    pub base_sha: &'a str,
    pub merge_base: &'a str,
    /// Relative to `merge_base`.
    pub changes: &'a [Change],
    /// Contracts named on the command line.
    pub flags: &'a [String],
    /// Whether every changed file needs a contract. Contracts and links
    /// that are there are checked either way.
    pub contract_needed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LinkMethod {
    /// Added by this change set.
    New,
    Trailer,
    Flag,
}

#[derive(Clone, Debug)]
pub struct LinkedContract {
    pub contract: Contract,
    pub link: LinkMethod,
}

#[derive(Clone, Debug, Default)]
pub struct Links {
    /// Sorted by contract ID.
    pub linked: Vec<LinkedContract>,
    /// Every readable contract, linked or not.
    pub known: Vec<Contract>,
    /// Something that needs a contract changed.
    pub has_work: bool,
    pub uncovered: Vec<RepoPath>,
    pub findings: Vec<Finding>,
}

/// `<name>` for the two files that make up the contract `contracts/<name>/`.
/// Anything else in that folder is ordinary work, or code there would never
/// be judged.
fn contract_of(path: &RepoPath) -> Option<String> {
    let rest = path.as_bytes().strip_prefix(CONTRACTS_DIR.as_bytes())?;
    let rest = rest.strip_prefix(b"/")?;
    let end = rest.iter().position(|b| *b == b'/')?;
    let file = &rest[end + 1..];
    let is_contract_file = file == ACCEPTANCE.as_bytes() || file == SPEC.as_bytes();
    is_contract_file.then(|| String::from_utf8_lossy(&rest[..end]).into_owned())
}

/// `Err` only for a bad call or a tool error.
pub fn link_contracts(req: &LinkRequest) -> Result<Links, Finding> {
    let git_error = |e: GitError| e.to_finding();
    let base = BaseContracts::read(req.git, req.base_sha).map_err(git_error)?;
    let touched = touched_contracts(req).map_err(git_error)?;

    let mut linker = Linker::default();
    let mut edited = vec![];
    for id in touched {
        let in_base = base.contracts.contains_key(&id);
        if in_base {
            edited.push(id.clone());
        }
        let files: BTreeSet<&RepoPath> = base
            .files
            .iter()
            .chain(req.changes.iter().map(|c| &c.path))
            .filter(|p| contract_of(p).as_ref() == Some(&id))
            .collect();
        match read_from_worktree(req.git.root(), &id, &files) {
            None => {}
            Some(Err(detail)) => linker.invalid(&id, &detail),
            Some(Ok(contract)) if !in_base => linker.link(contract, LinkMethod::New),
            Some(Ok(_)) => {}
        }
    }
    let new: Vec<Contract> = linker.linked.values().map(|l| l.contract.clone()).collect();
    linker.report_mixed(&edited, req.changes);

    let trailers = req.git.trailers(req.merge_base, TRAILER);
    for id in trailers.map_err(git_error)? {
        match linker.resolve(&id, &base) {
            Ok(Some(contract)) => linker.link(contract, LinkMethod::Trailer),
            Ok(None) => {}
            Err(problem) => {
                let key = match problem {
                    NotLinkable::Unknown => "con-link-unknown",
                    NotLinkable::Closed => "con-link-closed",
                };
                let finding = Finding::new(&rules::CON_BAD_LINK, key).param("contract", id);
                linker.findings.push(finding);
            }
        }
    }
    for id in req.flags {
        match linker.resolve(id, &base) {
            Ok(Some(contract)) => linker.link(contract, LinkMethod::Flag),
            Ok(None) => {}
            Err(problem) => {
                let key = match problem {
                    NotLinkable::Unknown => "arg-contract-unknown",
                    NotLinkable::Closed => "arg-contract-closed",
                };
                return Err(Finding::new(&rules::ARG_CONTRACT, key).param("contract", id));
            }
        }
    }

    let known = base.contracts.into_values().flatten().chain(new).collect();
    let work = req.changes.iter().map(|c| &c.path);
    let needs_contract = |p: &&RepoPath| contract_of(p).is_none() && !is_policy_file(p);
    let work = if req.contract_needed {
        work.filter(needs_contract).collect()
    } else {
        vec![]
    };
    Ok(linker.finish(known, &work))
}

struct BaseContracts {
    files: Vec<RepoPath>,
    /// Every folder below `contracts/`; the error says why it is unusable.
    contracts: BTreeMap<String, Result<Contract, String>>,
}

impl BaseContracts {
    /// The base tip, not the worktree: a contract is what was merged.
    fn read(git: &Git, base_sha: &str) -> Result<BaseContracts, GitError> {
        let files = git.list_files(base_sha, CONTRACTS_DIR)?;
        let names: BTreeSet<&[u8]> = files.iter().map(|p| p.as_bytes()).collect();
        let ids: BTreeSet<String> = files.iter().filter_map(contract_of).collect();
        let mut contracts = BTreeMap::new();
        let mut readable = vec![];
        let mut wanted = vec![];
        for id in ids {
            let paths = [ACCEPTANCE, SPEC].map(|f| format!("{CONTRACTS_DIR}/{id}/{f}"));
            if is_contract_id(&id) && paths.iter().all(|p| names.contains(p.as_bytes())) {
                for path in paths {
                    wanted.push(RepoPath::from_git(path.as_bytes())?);
                }
                readable.push(id);
            } else {
                let detail = format!("not a contract folder with {ACCEPTANCE} and {SPEC}");
                contracts.insert(id, Err(detail));
            }
        }
        let contents = git.read_files(base_sha, &wanted)?;
        let (pairs, _) = contents.as_chunks::<2>();
        for (id, [acceptance, spec]) in readable.into_iter().zip(pairs) {
            let contract = Contract::parse(&id, acceptance, spec);
            contracts.insert(id, contract);
        }
        Ok(BaseContracts { files, contracts })
    }
}

/// Contract folders whose files this change set adds, edits or removes.
fn touched_contracts(req: &LinkRequest) -> Result<BTreeSet<String>, GitError> {
    if !req.changes.iter().any(|c| contract_of(&c.path).is_some()) {
        return Ok(BTreeSet::new());
    }
    let open = req
        .git
        .unmerged(req.base_sha, req.merge_base, req.changes)?;
    Ok(open.iter().filter_map(|c| contract_of(&c.path)).collect())
}

/// `None` if the contract was removed. `files` are the ones git knows of:
/// a file it ignores would be missing for everyone else.
fn read_from_worktree(
    root: &Path,
    id: &str,
    files: &BTreeSet<&RepoPath>,
) -> Option<Result<Contract, String>> {
    let on_disk = |p: &RepoPath| p.to_fs_path(root).symlink_metadata().is_ok();
    if !files.iter().any(|p| on_disk(p)) {
        return None;
    }
    let read = |name: &str| {
        let path = format!("{CONTRACTS_DIR}/{id}/{name}");
        let known = files.iter().any(|p| p.as_bytes() == path.as_bytes());
        let path = root.join(path);
        let missing = || format!("{name} is missing or ignored by git");
        match path.symlink_metadata() {
            _ if !known => Err(missing()),
            Ok(meta) if meta.is_symlink() => Err(format!("{name} is a symbolic link")),
            Ok(_) => std::fs::read(&path).map_err(|e| format!("{name}: {e}")),
            Err(e) if e.kind() == ErrorKind::NotFound => Err(missing()),
            Err(e) => Err(format!("{name}: {e}")),
        }
    };
    let parsed = read(ACCEPTANCE).and_then(|acceptance| {
        let spec = read(SPEC)?;
        Contract::parse(id, &acceptance, &spec)
    });
    Some(parsed)
}

enum NotLinkable {
    Unknown,
    Closed,
}

#[derive(Default)]
struct Linker {
    linked: BTreeMap<String, LinkedContract>,
    /// Already reported, so that other findings about them only distract.
    invalid: BTreeSet<String>,
    findings: Vec<Finding>,
}

impl Linker {
    /// The first way to link a contract is the one that is recorded.
    fn link(&mut self, contract: Contract, link: LinkMethod) {
        let id = contract.id.clone();
        self.linked
            .entry(id)
            .or_insert(LinkedContract { contract, link });
    }

    fn invalid(&mut self, id: &str, detail: &str) {
        if self.invalid.insert(id.to_string()) {
            let finding = Finding::new(&rules::CON_INVALID, "con-invalid")
                .param("contract", id)
                .param("detail", detail);
            self.findings.push(finding);
        }
    }

    /// `Ok(None)` if there is nothing left to link or to report.
    fn resolve(&mut self, id: &str, base: &BaseContracts) -> Result<Option<Contract>, NotLinkable> {
        if self.linked.contains_key(id) {
            return Ok(None);
        }
        match base.contracts.get(id) {
            Some(Ok(c)) if c.status == ContractStatus::Closed => Err(NotLinkable::Closed),
            Some(Ok(c)) => Ok(Some(c.clone())),
            Some(Err(detail)) => {
                self.invalid(id, detail);
                Ok(None)
            }
            None if self.invalid.contains(id) => Ok(None),
            None => Err(NotLinkable::Unknown),
        }
    }

    fn report_mixed(&mut self, edited: &[String], changes: &[Change]) {
        let others = changes.iter().filter(|c| contract_of(&c.path).is_none());
        let others: Vec<String> = others.map(|c| c.path.display()).collect();
        if !edited.is_empty() && !others.is_empty() {
            let finding = Finding::new(&rules::CON_MERGED_MIXED, "con-merged-mixed")
                .param("contracts", edited.join(", "))
                .param("count", others.len().to_string())
                .param("paths", listed(others));
            self.findings.push(finding);
        }
    }

    fn finish(mut self, known: Vec<Contract>, work: &[&RepoPath]) -> Links {
        let linked: Vec<LinkedContract> = self.linked.into_values().collect();
        let covers = |p: &RepoPath| {
            let mut patterns = linked.iter().flat_map(|l| &l.contract.covers);
            patterns.any(|c| c.matches(p))
        };
        let uncovered: Vec<RepoPath> = work
            .iter()
            .filter(|p| !covers(p))
            .map(|p| (*p).clone())
            .collect();

        // With a broken link the files are uncovered because of it.
        let broken_link = self
            .findings
            .iter()
            .any(|f| f.rule_id == rules::CON_INVALID.id || f.rule_id == rules::CON_BAD_LINK.id);
        if !uncovered.is_empty() && !broken_link {
            let finding = if linked.is_empty() {
                Finding::new(&rules::CON_UNCOVERED, "con-no-contract")
            } else {
                let ids: Vec<&str> = linked.iter().map(|l| l.contract.id.as_str()).collect();
                Finding::new(&rules::CON_UNCOVERED, "con-uncovered")
                    .param("contracts", ids.join(", "))
            };
            let paths = uncovered.iter().map(|p| p.display()).collect();
            let finding = finding
                .param("count", uncovered.len().to_string())
                .param("paths", listed(paths));
            self.findings.push(finding);
        }
        for LinkedContract { contract, .. } in &linked {
            if contract.kind == ContractKind::Chore {
                let note = Finding::new(&rules::NOTE_CHORE, "note-chore-contract");
                self.findings.push(note.param("contract", &contract.id));
            }
            for pattern in contract.covers.iter().filter(|p| p.is_broad()) {
                let note = Finding::new(&rules::NOTE_BROAD_COVERS, "note-broad-covers")
                    .param("contract", &contract.id)
                    .param("pattern", pattern.as_str());
                self.findings.push(note);
            }
        }
        Links {
            has_work: !work.is_empty(),
            linked,
            known,
            uncovered,
            findings: self.findings,
        }
    }
}
