#![expect(clippy::unwrap_used, reason = "test helpers outside #[test] functions")]

use agt_core::agent::{AgentProvider, SessionSpec};
use agt_domain::agents::{AgentEvent, PermissionRequest, TurnOutcome};
use agt_testkit::contract::{self, Prompts};
use agt_testkit::provider::{FakeProvider, FakeScript, Step};

fn spec(session: &str) -> SessionSpec {
    SessionSpec {
        cwd: "/work".to_owned().try_into().unwrap(),
        session: session.to_owned().try_into().unwrap(),
        model: None,
        append_system_prompt: None,
    }
}

fn prompts() -> Prompts {
    Prompts {
        needs_permission: "Create hello.txt containing hi.".to_owned(),
        follow_up: "What did you do?".to_owned(),
    }
}

fn message(text: &str) -> Step {
    Step::Emit {
        event: AgentEvent::Message {
            text: text.to_owned(),
        },
    }
}

fn write_turn() -> Vec<Step> {
    let tool_use: agt_domain::agents::ToolUseId = "tool-1".to_owned().try_into().unwrap();
    let result = |is_error, output: &str| AgentEvent::ToolResult {
        tool_use: tool_use.clone(),
        output: output.to_owned(),
        is_error,
    };
    vec![
        Step::Emit {
            event: AgentEvent::ToolUse {
                id: tool_use.clone(),
                name: "Write".to_owned(),
                input_json: r#"{"file_path":"hello.txt","content":"hi\n"}"#.to_owned(),
            },
        },
        Step::Permission {
            request: PermissionRequest {
                request: "perm-1".to_owned().try_into().unwrap(),
                tool: "Write".to_owned(),
                description: "hello.txt".to_owned(),
                input_json: r#"{"file_path":"hello.txt","content":"hi\n"}"#.to_owned(),
                tool_use: Some(tool_use.clone()),
            },
            on_allow: vec![result(false, "File created.")],
            on_deny: vec![result(true, "Denied.")],
        },
        message("Done."),
    ]
}

fn script() -> FakeScript {
    FakeScript {
        turns: vec![write_turn(), vec![message("I created hello.txt.")]],
    }
}

#[tokio::test]
async fn fake_passes_allow_then_follow_up() {
    contract::allow_then_follow_up(&FakeProvider::new(script()), spec("s1"), &prompts()).await;
}

#[tokio::test]
async fn fake_passes_deny() {
    contract::deny(&FakeProvider::new(script()), spec("s1"), &prompts()).await;
}

#[tokio::test]
async fn fake_passes_resume() {
    let script = FakeScript {
        turns: vec![vec![message("first")], vec![message("second")]],
    };
    contract::resume(&FakeProvider::new(script), spec("s1"), &prompts()).await;
}

fn texts(events: Vec<AgentEvent>) -> Vec<String> {
    events
        .into_iter()
        .filter_map(|event| {
            if let AgentEvent::Message { text } = event {
                Some(text)
            } else {
                None
            }
        })
        .collect()
}

async fn one_turn(run: agt_core::agent::AgentRun) -> Vec<AgentEvent> {
    let (mut events, handle) = run.into_parts();
    handle.send("go").await.unwrap();
    let mut seen = Vec::new();
    while let Some(event) = events.recv().await {
        let done = matches!(event, AgentEvent::TurnFinished { .. });
        seen.push(event);
        if done {
            break;
        }
    }
    seen
}

#[tokio::test]
async fn resume_continues_the_script_and_start_restarts_it() {
    let script = FakeScript {
        turns: vec![vec![message("first")], vec![message("second")]],
    };
    let provider = FakeProvider::new(script);
    assert_eq!(
        texts(one_turn(provider.start(spec("s1")).unwrap()).await),
        ["first"]
    );
    assert_eq!(
        texts(one_turn(provider.resume(spec("s1")).unwrap()).await),
        ["second"]
    );
    assert_eq!(
        texts(one_turn(provider.start(spec("s1")).unwrap()).await),
        ["first"]
    );
    assert_eq!(
        texts(one_turn(provider.resume(spec("other")).unwrap()).await),
        ["first"]
    );
}

#[tokio::test]
async fn interrupt_aborts_a_turn_waiting_for_permission() {
    let provider = FakeProvider::new(script());
    let (mut events, handle) = provider.start(spec("s1")).unwrap().into_parts();
    handle.send("go").await.unwrap();
    loop {
        let event = events.recv().await.unwrap();
        if matches!(event, AgentEvent::PermissionRequested(_)) {
            handle.interrupt().await.unwrap();
        } else if let AgentEvent::TurnFinished { outcome, .. } = event {
            assert_eq!(outcome, TurnOutcome::Aborted);
            break;
        }
    }
}

#[test]
fn scripts_round_trip_as_json() {
    let json = serde_json::to_string_pretty(&script()).unwrap();
    assert!(json.contains(r#""step": "permission""#), "{json}");
    assert_eq!(serde_json::from_str::<FakeScript>(&json).unwrap(), script());
}
