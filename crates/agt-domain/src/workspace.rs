use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::hosts::HostPath;
use crate::kernel::validate_id;
use crate::vcs::BranchName;

crate::newtype! {
    pub struct ProjectId,
    validate = validate_id
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Project {
    pub id: ProjectId,
    pub name: String,
    pub root: HostPath,
    pub default_branch: BranchName,
}
