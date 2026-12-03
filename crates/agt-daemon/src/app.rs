use std::collections::HashMap;
use std::fmt;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};

use agt_core::agent::{AgentHandle, AgentProvider, AgentRun, SessionSpec};
use agt_core::broadcast::{Broadcaster, Subscription};
use agt_core::ids::IdGen;
use agt_core::store::{Change, ChangeLog, ChangeOp, Entity, ProjectRepo, TaskRepo};
use agt_core::vcs::Vcs;
use agt_domain::agents::{
    AgentEvent, AgentSessionId, Decision, PermissionRequest, PermissionRequestId,
};
use agt_domain::hosts::HostPath;
use agt_domain::kernel::Seq;
use agt_domain::vcs::BranchName;
use agt_domain::work::{
    Attempt, AttemptId, AttemptState, AttemptTransition, Task, TaskId, TaskTitle,
};
use agt_domain::workspace::{Project, ProjectId};
use agt_host::TokioSpawner;
use agt_protocol::board::{BoardSnapshot, Card};
use agt_protocol::events::{Event, EventEnvelope};
use agt_protocol::methods::AttemptDetail;
use agt_store::SqliteStore;
use agt_vcs_git::GitVcs;
use tokio::sync::broadcast;

use crate::error::AppError;
use crate::naming::branch_for;

const EVENT_BUFFER: usize = 1024;
const RESUME_PROMPT: &str =
    "Agenticator was restarted while you were working. Continue where you left off.";
const SYSTEM_PROMPT: &str = "You are working in a git worktree that Agenticator manages. \
Change files in this directory only. Do not push, and do not switch branches. \
When the work is done, stop: Agenticator validates and commits it.";

#[derive(Debug, Clone)]
pub struct Config {
    /// Each attempt gets a worktree in a directory of its own under this one.
    pub worktrees: HostPath,
}

/// The daemon's use cases. Cheap to clone; every clone is the same daemon.
pub struct App<P> {
    pub(crate) inner: Arc<Inner<P>>,
}

impl<P> fmt::Debug for App<P> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("App").finish_non_exhaustive()
    }
}

impl<P> Clone for App<P> {
    fn clone(&self) -> Self {
        Self {
            inner: Arc::clone(&self.inner),
        }
    }
}

pub(crate) struct Inner<P> {
    pub(crate) store: SqliteStore,
    pub(crate) vcs: GitVcs<TokioSpawner>,
    pub(crate) spawner: TokioSpawner,
    provider: P,
    ids: Box<dyn IdGen>,
    config: Config,
    bus: Broadcaster,
    events: broadcast::Sender<EventEnvelope>,
    live: Mutex<HashMap<AttemptId, Live>>,
}

/// What the daemon keeps in memory about an attempt. It is lost on restart.
#[derive(Default)]
pub(crate) struct Live {
    /// The only long-lived handle: dropping it lets the agent process exit.
    pub(crate) handle: Option<AgentHandle>,
    pub(crate) transcript: Vec<AgentEvent>,
    pub(crate) pending: Vec<PermissionRequest>,
}

