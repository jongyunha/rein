//! `rein check self`: whether the policy in the working tree fits together.
//! Runs none of its checks.

use std::path::Path;

use jiff::civil::Date;

use crate::config::{Config, Profile, check_version};
use crate::git::{Git, GitError};
use crate::markers::read_sources;
use crate::outcome::{Finding, Location};
use crate::ownership::ownership_findings;
use crate::policy::{CONFIG, Policy, PolicySource, RULES, worktree_policy};
use crate::ratchet::{today, waiver_finding};
use crate::redact::Redactor;
use crate::repo_rules::{RuleCheck, read_rules};
use crate::rules;
use crate::runner::locate;

/// Everything that is wrong with the policy, and notes.
pub fn check_self(start_dir: &Path, rein_version: &semver::Version, ci: bool) -> Vec<Finding> {
    let mut findings = vec![];
    if let Err(finding) = judge(start_dir, rein_version, ci, &mut findings) {
        findings.push(finding);
    }
    let redactor = Redactor::new(vec![]);
    for finding in &mut findings {
        redactor.redact_finding(finding);
    }
    findings
}

fn judge(
    start_dir: &Path,
    rein_version: &semver::Version,
    ci: bool,
    findings: &mut Vec<Finding>,
) -> Result<(), Finding> {
    let git = Git::discover(start_dir).map_err(|e| e.to_finding())?;
    let policy = own_policy(&git)?;
    let config = &policy.config;
    findings.extend(check_version(
        &config.rein,
        &config.rein_raw,
        rein_version,
        ci,
    )?);
    findings.extend(self_check(&git, &policy, today())?);
    Ok(())
}

/// The policy in the working tree, with the source that a change would have.
pub(crate) fn own_policy(git: &Git) -> Result<Policy, Finding> {
    let mut policy = worktree_policy(git)?;
    if !is_committed(git, CONFIG).map_err(|e| e.to_finding())? {
        // The change that brings the policy may bring all that it lacks.
        policy.source = PolicySource::Bootstrap;
    }
    Ok(policy)
}

fn is_committed(git: &Git, path: &str) -> Result<bool, GitError> {
    let Some(head) = git.rev_parse("HEAD")? else {
        return Ok(false);
    };
    Ok(git.read_optional(&head, path)?.is_some())
}

/// A verdict judges by the same parts; see [`rules_fit`].
pub(crate) fn self_check(git: &Git, policy: &Policy, today: Date) -> Result<Vec<Finding>, Finding> {
    let config = &policy.config;
    // A server judges by `full`.
    let mut findings: Vec<Finding> = config
        .require_checks(Profile::Full)
        .err()
        .into_iter()
        .collect();
    findings.extend(config.waivers.iter().map(|w| waiver_finding(w, today)));
    findings.extend(ownership_findings(git, policy, &[])?);
    findings.extend(rules_fit(git, config));
    // What is installed is up to the machine, not to the policy.
    let is_ours = |program: &str| {
        program.contains(std::path::is_separator) && Path::new(program).is_relative()
    };
    findings.extend(config.checks.iter().filter_map(|decl| {
        let broken = locate(decl, git.root(), None).err()?;
        let is_program = broken.rule_id == rules::RUN_PROGRAM_NOT_FOUND.id;
        (!is_program || is_ours(&decl.program)).then_some(broken)
    }));
    let sources = config.markers.as_ref().map(|m| read_sources(git, m));
    findings.extend(sources.and_then(Result::err));
    Ok(findings)
}

/// Whether rules.md can be read, and each rule and check in it and in
/// rein.toml has its counterpart. A verdict only asks if the policy itself is
/// what changes: no other change is judged by rules.md.
pub(crate) fn rules_fit(git: &Git, config: &Config) -> Vec<Finding> {
    let Some(prefix) = &config.rules_prefix else {
        return vec![];
    };
    let rules = match read_rules(git, config) {
        Ok(rules) => rules,
        Err(finding) => return vec![finding],
    };
    if rules.is_empty() {
        let none = Finding::new(&rules::CFG_RULES, "rules-none").param("prefix", prefix);
        return vec![none.at(Location::file(RULES))];
    }
    let mut findings = vec![];
    for rule in &rules {
        if let RuleCheck::Check(check) = &rule.check
            && !config.checks.iter().any(|c| c.id == *check)
        {
            let finding = Finding::new(&rules::CFG_RULES, "rules-unknown-check")
                .param("rule", &rule.id)
                .param("check", check);
            let place = Location {
                line: u32::try_from(rule.line).ok(),
                ..Location::file(RULES)
            };
            findings.push(finding.at(place));
        }
    }
    for check in &config.checks {
        let own = check.rule.as_ref();
        let own = own.filter(|rule| rule.starts_with(&format!("{prefix}-")));
        let Some(rule) = own else { continue };
        let key = match rules.iter().find(|r| r.id == *rule) {
            None => "rules-unlisted",
            // Then `rein rules` would say that it blocks nothing.
            Some(r) if r.check == RuleCheck::ReviewOnly => "rules-check-not-named",
            Some(_) => continue,
        };
        let finding = Finding::new(&rules::CFG_RULES, key)
            .param("check", &check.id)
            .param("rule", rule);
        findings.push(finding.check(&check.id));
    }
    findings
}
