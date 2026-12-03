use agt_domain::agents::{
    AgentEvent, AgentSessionId, Capabilities, Decision, PermissionRequestId, ProviderId,
};
use agt_domain::hosts::HostPath;
use agt_domain::kernel::ErrorKind;
use tokio::sync::mpsc;

use crate::process::ProcessError;

const CHANNEL_CAPACITY: usize = 256;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionSpec {
    pub cwd: HostPath,
    /// Also the provider's own session id, so a later `resume` finds the session.
    pub session: AgentSessionId,
    pub model: Option<String>,
    pub append_system_prompt: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserInput {
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AgentCommand {
    Send(UserInput),
    Answer {
        request: PermissionRequestId,
        decision: Decision,
    },
    Interrupt,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderStatus {
    pub version: String,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ProviderError {
    #[error("{provider} needs version {required} or later, found {found}")]
    UnsupportedVersion {
        provider: ProviderId,
        found: String,
        required: String,
    },
    #[error("could not read the version of {provider}: {detail}")]
    Probe {
        provider: ProviderId,
        detail: String,
    },
    #[error("the agent run has ended")]
    Closed,
    #[error(transparent)]
    Process(#[from] ProcessError),
}

impl ProviderError {
    #[must_use]
    pub const fn kind(&self) -> ErrorKind {
        match self {
            Self::UnsupportedVersion { .. } => ErrorKind::Unsupported,
            Self::Probe { .. } => ErrorKind::Internal,
            Self::Closed => ErrorKind::Conflict,
            Self::Process(error) => error.kind(),
        }
    }
}

/// The consumer's end of a run. The run ends when the events are dropped or
/// every `AgentHandle` is.
#[derive(Debug)]
pub struct AgentRun {
    events: mpsc::Receiver<AgentEvent>,
    handle: AgentHandle,
}

#[derive(Debug, Clone)]
pub struct AgentHandle {
    commands: mpsc::Sender<AgentCommand>,
}

/// The provider's end of a run.
#[derive(Debug)]
pub struct AgentDriver {
    pub events: mpsc::Sender<AgentEvent>,
    pub commands: mpsc::Receiver<AgentCommand>,
}

impl AgentRun {
    #[must_use]
    pub fn channel() -> (Self, AgentDriver) {
        let (events_tx, events_rx) = mpsc::channel(CHANNEL_CAPACITY);
        let (commands_tx, commands_rx) = mpsc::channel(CHANNEL_CAPACITY);
        let run = Self {
            events: events_rx,
            handle: AgentHandle {
                commands: commands_tx,
            },
        };
        let driver = AgentDriver {
            events: events_tx,
            commands: commands_rx,
        };
        (run, driver)
    }

    /// `None` once the run has ended and every event has been read.
    pub async fn next_event(&mut self) -> Option<AgentEvent> {
        self.events.recv().await
    }

    #[must_use]
    pub fn handle(&self) -> AgentHandle {
        self.handle.clone()
    }

    #[must_use]
    pub fn into_parts(self) -> (mpsc::Receiver<AgentEvent>, AgentHandle) {
        (self.events, self.handle)
    }
}

impl AgentHandle {
    async fn command(&self, command: AgentCommand) -> Result<(), ProviderError> {
        self.commands
            .send(command)
            .await
            .map_err(|_| ProviderError::Closed)
    }

    pub async fn send(&self, text: impl Into<String>) -> Result<(), ProviderError> {
        self.command(AgentCommand::Send(UserInput { text: text.into() }))
            .await
    }

    pub async fn answer(
        &self,
        request: PermissionRequestId,
        decision: Decision,
    ) -> Result<(), ProviderError> {
        self.command(AgentCommand::Answer { request, decision })
            .await
    }

    pub async fn interrupt(&self) -> Result<(), ProviderError> {
        self.command(AgentCommand::Interrupt).await
    }
}

pub trait AgentProvider: Send + Sync {
    fn id(&self) -> ProviderId;
    fn capabilities(&self) -> Capabilities;

    /// Checks that the agent is installed and new enough.
    fn probe(&self) -> impl Future<Output = Result<ProviderStatus, ProviderError>> + Send;

    /// Starts a new session. Nothing happens until the first `send`.
    fn start(&self, spec: SessionSpec) -> Result<AgentRun, ProviderError>;

    /// Continues the session `spec.session` in a new run, with its context intact.
    fn resume(&self, spec: SessionSpec) -> Result<AgentRun, ProviderError>;
}
