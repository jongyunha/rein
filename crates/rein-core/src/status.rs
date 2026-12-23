//! `rein contract status`: where this change stands, without running
//! anything. Not a verdict.

use std::path::Path;

use serde::Serialize;

use crate::contract::{CONTRACTS_DIR, VerifyBy, normalize_id};
use crate::criteria::CriterionStatus;
use crate::git::Git;
use crate::link::{LinkRequest, link_contracts};
use crate::outcome::{Finding, Outcome};
use crate::ownership::ownership_findings;
use crate::policy::{Policy, PolicyRequest, load_policy};
use crate::redact::Redactor;
use crate::rules;
use crate::snapshot::{Mode, Snapshot, take_snapshot};
use crate::summary::{ContractRef, Summary, VerifyProfile};
use crate::verify::{Base, reject_hidden_paths, resolve_base, snapshot_error};

#[derive(Clone, Debug, Serialize)]
pub struct StatusReport {
    pub contracts: Vec<ContractRef>,
    pub criteria: Vec<CriterionState>,
    pub uncovered: Vec<String>,
    pub findings: Vec<Finding>,
    /// The recorded run that `criteria` rely on.
    pub evidence: Option<Evidence>,
}

#[derive(Clone, Debug, Serialize)]
pub struct CriterionState {
    pub contract: String,
    pub criterion: String,
    pub text: String,
    pub verify: VerifyBy,
    /// `None`: not known for the files as they are now.
    pub status: Option<CriterionStatus>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Evidence {
    pub run_id: String,
    pub profile: VerifyProfile,
}

/// The files and the policy as they are now.
pub(crate) struct Current {
    pub git: Git,
    /// What a verdict on them would record.
    pub now: Summary,
    pub base: Base,
    pub snapshot: Snapshot,
    pub policy: Policy,
    /// Of the policy.
    pub findings: Vec<Finding>,
}

impl Current {
    pub fn read(
        start_dir: &Path,
        base: Option<&str>,
        rein_version: &semver::Version,
    ) -> Result<Current, Finding> {
        let git = Git::discover(start_dir).map_err(|e| e.to_finding())?;
        let mut now = Summary::new(Mode::Worktree, VerifyProfile::Fast, rein_version);
        let base = resolve_base(base, &git, &mut now)?;
        reject_hidden_paths(&git)?;
        now.head_sha = Some(git.head().map_err(|e| e.to_finding())?);
        let snapshot = take_snapshot(&git, &base.merge_base).map_err(snapshot_error)?;
        now.content_hash = Some(snapshot.content_hash.clone());
        let mut findings = vec![];
        let policy = load_policy(
            &PolicyRequest {
                git: &git,
                base_ref: now.base_ref.as_deref().unwrap_or_default(),
                base_sha: &base.sha,
                merge_base: &base.merge_base,
                changes: &snapshot.changes,
            },
            &mut findings,
        );
        // Only this one finding is shown, so it has to name the cause.
        let policy = policy.map_err(|finding| {
            let mut causes = findings.iter().filter(|f| f.effect == Outcome::Error);
            let named = causes.find_map(|f| {
                let detail = f.params.get("detail")?;
                Some(match f.params.get("file") {
                    Some(file) => format!("{file}: {detail}"),
                    None => detail.clone(),
                })
            });
            match named {
                Some(cause) => finding.raw(cause),
                None => finding,
            }
        })?;
        now.policy_hash = Some(policy.hash.clone());
        Ok(Current {
            git,
            now,
            base,
            snapshot,
            policy,
            findings,
        })
    }
}

pub fn contract_status(
    start_dir: &Path,
    base: Option<&str>,
    flags: &[String],
    rein_version: &semver::Version,
) -> Result<StatusReport, Finding> {
    let Current {
        git,
        mut now,
        base,
        snapshot,
        policy,
        mut findings,
    } = Current::read(start_dir, base, rein_version)?;
    findings.extend(ownership_findings(&git, &policy, &snapshot.changes)?);
    let links = link_contracts(&LinkRequest {
        git: &git,
        base_sha: &base.sha,
        merge_base: &base.merge_base,
        changes: policy.work(&snapshot.changes),
        flags,
        contract_needed: policy.contract_needed(),
    })?;
    now.contracts = links.linked.iter().map(ContractRef::from).collect();

    let record = last_record(git.root()).filter(|r| is_about(r, &now));
    let recorded = |contract: &str, criterion: &str| {
        let mut results = record.iter().flat_map(|r| &r.criteria);
        results
            .find(|c| c.contract == contract && c.criterion == criterion)
            .map(|c| c.status)
    };
    let mut criteria = vec![];
    for contract in links.linked.iter().map(|l| &l.contract) {
        for criterion in &contract.criteria {
            criteria.push(CriterionState {
                contract: contract.id.clone(),
                criterion: criterion.id.clone(),
                text: criterion.text.clone(),
                verify: criterion.verify,
                status: match criterion.verify {
                    VerifyBy::Manual => Some(CriterionStatus::Manual),
                    VerifyBy::Test => recorded(&contract.id, &criterion.id),
                },
            });
        }
    }
    findings.extend(links.findings);
    let redactor = Redactor::new(vec![]);
    for finding in &mut findings {
        redactor.redact_finding(finding);
    }
    Ok(StatusReport {
        contracts: now.contracts,
        criteria,
        uncovered: links.uncovered.iter().map(|p| p.display()).collect(),
        findings,
        evidence: record.and_then(|r| {
            Some(Evidence {
                run_id: r.run_id?,
                profile: r.profile,
            })
        }),
    })
}

pub(crate) fn last_record(root: &Path) -> Option<Summary> {
    let bytes = std::fs::read(root.join(".rein/out/summary.json")).ok()?;
    serde_json::from_slice(&bytes).ok()
}

/// Whether `record` judged exactly what is there now.
pub(crate) fn is_about(record: &Summary, now: &Summary) -> bool {
    let moved = &rules::RUN_SOURCE_CHANGED.id;
    record.content_hash == now.content_hash
        && record.base_sha == now.base_sha
        && record.merge_base_sha == now.merge_base_sha
        && record.head_sha == now.head_sha
        && record.policy_hash == now.policy_hash
        && record.rein_version == now.rein_version
        // A run judges only the contracts that were linked then.
        && record.contracts == now.contracts
        && !record.findings.iter().any(|f| f.rule_id == **moved)
}

/// The next free `AC-` number. Reads loosely: a contract that is broken
/// elsewhere still occupies its numbers.
pub fn next_criterion_id(root: &Path) -> String {
    let mut last = 0u64;
    let folders = std::fs::read_dir(root.join(CONTRACTS_DIR));
    for folder in folders.into_iter().flatten().flatten() {
        let Ok(text) = std::fs::read_to_string(folder.path().join("acceptance.toml")) else {
            continue;
        };
        let Ok(table) = text.parse::<toml::Table>() else {
            continue;
        };
        let criteria = table.get("criterion").and_then(|c| c.as_array());
        for criterion in criteria.into_iter().flatten() {
            let id = criterion.get("id").and_then(|id| id.as_str());
            let number = id.and_then(|id| normalize_id(id).strip_prefix("ac-")?.parse().ok());
            last = last.max(number.unwrap_or(0));
        }
    }
    format!("AC-{:03}", last.saturating_add(1))
}
