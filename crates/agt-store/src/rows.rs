use agt_core::store::{Change, ChangeOp, Entity, StoreError};
use agt_domain::kernel::{ParseError, Seq};
use agt_domain::work::{Attempt, AttemptState, Task};
use agt_domain::workspace::Project;
use rusqlite::Row;

fn parse<T: TryFrom<String, Error = ParseError>>(value: String) -> Result<T, StoreError> {
    T::try_from(value).map_err(|e| StoreError::Corrupt(e.to_string()))
}

pub(crate) const fn state_to_sql(state: AttemptState) -> &'static str {
    match state {
        AttemptState::Running => "running",
        AttemptState::Interrupted => "interrupted",
        AttemptState::Validating => "validating",
        AttemptState::InReview => "in_review",
        AttemptState::Merged => "merged",
        AttemptState::Failed => "failed",
    }
}

fn state_from_sql(value: &str) -> Result<AttemptState, StoreError> {
    Ok(match value {
        "running" => AttemptState::Running,
        "interrupted" => AttemptState::Interrupted,
        "validating" => AttemptState::Validating,
        "in_review" => AttemptState::InReview,
        "merged" => AttemptState::Merged,
        "failed" => AttemptState::Failed,
        other => {
            return Err(StoreError::Corrupt(format!(
                "unknown attempt state {other:?}"
            )));
        }
    })
}

pub(crate) const PROJECT_COLUMNS: &str = "id, name, root, default_branch";

pub(crate) struct ProjectRow(String, String, String, String);

impl ProjectRow {
    pub(crate) fn read(row: &Row<'_>) -> rusqlite::Result<Self> {
        Ok(Self(row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
    }

    pub(crate) fn into_domain(self) -> Result<Project, StoreError> {
        Ok(Project {
            id: parse(self.0)?,
            name: self.1,
            root: parse(self.2)?,
            default_branch: parse(self.3)?,
        })
    }
}

pub(crate) const TASK_COLUMNS: &str = "id, project_id, title, prompt, base, archived";

pub(crate) struct TaskRow(String, String, String, String, String, bool);

impl TaskRow {
    pub(crate) fn read(row: &Row<'_>) -> rusqlite::Result<Self> {
        Ok(Self(
            row.get(0)?,
            row.get(1)?,
            row.get(2)?,
            row.get(3)?,
            row.get(4)?,
            row.get(5)?,
        ))
    }

    pub(crate) fn into_domain(self) -> Result<Task, StoreError> {
        Ok(Task {
            id: parse(self.0)?,
            project: parse(self.1)?,
            title: parse(self.2)?,
            prompt: self.3,
            base: parse(self.4)?,
            archived: self.5,
        })
    }
}

pub(crate) const ATTEMPT_COLUMNS: &str = "id, task_id, provider, worktree, branch, session, state";

pub(crate) struct AttemptRow(String, String, String, String, String, String, String);

impl AttemptRow {
    pub(crate) fn read(row: &Row<'_>) -> rusqlite::Result<Self> {
        Ok(Self(
            row.get(0)?,
            row.get(1)?,
            row.get(2)?,
            row.get(3)?,
            row.get(4)?,
            row.get(5)?,
            row.get(6)?,
        ))
    }

    pub(crate) fn into_domain(self) -> Result<Attempt, StoreError> {
        Ok(Attempt {
            id: parse(self.0)?,
            task: parse(self.1)?,
            provider: parse(self.2)?,
            worktree: parse(self.3)?,
            branch: parse(self.4)?,
            session: parse(self.5)?,
            state: state_from_sql(&self.6)?,
        })
    }
}

pub(crate) struct ChangeRow(i64, String, String, String);

impl ChangeRow {
    pub(crate) fn read(row: &Row<'_>) -> rusqlite::Result<Self> {
        Ok(Self(row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
    }

    pub(crate) fn into_domain(self) -> Result<Change, StoreError> {
        let seq = u64::try_from(self.0)
            .map_err(|_| StoreError::Corrupt(format!("negative seq {}", self.0)))?;
        let entity = match self.1.as_str() {
            "project" => Entity::Project,
            "task" => Entity::Task,
            "attempt" => Entity::Attempt,
            other => return Err(StoreError::Corrupt(format!("unknown entity {other:?}"))),
        };
        let op = match self.3.as_str() {
            "insert" => ChangeOp::Insert,
            "update" => ChangeOp::Update,
            "delete" => ChangeOp::Delete,
            other => return Err(StoreError::Corrupt(format!("unknown op {other:?}"))),
        };
        Ok(Change {
            seq: Seq(seq),
            entity,
            id: self.2,
            op,
        })
    }
}
