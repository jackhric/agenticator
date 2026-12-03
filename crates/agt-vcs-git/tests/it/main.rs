#![expect(clippy::unwrap_used, reason = "test helpers outside #[test] functions")]

use std::fs;
use std::path::Path;

use agt_core::process::{CommandSpec, ProcessSpawner};
use agt_core::vcs::{Vcs, VcsError};
use agt_domain::hosts::HostPath;
use agt_domain::kernel::ErrorKind;
use agt_domain::vcs::BranchName;
use agt_domain::work::AttemptId;
use agt_host::TokioSpawner;
use agt_vcs_git::GitVcs;
use tempfile::TempDir;

struct Fixture {
    _dir: TempDir,
    repo: HostPath,
    worktrees: HostPath,
    vcs: GitVcs<TokioSpawner>,
}

fn host_path(path: &Path) -> HostPath {
    HostPath::try_from(path.to_str().unwrap().to_owned()).unwrap()
}

fn branch(name: &str) -> BranchName {
    BranchName::try_from(name).unwrap()
}

fn attempt(id: &str) -> AttemptId {
    AttemptId::try_from(id).unwrap()
}

async fn git(dir: &HostPath, args: &[&str]) -> String {
    let spec = CommandSpec::new("git").args(args.iter().copied()).cwd(dir);
    let output = TokioSpawner.run(spec).await.unwrap();
    assert!(
        output.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_owned()
}

fn write(dir: &HostPath, file: &str, content: &str) {
    let path = Path::new(dir.as_str()).join(file);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

fn read(dir: &HostPath, file: &str) -> String {
    fs::read_to_string(Path::new(dir.as_str()).join(file)).unwrap()
}

impl Fixture {
    async fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let repo_dir = dir.path().join("repo");
        fs::create_dir_all(&repo_dir).unwrap();
        let repo = host_path(&repo_dir);
        let worktrees = host_path(&dir.path().join("worktrees"));
        git(&repo, &["init", "--quiet", "--initial-branch=main"]).await;
        for (key, value) in [
            ("user.name", "Test"),
            ("user.email", "test@example.invalid"),
            ("commit.gpgsign", "false"),
            ("core.autocrlf", "false"),
        ] {
            git(&repo, &["config", key, value]).await;
        }
        write(&repo, "README.md", "hello\n");
        git(&repo, &["add", "--all"]).await;
        git(&repo, &["commit", "--quiet", "-m", "initial"]).await;
        Self {
            _dir: dir,
            repo,
            worktrees,
            vcs: GitVcs::new(TokioSpawner),
        }
    }

    fn worktree_path(&self, name: &str) -> HostPath {
        host_path(&Path::new(self.worktrees.as_str()).join(name))
    }

    async fn worktree(&self, name: &str) -> HostPath {
        let path = self.worktree_path(name);
        let task_branch = branch(&format!("agt/{name}"));
        self.vcs
            .add_worktree(&self.repo, &path, &task_branch, &branch("main"))
            .await
            .unwrap();
        path
    }
}

#[tokio::test]
async fn discover_resolves_a_subdirectory_to_its_repository() {
    let fx = Fixture::new().await;
    write(&fx.repo, "src/lib.rs", "");
    let sub = host_path(&Path::new(fx.repo.as_str()).join("src"));

    let info = fx.vcs.discover(&sub).await.unwrap();
    assert!(Path::new(info.root.as_str()).join(".git").exists());
    assert!(Path::new(info.root.as_str()).join("README.md").exists());
    assert_eq!(info.current_branch, Some(branch("main")));
}

#[tokio::test]
async fn discover_reports_a_detached_head_and_rejects_non_repositories() {
    let fx = Fixture::new().await;
    git(&fx.repo, &["checkout", "--quiet", "--detach"]).await;
    assert_eq!(
        fx.vcs.discover(&fx.repo).await.unwrap().current_branch,
        None
    );

    let outside = tempfile::tempdir().unwrap();
    let error = fx
        .vcs
        .discover(&host_path(outside.path()))
        .await
        .unwrap_err();
    assert!(matches!(error, VcsError::NotARepository(_)), "{error:?}");
    assert_eq!(error.kind(), ErrorKind::Invalid);
}

#[tokio::test]
async fn a_worktree_starts_on_a_new_branch_at_the_base() {
    let fx = Fixture::new().await;
    let wt = fx.worktree("fix-login").await;

    assert_eq!(read(&wt, "README.md"), "hello\n");
    assert_eq!(
        git(&wt, &["branch", "--show-current"]).await,
        "agt/fix-login"
    );
    assert_eq!(
        git(&wt, &["rev-parse", "HEAD"]).await,
        git(&fx.repo, &["rev-parse", "main"]).await
    );
    assert_eq!(git(&fx.repo, &["branch", "--show-current"]).await, "main");

    let error = fx
        .vcs
        .add_worktree(
            &fx.repo,
            &fx.worktree_path("again"),
            &branch("agt/fix-login"),
            &branch("main"),
        )
        .await
        .unwrap_err();
    assert!(matches!(error, VcsError::Git { .. }), "{error:?}");
}

#[tokio::test]
async fn commit_all_commits_everything_or_nothing() {
    let fx = Fixture::new().await;
    let wt = fx.worktree("docs").await;
    assert!(!fx.vcs.is_dirty(&wt).await.unwrap());
    assert_eq!(fx.vcs.commit_all(&wt, "nothing").await.unwrap(), None);

    write(&wt, "README.md", "changed\n");
    write(&wt, "docs/new file.md", "new\n");
    assert!(fx.vcs.is_dirty(&wt).await.unwrap());

    let sha = fx
        .vcs
        .commit_all(&wt, "Update docs")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(git(&wt, &["rev-parse", "HEAD"]).await, sha.as_str());
    assert_eq!(git(&wt, &["log", "-1", "--format=%s"]).await, "Update docs");
    assert!(!fx.vcs.is_dirty(&wt).await.unwrap());
    assert_eq!(git(&wt, &["show", "HEAD:docs/new file.md"]).await, "new");
}

#[tokio::test]
async fn diff_covers_committed_modified_and_untracked_work_but_not_base_changes() {
    let fx = Fixture::new().await;
    let wt = fx.worktree("feature").await;
    write(&wt, "committed.txt", "committed\n");
    fx.vcs.commit_all(&wt, "Add committed").await.unwrap();
    write(&wt, "README.md", "hello\nmodified\n");
    write(&wt, "untracked.txt", "untracked\n");

    write(&fx.repo, "base-only.txt", "base moved on\n");
    git(&fx.repo, &["add", "--all"]).await;
    git(&fx.repo, &["commit", "--quiet", "-m", "base moves"]).await;

    let diff = fx.vcs.diff(&wt, &branch("main")).await.unwrap();
    assert!(diff.contains("+++ b/committed.txt"), "{diff}");
    assert!(diff.contains("+modified"), "{diff}");
    assert!(diff.contains("+++ b/untracked.txt"), "{diff}");
    assert!(diff.contains("+untracked"), "{diff}");
    assert!(!diff.contains("base-only.txt"), "{diff}");

    let clean = fx.worktree("untouched").await;
    assert_eq!(fx.vcs.diff(&clean, &branch("main")).await.unwrap(), "");
}

#[tokio::test]
async fn removing_a_clean_worktree_preserves_nothing() {
    let fx = Fixture::new().await;
    let wt = fx.worktree("clean").await;
    let preserved = fx
        .vcs
        .remove_worktree(&fx.repo, &wt, &attempt("a1"))
        .await
        .unwrap();
    assert_eq!(preserved, None);
    assert!(!Path::new(wt.as_str()).exists());
    assert_eq!(git(&fx.repo, &["for-each-ref", "refs/agt/"]).await, "");
}

#[tokio::test]
async fn removing_a_dirty_worktree_preserves_uncommitted_work() {
    let fx = Fixture::new().await;
    let wt = fx.worktree("dirty").await;
    write(&wt, "README.md", "edited\n");
    write(&wt, "scratch/notes.txt", "do not lose me\n");
    let head_before = git(&wt, &["rev-parse", "HEAD"]).await;

    let preserved = fx
        .vcs
        .remove_worktree(&fx.repo, &wt, &attempt("a7"))
        .await
        .unwrap()
        .unwrap();

    assert!(!Path::new(wt.as_str()).exists());
    assert_eq!(
        git(&fx.repo, &["rev-parse", "refs/agt/preserved/a7"]).await,
        preserved.as_str()
    );
    assert_eq!(
        git(
            &fx.repo,
            &["show", "refs/agt/preserved/a7:scratch/notes.txt"]
        )
        .await,
        "do not lose me"
    );
    assert_eq!(
        git(&fx.repo, &["show", "refs/agt/preserved/a7:README.md"]).await,
        "edited"
    );
    assert_eq!(
        git(&fx.repo, &["rev-parse", "refs/agt/preserved/a7^"]).await,
        head_before
    );
    assert_eq!(
        git(&fx.repo, &["rev-parse", "agt/dirty"]).await,
        head_before
    );
}

#[tokio::test]
async fn merge_creates_a_merge_commit_on_the_base() {
    let fx = Fixture::new().await;
    let wt = fx.worktree("feature").await;
    write(&wt, "feature.txt", "feature\n");
    fx.vcs.commit_all(&wt, "Add feature").await.unwrap();
    let main_before = git(&fx.repo, &["rev-parse", "main"]).await;
    let feature_head = git(&wt, &["rev-parse", "HEAD"]).await;

    let merged = fx
        .vcs
        .merge(
            &fx.repo,
            &branch("agt/feature"),
            &branch("main"),
            "Merge agt/feature",
        )
        .await
        .unwrap();

    assert_eq!(git(&fx.repo, &["rev-parse", "main"]).await, merged.as_str());
    assert_eq!(
        git(&fx.repo, &["log", "-1", "--format=%P"]).await,
        format!("{main_before} {feature_head}")
    );
    assert_eq!(
        git(&fx.repo, &["log", "-1", "--format=%s"]).await,
        "Merge agt/feature"
    );
    assert_eq!(read(&fx.repo, "feature.txt"), "feature\n");
}

#[tokio::test]
async fn merge_refuses_when_the_base_is_not_checked_out_or_is_dirty() {
    let fx = Fixture::new().await;
    let wt = fx.worktree("feature").await;
    write(&wt, "feature.txt", "feature\n");
    fx.vcs.commit_all(&wt, "Add feature").await.unwrap();

    write(&fx.repo, "README.md", "local edit\n");
    let error = fx
        .vcs
        .merge(&fx.repo, &branch("agt/feature"), &branch("main"), "m")
        .await
        .unwrap_err();
    assert!(matches!(error, VcsError::DirtyWorkTree { .. }), "{error:?}");
    assert_eq!(error.kind(), ErrorKind::Conflict);
    git(&fx.repo, &["checkout", "--quiet", "--", "README.md"]).await;

    git(&fx.repo, &["checkout", "--quiet", "-b", "other"]).await;
    let error = fx
        .vcs
        .merge(&fx.repo, &branch("agt/feature"), &branch("main"), "m")
        .await
        .unwrap_err();
    assert!(
        matches!(&error, VcsError::BaseNotCheckedOut { actual, .. } if actual == "other"),
        "{error:?}"
    );
}

#[tokio::test]
async fn a_conflicting_merge_is_aborted_and_names_the_files() {
    let fx = Fixture::new().await;
    let wt = fx.worktree("feature").await;
    write(&wt, "README.md", "from the branch\n");
    write(&wt, "docs/my notes.md", "branch\n");
    fx.vcs.commit_all(&wt, "Branch edit").await.unwrap();

    write(&fx.repo, "README.md", "from main\n");
    write(&fx.repo, "docs/my notes.md", "main\n");
    git(&fx.repo, &["add", "--all"]).await;
    git(&fx.repo, &["commit", "--quiet", "-m", "Main edit"]).await;
    let main_before = git(&fx.repo, &["rev-parse", "main"]).await;

    let error = fx
        .vcs
        .merge(&fx.repo, &branch("agt/feature"), &branch("main"), "m")
        .await
        .unwrap_err();

    let VcsError::MergeConflict { files, .. } = &error else {
        panic!("expected a merge conflict, got {error:?}");
    };
    let files: Vec<_> = files.iter().map(ToString::to_string).collect();
    assert_eq!(files, ["README.md", "docs/my notes.md"]);
    assert_eq!(error.kind(), ErrorKind::Conflict);

    assert_eq!(git(&fx.repo, &["rev-parse", "main"]).await, main_before);
    assert_eq!(git(&fx.repo, &["status", "--porcelain"]).await, "");
    assert_eq!(read(&fx.repo, "README.md"), "from main\n");
}
