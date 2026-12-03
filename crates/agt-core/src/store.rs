use agt_domain::hosts::HostPath;
use agt_domain::kernel::{ErrorKind, Seq};
use agt_domain::work::{Attempt, AttemptId, AttemptState, Task, TaskId};
use agt_domain::workspace::{Project, ProjectId};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Entity {
    Project,
    Task,
    Attempt,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ChangeOp {
    Insert,
    Update,
    Delete,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    pub seq: Seq,
    pub entity: Entity,
    pub id: String,
    pub op: ChangeOp,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum StoreError {
    #[error("{entity:?} {id} not found")]
    NotFound { entity: Entity, id: String },
    #[error("conflict: {0}")]
    Conflict(String),
    #[error("stored data is corrupt: {0}")]
    Corrupt(String),
    #[error("storage backend failed: {0}")]
    Backend(String),
}

impl StoreError {
    #[must_use]
    pub const fn kind(&self) -> ErrorKind {
        match self {
            Self::NotFound { .. } => ErrorKind::NotFound,
            Self::Conflict(_) => ErrorKind::Conflict,
            Self::Corrupt(_) | Self::Backend(_) => ErrorKind::Internal,
        }
    }
}

pub trait ProjectRepo {
    fn insert_project(&self, project: &Project) -> Result<(), StoreError>;
    fn project(&self, id: &ProjectId) -> Result<Project, StoreError>;
    fn project_by_root(&self, root: &HostPath) -> Result<Option<Project>, StoreError>;
    fn projects(&self) -> Result<Vec<Project>, StoreError>;
}

pub trait TaskRepo {
    fn insert_task(&self, task: &Task) -> Result<(), StoreError>;
    fn task(&self, id: &TaskId) -> Result<Task, StoreError>;
    fn tasks(&self, project: &ProjectId) -> Result<Vec<Task>, StoreError>;
    fn set_task_archived(&self, id: &TaskId, archived: bool) -> Result<(), StoreError>;

    fn insert_attempt(&self, attempt: &Attempt) -> Result<(), StoreError>;
    fn attempt(&self, id: &AttemptId) -> Result<Attempt, StoreError>;
    fn attempts(&self, task: &TaskId) -> Result<Vec<Attempt>, StoreError>;

    /// Compare-and-set: fails with `Conflict` when the stored state is no longer `from`.
    fn transition_attempt(
        &self,
        id: &AttemptId,
        from: AttemptState,
        to: AttemptState,
    ) -> Result<(), StoreError>;
}

pub trait ChangeLog {
    fn changes_since(&self, seq: Seq) -> Result<Vec<Change>, StoreError>;
    fn last_seq(&self) -> Result<Seq, StoreError>;
}

pub trait Store: ProjectRepo + TaskRepo + ChangeLog + Send + Sync {}

impl<T: ProjectRepo + TaskRepo + ChangeLog + Send + Sync> Store for T {}
