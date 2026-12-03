use agt_client::{Client, ClientError};
use agt_daemon::serve;
use agt_domain::kernel::ErrorKind;
use agt_domain::work::Column;
use agt_protocol::events::Event;
use agt_protocol::methods::{
    BoardSubscribe, BoardSubscribeParams, DaemonHello, HelloParams, ProjectList, ProtocolVersion,
    TaskCreate, TaskCreateParams, TaskStart, TaskStartParams,
};
use agt_protocol::rpc::{Request, RequestId};
use tokio::time::timeout;

use super::{Fixture, WAIT, message};

fn connect(
    fx: &Fixture,
) -> (
    Client,
    tokio::sync::mpsc::Receiver<agt_protocol::events::EventEnvelope>,
) {
    let (client_side, daemon_side) = tokio::io::duplex(64 * 1024);
    let (daemon_read, daemon_write) = tokio::io::split(daemon_side);
    tokio::spawn(serve(fx.app.clone(), daemon_read, daemon_write));
    let (client_read, client_write) = tokio::io::split(client_side);
    Client::connect(client_read, client_write)
}

fn kind(error: ClientError) -> ErrorKind {
    match error {
        ClientError::Rpc(error) => error.data.kind,
        other @ (ClientError::Protocol(_) | ClientError::Frame(_) | ClientError::Closed) => {
            panic!("expected an RPC error, got {other}")
        }
    }
}

#[tokio::test]
async fn hello_checks_the_protocol_version() {
    let fx = Fixture::new(vec![]).await;
    let (client, _events) = connect(&fx);

    let current = HelloParams {
        protocol: ProtocolVersion::CURRENT,
    };
    assert_eq!(
        client.call::<DaemonHello>(&current).await.unwrap().protocol,
        ProtocolVersion::CURRENT
    );

    let future = HelloParams {
        protocol: ProtocolVersion {
            major: ProtocolVersion::CURRENT.major + 1,
            minor: 0,
        },
    };
    assert_eq!(
        kind(client.call::<DaemonHello>(&future).await.unwrap_err()),
        ErrorKind::Unsupported
    );
}

#[tokio::test]
async fn errors_keep_their_kind_across_the_wire() {
    let fx = Fixture::new(vec![]).await;
    let (client, _events) = connect(&fx);

    let missing = BoardSubscribeParams {
        project: "nope".to_owned().try_into().unwrap(),
    };
    assert_eq!(
        kind(client.call::<BoardSubscribe>(&missing).await.unwrap_err()),
        ErrorKind::NotFound
    );

    let start = TaskStartParams {
        task: "nope".to_owned().try_into().unwrap(),
    };
    assert_eq!(
        kind(client.call::<TaskStart>(&start).await.unwrap_err()),
        ErrorKind::NotFound
    );
    assert_eq!(
        client.call::<ProjectList>(&()).await.unwrap(),
        std::slice::from_ref(&fx.project)
    );
}

#[tokio::test]
async fn bad_params_and_unknown_methods_are_answered_not_dropped() {
    let fx = Fixture::new(vec![]).await;
    let (near, far) = tokio::io::duplex(64 * 1024);
    let (far_read, far_write) = tokio::io::split(far);
    tokio::spawn(serve(fx.app.clone(), far_read, far_write));
    let (near_read, mut near_write) = tokio::io::split(near);
    let mut frames = agt_client::framed::FrameReader::new(near_read);

    let mut ask = async |id: u64, method: &str, params: serde_json::Value| {
        let request = Request {
            jsonrpc: agt_protocol::rpc::JsonRpcVersion::V2,
            id: RequestId(id),
            method: method.to_owned(),
            params,
        };
        let frame = serde_json::to_vec(&request).unwrap();
        agt_client::framed::write_frame(&mut near_write, &frame)
            .await
            .unwrap();
        let reply = frames.next().await.unwrap().unwrap();
        serde_json::from_slice::<serde_json::Value>(&reply).unwrap()
    };

    let reply = ask(1, "no.such.method", serde_json::Value::Null).await;
    assert_eq!(reply["id"], 1);
    assert_eq!(reply["error"]["data"]["kind"], "unsupported");

    let reply = ask(2, "task.start", serde_json::json!({ "task": "has spaces" })).await;
    assert_eq!(reply["error"]["data"]["kind"], "invalid");
    assert_eq!(reply["error"]["code"], -32602);
}

#[tokio::test]
async fn a_subscribed_client_watches_a_task_reach_review() {
    let fx = Fixture::new(vec![vec![message("done")]]).await;
    let (client, mut events) = connect(&fx);

    let board = BoardSubscribeParams {
        project: fx.project.id.clone(),
    };
    assert_eq!(
        client.call::<BoardSubscribe>(&board).await.unwrap().cards,
        []
    );

    let create = TaskCreateParams {
        project: fx.project.id.clone(),
        title: "Over the wire".to_owned().try_into().unwrap(),
        prompt: "Go.".to_owned(),
        base: None,
    };
    let task = client.call::<TaskCreate>(&create).await.unwrap();
    let attempt = client
        .call::<TaskStart>(&TaskStartParams {
            task: task.id.clone(),
        })
        .await
        .unwrap();

    let mut saw_transcript = false;
    loop {
        let envelope = timeout(WAIT, events.recv()).await.unwrap().unwrap();
        match envelope.event {
            Event::Agent { attempt: of, .. } => saw_transcript |= of == attempt.id,
            Event::CardChanged { card, .. } if card.column == Column::InReview => break,
            Event::CardChanged { .. } | Event::PermissionRequested { .. } => {}
        }
    }
    assert!(saw_transcript, "transcript events must reach subscribers");

    let snapshot = client.call::<BoardSubscribe>(&board).await.unwrap();
    assert_eq!(snapshot.cards.len(), 1);
    assert_eq!(snapshot.cards[0].column, Column::InReview);
}

#[tokio::test]
async fn calls_fail_cleanly_when_the_daemon_goes_away() {
    let (client_side, daemon_side) = tokio::io::duplex(1024);
    let (client_read, client_write) = tokio::io::split(client_side);
    let (client, _events) = Client::connect(client_read, client_write);
    drop(daemon_side);
    assert!(matches!(
        client.call::<ProjectList>(&()).await.unwrap_err(),
        ClientError::Closed
    ));
}
