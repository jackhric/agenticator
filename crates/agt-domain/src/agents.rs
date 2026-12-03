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

crate::newtype! {
    pub struct ToolUseId,
    validate = validate_id
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Capabilities {
    pub resume: bool,
    pub permission_requests: bool,
    pub interrupt: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct PermissionRequest {
    pub request: PermissionRequestId,
    pub tool: String,
    pub description: String,
    /// The tool's arguments as JSON text. Providers define the shape.
    pub input_json: String,
    pub tool_use: Option<ToolUseId>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum TurnOutcome {
    Completed,
    Aborted,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AgentEvent {
    SessionStarted {
        model: Option<String>,
    },
    Message {
        text: String,
    },
    ToolUse {
        id: ToolUseId,
        name: String,
        input_json: String,
    },
    ToolResult {
        tool_use: ToolUseId,
        output: String,
        is_error: bool,
    },
    PermissionRequested(PermissionRequest),
    /// Totals for the whole run so far, not for one turn.
    Usage {
        #[ts(type = "number")]
        input_tokens: u64,
        #[ts(type = "number")]
        output_tokens: u64,
        #[ts(type = "number")]
        cost_micro_usd: u64,
    },
    TurnFinished {
        outcome: TurnOutcome,
        summary: String,
    },
    Exited {
        code: Option<i32>,
        error: Option<String>,
    },
}