impl<P: AgentProvider + 'static> App<P> {
    /// Must be called inside a tokio runtime.
    pub fn new(
        store: SqliteStore,
        provider: P,
        ids: Box<dyn IdGen>,
        config: Config,
    ) -> Result<Self, AppError> {
        let start = store.last_seq()?;
        let bus = Broadcaster::new(EVENT_BUFFER, start);
        let (events, _) = broadcast::channel(EVENT_BUFFER);
        let subscription = bus.subscribe(&store, start)?;
        let inner = Arc::new(Inner {
            store,
            vcs: GitVcs::new(TokioSpawner),
            spawner: TokioSpawner,
            provider,
            ids,
            config,
            bus,
            events,
            live: Mutex::default(),
        });
        tokio::spawn(forward_changes(Arc::downgrade(&inner), subscription));
        Ok(Self { inner })
    }

    #[must_use]
    pub fn subscribe(&self) -> broadcast::Receiver<EventEnvelope> {
        self.inner.events.subscribe()
    }

    /// Marks attempts a previous daemon left mid-flight as interrupted.
    pub fn recover(&self) -> Result<usize, AppError> {
        let store = &self.inner.store;
        let mut interrupted = 0;
        for project in store.projects()? {
            for task in store.tasks(&project.id)? {
                for attempt in store.attempts(&task.id)? {
                    if let Ok(next) = attempt.state.apply(AttemptTransition::Interrupt) {
                        store.transition_attempt(&attempt.id, attempt.state, next)?;
                        interrupted += 1;
                    }
                }
            }
        }
        self.changed();
        Ok(interrupted)
    }

    pub async fn project_open(&self, dir: &HostPath) -> Result<Project, AppError> {
        let repo = self.inner.vcs.discover(dir).await?;
        if let Some(existing) = self.inner.store.project_by_root(&repo.root)? {
            return Ok(existing);
        }
        let name = Path::new(repo.root.as_str()).file_name().map_or_else(
            || repo.root.to_string(),
            |name| name.to_string_lossy().into_owned(),
        );
        let project = Project {
            id: ProjectId::try_from(self.inner.ids.next_id())?,
            name,
            default_branch: repo.current_branch.ok_or_else(|| {
                AppError::Conflict(format!(
                    "{} has a detached HEAD; check out a branch first",
                    repo.root
                ))
            })?,
            root: repo.root,
        };
        self.inner.store.insert_project(&project)?;
        self.changed();
        Ok(project)
    }

    pub fn projects(&self) -> Result<Vec<Project>, AppError> {
        Ok(self.inner.store.projects()?)
    }

    pub fn task_create(
        &self,
        project: &ProjectId,
        title: TaskTitle,
        prompt: String,
        base: Option<BranchName>,
    ) -> Result<Task, AppError> {
        let project = self.inner.store.project(project)?;
        let task = Task {
            id: TaskId::try_from(self.inner.ids.next_id())?,
            project: project.id,
            title,
            prompt,
            base: base.unwrap_or(project.default_branch),
            archived: false,
        };
        self.inner.store.insert_task(&task)?;
        self.changed();
        Ok(task)
    }

    pub async fn task_start(&self, task: &TaskId) -> Result<Attempt, AppError> {
        let store = &self.inner.store;
        let task = store.task(task)?;
        let project = store.project(&task.project)?;
        if let Some(active) = store
            .attempts(&task.id)?
            .into_iter()
            .find(|a| !a.state.is_terminal())
        {
            return Err(AppError::Conflict(format!(
                "task {} already has attempt {} in progress",
                task.id, active.id
            )));
        }

        let id = AttemptId::try_from(self.inner.ids.next_id())?;
        let worktree = Path::new(self.inner.config.worktrees.as_str()).join(id.as_str());
        let attempt = Attempt {
            branch: branch_for(&task.title, &id)?,
            worktree: HostPath::try_from(worktree.to_string_lossy().into_owned())?,
            session: AgentSessionId::try_from(self.inner.ids.next_id())?,
            provider: self.inner.provider.id(),
            task: task.id.clone(),
            state: AttemptState::Running,
            id,
        };
        self.inner
            .vcs
            .add_worktree(
                &project.root,
                &attempt.worktree,
                &attempt.branch,
                &task.base,
            )
            .await?;
        store.insert_attempt(&attempt)?;
        self.changed();

        let run = self.inner.provider.start(session_spec(&attempt))?;
        self.attach(&attempt.id, run).send(task.prompt).await?;
        Ok(attempt)
    }

    pub async fn attempt_get(&self, id: &AttemptId) -> Result<AttemptDetail, AppError> {
        let attempt = self.inner.store.attempt(id)?;
        let task = self.inner.store.task(&attempt.task)?;
        let diff = if Path::new(attempt.worktree.as_str()).exists() {
            self.inner.vcs.diff(&attempt.worktree, &task.base).await?
        } else {
            String::new()
        };
        let (transcript, pending_permissions) = {
            let live = self.live();
            live.get(id)
                .map_or_default(|live| (live.transcript.clone(), live.pending.clone()))
        };
        Ok(AttemptDetail {
            attempt,
            transcript,
            pending_permissions,
            diff,
        })
    }

    /// Merges the attempt's branch into the task's base and removes the worktree.
    pub async fn attempt_approve(&self, id: &AttemptId) -> Result<Attempt, AppError> {
        let store = &self.inner.store;
        let attempt = store.attempt(id)?;
        let merged = attempt.state.apply(AttemptTransition::Approve)?;
        let task = store.task(&attempt.task)?;
        let project = store.project(&task.project)?;

        let message = format!("Merge {}: {}", attempt.branch, task.title);
        self.inner
            .vcs
            .merge(&project.root, &attempt.branch, &task.base, &message)
            .await?;
        store.transition_attempt(id, attempt.state, merged)?;
        self.changed();

        self.release(id);
        self.inner
            .vcs
            .remove_worktree(&project.root, &attempt.worktree, id)
            .await?;
        Ok(store.attempt(id)?)
    }

    /// Sends the attempt back to the agent with the reviewer's feedback.
    pub async fn attempt_reject(
        &self,
        id: &AttemptId,
        feedback: String,
    ) -> Result<Attempt, AppError> {
        let attempt = self.transition(id, AttemptTransition::Reject)?;
        self.handle_or_resume(&attempt)?.send(feedback).await?;
        Ok(attempt)
    }

    /// Continues an interrupted attempt in the provider's stored session.
    pub async fn attempt_resume(&self, id: &AttemptId) -> Result<Attempt, AppError> {
        let attempt = self.transition(id, AttemptTransition::Resume)?;
        self.handle_or_resume(&attempt)?.send(RESUME_PROMPT).await?;
        Ok(attempt)
    }

    pub async fn permission_answer(
        &self,
        request: &PermissionRequestId,
        decision: Decision,
    ) -> Result<(), AppError> {
        let handle = {
            let mut live = self.live();
            live.values_mut().find_map(|live| {
                let index = live.pending.iter().position(|p| &p.request == request)?;
                live.pending.remove(index);
                live.handle.clone()
            })
        };
        let handle = handle.ok_or_else(|| {
            AppError::NotFound(format!("no pending permission request {request}"))
        })?;
        Ok(handle.answer(request.clone(), decision).await?)
    }

    pub fn board(&self, project: &ProjectId) -> Result<BoardSnapshot, AppError> {
        let store = &self.inner.store;
        let seq = store.last_seq()?;
        let cards = store
            .tasks(&store.project(project)?.id)?
            .into_iter()
            .map(|task| {
                let attempts = store.attempts(&task.id)?;
                Ok(Card::derive(task, attempts))
            })
            .collect::<Result<_, AppError>>()?;
        Ok(BoardSnapshot { seq, cards })
    }

    pub(crate) fn live(&self) -> MutexGuard<'_, HashMap<AttemptId, Live>> {
        self.inner
            .live
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// Publishes what the last writes put in the change log.
    pub(crate) fn changed(&self) {
        let _store_failed = self.inner.bus.pump(&self.inner.store);
    }

    pub(crate) fn emit(&self, event: Event) {
        let seq = self.inner.store.last_seq().unwrap_or_default();
        let _no_subscribers = self.inner.events.send(EventEnvelope { seq, event });
    }

    pub(crate) fn transition(
        &self,
        id: &AttemptId,
        on: AttemptTransition,
    ) -> Result<Attempt, AppError> {
        let store = &self.inner.store;
        let attempt = store.attempt(id)?;
        let next = attempt.state.apply(on)?;
        store.transition_attempt(id, attempt.state, next)?;
        self.changed();
        Ok(Attempt {
            state: next,
            ..attempt
        })
    }

    /// Drops the daemon's handle so the agent process can exit.
    pub(crate) fn release(&self, id: &AttemptId) {
        if let Some(live) = self.live().get_mut(id) {
            live.handle = None;
            live.pending.clear();
        }
    }

    pub(crate) fn handle(&self, id: &AttemptId) -> Option<AgentHandle> {
        self.live().get(id).and_then(|live| live.handle.clone())
    }

    fn handle_or_resume(&self, attempt: &Attempt) -> Result<AgentHandle, AppError> {
        if let Some(handle) = self.handle(&attempt.id) {
            return Ok(handle);
        }
        let run = self.inner.provider.resume(session_spec(attempt))?;
        Ok(self.attach(&attempt.id, run))
    }

    fn attach(&self, id: &AttemptId, run: AgentRun) -> AgentHandle {
        let (events, handle) = run.into_parts();
        self.live().entry(id.clone()).or_default().handle = Some(handle.clone());
        tokio::spawn(self.clone().supervise(id.clone(), events));
        handle
    }
}

