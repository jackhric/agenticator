use agt_domain::hosts::HostPath;
use agt_domain::kernel::ErrorKind;
use tokio::sync::{mpsc, oneshot};

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CommandSpec {
    pub program: String,
    pub args: Vec<String>,
    pub cwd: Option<HostPath>,
    pub env: Vec<(String, String)>,
    /// Inherited variables whose names start with one of these are not passed on.
    pub env_remove_prefixes: Vec<String>,
    pub stdin: Option<Vec<u8>>,
}

impl CommandSpec {
    #[must_use]
    pub fn new(program: impl Into<String>) -> Self {
        Self {
            program: program.into(),
            ..Self::default()
        }
    }

    #[must_use]
    pub fn args<I, S>(mut self, args: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.args.extend(args.into_iter().map(Into::into));
        self
    }

    #[must_use]
    pub fn cwd(mut self, cwd: &HostPath) -> Self {
        self.cwd = Some(cwd.clone());
        self
    }

    #[must_use]
    pub fn env(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.env.push((key.into(), value.into()));
        self
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Output {
    /// `None` when a signal ended the process.
    pub code: Option<i32>,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

impl Output {
    #[must_use]
    pub const fn success(&self) -> bool {
        matches!(self.code, Some(0))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ProcessError {
    #[error("{program} is not installed or not on PATH")]
    NotFound { program: String },
    #[error("could not run {program}: {reason}")]
    Io { program: String, reason: String },
}

impl ProcessError {
    #[must_use]
    pub const fn kind(&self) -> ErrorKind {
        match self {
            Self::NotFound { .. } => ErrorKind::Unsupported,
            Self::Io { .. } => ErrorKind::Internal,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Exit {
    /// `None` when a signal ended the process.
    pub code: Option<i32>,
    pub stderr: String,
}

/// A running process that speaks lines. Dropping `stdin` closes the child's
/// stdin; dropping `stdout` kills the child.
#[derive(Debug)]
pub struct Child {
    pub stdin: mpsc::Sender<String>,
    pub stdout: mpsc::Receiver<String>,
    pub exit: oneshot::Receiver<Exit>,
}

pub trait ProcessSpawner: Send + Sync {
    /// Runs the command to completion and collects its output.
    fn run(&self, spec: CommandSpec) -> impl Future<Output = Result<Output, ProcessError>> + Send;

    /// Starts a long-lived process. `spec.stdin` is ignored.
    fn spawn(&self, spec: CommandSpec) -> Result<Child, ProcessError>;
}
