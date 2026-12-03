use agt_domain::hosts::HostPath;
use agt_domain::kernel::ErrorKind;
use agt_domain::vcs::{BranchName, CommitSha, RepoRelPath};
use agt_domain::work::AttemptId;

use crate::process::ProcessError;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum VcsError {
    #[error("{0} is not inside a git repository")]
    NotARepository(HostPath),
    #[error("merge of {branch} into {into} conflicts in {} file(s)", files.len())]
    MergeConflict {
        branch: BranchName,
        into: BranchName,
        files: Vec<RepoRelPath>,
    },
    #[error("{expected} must be checked out in {repo} to merge into it, but {actual} is")]
    BaseNotCheckedOut {
        repo: HostPath,
        expected: BranchName,
        actual: String,
    },
    #[error("{repo} has uncommitted changes")]
    DirtyWorkTree { repo: HostPath },
    #[error("git {command} failed: {stderr}")]
    Git { command: String, stderr: String },
    #[error("unexpected git output for {command}: {detail}")]
    UnexpectedOutput { command: String, detail: String },
    #[error(transparent)]
    Process(#[from] ProcessError),
}

impl VcsError {
    #[must_use]
    pub const fn kind(&self) -> ErrorKind {
        match self {
            Self::NotARepository(_) => ErrorKind::Invalid,
            Self::MergeConflict { .. }
            | Self::BaseNotCheckedOut { .. }
            | Self::DirtyWorkTree { .. } => ErrorKind::Conflict,
            Self::Git { .. } | Self::UnexpectedOutput { .. } => ErrorKind::Internal,
            Self::Process(error) => error.kind(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepoInfo {
    pub root: HostPath,
    /// `None` on a detached HEAD.
    pub current_branch: Option<BranchName>,
}

pub trait Vcs: Send + Sync {
    /// Resolves any directory inside a repository to that repository.
    fn discover(&self, dir: &HostPath) -> impl Future<Output = Result<RepoInfo, VcsError>> + Send;

    /// Creates `branch` from `base` and checks it out in a new worktree at `path`.
    fn add_worktree(
        &self,
        repo: &HostPath,
        path: &HostPath,
        branch: &BranchName,
        base: &BranchName,
    ) -> impl Future<Output = Result<(), VcsError>> + Send;

    /// Removes the worktree. Uncommitted work is first saved as a commit at
    /// `refs/agt/preserved/<attempt>`, whose id is returned.
    fn remove_worktree(
        &self,
        repo: &HostPath,
        path: &HostPath,
        attempt: &AttemptId,
    ) -> impl Future<Output = Result<Option<CommitSha>, VcsError>> + Send;

    fn is_dirty(&self, worktree: &HostPath) -> impl Future<Output = Result<bool, VcsError>> + Send;

    /// Unified diff of everything the worktree has that `base` lacks,
    /// committed or not, measured from their merge base.
    fn diff(
        &self,
        worktree: &HostPath,
        base: &BranchName,
    ) -> impl Future<Output = Result<String, VcsError>> + Send;

    /// Commits every change in the worktree. `None` when there was nothing to commit.
    fn commit_all(
        &self,
        worktree: &HostPath,
        message: &str,
    ) -> impl Future<Output = Result<Option<CommitSha>, VcsError>> + Send;

    /// Merges `branch` into `into` with a merge commit. `into` must be the
    /// branch checked out in `repo`, with a clean work tree. A conflicting
    /// merge is aborted and leaves `repo` untouched.
    fn merge(
        &self,
        repo: &HostPath,
        branch: &BranchName,
        into: &BranchName,
        message: &str,
    ) -> impl Future<Output = Result<CommitSha, VcsError>> + Send;
}
