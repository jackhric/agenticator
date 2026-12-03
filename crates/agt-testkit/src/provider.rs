use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use agt_core::agent::{
    AgentCommand, AgentDriver, AgentProvider, AgentRun, ProviderError, ProviderStatus, SessionSpec,
};
use agt_domain::agents::{
    AgentEvent, AgentSessionId, Capabilities, Decision, PermissionRequest, ProviderId, TurnOutcome,
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "step", rename_all = "snake_case")]
pub enum Step {
    Emit {
        event: AgentEvent,
    },
    /// Writes a file under the session's working directory, as a real agent's tool would.
    WriteFile {
        path: String,
        content: String,
    },
    /// Asks for permission and waits for the answer.
    Permission {
        request: PermissionRequest,
        on_allow: Vec<AgentEvent>,
        on_deny: Vec<AgentEvent>,
    },
}

/// One list of steps per user message. A turn that does not end with
/// `TurnFinished` gets a `Completed` one appended.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct FakeScript {
    pub turns: Vec<Vec<Step>>,
}

/// A provider that replays a script. Sessions remember how many turns they
/// have played, so `resume` continues where the last run stopped.
#[derive(Debug, Clone, Default)]
pub struct FakeProvider {
    script: Arc<FakeScript>,
    progress: Arc<Mutex<HashMap<AgentSessionId, usize>>>,
}

impl FakeProvider {
    #[must_use]
    pub fn new(script: FakeScript) -> Self {
        Self {
            script: Arc::new(script),
            progress: Arc::default(),
        }
    }

    fn run(&self, spec: SessionSpec, resumed: bool) -> AgentRun {
        let SessionSpec { cwd, session, .. } = spec;
        let (run, driver) = AgentRun::channel();
        if !resumed {
            self.progress
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .insert(session.clone(), 0);
        }
        let player = Player {
            script: Arc::clone(&self.script),
            progress: Arc::clone(&self.progress),
            session,
            cwd: PathBuf::from(cwd.as_str()),
            driver,
            announced: false,
        };
        tokio::spawn(player.play());
        run
    }
}

impl AgentProvider for FakeProvider {
    fn id(&self) -> ProviderId {
        ProviderId::try_from("fake").expect("valid provider id")
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            resume: true,
            permission_requests: true,
            interrupt: true,
        }
    }

    fn probe(&self) -> impl Future<Output = Result<ProviderStatus, ProviderError>> + Send {
        std::future::ready(Ok(ProviderStatus {
            version: "fake".to_owned(),
        }))
    }

    fn start(&self, spec: SessionSpec) -> Result<AgentRun, ProviderError> {
        Ok(self.run(spec, false))
    }

    fn resume(&self, spec: SessionSpec) -> Result<AgentRun, ProviderError> {
        Ok(self.run(spec, true))
    }
}

struct Player {
    script: Arc<FakeScript>,
    progress: Arc<Mutex<HashMap<AgentSessionId, usize>>>,
    session: AgentSessionId,
    cwd: PathBuf,
    driver: AgentDriver,
    announced: bool,
}

enum Flow {
    Continue,
    TurnEnded,
    ConsumerGone,
}

impl Player {
    async fn play(mut self) {
        while let Some(command) = self.driver.commands.recv().await {
            if matches!(command, AgentCommand::Send(_))
                && matches!(self.turn().await, Flow::ConsumerGone)
            {
                return;
            }
        }
        let exited = AgentEvent::Exited {
            code: Some(0),
            error: None,
        };
        let _consumer_gone = self.driver.events.send(exited).await;
    }

    fn next_turn(&self) -> Option<Vec<Step>> {
        let mut progress = self.progress.lock().unwrap_or_else(PoisonError::into_inner);
        let index = progress.entry(self.session.clone()).or_insert(0);
        let steps = self.script.turns.get(*index).cloned();
        *index += 1;
        drop(progress);
        steps
    }

    async fn emit(&self, event: AgentEvent) -> Flow {
        let ended = matches!(event, AgentEvent::TurnFinished { .. });
        if self.driver.events.send(event).await.is_err() {
            Flow::ConsumerGone
        } else if ended {
            Flow::TurnEnded
        } else {
            Flow::Continue
        }
    }

    async fn emit_all(&self, events: Vec<AgentEvent>) -> Flow {
        for event in events {
            match self.emit(event).await {
                Flow::Continue => {}
                flow @ (Flow::TurnEnded | Flow::ConsumerGone) => return flow,
            }
        }
        Flow::Continue
    }

    async fn finish(&self, outcome: TurnOutcome, summary: &str) -> Flow {
        self.emit(AgentEvent::TurnFinished {
            outcome,
            summary: summary.to_owned(),
        })
        .await
    }

    async fn turn(&mut self) -> Flow {
        if !self.announced {
            self.announced = true;
            let started = AgentEvent::SessionStarted {
                model: Some("fake".to_owned()),
            };
            if matches!(self.emit(started).await, Flow::ConsumerGone) {
                return Flow::ConsumerGone;
            }
        }
        let Some(steps) = self.next_turn() else {
            let text = "The fake provider has no scripted turn left.".to_owned();
            if matches!(
                self.emit(AgentEvent::Message { text }).await,
                Flow::ConsumerGone
            ) {
                return Flow::ConsumerGone;
            }
            return self.finish(TurnOutcome::Completed, "").await;
        };
        for step in steps {
            let flow = match step {
                Step::Emit { event } => self.emit(event).await,
                Step::WriteFile { path, content } => {
                    let target = self.cwd.join(path);
                    if let Some(parent) = target.parent() {
                        fs::create_dir_all(parent).expect("creating the scripted file's directory");
                    }
                    fs::write(target, content).expect("writing the scripted file");
                    Flow::Continue
                }
                Step::Permission {
                    request,
                    on_allow,
                    on_deny,
                } => self.ask(request, on_allow, on_deny).await,
            };
            match flow {
                Flow::Continue => {}
                Flow::TurnEnded | Flow::ConsumerGone => return flow,
            }
        }
        self.finish(TurnOutcome::Completed, "").await
    }

    async fn ask(
        &mut self,
        request: PermissionRequest,
        on_allow: Vec<AgentEvent>,
        on_deny: Vec<AgentEvent>,
    ) -> Flow {
        let id = request.request.clone();
        if matches!(
            self.emit(AgentEvent::PermissionRequested(request)).await,
            Flow::ConsumerGone
        ) {
            return Flow::ConsumerGone;
        }
        loop {
            match self.driver.commands.recv().await {
                Some(AgentCommand::Answer { request, decision }) if request == id => {
                    return match decision {
                        Decision::Allow => self.emit_all(on_allow).await,
                        Decision::Deny { .. } => self.emit_all(on_deny).await,
                    };
                }
                Some(AgentCommand::Interrupt) => {
                    return self.finish(TurnOutcome::Aborted, "").await;
                }
                Some(AgentCommand::Answer { .. } | AgentCommand::Send(_)) => {}
                None => return Flow::ConsumerGone,
            }
        }
    }
}
