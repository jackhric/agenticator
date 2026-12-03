use agt_domain::agents::{AgentEvent, PermissionRequest};
use agt_domain::work::AttemptId;
use agt_domain::workspace::ProjectId;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::board::{Card, Seq};

pub const EVENT_METHOD: &str = "event";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Event {
    CardChanged {
        project: ProjectId,
        card: Card,
    },
    /// One step of an attempt's transcript.
    Agent {
        attempt: AttemptId,
        event: AgentEvent,
    },
    /// The daemon's policy did not settle this request, so a person must.
    PermissionRequested {
        attempt: AttemptId,
        request: PermissionRequest,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct EventEnvelope {
    pub seq: Seq,
    pub event: Event,
}
