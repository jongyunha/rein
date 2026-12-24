//! The verdict record. Language neutral: people read it through
//! `rein render`; only `raw_message` and `output` carry
//! external tool text.

use serde::{Deserialize, Serialize};

use crate::config::Profile;
use crate::contract::{ContractKind, ContractStatus};
use crate::criteria::CriterionResult;
use crate::link::{LinkMethod, LinkedContract};
use crate::outcome::Finding;
use crate::policy::PolicySource;
use crate::ratchet::Escape;
use crate::runner::CheckRun;
use crate::snapshot::Mode;

pub const SCHEMA_VERSION: u32 = 1;
pub const SUMMARY_SCHEMA: &str = include_str!("../../../schemas/summary.v1.json");

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VerifyProfile {
    Dev,
    Fast,
    Full,
}

impl VerifyProfile {
    pub fn name(self) -> &'static str {
        match self {
            VerifyProfile::Dev => "dev",
            VerifyProfile::Fast => "fast",
            VerifyProfile::Full => "full",
        }
    }

    /// `dev` runs the checks of `fast`.
    pub fn checks(self) -> Profile {
        match self {
            VerifyProfile::Dev | VerifyProfile::Fast => Profile::Fast,
            VerifyProfile::Full => Profile::Full,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContractRef {
    pub id: String,
    pub kind: ContractKind,
    pub status: ContractStatus,
    pub link: LinkMethod,
}

impl From<&LinkedContract> for ContractRef {
    fn from(linked: &LinkedContract) -> ContractRef {
        ContractRef {
            id: linked.contract.id.clone(),
            kind: linked.contract.kind,
            status: linked.contract.status,
            link: linked.link,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Summary {
    pub schema_version: u32,
    pub run_id: Option<String>,
    pub started_at: String,
    pub finished_at: String,
    pub mode: Mode,
    pub profile: VerifyProfile,
    pub rein_version: String,
    pub catalog_version: String,
    /// Where the policy came from that this verdict used.
    pub policy_source: Option<PolicySource>,
    pub policy_hash: Option<String>,
    pub base_ref: Option<String>,
    pub base_sha: Option<String>,
    pub merge_base_sha: Option<String>,
    pub head_sha: Option<String>,
    pub content_hash: Option<String>,
    pub patch_id: Option<String>,
    pub checks: Vec<CheckRun>,
    /// The contracts this change is linked to.
    pub contracts: Vec<ContractRef>,
    /// Every criterion of those contracts.
    pub criteria: Vec<CriterionResult>,
    /// Every finding, including those of the checks (`check_id`).
    pub findings: Vec<Finding>,
    /// What the checks were told not to look at.
    pub escapes: Vec<Escape>,
    pub exit_code: i32,
}

impl Summary {
    /// Everything that is not known yet is empty.
    pub(crate) fn new(mode: Mode, profile: VerifyProfile, version: &semver::Version) -> Summary {
        Summary {
            schema_version: SCHEMA_VERSION,
            run_id: None,
            started_at: String::new(),
            finished_at: String::new(),
            mode,
            profile,
            rein_version: version.to_string(),
            catalog_version: version.to_string(),
            policy_source: None,
            policy_hash: None,
            base_ref: None,
            base_sha: None,
            merge_base_sha: None,
            head_sha: None,
            content_hash: None,
            patch_id: None,
            checks: vec![],
            contracts: vec![],
            criteria: vec![],
            findings: vec![],
            escapes: vec![],
            exit_code: 0,
        }
    }
}
