use std::path::Path;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use agt_core::store::{Change, ChangeLog, Entity, ProjectRepo, StoreError, TaskRepo};
use agt_domain::hosts::HostPath;
use agt_domain::kernel::Seq;
use agt_domain::work::{Attempt, AttemptId, AttemptState, Task, TaskId};
use agt_domain::workspace::{Project, ProjectId};
use rusqlite::{Connection, ErrorCode, OptionalExtension, Params, Row, params};

use crate::migrations::{latest_version, migrate, schema_version};
use crate::rows::{
    ATTEMPT_COLUMNS, AttemptRow, ChangeRow, PROJECT_COLUMNS, ProjectRow, TASK_COLUMNS, TaskRow,
    state_to_sql,
};

#[derive(Debug)]
pub struct SqliteStore {
    conn: Mutex<Connection>,
}

#[expect(clippy::needless_pass_by_value, reason = "passed to map_err")]
fn backend(error: rusqlite::Error) -> StoreError {
    if let rusqlite::Error::SqliteFailure(failure, _) = &error
        && failure.code == ErrorCode::ConstraintViolation
    {
        StoreError::Conflict(error.to_string())
    } else {
        StoreError::Backend(error.to_string())
    }
}

fn not_found(entity: Entity, id: &str) -> StoreError {
    StoreError::NotFound {
        entity,
        id: id.to_owned(),
    }
}

impl SqliteStore {
    pub fn open(path: &Path) -> Result<Self, StoreError> {
        let conn = Connection::open(path).map_err(backend)?;
        conn.pragma_update(None, "journal_mode", "WAL")
            .map_err(backend)?;
        Self::prepare(conn)
    }

    pub fn open_in_memory() -> Result<Self, StoreError> {
        Self::prepare(Connection::open_in_memory().map_err(backend)?)
    }

