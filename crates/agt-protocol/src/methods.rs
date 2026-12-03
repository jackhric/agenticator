use agt_domain::agents::{AgentEvent, Decision, PermissionRequest, PermissionRequestId};
use agt_domain::hosts::HostPath;
use agt_domain::vcs::BranchName;
use agt_domain::work::{Attempt, AttemptId, Task, TaskId, TaskTitle};
use agt_domain::workspace::{Project, ProjectId};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::board::BoardSnapshot;

pub trait Method {
    const NAME: &'static str;
    type Params: Serialize + DeserializeOwned;
    type Result: Serialize + DeserializeOwned;
}

#[derive(Debug, TS)]
pub struct MethodSig<P, R> {
    pub params: P,
    pub result: R,
}

macro_rules! rpc_methods {
    ($( $name:literal => $marker:ident / $field:ident ($params:ty) -> $result:ty; )*) => {
        $(
            #[derive(Debug, Clone, Copy)]
            pub struct $marker;

            impl Method for $marker {
                const NAME: &'static str = $name;
                type Params = $params;
                type Result = $result;
            }
        )*

        /// Never sent on the wire. It exists so ts-rs emits the method map
        /// that types the TypeScript client.
        #[derive(Debug, TS)]
        pub struct Methods {
            $( #[ts(rename = $name)] pub $field: MethodSig<$params, $result>, )*
        }

        pub const METHOD_NAMES: &[&str] = &[$($name),*];
    };
}

rpc_methods! {
    "daemon.hello" => DaemonHello / daemon_hello (HelloParams) -> HelloResult;
    "project.open" => ProjectOpen / project_open (ProjectOpenParams) -> Project;
    "project.list" => ProjectList / project_list (()) -> Vec<Project>;
    "task.create" => TaskCreate / task_create (TaskCreateParams) -> Task;
    "task.start" => TaskStart / task_start (TaskStartParams) -> Attempt;
    "attempt.get" => AttemptGet / attempt_get (AttemptRef) -> AttemptDetail;
    "attempt.resume" => AttemptResume / attempt_resume (AttemptRef) -> Attempt;
    "attempt.approve" => AttemptApprove / attempt_approve (AttemptRef) -> Attempt;
    "attempt.reject" => AttemptReject / attempt_reject (AttemptRejectParams) -> Attempt;
    "permission.answer" => PermissionAnswer / permission_answer (PermissionAnswerParams) -> ();
    "board.subscribe" => BoardSubscribe / board_subscribe (BoardSubscribeParams) -> BoardSnapshot;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct ProtocolVersion {
    pub major: u16,
    pub minor: u16,
}

impl ProtocolVersion {
    pub const CURRENT: Self = Self { major: 0, minor: 1 };

    #[must_use]
    pub const fn is_compatible_with(self, other: Self) -> bool {
        self.major == other.major
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct HelloParams {
    pub protocol: ProtocolVersion,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct HelloResult {
    pub protocol: ProtocolVersion,
    pub daemon_version: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct ProjectOpenParams {
    pub root: HostPath,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct TaskCreateParams {
    pub project: ProjectId,
    pub title: TaskTitle,
    pub prompt: String,
    pub base: Option<BranchName>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct TaskStartParams {
    pub task: TaskId,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct AttemptRef {
    pub attempt: AttemptId,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct AttemptDetail {
    pub attempt: Attempt,
    pub transcript: Vec<AgentEvent>,
    pub pending_permissions: Vec<PermissionRequest>,
    /// Unified diff against the task's base branch. Empty once the worktree is gone.
    pub diff: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct AttemptRejectParams {
    pub attempt: AttemptId,
    pub feedback: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct PermissionAnswerParams {
    pub request: PermissionRequestId,
    pub decision: Decision,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct BoardSubscribeParams {
    pub project: ProjectId,
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    #[test]
    fn method_names_are_unique_and_namespaced() {
        let unique: BTreeSet<_> = METHOD_NAMES.iter().collect();
        assert_eq!(unique.len(), METHOD_NAMES.len());
        assert!(METHOD_NAMES.iter().all(|n| n.split_once('.').is_some()));
        assert_eq!(TaskCreate::NAME, "task.create");
    }

    #[test]
    fn method_map_is_keyed_by_wire_name() {
        let decl = Methods::decl(&ts_rs::Config::new());
        for name in METHOD_NAMES {
            assert!(
                decl.contains(&format!("\"{name}\": MethodSig<")),
                "{name} missing in {decl}"
            );
        }
    }

    #[test]
    fn versions_are_compatible_within_a_major() {
        let v = ProtocolVersion::CURRENT;
        assert!(v.is_compatible_with(ProtocolVersion {
            minor: v.minor + 1,
            ..v
        }));
        assert!(!v.is_compatible_with(ProtocolVersion {
            major: v.major + 1,
            ..v
        }));
    }
}
