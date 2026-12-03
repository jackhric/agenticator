//! What every `AgentProvider` must do. The fake runs this on every PR; real
//! adapters run it nightly, so the fake cannot drift from them unnoticed.

use std::time::Duration;

use agt_core::agent::{AgentHandle, AgentProvider, SessionSpec};
use agt_domain::agents::{AgentEvent, Decision, PermissionRequest, TurnOutcome};
use tokio::sync::mpsc;
use tokio::time::timeout;

const STEP_TIMEOUT: Duration = Duration::from_secs(180);

#[derive(Debug, Clone)]
pub struct Prompts {
    /// Must make the agent use exactly one tool that needs permission.
    pub needs_permission: String,
    /// Must be answerable without any permission.
    pub follow_up: String,
}

#[derive(Debug)]
struct Turn {
    events: Vec<AgentEvent>,
    outcome: TurnOutcome,
}

async fn next(events: &mut mpsc::Receiver<AgentEvent>) -> Option<AgentEvent> {
    timeout(STEP_TIMEOUT, events.recv())
        .await
        .expect("the provider went quiet")
}

async fn turn(
    events: &mut mpsc::Receiver<AgentEvent>,
    handle: &AgentHandle,
    decision: &Decision,
) -> Turn {
    let mut seen = Vec::new();
    loop {
        let event = next(events)
            .await
            .expect("the run ended before the turn did");
        if let AgentEvent::PermissionRequested(request) = &event {
            handle
                .answer(request.request.clone(), decision.clone())
                .await
                .expect("answering a permission request");
        }
        if let AgentEvent::TurnFinished { outcome, .. } = &event {
            let outcome = *outcome;
            seen.push(event);
            return Turn {
                events: seen,
                outcome,
            };
        }
        assert!(
            !matches!(event, AgentEvent::Exited { .. }),
            "the run exited mid-turn: {seen:?}"
        );
        seen.push(event);
    }
}

fn permission_requests(turn: &Turn) -> Vec<&PermissionRequest> {
    turn.events
        .iter()
        .filter_map(|event| {
            if let AgentEvent::PermissionRequested(request) = event {
                Some(request)
            } else {
                None
            }
        })
        .collect()
}

fn tool_result_error(turn: &Turn, request: &PermissionRequest) -> Option<bool> {
    let wanted = request.tool_use.as_ref()?;
    turn.events.iter().find_map(|event| {
        if let AgentEvent::ToolResult {
            tool_use, is_error, ..
        } = event
            && tool_use == wanted
        {
            Some(*is_error)
        } else {
            None
        }
    })
}

async fn expect_exit(mut events: mpsc::Receiver<AgentEvent>) {
    let mut last = None;
    while let Some(event) = next(&mut events).await {
        last = Some(event);
    }
    assert!(
        matches!(last, Some(AgentEvent::Exited { .. })),
        "a run must end with Exited, got {last:?}"
    );
}

/// An allowed tool runs, a follow-up turn works in the same run, and the run
/// exits once its handles are dropped.
pub async fn allow_then_follow_up<P: AgentProvider>(
    provider: &P,
    spec: SessionSpec,
    prompts: &Prompts,
) {
    let (mut events, handle) = provider.start(spec).expect("starting a run").into_parts();

    handle
        .send(prompts.needs_permission.clone())
        .await
        .expect("sending a prompt");
    let first = turn(&mut events, &handle, &Decision::Allow).await;
    assert!(
        matches!(
            first.events.first(),
            Some(AgentEvent::SessionStarted { .. })
        ),
        "a run must begin with SessionStarted: {first:?}"
    );
    let requests = permission_requests(&first);
    assert_eq!(
        requests.len(),
        1,
        "expected one permission request: {first:?}"
    );
    let request = requests.first().copied().expect("one request");
    assert_eq!(
        tool_result_error(&first, request),
        Some(false),
        "an allowed tool must produce a successful result: {first:?}"
    );
    assert_eq!(first.outcome, TurnOutcome::Completed);

    handle
        .send(prompts.follow_up.clone())
        .await
        .expect("sending a follow-up");
    let second = turn(&mut events, &handle, &Decision::Allow).await;
    assert_eq!(second.outcome, TurnOutcome::Completed);
    assert!(
        second
            .events
            .iter()
            .any(|e| matches!(e, AgentEvent::Message { .. })),
        "a follow-up turn must say something: {second:?}"
    );
    assert!(
        !second
            .events
            .iter()
            .any(|e| matches!(e, AgentEvent::SessionStarted { .. })),
        "SessionStarted must come once per run: {second:?}"
    );

    drop(handle);
    expect_exit(events).await;
}

/// A denied tool yields an error result and the turn still ends.
pub async fn deny<P: AgentProvider>(provider: &P, spec: SessionSpec, prompts: &Prompts) {
    let (mut events, handle) = provider.start(spec).expect("starting a run").into_parts();
    handle
        .send(prompts.needs_permission.clone())
        .await
        .expect("sending a prompt");
    let decision = Decision::Deny {
        message: "Denied by the contract test.".to_owned(),
    };
    let denied = turn(&mut events, &handle, &decision).await;
    let requests = permission_requests(&denied);
    let request = requests.first().copied().expect("a permission request");
    assert_eq!(
        tool_result_error(&denied, request),
        Some(true),
        "a denied tool must produce an error result: {denied:?}"
    );
    drop(handle);
    expect_exit(events).await;
}

/// A resumed session starts a new run that completes a turn.
pub async fn resume<P: AgentProvider>(provider: &P, spec: SessionSpec, prompts: &Prompts) {
    let (mut events, handle) = provider
        .start(spec.clone())
        .expect("starting a run")
        .into_parts();
    handle
        .send(prompts.follow_up.clone())
        .await
        .expect("sending a prompt");
    assert_eq!(
        turn(&mut events, &handle, &Decision::Allow).await.outcome,
        TurnOutcome::Completed
    );
    drop(handle);
    expect_exit(events).await;

    let (mut events, handle) = provider.resume(spec).expect("resuming a run").into_parts();
    handle
        .send(prompts.follow_up.clone())
        .await
        .expect("sending a prompt");
    let resumed = turn(&mut events, &handle, &Decision::Allow).await;
    assert!(matches!(
        resumed.events.first(),
        Some(AgentEvent::SessionStarted { .. })
    ));
    assert_eq!(resumed.outcome, TurnOutcome::Completed);
    drop(handle);
    expect_exit(events).await;
}