fn session_spec(attempt: &Attempt) -> SessionSpec {
    SessionSpec {
        cwd: attempt.worktree.clone(),
        session: attempt.session.clone(),
        model: None,
        append_system_prompt: Some(SYSTEM_PROMPT.to_owned()),
    }
}

impl<P> Inner<P> {
    fn card_for(&self, change: &Change) -> Option<(ProjectId, Card)> {
        if change.op == ChangeOp::Delete {
            return None;
        }
        let task = match change.entity {
            Entity::Project => return None,
            Entity::Task => TaskId::try_from(change.id.clone()).ok()?,
            Entity::Attempt => {
                let attempt = AttemptId::try_from(change.id.clone()).ok()?;
                self.store.attempt(&attempt).ok()?.task
            }
        };
        let task = self.store.task(&task).ok()?;
        let attempts = self.store.attempts(&task.id).ok()?;
        Some((task.project.clone(), Card::derive(task, attempts)))
    }
}

/// Turns change-log rows into `CardChanged` events until the daemon is dropped.
async fn forward_changes<P>(inner: Weak<Inner<P>>, mut subscription: Subscription) {
    let mut resume_from: Option<Seq> = None;
    loop {
        if let Some(since) = resume_from.take() {
            let Some(inner) = inner.upgrade() else { return };
            let Ok(resubscribed) = inner.bus.subscribe(&inner.store, since) else {
                return;
            };
            subscription = resubscribed;
        }
        match subscription.next().await {
            Some(Ok(change)) => {
                let Some(inner) = inner.upgrade() else { return };
                if let Some((project, card)) = inner.card_for(&change) {
                    let event = Event::CardChanged { project, card };
                    let _no_subscribers = inner.events.send(EventEnvelope {
                        seq: change.seq,
                        event,
                    });
                }
            }
            Some(Err(lagged)) => resume_from = Some(lagged.resume_from),
            None => return,
        }
    }
}
