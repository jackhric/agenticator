use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::agents::{AgentSessionId, ProviderId};
use crate::forge::{ChangeRequestFacts, ChangeRequestState, CheckSummary, ReviewSummary};
use crate::hosts::HostPath;
use crate::kernel::{ErrorKind, validate_id};
use crate::vcs::BranchName;
use crate::workspace::ProjectId;

const MAX_TITLE_LEN: usize = 200;

crate::newtype! {
    pub struct TaskId,
    validate = validate_id
}

crate::newtype! {
    pub struct AttemptId,
    validate = validate_id
}

crate::newtype! {
    pub struct TaskTitle,
    validate = |s| {
        if s.trim().is_empty() {
            Err("must not be blank".to_owned())
        } else if s.chars().count() > MAX_TITLE_LEN {
            Err(format!("must be at most {MAX_TITLE_LEN} characters"))
        } else if s.chars().any(char::is_control) {
            Err("must be a single line without control characters".to_owned())
        } else {
            Ok(())
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Task {
    pub id: TaskId,
    pub project: ProjectId,
    pub title: TaskTitle,
    pub prompt: String,
    pub base: BranchName,
    pub archived: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Attempt {
    pub id: AttemptId,
    pub task: TaskId,
    pub provider: ProviderId,
    pub worktree: HostPath,
    pub branch: BranchName,
    pub session: AgentSessionId,
    pub state: AttemptState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum AttemptState {
    Running,
    Interrupted,
    Validating,
    InReview,
    Merged,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AttemptTransition {
    TurnFinished,
    ValidationPassed,
    ValidationFailed,
    Approve,
    Reject,
    Interrupt,
    Resume,
    Fail,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum WorkError {
    #[error("an attempt that is {from:?} cannot {on:?}")]
    InvalidTransition {
        from: AttemptState,
        on: AttemptTransition,
    },
}

impl WorkError {
    #[must_use]
    pub const fn kind(&self) -> ErrorKind {
        match self {
            Self::InvalidTransition { .. } => ErrorKind::Conflict,
        }
    }
}

impl AttemptState {
    pub const fn apply(self, on: AttemptTransition) -> Result<Self, WorkError> {
        use AttemptTransition as T;
        match (self, on) {
            (Self::Running, T::TurnFinished) => Ok(Self::Validating),
            (Self::Validating, T::ValidationPassed) => Ok(Self::InReview),
            (Self::InReview, T::Approve) => Ok(Self::Merged),
            (Self::Validating, T::ValidationFailed)
            | (Self::InReview, T::Reject)
            | (Self::Interrupted, T::Resume) => Ok(Self::Running),
            (Self::Running | Self::Validating, T::Interrupt) => Ok(Self::Interrupted),
            (Self::Running | Self::Interrupted | Self::Validating, T::Fail) => Ok(Self::Failed),
            (from, on) => Err(WorkError::InvalidTransition { from, on }),
        }
    }

    #[must_use]
    pub const fn is_terminal(self) -> bool {
        match self {
            Self::Merged | Self::Failed => true,
            Self::Running | Self::Interrupted | Self::Validating | Self::InReview => false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum Column {
    Backlog,
    Building,
    Validating,
    InReview,
    Ready,
    Archived,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TaskFacts {
    pub archived: bool,
    pub attempts: Vec<AttemptState>,
}

/// The column says whose turn it is. Several attempts or change requests can
/// coexist, and the furthest-along one decides.
#[must_use]
pub fn column(task: &TaskFacts, change_requests: &[ChangeRequestFacts]) -> Column {
    if task.archived {
        return Column::Archived;
    }
    let from_change_requests = change_requests
        .iter()
        .copied()
        .filter_map(change_request_column)
        .max();
    let from_attempts = task.attempts.iter().copied().map(attempt_column).max();
    if from_change_requests == Some(Column::Ready) || from_attempts == Some(Column::Ready) {
        return Column::Ready;
    }
    from_change_requests
        .or(from_attempts)
        .unwrap_or(Column::Backlog)
}

const fn attempt_column(state: AttemptState) -> Column {
    match state {
        AttemptState::Running | AttemptState::Interrupted => Column::Building,
        AttemptState::Validating => Column::Validating,
        AttemptState::InReview | AttemptState::Failed => Column::InReview,
        AttemptState::Merged => Column::Ready,
    }
}

const fn change_request_column(cr: ChangeRequestFacts) -> Option<Column> {
    match (cr.state, cr.checks, cr.review) {
        (ChangeRequestState::Closed, _, _) => None,
        (ChangeRequestState::Open, _, ReviewSummary::ChangesRequested) => Some(Column::Building),
        (ChangeRequestState::Open, CheckSummary::Pending | CheckSummary::Failing, _) => {
            Some(Column::Validating)
        }
        (
            ChangeRequestState::Open,
            CheckSummary::None | CheckSummary::Passing,
            ReviewSummary::None,
        ) => Some(Column::InReview),
        (ChangeRequestState::Merged, _, _)
        | (
            ChangeRequestState::Open,
            CheckSummary::None | CheckSummary::Passing,
            ReviewSummary::Approved,
        ) => Some(Column::Ready),
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use proptest::sample::select;

    use super::*;

    const STATES: [AttemptState; 6] = [
        AttemptState::Running,
        AttemptState::Interrupted,
        AttemptState::Validating,
        AttemptState::InReview,
        AttemptState::Merged,
        AttemptState::Failed,
    ];
    const TRANSITIONS: [AttemptTransition; 8] = [
        AttemptTransition::TurnFinished,
        AttemptTransition::ValidationPassed,
        AttemptTransition::ValidationFailed,
        AttemptTransition::Approve,
        AttemptTransition::Reject,
        AttemptTransition::Interrupt,
        AttemptTransition::Resume,
        AttemptTransition::Fail,
    ];

    fn cr(
        state: ChangeRequestState,
        checks: CheckSummary,
        review: ReviewSummary,
    ) -> ChangeRequestFacts {
        ChangeRequestFacts {
            state,
            checks,
            review,
        }
    }

    fn facts(attempts: &[AttemptState]) -> TaskFacts {
        TaskFacts {
            archived: false,
            attempts: attempts.to_vec(),
        }
    }

    #[test]
    fn allowed_transitions_are_exactly_these() {
        use AttemptState as S;
        use AttemptTransition as T;
        let allowed = [
            (S::Running, T::TurnFinished, S::Validating),
            (S::Running, T::Interrupt, S::Interrupted),
            (S::Running, T::Fail, S::Failed),
            (S::Interrupted, T::Resume, S::Running),
            (S::Interrupted, T::Fail, S::Failed),
            (S::Validating, T::ValidationPassed, S::InReview),
            (S::Validating, T::ValidationFailed, S::Running),
            (S::Validating, T::Interrupt, S::Interrupted),
            (S::Validating, T::Fail, S::Failed),
            (S::InReview, T::Approve, S::Merged),
            (S::InReview, T::Reject, S::Running),
        ];
        for from in STATES {
            for on in TRANSITIONS {
                let expected = allowed
                    .iter()
                    .find(|(f, t, _)| *f == from && *t == on)
                    .map(|(_, _, to)| *to);
                if let Some(to) = expected {
                    assert_eq!(from.apply(on), Ok(to), "{from:?} {on:?}");
                } else {
                    let err = from.apply(on).unwrap_err();
                    assert_eq!(err, WorkError::InvalidTransition { from, on });
                    assert_eq!(err.kind(), ErrorKind::Conflict);
                }
            }
        }
    }

    #[test]
    fn terminal_states_accept_no_transition() {
        for from in STATES.into_iter().filter(|s| s.is_terminal()) {
            for on in TRANSITIONS {
                assert!(from.apply(on).is_err(), "{from:?} {on:?}");
            }
        }
    }

    #[test]
    fn column_table() {
        use AttemptState as S;
        use ChangeRequestState::{Closed, Merged, Open};
        use CheckSummary as C;
        use ReviewSummary as R;
        let cases: &[(&[AttemptState], &[ChangeRequestFacts], Column)] = &[
            (&[], &[], Column::Backlog),
            (&[S::Running], &[], Column::Building),
            (&[S::Interrupted], &[], Column::Building),
            (&[S::Validating], &[], Column::Validating),
            (&[S::InReview], &[], Column::InReview),
            (&[S::Failed], &[], Column::InReview),
            (&[S::Merged], &[], Column::Ready),
            (&[S::Failed, S::Running], &[], Column::InReview),
            (&[S::Running, S::Validating], &[], Column::Validating),
            (&[S::Running, S::Merged], &[], Column::Ready),
            (
                &[S::InReview],
                &[cr(Open, C::Pending, R::None)],
                Column::Validating,
            ),
            (
                &[S::InReview],
                &[cr(Open, C::Failing, R::Approved)],
                Column::Validating,
            ),
            (
                &[S::InReview],
                &[cr(Open, C::Passing, R::None)],
                Column::InReview,
            ),
            (
                &[S::InReview],
                &[cr(Open, C::None, R::None)],
                Column::InReview,
            ),
            (
                &[S::InReview],
                &[cr(Open, C::Passing, R::Approved)],
                Column::Ready,
            ),
            (
                &[S::Running],
                &[cr(Open, C::Passing, R::ChangesRequested)],
                Column::Building,
            ),
            (
                &[S::Running],
                &[cr(Merged, C::Failing, R::None)],
                Column::Ready,
            ),
            (
                &[S::Running],
                &[cr(Closed, C::Passing, R::Approved)],
                Column::Building,
            ),
            (&[], &[cr(Closed, C::None, R::None)], Column::Backlog),
        ];
        for (attempts, crs, expected) in cases {
            assert_eq!(
                column(&facts(attempts), crs),
                *expected,
                "{attempts:?} {crs:?}"
            );
        }
    }

    #[test]
    fn titles_are_single_line_and_bounded() {
        assert!(TaskTitle::try_from("Fix login").is_ok());
        assert!(TaskTitle::try_from("  ").is_err());
        assert!(TaskTitle::try_from("a\nb").is_err());
        assert!(TaskTitle::try_from("x".repeat(201)).is_err());
        assert!(TaskTitle::try_from("é".repeat(200)).is_ok());
    }

    fn any_cr() -> impl Strategy<Value = ChangeRequestFacts> {
        (
            select(vec![
                ChangeRequestState::Open,
                ChangeRequestState::Merged,
                ChangeRequestState::Closed,
            ]),
            select(vec![
                CheckSummary::None,
                CheckSummary::Pending,
                CheckSummary::Passing,
                CheckSummary::Failing,
            ]),
            select(vec![
                ReviewSummary::None,
                ReviewSummary::ChangesRequested,
                ReviewSummary::Approved,
            ]),
        )
            .prop_map(|(state, checks, review)| ChangeRequestFacts {
                state,
                checks,
                review,
            })
    }

    fn any_attempts() -> impl Strategy<Value = Vec<AttemptState>> {
        prop::collection::vec(select(STATES.to_vec()), 0..4)
    }

    proptest! {
        #[test]
        fn archived_wins(attempts in any_attempts(), crs in prop::collection::vec(any_cr(), 0..4)) {
            let task = TaskFacts { archived: true, attempts };
            prop_assert_eq!(column(&task, &crs), Column::Archived);
        }

        #[test]
        fn merged_change_request_is_always_ready(
            attempts in any_attempts(),
            mut crs in prop::collection::vec(any_cr(), 0..4),
        ) {
            crs.push(cr(ChangeRequestState::Merged, CheckSummary::None, ReviewSummary::None));
            prop_assert_eq!(column(&facts(&attempts), &crs), Column::Ready);
        }

        #[test]
        fn nothing_merged_and_no_change_request_is_never_ready(attempts in any_attempts()) {
            prop_assume!(!attempts.contains(&AttemptState::Merged));
            prop_assert_ne!(column(&facts(&attempts), &[]), Column::Ready);
        }

        #[test]
        fn order_does_not_matter(
            attempts in any_attempts(),
            crs in prop::collection::vec(any_cr(), 0..4),
        ) {
            let forward = column(&facts(&attempts), &crs);
            let attempts_rev: Vec<_> = attempts.iter().rev().copied().collect();
            let crs_rev: Vec<_> = crs.iter().rev().copied().collect();
            prop_assert_eq!(column(&facts(&attempts_rev), &crs_rev), forward);
        }
    }
}
