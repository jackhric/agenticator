#![expect(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test helpers outside #[test] functions"
)]

use std::fs;
use std::sync::Arc;

use agt_core::agent::{AgentProvider, ProviderError, SessionSpec};
use agt_core::process::{CommandSpec, Exit, Output, ProcessError, ProcessSpawner};
use agt_domain::agents::{AgentEvent, Decision, TurnOutcome};
use agt_domain::hosts::HostPath;
use agt_host::TokioSpawner;
use agt_provider_claude::{ClaudeConfig, ClaudeProvider};
use agt_testkit::contract::{self, Prompts};
use agt_testkit::process::QueueSpawner;
use serde_json::Value;

struct Shared(Arc<QueueSpawner>);

impl ProcessSpawner for Shared {
    fn run(&self, spec: CommandSpec) -> impl Future<Output = Result<Output, ProcessError>> + Send {
        self.0.run(spec)
    }

    fn spawn(&self, spec: CommandSpec) -> Result<agt_core::process::Child, ProcessError> {
        self.0.spawn(spec)
    }
}

fn spec(cwd: &str, session: &str) -> SessionSpec {
    SessionSpec {
        cwd: HostPath::try_from(cwd).unwrap(),
        session: session.to_owned().try_into().unwrap(),
        model: Some("haiku".to_owned()),
        append_system_prompt: None,
    }
}

fn recorded(name: &str) -> Vec<(String, String)> {
    let path = format!(
        "{}/../../spikes/claude-stream-json/fixtures/{name}.ndjson",
        env!("CARGO_MANIFEST_DIR")
    );
    fs::read_to_string(path)
        .unwrap()
        .lines()
        .map(|raw| {
            let value: Value = serde_json::from_str(raw).unwrap();
            (
                value["dir"].as_str().unwrap().to_owned(),
                value["line"].as_str().unwrap().to_owned(),
            )
        })
        .filter(|(_, line)| !is_initialize_exchange(line))
        .collect()
}

