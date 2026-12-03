use agt_core::agent::ProviderError;
use agt_core::process::ProcessError;
use agt_core::store::StoreError;
use agt_core::vcs::VcsError;
use agt_domain::kernel::{ErrorKind, ParseError};
use agt_domain::work::WorkError;

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error(transparent)]
    Store(#[from] StoreError),
    #[error(transparent)]
    Vcs(#[from] VcsError),
    #[error(transparent)]
    Provider(#[from] ProviderError),
    #[error(transparent)]
    Process(#[from] ProcessError),
    #[error(transparent)]
    Work(#[from] WorkError),
    #[error(transparent)]
    Parse(#[from] ParseError),
    #[error("{0}")]
    Conflict(String),
    #[error("{0}")]
    NotFound(String),
}

impl AppError {
    #[must_use]
    pub const fn kind(&self) -> ErrorKind {
        match self {
            Self::Store(error) => error.kind(),
            Self::Vcs(error) => error.kind(),
            Self::Provider(error) => error.kind(),
            Self::Process(error) => error.kind(),
            Self::Work(error) => error.kind(),
            Self::Parse(_) => ErrorKind::Invalid,
            Self::Conflict(_) => ErrorKind::Conflict,
            Self::NotFound(_) => ErrorKind::NotFound,
        }
    }
}
