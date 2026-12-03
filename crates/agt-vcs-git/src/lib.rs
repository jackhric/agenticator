use agt_core::process::{CommandSpec, Output, ProcessSpawner};
use agt_core::vcs::{RepoInfo, Vcs, VcsError};
use agt_domain::hosts::HostPath;
use agt_domain::kernel::ParseError;
use agt_domain::vcs::{BranchName, CommitSha, RepoRelPath};
use agt_domain::work::AttemptId;

#[derive(Debug, Clone)]
pub struct GitVcs<S> {
    spawner: S,
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes)
        .trim_end_matches(['\n', '\r'])
        .to_owned()
}

fn unexpected(command: &str) -> impl FnOnce(ParseError) -> VcsError {
    move |error| VcsError::UnexpectedOutput {
        command: command.to_owned(),
        detail: error.to_string(),
    }
}

impl<S: ProcessSpawner> GitVcs<S> {
    pub const fn new(spawner: S) -> Self {
        Self { spawner }
    }

    async fn raw(&self, dir: &HostPath, args: &[&str]) -> Result<Output, VcsError> {
        let spec = CommandSpec::new("git")
            .args(["-c", "core.quotepath=off"])
            .args(args.iter().copied())
            .cwd(dir)
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("LC_ALL", "C");
        Ok(self.spawner.run(spec).await?)
    }

    async fn git(&self, dir: &HostPath, args: &[&str]) -> Result<String, VcsError> {
        let output = self.raw(dir, args).await?;
        if output.success() {
            Ok(text(&output.stdout))
        } else {
            Err(VcsError::Git {
                command: args.join(" "),
                stderr: text(&output.stderr),
            })
        }
    }

    async fn head(&self, dir: &HostPath) -> Result<CommitSha, VcsError> {
        let sha = self.git(dir, &["rev-parse", "HEAD"]).await?;
        CommitSha::try_from(sha).map_err(unexpected("rev-parse HEAD"))
    }

    async fn current_branch(&self, dir: &HostPath) -> Result<Option<BranchName>, VcsError> {
        let output = self
            .raw(dir, &["symbolic-ref", "--quiet", "--short", "HEAD"])
            .await?;
        if !output.success() {
            return Ok(None);
        }
        BranchName::try_from(text(&output.stdout))
            .map(Some)
            .map_err(unexpected("symbolic-ref HEAD"))
    }

    async fn conflicted_files(&self, repo: &HostPath) -> Result<Vec<RepoRelPath>, VcsError> {
        let command = "diff --name-only --diff-filter=U";
        let listing = self
            .git(repo, &["diff", "--name-only", "--diff-filter=U"])
            .await?;
        listing
            .lines()
            .map(|line| RepoRelPath::try_from(line.to_owned()).map_err(unexpected(command)))
            .collect()
    }
}

impl<S: ProcessSpawner> Vcs for GitVcs<S> {
    async fn discover(&self, dir: &HostPath) -> Result<RepoInfo, VcsError> {
        let output = self.raw(dir, &["rev-parse", "--show-toplevel"]).await?;
        if !output.success() {
            return Err(VcsError::NotARepository(dir.clone()));
        }
        let root = HostPath::try_from(text(&output.stdout))
            .map_err(unexpected("rev-parse --show-toplevel"))?;
        let current_branch = self.current_branch(&root).await?;
        Ok(RepoInfo {
            root,
            current_branch,
        })
    }

    async fn add_worktree(
        &self,
        repo: &HostPath,
        path: &HostPath,
        branch: &BranchName,
        base: &BranchName,
    ) -> Result<(), VcsError> {
        let args = [
            "worktree",
            "add",
            "-b",
            branch.as_str(),
            path.as_str(),
            base.as_str(),
        ];
        self.git(repo, &args).await.map(drop)
    }

    async fn remove_worktree(
        &self,
        repo: &HostPath,
        path: &HostPath,
        attempt: &AttemptId,
    ) -> Result<Option<CommitSha>, VcsError> {
        let preserved = if self.is_dirty(path).await? {
            self.git(path, &["add", "--all"]).await?;
            let tree = self.git(path, &["write-tree"]).await?;
            let message = format!("Uncommitted work preserved from attempt {attempt}");
            let commit = self
                .git(path, &["commit-tree", &tree, "-p", "HEAD", "-m", &message])
                .await?;
            let reference = format!("refs/agt/preserved/{attempt}");
            self.git(path, &["update-ref", &reference, &commit]).await?;
            Some(CommitSha::try_from(commit).map_err(unexpected("commit-tree"))?)
        } else {
            None
        };
        self.git(repo, &["worktree", "remove", "--force", path.as_str()])
            .await?;
        Ok(preserved)
    }

    async fn is_dirty(&self, worktree: &HostPath) -> Result<bool, VcsError> {
        let status = self.git(worktree, &["status", "--porcelain"]).await?;
        Ok(!status.is_empty())
    }

    async fn diff(&self, worktree: &HostPath, base: &BranchName) -> Result<String, VcsError> {
        let merge_base = self
            .git(worktree, &["merge-base", base.as_str(), "HEAD"])
            .await?;
        // `git diff` ignores untracked files; intent-to-add makes them show up
        // without staging their content.
        self.git(worktree, &["add", "--intent-to-add", "--all"])
            .await?;
        let output = self
            .raw(
                worktree,
                &["diff", "--no-color", "--no-ext-diff", &merge_base],
            )
            .await?;
        if output.success() {
            Ok(String::from_utf8_lossy(&output.stdout).into_owned())
        } else {
            Err(VcsError::Git {
                command: "diff".to_owned(),
                stderr: text(&output.stderr),
            })
        }
    }

    async fn commit_all(
        &self,
        worktree: &HostPath,
        message: &str,
    ) -> Result<Option<CommitSha>, VcsError> {
        if !self.is_dirty(worktree).await? {
            return Ok(None);
        }
        self.git(worktree, &["add", "--all"]).await?;
        self.git(worktree, &["commit", "--quiet", "-m", message])
            .await?;
        self.head(worktree).await.map(Some)
    }

    async fn merge(
        &self,
        repo: &HostPath,
        branch: &BranchName,
        into: &BranchName,
        message: &str,
    ) -> Result<CommitSha, VcsError> {
        let current = self.current_branch(repo).await?;
        if current.as_ref() != Some(into) {
            return Err(VcsError::BaseNotCheckedOut {
                repo: repo.clone(),
                expected: into.clone(),
                actual: current.map_or_else(|| "a detached HEAD".to_owned(), String::from),
            });
        }
        if self.is_dirty(repo).await? {
            return Err(VcsError::DirtyWorkTree { repo: repo.clone() });
        }
        let output = self
            .raw(
                repo,
                &[
                    "merge",
                    "--no-ff",
                    "--no-edit",
                    "-m",
                    message,
                    branch.as_str(),
                ],
            )
            .await?;
        if output.success() {
            return self.head(repo).await;
        }
        let files = self.conflicted_files(repo).await?;
        if files.is_empty() {
            return Err(VcsError::Git {
                command: "merge".to_owned(),
                stderr: text(&output.stderr),
            });
        }
        self.git(repo, &["merge", "--abort"]).await?;
        Err(VcsError::MergeConflict {
            branch: branch.clone(),
            into: into.clone(),
            files,
        })
    }
}
