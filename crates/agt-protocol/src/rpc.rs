use agt_domain::kernel::ErrorKind;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

use crate::events::{EVENT_METHOD, EventEnvelope};
use crate::methods::Method;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
pub enum JsonRpcVersion {
    #[default]
    #[serde(rename = "2.0")]
    V2,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[serde(transparent)]
#[ts(type = "number")]
pub struct RequestId(pub u64);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Request {
    pub jsonrpc: JsonRpcVersion,
    pub id: RequestId,
    pub method: String,
    #[serde(default)]
    pub params: Value,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Notification {
    pub jsonrpc: JsonRpcVersion,
    pub method: String,
    #[serde(default)]
    pub params: Value,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Response {
    pub jsonrpc: JsonRpcVersion,
    pub id: RequestId,
    #[serde(flatten)]
    pub outcome: Outcome,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Result(Value),
    Error(RpcError),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS, thiserror::Error)]
#[error("{message}")]
pub struct RpcError {
    pub code: i32,
    pub message: String,
    pub data: RpcErrorData,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct RpcErrorData {
    pub kind: ErrorKind,
}

/// Anything that can arrive in a frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Message {
    Request(Request),
    Response(Response),
    Notification(Notification),
}

impl Message {
    pub fn parse(frame: &[u8]) -> Result<Self, ProtocolError> {
        let value: Value = serde_json::from_slice(frame).map_err(malformed("frame"))?;
        let has = |key: &str| value.get(key).is_some();
        let parsed = match (has("method"), has("id")) {
            (true, true) => serde_json::from_value(value).map(Self::Request),
            (true, false) => serde_json::from_value(value).map(Self::Notification),
            (false, _) => serde_json::from_value(value).map(Self::Response),
        };
        parsed.map_err(malformed("message"))
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ProtocolError {
    #[error("malformed {what}: {source}")]
    Malformed {
        what: &'static str,
        source: serde_json::Error,
    },
    #[error("expected method {expected}, got {actual}")]
    WrongMethod {
        expected: &'static str,
        actual: String,
    },
}

impl ProtocolError {
    #[must_use]
    pub const fn kind(&self) -> ErrorKind {
        match self {
            Self::Malformed { .. } | Self::WrongMethod { .. } => ErrorKind::Invalid,
        }
    }
}

const fn malformed(what: &'static str) -> impl FnOnce(serde_json::Error) -> ProtocolError {
    move |source| ProtocolError::Malformed { what, source }
}

#[must_use]
pub const fn error_code(kind: ErrorKind) -> i32 {
    match kind {
        ErrorKind::Invalid => -32602,
        ErrorKind::Internal => -32603,
        ErrorKind::NotFound => -32001,
        ErrorKind::Conflict => -32002,
        ErrorKind::Auth => -32003,
        ErrorKind::Unsupported => -32004,
        ErrorKind::Transient => -32005,
    }
}

impl RpcError {
    #[must_use]
    pub fn new(kind: ErrorKind, message: impl Into<String>) -> Self {
        Self {
            code: error_code(kind),
            message: message.into(),
            data: RpcErrorData { kind },
        }
    }
}

impl Request {
    pub fn new<M: Method>(id: RequestId, params: &M::Params) -> Result<Self, ProtocolError> {
        Ok(Self {
            jsonrpc: JsonRpcVersion::V2,
            id,
            method: M::NAME.to_owned(),
            params: serde_json::to_value(params).map_err(malformed("params"))?,
        })
    }

    pub fn params<M: Method>(&self) -> Result<M::Params, ProtocolError> {
        if self.method != M::NAME {
            return Err(ProtocolError::WrongMethod {
                expected: M::NAME,
                actual: self.method.clone(),
            });
        }
        serde_json::from_value(self.params.clone()).map_err(malformed("params"))
    }
}

impl Response {
    pub fn success<M: Method>(id: RequestId, result: &M::Result) -> Result<Self, ProtocolError> {
        Ok(Self {
            jsonrpc: JsonRpcVersion::V2,
            id,
            outcome: Outcome::Result(serde_json::to_value(result).map_err(malformed("result"))?),
        })
    }

    #[must_use]
    pub const fn failure(id: RequestId, error: RpcError) -> Self {
        Self {
            jsonrpc: JsonRpcVersion::V2,
            id,
            outcome: Outcome::Error(error),
        }
    }

    pub fn result<M: Method>(self) -> Result<Result<M::Result, RpcError>, ProtocolError> {
        match self.outcome {
            Outcome::Result(value) => serde_json::from_value(value)
                .map(Ok)
                .map_err(malformed("result")),
            Outcome::Error(error) => Ok(Err(error)),
        }
    }
}

impl Notification {
    pub fn event(envelope: &EventEnvelope) -> Result<Self, ProtocolError> {
        Ok(Self {
            jsonrpc: JsonRpcVersion::V2,
            method: EVENT_METHOD.to_owned(),
            params: serde_json::to_value(envelope).map_err(malformed("event"))?,
        })
    }

    pub fn as_event(&self) -> Result<EventEnvelope, ProtocolError> {
        if self.method != EVENT_METHOD {
            return Err(ProtocolError::WrongMethod {
                expected: EVENT_METHOD,
                actual: self.method.clone(),
            });
        }
        serde_json::from_value(self.params.clone()).map_err(malformed("event"))
    }
}

#[cfg(test)]
mod tests {
    use agt_domain::work::{Attempt, AttemptState, Column, Task};
    use insta::assert_json_snapshot;

    use super::*;
    use crate::board::{BoardSnapshot, Card, Seq};
    use crate::events::Event;
    use crate::methods::{
        AttemptApprove, BoardSubscribe, PermissionAnswer, PermissionAnswerParams, ProjectList,
        TaskCreate, TaskCreateParams,
    };

    fn parse<T: serde::de::DeserializeOwned>(s: &str) -> T {
        serde_json::from_value(Value::String(s.to_owned())).unwrap()
    }

    fn task() -> Task {
        Task {
            id: parse("t1"),
            project: parse("p1"),
            title: parse("Add CONTRIBUTING.md"),
            prompt: "Write a short contributing guide.".to_owned(),
            base: parse("main"),
            archived: false,
        }
    }

    fn attempt(state: AttemptState) -> Attempt {
        Attempt {
            id: parse("a1"),
            task: parse("t1"),
            provider: parse("claude"),
            worktree: parse("/work/p1/.agt/worktrees/a1"),
            branch: parse("agt/add-contributing-md"),
            session: parse("s1"),
            state,
        }
    }

    #[test]
    fn request_round_trips_typed_params() {
        let params = TaskCreateParams {
            project: parse("p1"),
            title: parse("Add CONTRIBUTING.md"),
            prompt: "Write it.".to_owned(),
            base: None,
        };
        let request = Request::new::<TaskCreate>(RequestId(7), &params).unwrap();
        assert_json_snapshot!("request_task_create", request);
        let wire = serde_json::to_string(&request).unwrap();
        let back: Request = serde_json::from_str(&wire).unwrap();
        assert_eq!(back.params::<TaskCreate>().unwrap(), params);
    }

    #[test]
    fn params_reject_other_methods_and_bad_values() {
        let request = Request::new::<ProjectList>(RequestId(1), &()).unwrap();
        let err = request.params::<TaskCreate>().unwrap_err();
        assert!(matches!(err, ProtocolError::WrongMethod { .. }));
        assert_eq!(err.kind(), ErrorKind::Invalid);

        let bad: Request = serde_json::from_str(
            r#"{"jsonrpc":"2.0","id":2,"method":"task.create","params":{"project":"p 1","title":"x","prompt":"","base":null}}"#,
        )
        .unwrap();
        let err = bad.params::<TaskCreate>().unwrap_err();
        assert!(err.to_string().contains("invalid ProjectId"), "{err}");
    }

    #[test]
    fn omitted_params_mean_unit() {
        let request: Request =
            serde_json::from_str(r#"{"jsonrpc":"2.0","id":3,"method":"project.list"}"#).unwrap();
        request.params::<ProjectList>().unwrap();
    }

    #[test]
    fn other_jsonrpc_versions_are_rejected() {
        assert!(
            serde_json::from_str::<Request>(r#"{"jsonrpc":"1.0","id":3,"method":"project.list"}"#)
                .is_err()
        );
    }

    #[test]
    fn success_response_round_trips() {
        let response =
            Response::success::<AttemptApprove>(RequestId(9), &attempt(AttemptState::Merged))
                .unwrap();
        assert_json_snapshot!("response_attempt_approve", response);
        let wire = serde_json::to_string(&response).unwrap();
        let back: Response = serde_json::from_str(&wire).unwrap();
        assert_eq!(
            back.result::<AttemptApprove>().unwrap(),
            Ok(attempt(AttemptState::Merged))
        );
    }

    #[test]
    fn unit_result_is_null() {
        let response = Response::success::<PermissionAnswer>(RequestId(4), &()).unwrap();
        let wire = serde_json::to_string(&response).unwrap();
        assert_eq!(wire, r#"{"jsonrpc":"2.0","id":4,"result":null}"#);
        let back: Response = serde_json::from_str(&wire).unwrap();
        assert_eq!(back.result::<PermissionAnswer>().unwrap(), Ok(()));
    }

    #[test]
    fn error_response_carries_kind_and_code() {
        let error = RpcError::new(
            ErrorKind::Conflict,
            "an attempt that is Merged cannot Approve",
        );
        let response = Response::failure(RequestId(9), error.clone());
        assert_json_snapshot!("response_error", response);
        let wire = serde_json::to_string(&response).unwrap();
        let back: Response = serde_json::from_str(&wire).unwrap();
        assert_eq!(back.result::<AttemptApprove>().unwrap(), Err(error));
    }

    #[test]
    fn frames_parse_into_the_right_kind_of_message() {
        let request = Request::new::<ProjectList>(RequestId(1), &()).unwrap();
        let response = Response::success::<PermissionAnswer>(RequestId(1), &()).unwrap();
        let failure = Response::failure(RequestId(2), RpcError::new(ErrorKind::NotFound, "nope"));
        let notification = Notification {
            jsonrpc: JsonRpcVersion::V2,
            method: "event".to_owned(),
            params: Value::Null,
        };
        let bytes = |value: &dyn erased::Json| value.to_bytes();
        assert_eq!(
            Message::parse(&bytes(&request)).unwrap(),
            Message::Request(request)
        );
        assert_eq!(
            Message::parse(&bytes(&response)).unwrap(),
            Message::Response(response)
        );
        assert_eq!(
            Message::parse(&bytes(&failure)).unwrap(),
            Message::Response(failure)
        );
        assert_eq!(
            Message::parse(&bytes(&notification)).unwrap(),
            Message::Notification(notification)
        );
        assert!(Message::parse(b"not json").is_err());
        assert!(Message::parse(br#"{"jsonrpc":"2.0","id":1}"#).is_err());
    }

    mod erased {
        pub(super) trait Json {
            fn to_bytes(&self) -> Vec<u8>;
        }

        impl<T: serde::Serialize> Json for T {
            fn to_bytes(&self) -> Vec<u8> {
                serde_json::to_vec(self).unwrap()
            }
        }
    }

    #[test]
    fn error_codes_are_distinct() {
        let kinds = [
            ErrorKind::Invalid,
            ErrorKind::NotFound,
            ErrorKind::Conflict,
            ErrorKind::Auth,
            ErrorKind::Unsupported,
            ErrorKind::Transient,
            ErrorKind::Internal,
        ];
        let codes: std::collections::BTreeSet<_> = kinds.into_iter().map(error_code).collect();
        assert_eq!(codes.len(), kinds.len());
    }

    #[test]
    fn events_travel_as_notifications() {
        let envelope = EventEnvelope {
            seq: Seq(42),
            event: Event::CardChanged {
                project: parse("p1"),
                card: Card::derive(task(), vec![attempt(AttemptState::Validating)]),
            },
        };
        let notification = Notification::event(&envelope).unwrap();
        assert_json_snapshot!("notification_card_changed", notification);
        let wire = serde_json::to_string(&notification).unwrap();
        let back: Notification = serde_json::from_str(&wire).unwrap();
        assert_eq!(back.as_event().unwrap(), envelope);
    }

    #[test]
    fn permission_answer_params_snapshot() {
        let params: PermissionAnswerParams =
            serde_json::from_str(r#"{"request":"r1","decision":{"behavior":"deny","message":"not outside the worktree"}}"#)
                .unwrap();
        assert_json_snapshot!("permission_answer_params", params);
    }

    #[test]
    fn card_column_is_derived_from_attempts() {
        assert_eq!(Card::derive(task(), vec![]).column, Column::Backlog);
        assert_eq!(
            Card::derive(task(), vec![attempt(AttemptState::InReview)]).column,
            Column::InReview
        );
        let archived = Task {
            archived: true,
            ..task()
        };
        assert_eq!(
            Card::derive(archived, vec![attempt(AttemptState::Running)]).column,
            Column::Archived
        );

        let snapshot = BoardSnapshot {
            seq: Seq(1),
            cards: vec![Card::derive(task(), vec![])],
        };
        let response = Response::success::<BoardSubscribe>(RequestId(1), &snapshot).unwrap();
        assert_eq!(response.result::<BoardSubscribe>().unwrap(), Ok(snapshot));
    }
}
