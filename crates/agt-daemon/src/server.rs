use agt_client::framed::{FrameReader, write_frame};
use agt_core::agent::AgentProvider;
use agt_domain::kernel::ErrorKind;
use agt_protocol::methods::{
    AttemptApprove, AttemptGet, AttemptReject, AttemptResume, BoardSubscribe, DaemonHello,
    HelloResult, Method, PermissionAnswer, ProjectList, ProjectOpen, ProtocolVersion, TaskCreate,
    TaskStart,
};
use agt_protocol::rpc::{Message, Notification, ProtocolError, Request, Response, RpcError};
use serde::Serialize;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::broadcast::error::RecvError;
use tokio::sync::mpsc;

use crate::app::App;
use crate::error::AppError;

const OUTGOING_BUFFER: usize = 256;

fn encode<T: Serialize>(message: &T) -> Option<Vec<u8>> {
    serde_json::to_vec(message).ok()
}

fn app_error(error: &AppError) -> RpcError {
    RpcError::new(error.kind(), error.to_string())
}

fn protocol_error(error: &ProtocolError) -> RpcError {
    RpcError::new(error.kind(), error.to_string())
}

/// Serves one client until it disconnects. Events are pushed from the
/// client's first `board.subscribe` on.
pub async fn serve<P, R, W>(app: App<P>, reader: R, mut writer: W)
where
    P: AgentProvider + 'static,
    R: AsyncRead + Unpin + Send,
    W: AsyncWrite + Unpin + Send + 'static,
{
    let (outgoing, mut frames) = mpsc::channel::<Vec<u8>>(OUTGOING_BUFFER);
    let writing = tokio::spawn(async move {
        while let Some(frame) = frames.recv().await {
            if write_frame(&mut writer, &frame).await.is_err() {
                break;
            }
        }
    });

    let mut reader = FrameReader::new(reader);
    let mut pushing = None;
    while let Ok(Some(frame)) = reader.next().await {
        let Ok(Message::Request(request)) = Message::parse(&frame) else {
            continue;
        };
        if request.method == BoardSubscribe::NAME && pushing.is_none() {
            pushing = Some(tokio::spawn(push_events(app.clone(), outgoing.clone())));
        }
        let response = match dispatch(&app, &request).await {
            Ok(response) => response,
            Err(error) => Response::failure(request.id, error),
        };
        let Some(frame) = encode(&response) else {
            continue;
        };
        if outgoing.send(frame).await.is_err() {
            break;
        }
    }

    if let Some(pushing) = pushing {
        pushing.abort();
    }
    drop(outgoing);
    let _writer_stopped = writing.await;
}

async fn push_events<P: AgentProvider + 'static>(app: App<P>, outgoing: mpsc::Sender<Vec<u8>>) {
    let mut events = app.subscribe();
    drop(app);
    loop {
        match events.recv().await {
            Ok(envelope) => {
                let frame = Notification::event(&envelope).ok().and_then(|n| encode(&n));
                if let Some(frame) = frame
                    && outgoing.send(frame).await.is_err()
                {
                    return;
                }
            }
            // A slow client misses events; its next board.subscribe gives it the current state.
            Err(RecvError::Lagged(_)) => {}
            Err(RecvError::Closed) => return,
        }
    }
}

fn reply<M: Method>(
    request: &Request,
    result: Result<M::Result, AppError>,
) -> Result<Response, RpcError> {
    let result = result.map_err(|error| app_error(&error))?;
    Response::success::<M>(request.id, &result).map_err(|error| protocol_error(&error))
}

fn params<M: Method>(request: &Request) -> Result<M::Params, RpcError> {
    request
        .params::<M>()
        .map_err(|error| protocol_error(&error))
}

async fn dispatch<P: AgentProvider + 'static>(
    app: &App<P>,
    request: &Request,
) -> Result<Response, RpcError> {
    match request.method.as_str() {
        DaemonHello::NAME => {
            let client = params::<DaemonHello>(request)?.protocol;
            if !ProtocolVersion::CURRENT.is_compatible_with(client) {
                return Err(RpcError::new(
                    ErrorKind::Unsupported,
                    format!(
                        "this daemon speaks protocol {}.x and the client speaks {}.x",
                        ProtocolVersion::CURRENT.major,
                        client.major
                    ),
                ));
            }
            let hello = HelloResult {
                protocol: ProtocolVersion::CURRENT,
                daemon_version: env!("CARGO_PKG_VERSION").to_owned(),
            };
            reply::<DaemonHello>(request, Ok(hello))
        }
        ProjectOpen::NAME => {
            let p = params::<ProjectOpen>(request)?;
            reply::<ProjectOpen>(request, app.project_open(&p.root).await)
        }
        ProjectList::NAME => reply::<ProjectList>(request, app.projects()),
        TaskCreate::NAME => {
            let p = params::<TaskCreate>(request)?;
            reply::<TaskCreate>(
                request,
                app.task_create(&p.project, p.title, p.prompt, p.base),
            )
        }
        TaskStart::NAME => {
            let p = params::<TaskStart>(request)?;
            reply::<TaskStart>(request, app.task_start(&p.task).await)
        }
        AttemptGet::NAME => {
            let p = params::<AttemptGet>(request)?;
            reply::<AttemptGet>(request, app.attempt_get(&p.attempt).await)
        }
        AttemptResume::NAME => {
            let p = params::<AttemptResume>(request)?;
            reply::<AttemptResume>(request, app.attempt_resume(&p.attempt).await)
        }
        AttemptApprove::NAME => {
            let p = params::<AttemptApprove>(request)?;
            reply::<AttemptApprove>(request, app.attempt_approve(&p.attempt).await)
        }
        AttemptReject::NAME => {
            let p = params::<AttemptReject>(request)?;
            reply::<AttemptReject>(request, app.attempt_reject(&p.attempt, p.feedback).await)
        }
        PermissionAnswer::NAME => {
            let p = params::<PermissionAnswer>(request)?;
            reply::<PermissionAnswer>(request, app.permission_answer(&p.request, p.decision).await)
        }
        BoardSubscribe::NAME => {
            let p = params::<BoardSubscribe>(request)?;
            reply::<BoardSubscribe>(request, app.board(&p.project))
        }
        unknown => Err(RpcError::new(
            ErrorKind::Unsupported,
            format!("unknown method {unknown:?}"),
        )),
    }
}

#[cfg(test)]
mod tests {
    use agt_protocol::methods::METHOD_NAMES;

    #[test]
    fn every_protocol_method_is_dispatched() {
        let source = include_str!("server.rs");
        let dispatch = source.split("async fn dispatch").nth(1).unwrap();
        let arms = dispatch.matches("::NAME =>").count();
        assert_eq!(
            arms,
            METHOD_NAMES.len(),
            "dispatch and rpc_methods! disagree"
        );
    }
}
