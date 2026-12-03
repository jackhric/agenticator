use agt_core::agent::AgentProvider;
use agt_core::store::TaskRepo;
use agt_core::vcs::Vcs;
use agt_domain::agents::{AgentEvent, Decision, PermissionRequest, TurnOutcome};
use agt_domain::work::{AttemptId, AttemptState, AttemptTransition};
use agt_protocol::events::Event;
use tokio::sync::mpsc;

use crate::app::App;
use crate::error::AppError;
use crate::policy::allows_without_asking;
use crate::validate::{Validation, validate};

impl<P: AgentProvider + 'static> App<P> {
    /// Follows one agent run to its end: records the transcript, settles
    /// permission requests and moves the attempt through its states.
    pub(crate) async fn supervise(self, id: AttemptId, mut events: mpsc::Receiver<AgentEvent>) {
        while let Some(event) = events.recv().await {
            self.record(&id, event.clone());
            if let Err(error) = self.react(&id, event).await {
                let text = format!("Agenticator: {error}");
                self.record(&id, AgentEvent::Message { text });
            }
        }
        self.release(&id);
    }

    fn record(&self, id: &AttemptId, event: AgentEvent) {
        self.live()
            .entry(id.clone())
            .or_default()
            .transcript
            .push(event.clone());
        self.emit(Event::Agent {
            attempt: id.clone(),
            event,
        });
    }

    async fn react(&self, id: &AttemptId, event: AgentEvent) -> Result<(), AppError> {
        match event {
            AgentEvent::PermissionRequested(request) => self.settle(id, request).await,
            AgentEvent::TurnFinished {
                outcome: TurnOutcome::Completed,
                ..
            } => self.finish_turn(id).await,
            AgentEvent::TurnFinished {
                outcome: TurnOutcome::Aborted | TurnOutcome::Failed,
                ..
            }
            | AgentEvent::Exited { .. } => {
                self.fail_if_working(id)?;
                Ok(())
            }
            AgentEvent::SessionStarted { .. }
            | AgentEvent::Message { .. }
            | AgentEvent::ToolUse { .. }
            | AgentEvent::ToolResult { .. }
            | AgentEvent::Usage { .. } => Ok(()),
        }
    }

    async fn settle(&self, id: &AttemptId, request: PermissionRequest) -> Result<(), AppError> {
        let attempt = self.inner.store.attempt(id)?;
        if allows_without_asking(&request, &attempt.worktree) {
            if let Some(handle) = self.handle(id) {
                handle.answer(request.request, Decision::Allow).await?;
            }
            return Ok(());
        }
        self.live()
            .entry(id.clone())
            .or_default()
            .pending
            .push(request.clone());
        self.emit(Event::PermissionRequested {
            attempt: id.clone(),
            request,
        });
        Ok(())
    }

    /// An agent that stops while its attempt is still being worked on has failed it.
    fn fail_if_working(&self, id: &AttemptId) -> Result<(), AppError> {
        let state = self.inner.store.attempt(id)?.state;
        match state {
            AttemptState::Running | AttemptState::Validating => {
                self.transition(id, AttemptTransition::Fail)?;
            }
            AttemptState::Interrupted
            | AttemptState::InReview
            | AttemptState::Merged
            | AttemptState::Failed => {}
        }
        Ok(())
    }

    /// The agent says it is done: commit its work and validate it.
    async fn finish_turn(&self, id: &AttemptId) -> Result<(), AppError> {
        let attempt = self.inner.store.attempt(id)?;
        if attempt.state != AttemptState::Running {
            return Ok(());
        }
        self.transition(id, AttemptTransition::TurnFinished)?;
        let task = self.inner.store.task(&attempt.task)?;

        let checked = async {
            self.inner
                .vcs
                .commit_all(&attempt.worktree, task.title.as_str())
                .await?;
            Ok::<_, AppError>(validate(&self.inner.spawner, &attempt.worktree).await?)
        }
        .await;
        match checked {
            Ok(Validation::Passed | Validation::Skipped) => {
                self.transition(id, AttemptTransition::ValidationPassed)?;
            }
            Ok(Validation::Failed { output }) => {
                self.transition(id, AttemptTransition::ValidationFailed)?;
                if let Some(handle) = self.handle(id) {
                    let feedback = format!(
                        "Validation failed. Fix the problem, then stop again so it can be re-checked.\n\n{output}"
                    );
                    handle.send(feedback).await?;
                }
            }
            Err(error) => {
                self.transition(id, AttemptTransition::Fail)?;
                return Err(error);
            }
        }
        Ok(())
    }
}