/// The recording opens with an optional `initialize` handshake the adapter does not send.
fn is_initialize_exchange(line: &str) -> bool {
    line.contains(r#""subtype":"initialize""#) || line.contains(r#""pending_permission_requests""#)
}

fn json(line: &str) -> Value {
    serde_json::from_str(line).unwrap()
}

/// Plays Claude's side of a recorded session against the adapter: stdout
/// records are fed in, and each stdin record must be what the adapter writes.
#[tokio::test]
async fn a_recorded_session_replays_through_the_adapter() {
    let spawner = Arc::new(QueueSpawner::default());
    let mut claude = spawner.push_child();
    let provider = ClaudeProvider::new(Shared(Arc::clone(&spawner)), ClaudeConfig::default());

    let (mut events, handle) = provider
        .start(spec("/work/r02", "s-02"))
        .unwrap()
        .into_parts();
    let consumer = tokio::spawn(async move {
        let prompts = [
            "Create hello.txt containing hi, using the Write tool.",
            "Now read hello.txt back and tell me its contents in one short sentence.",
        ];
        let mut seen = Vec::new();
        let mut turn = 0;
        handle.send(prompts[0]).await.unwrap();
        while let Some(event) = events.recv().await {
            if let AgentEvent::PermissionRequested(request) = &event {
                handle
                    .answer(request.request.clone(), Decision::Allow)
                    .await
                    .unwrap();
            }
            let finished = matches!(event, AgentEvent::TurnFinished { .. });
            seen.push(event);
            if finished {
                turn += 1;
                if turn == 1 {
                    handle.send(prompts[1]).await.unwrap();
                } else {
                    break;
                }
            }
        }
        drop(handle);
        while let Some(event) = events.recv().await {
            seen.push(event);
        }
        seen
    });

    for (dir, line) in recorded("02-allow-then-followup") {
        match dir.as_str() {
            "stdout" => claude.stdout.send(line).await.unwrap(),
            "stdin" => assert_eq!(json(&claude.stdin.recv().await.unwrap()), json(&line)),
            _ => {}
        }
    }
    assert_eq!(
        claude.stdin.recv().await,
        None,
        "stdin closes once every handle is dropped"
    );
    drop(claude.stdout);
    claude
        .exit
        .send(Exit {
            code: Some(0),
            stderr: String::new(),
        })
        .unwrap();

    let seen = consumer.await.unwrap();
    assert!(matches!(
        seen.first(),
        Some(AgentEvent::SessionStarted { .. })
    ));
    let outcomes: Vec<_> = seen
        .iter()
        .filter_map(|event| {
            if let AgentEvent::TurnFinished { outcome, .. } = event {
                Some(*outcome)
            } else {
                None
            }
        })
        .collect();
    assert_eq!(outcomes, [TurnOutcome::Completed, TurnOutcome::Completed]);
    assert_eq!(
        seen.last(),
        Some(&AgentEvent::Exited {
            code: Some(0),
            error: None
        })
    );
}

#[tokio::test]
async fn the_launch_command_has_both_permission_flags_and_a_clean_environment() {
    let spawner = Arc::new(QueueSpawner::default());
    let _first = spawner.push_child();
    let _second = spawner.push_child();
    let config = ClaudeConfig {
        program: "claude".to_owned(),
        setting_sources: Some(String::new()),
    };
    let provider = ClaudeProvider::new(Shared(Arc::clone(&spawner)), config);
    let mut with_prompt = spec("/work/repo", "s-1");
    with_prompt.append_system_prompt = Some("Stay in the worktree.".to_owned());
    let _run = provider.start(with_prompt).unwrap();
    let _resumed = provider.resume(spec("/work/repo", "s-1")).unwrap();

    let specs = spawner.specs();
    let started = &specs[0];
    assert_eq!(started.program, "claude");
    assert_eq!(started.cwd, Some(HostPath::try_from("/work/repo").unwrap()));
    let args = started.args.join(" ");
    for expected in [
        "-p --input-format stream-json --output-format stream-json --verbose",
        "--permission-prompts host --permission-prompt-tool stdio",
        "--strict-mcp-config --mcp-config {\"mcpServers\":{}}",
        "--session-id s-1",
        "--model haiku",
        "--append-system-prompt Stay in the worktree.",
        "--setting-sources ",
    ] {
        assert!(args.contains(expected), "missing {expected:?} in {args}");
    }
    assert!(started.env_remove_prefixes.contains(&"CLAUDE".to_owned()));

    let resumed = specs[1].args.join(" ");
    assert!(resumed.contains("--resume s-1"), "{resumed}");
    assert!(!resumed.contains("--session-id"), "{resumed}");
}

#[tokio::test]
async fn a_failed_start_surfaces_stderr_in_the_exit_event() {
    let spawner = Arc::new(QueueSpawner::default());
    let claude = spawner.push_child();
    let provider = ClaudeProvider::new(Shared(Arc::clone(&spawner)), ClaudeConfig::default());
    let mut run = provider.start(spec("/work", "s-1")).unwrap();

    drop(claude.stdout);
    claude
        .exit
        .send(Exit {
            code: Some(1),
            stderr: "Error: Session ID s-1 is already in use.".to_owned(),
        })
        .unwrap();

    assert_eq!(
        run.next_event().await,
        Some(AgentEvent::Exited {
            code: Some(1),
            error: Some("Error: Session ID s-1 is already in use.".to_owned()),
        })
    );
    assert_eq!(run.next_event().await, None);
}

#[tokio::test]
async fn probe_accepts_a_supported_version_and_rejects_others() {
    let spawner = Arc::new(QueueSpawner::default());
    let provider = ClaudeProvider::new(Shared(Arc::clone(&spawner)), ClaudeConfig::default());

    spawner.push_output(0, "2.1.334 (Claude Code)\n");
    assert_eq!(
        provider.probe().await.unwrap().version,
        "2.1.334 (Claude Code)"
    );

    spawner.push_output(0, "2.0.9 (Claude Code)\n");
    assert!(matches!(
        provider.probe().await.unwrap_err(),
        ProviderError::UnsupportedVersion { .. }
    ));

    spawner.push_output(0, "something else\n");
    assert!(matches!(
        provider.probe().await.unwrap_err(),
        ProviderError::Probe { .. }
    ));

    spawner.push_output(127, "");
    assert!(matches!(
        provider.probe().await.unwrap_err(),
        ProviderError::Probe { .. }
    ));

    assert!(matches!(
        provider.probe().await.unwrap_err(),
        ProviderError::Process(ProcessError::NotFound { .. })
    ));
}

mod real {
    use super::*;

    #[expect(
        clippy::disallowed_methods,
        reason = "the real CLI needs a fresh UUID per session"
    )]
    fn new_session(dir: &tempfile::TempDir) -> SessionSpec {
        spec(
            dir.path().to_str().unwrap(),
            &uuid::Uuid::new_v4().to_string(),
        )
    }

    fn provider() -> ClaudeProvider<TokioSpawner> {
        let config = ClaudeConfig {
            program: "claude".to_owned(),
            setting_sources: Some(String::new()),
        };
        ClaudeProvider::new(TokioSpawner, config)
    }

    fn prompts() -> Prompts {
        Prompts {
            needs_permission:
                "Create hello.txt containing hi, using the Write tool. Do nothing else.".to_owned(),
            follow_up: "Reply with the single word: done.".to_owned(),
        }
    }

    #[tokio::test]
    #[ignore = "runs the real claude CLI: needs a login, network access and a few cents"]
    async fn real_claude_passes_the_provider_contract() {
        let provider = provider();
        provider.probe().await.unwrap();

        let dir = tempfile::tempdir().unwrap();
        contract::allow_then_follow_up(&provider, new_session(&dir), &prompts()).await;
        assert_eq!(
            fs::read_to_string(dir.path().join("hello.txt"))
                .unwrap()
                .trim(),
            "hi"
        );

        let dir = tempfile::tempdir().unwrap();
        contract::deny(&provider, new_session(&dir), &prompts()).await;
        assert!(!dir.path().join("hello.txt").exists());

        let dir = tempfile::tempdir().unwrap();
        contract::resume(&provider, new_session(&dir), &prompts()).await;
    }
}
