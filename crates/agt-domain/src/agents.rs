use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::kernel::validate_id;

crate::newtype! {
    pub struct AgentSessionId,
    validate = validate_id
}

crate::newtype! {
    pub struct PermissionRequestId,
    validate = validate_id
}

crate::newtype! {
    pub struct ProviderId,
    validate = |s| {
        let ok = !s.is_empty()
            && s.len() <= 32
            && s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
        if ok { Ok(()) } else { Err(format!("{s:?} is not a lowercase provider slug")) }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "behavior", rename_all = "snake_case")]
pub enum Decision {
    Allow,
    Deny { message: String },
}