    fn prepare(mut conn: Connection) -> Result<Self, StoreError> {
        conn.busy_timeout(Duration::from_secs(5)).map_err(backend)?;
        conn.pragma_update(None, "foreign_keys", true)
            .map_err(backend)?;
        let version = schema_version(&conn).map_err(backend)?;
        if version > latest_version() {
            return Err(StoreError::Backend(format!(
                "database schema {version} is newer than this build supports ({})",
                latest_version()
            )));
        }
        migrate(&mut conn).map_err(backend)?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    fn conn(&self) -> MutexGuard<'_, Connection> {
        self.conn.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn one<R>(
        &self,
        sql: &str,
        key: &str,
        read: fn(&Row<'_>) -> rusqlite::Result<R>,
    ) -> Result<Option<R>, StoreError> {
        self.conn()
            .query_row(sql, [key], read)
            .optional()
            .map_err(backend)
    }

    fn many<P: Params, R>(
        &self,
        sql: &str,
        params: P,
        read: fn(&Row<'_>) -> rusqlite::Result<R>,
    ) -> Result<Vec<R>, StoreError> {
        let conn = self.conn();
        let mut statement = conn.prepare(sql).map_err(backend)?;
        let rows = statement
            .query_map(params, read)
            .and_then(Iterator::collect::<rusqlite::Result<Vec<_>>>);
        drop(statement);
        drop(conn);
        rows.map_err(backend)
    }
}

impl ProjectRepo for SqliteStore {
    fn insert_project(&self, project: &Project) -> Result<(), StoreError> {
        self.conn()
            .execute(
                "INSERT INTO projects (id, name, root, default_branch) VALUES (?1, ?2, ?3, ?4)",
                params![
                    project.id.as_str(),
                    project.name,
                    project.root.as_str(),
                    project.default_branch.as_str()
                ],
            )
            .map_err(backend)?;
        Ok(())
    }

    fn project(&self, id: &ProjectId) -> Result<Project, StoreError> {
        let sql = format!("SELECT {PROJECT_COLUMNS} FROM projects WHERE id = ?1");
        self.one(&sql, id.as_str(), ProjectRow::read)?
            .ok_or_else(|| not_found(Entity::Project, id.as_str()))?
            .into_domain()
    }

    fn project_by_root(&self, root: &HostPath) -> Result<Option<Project>, StoreError> {
        let sql = format!("SELECT {PROJECT_COLUMNS} FROM projects WHERE root = ?1");
        self.one(&sql, root.as_str(), ProjectRow::read)?
            .map(ProjectRow::into_domain)
            .transpose()
    }

    fn projects(&self) -> Result<Vec<Project>, StoreError> {
        let sql = format!("SELECT {PROJECT_COLUMNS} FROM projects ORDER BY rowid");
        self.many(&sql, [], ProjectRow::read)?
            .into_iter()
            .map(ProjectRow::into_domain)
            .collect()
    }
}

impl TaskRepo for SqliteStore {
    fn insert_task(&self, task: &Task) -> Result<(), StoreError> {
        self.conn()
            .execute(
                "INSERT INTO tasks (id, project_id, title, prompt, base, archived) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    task.id.as_str(),
                    task.project.as_str(),
                    task.title.as_str(),
                    task.prompt,
                    task.base.as_str(),
                    task.archived
                ],
            )
            .map_err(backend)?;
        Ok(())
    }

    fn task(&self, id: &TaskId) -> Result<Task, StoreError> {
        let sql = format!("SELECT {TASK_COLUMNS} FROM tasks WHERE id = ?1");
        self.one(&sql, id.as_str(), TaskRow::read)?
            .ok_or_else(|| not_found(Entity::Task, id.as_str()))?
            .into_domain()
    }

    fn tasks(&self, project: &ProjectId) -> Result<Vec<Task>, StoreError> {
        let sql = format!("SELECT {TASK_COLUMNS} FROM tasks WHERE project_id = ?1 ORDER BY rowid");
        self.many(&sql, [project.as_str()], TaskRow::read)?
            .into_iter()
            .map(TaskRow::into_domain)
            .collect()
    }

    fn set_task_archived(&self, id: &TaskId, archived: bool) -> Result<(), StoreError> {
        let changed = self
            .conn()
            .execute(
                "UPDATE tasks SET archived = ?2 WHERE id = ?1",
                params![id.as_str(), archived],
            )
            .map_err(backend)?;
        if changed == 0 {
            return Err(not_found(Entity::Task, id.as_str()));
        }
        Ok(())
    }

    fn insert_attempt(&self, attempt: &Attempt) -> Result<(), StoreError> {
        self.conn()
            .execute(
                "INSERT INTO attempts (id, task_id, provider, worktree, branch, session, state) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    attempt.id.as_str(),
                    attempt.task.as_str(),
                    attempt.provider.as_str(),
                    attempt.worktree.as_str(),
                    attempt.branch.as_str(),
                    attempt.session.as_str(),
                    state_to_sql(attempt.state)
                ],
            )
            .map_err(backend)?;
        Ok(())
    }

    fn attempt(&self, id: &AttemptId) -> Result<Attempt, StoreError> {
        let sql = format!("SELECT {ATTEMPT_COLUMNS} FROM attempts WHERE id = ?1");
        self.one(&sql, id.as_str(), AttemptRow::read)?
            .ok_or_else(|| not_found(Entity::Attempt, id.as_str()))?
            .into_domain()
    }

    fn attempts(&self, task: &TaskId) -> Result<Vec<Attempt>, StoreError> {
        let sql =
            format!("SELECT {ATTEMPT_COLUMNS} FROM attempts WHERE task_id = ?1 ORDER BY rowid");
        self.many(&sql, [task.as_str()], AttemptRow::read)?
            .into_iter()
            .map(AttemptRow::into_domain)
            .collect()
    }

    fn transition_attempt(
        &self,
        id: &AttemptId,
        from: AttemptState,
        to: AttemptState,
    ) -> Result<(), StoreError> {
        let changed = self
            .conn()
            .execute(
                "UPDATE attempts SET state = ?3 WHERE id = ?1 AND state = ?2",
                params![id.as_str(), state_to_sql(from), state_to_sql(to)],
            )
            .map_err(backend)?;
        if changed == 1 {
            return Ok(());
        }
        let current = self.attempt(id)?.state;
        Err(StoreError::Conflict(format!(
            "attempt {id} is {current:?}, expected {from:?}"
        )))
    }
}

impl ChangeLog for SqliteStore {
    fn changes_since(&self, seq: Seq) -> Result<Vec<Change>, StoreError> {
        let after = i64::try_from(seq.0)
            .map_err(|_| StoreError::Backend(format!("seq {} out of range", seq.0)))?;
        let sql = "SELECT seq, entity, entity_id, op FROM change_log WHERE seq > ?1 ORDER BY seq";
        self.many(sql, [after], ChangeRow::read)?
            .into_iter()
            .map(ChangeRow::into_domain)
            .collect()
    }

    fn last_seq(&self) -> Result<Seq, StoreError> {
        let last: i64 = self
            .conn()
            .query_row("SELECT COALESCE(MAX(seq), 0) FROM change_log", [], |row| {
                row.get(0)
            })
            .map_err(backend)?;
        u64::try_from(last)
            .map(Seq)
            .map_err(|_| StoreError::Corrupt(format!("negative seq {last}")))
    }
}
