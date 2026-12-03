#![expect(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test helpers outside #[test] functions"
)]

mod rpc;

use std::fs;
use std::path::Path;
use std::time::Duration;

use agt_core::process::{CommandSpec, ProcessSpawner};
use agt_daemon::{App, Config};
use agt_domain::agents::{AgentEvent, Decision, PermissionRequest, ToolUseId};
use agt_domain::hosts::HostPath;
use agt_domain::kernel::ErrorKind;
use agt_domain::work::{Attempt, AttemptState, Column, Task};
use agt_domain::workspace::Project;
use agt_host::TokioSpawner;
use agt_protocol::events::{Event, EventEnvelope};
use agt_store::SqliteStore;
use agt_testkit::ids::SequentialIds;
use agt_testkit::provider::{FakeProvider, FakeScript, Step};
use tempfile::TempDir;
use tokio::sync::broadcast;
use tokio::time::timeout;

const WAIT: Duration = Duration::from_secs(20);

struct Fixture {
    dir: TempDir,
    repo: HostPath,
    app: App<FakeProvider>,
    events: broadcast::Receiver<EventEnvelope>,
    project: Project,
}

fn host_path(path: &Path) -> HostPath {
    HostPath::try_from(path.to_str().unwrap().to_owned()).unwrap()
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

fn message(text: &str) -> Step {
    Step::Emit {
        event: AgentEvent::Message {
            text: text.to_owned(),
        },
    }
}

fn write(path: &str, content: &str) -> Step {
    Step::WriteFile {
        path: path.to_owned(),
        content: content.to_owned(),
    }
}

fn app_over(store: SqliteStore, script: FakeScript, worktrees: &Path) -> App<FakeProvider> {
    let config = Config {
        worktrees: host_path(worktrees),
    };
    App::new(
        store,
        FakeProvider::new(script),
        Box::new(SequentialIds::default()),
        config,
    )
    .unwrap()
}

impl Fixture {
    async fn new(turns: Vec<Vec<Step>>) -> Self {
        Self::build(|_| turns, None).await
    }

    async fn with_config(turns: Vec<Vec<Step>>, agt_json: Option<&str>) -> Self {
        Self::build(|_| turns, agt_json).await
    }

    /// `script` receives the directory the daemon will create worktrees in.
    async fn build(script: impl FnOnce(&Path) -> Vec<Vec<Step>>, agt_json: Option<&str>) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let repo_dir = dir.path().join("repo");
        fs::create_dir_all(&repo_dir).unwrap();
        let repo = host_path(&repo_dir);
        git(&repo, &["init", "--quiet", "--initial-branch=main"]).await;
        for (key, value) in [
            ("user.name", "Test"),
            ("user.email", "test@example.invalid"),
            ("commit.gpgsign", "false"),
            ("core.autocrlf", "false"),
        ] {
            git(&repo, &["config", key, value]).await;
        }
        fs::write(repo_dir.join("README.md"), "hello\n").unwrap();
        if let Some(config) = agt_json {
            fs::write(repo_dir.join(".agt.json"), config).unwrap();
        }
        git(&repo, &["add", "--all"]).await;
        git(&repo, &["commit", "--quiet", "-m", "initial"]).await;

        let worktrees = dir.path().join("worktrees");
        let turns = script(&worktrees);
        let app = app_over(
            SqliteStore::open_in_memory().unwrap(),
            FakeScript { turns },
            &worktrees,
        );
        let events = app.subscribe();
        let project = app.project_open(&repo).await.unwrap();
        Self {
            dir,
            repo,
            app,
            events,
            project,
        }
    }

    fn task(&self, title: &str) -> Task {
        self.app
            .task_create(
                &self.project.id,
                title.to_owned().try_into().unwrap(),
                "Do it.".to_owned(),
                None,
            )
            .unwrap()
    }

    async fn next_event(&mut self) -> Event {
        let Ok(received) = timeout(WAIT, self.events.recv()).await else {
            panic!("no event arrived in time");
        };
        received.unwrap().event
    }

    /// Waits for the card to reach `column` and returns the columns it showed on the way.
    async fn until_column(&mut self, column: Column) -> Vec<Column> {
        let mut seen = Vec::new();
        loop {
            if let Event::CardChanged { card, .. } = self.next_event().await {
                if seen.last() != Some(&card.column) {
                    seen.push(card.column);
                }
                if card.column == column {
                    return seen;
                }
            }
        }
    }

    async fn until_permission_request(&mut self) -> PermissionRequest {
        loop {
            if let Event::PermissionRequested { request, .. } = self.next_event().await {
                return request;
            }
        }
    }

    fn column(&self, task: &Task) -> Column {
        let board = self.app.board(&self.project.id).unwrap();
        board
            .cards
            .iter()
            .find(|card| card.task.id == task.id)
            .unwrap()
            .column
    }

    fn attempt(&self, attempt: &Attempt) -> Attempt {
        self.app
            .board(&self.project.id)
            .unwrap()
            .cards
            .into_iter()
            .flat_map(|c| c.attempts)
            .find(|a| a.id == attempt.id)
            .unwrap()
    }
}

#[tokio::test]
async fn opening_a_folder_registers_its_repository_once() {
    let fx = Fixture::new(vec![]).await;
    assert_eq!(fx.project.name, "repo");
    assert_eq!(fx.project.default_branch.as_str(), "main");

    let sub = host_path(&fx.dir.path().join("repo"));
    assert_eq!(fx.app.project_open(&sub).await.unwrap(), fx.project);
    assert_eq!(
        fx.app.projects().unwrap(),
        std::slice::from_ref(&fx.project)
    );

    let outside = tempfile::tempdir().unwrap();
    let error = fx
        .app
        .project_open(&host_path(outside.path()))
        .await
        .unwrap_err();
    assert_eq!(error.kind(), ErrorKind::Invalid);
}

#[tokio::test]
async fn a_task_moves_from_backlog_to_ready_and_its_work_lands_on_the_base() {
    let turns = vec![vec![
        write("CONTRIBUTING.md", "Be kind.\n"),
        message("Wrote the guide."),
    ]];
    let mut fx = Fixture::new(turns).await;
    let task = fx.task("Add CONTRIBUTING.md");
    assert_eq!(fx.column(&task), Column::Backlog);

    let attempt = fx.app.task_start(&task.id).await.unwrap();
    assert_eq!(attempt.branch.as_str(), "agt/add-contributing-md-00000003");
    let seen = fx.until_column(Column::InReview).await;
    assert!(seen.contains(&Column::Validating), "{seen:?}");

    let detail = fx.app.attempt_get(&attempt.id).await.unwrap();
    assert!(detail.diff.contains("+Be kind."), "{}", detail.diff);
    assert!(
        detail.transcript.contains(&AgentEvent::Message {
            text: "Wrote the guide.".to_owned()
        }),
        "{:?}",
        detail.transcript
    );

    let merged = fx.app.attempt_approve(&attempt.id).await.unwrap();
    assert_eq!(merged.state, AttemptState::Merged);
    assert_eq!(
        fx.until_column(Column::Ready).await.last(),
        Some(&Column::Ready)
    );

    assert_eq!(
        fs::read_to_string(fx.dir.path().join("repo/CONTRIBUTING.md")).unwrap(),
        "Be kind.\n"
    );
    let parents = git(&fx.repo, &["log", "-1", "--format=%P"]).await;
    assert_eq!(
        parents.split(' ').count(),
        2,
        "approval must make a merge commit"
    );
    assert!(!Path::new(attempt.worktree.as_str()).exists());
    assert_eq!(fx.app.attempt_get(&attempt.id).await.unwrap().diff, "");
}

#[cfg(unix)]
#[tokio::test]
async fn failed_validation_sends_the_agent_back_until_it_passes() {
    let turns = vec![
        vec![write("a.txt", "first try\n")],
        vec![write("fixed.txt", "now valid\n")],
    ];
    let mut fx = Fixture::with_config(turns, Some(r#"{"validate":"test -f fixed.txt"}"#)).await;
    let task = fx.task("Needs two tries");

    let attempt = fx.app.task_start(&task.id).await.unwrap();
    let seen = fx.until_column(Column::InReview).await;
    assert!(seen.contains(&Column::Validating), "{seen:?}");
    assert!(
        fx.app
            .attempt_get(&attempt.id)
            .await
            .unwrap()
            .transcript
            .iter()
            .filter(|e| matches!(e, AgentEvent::TurnFinished { .. }))
            .count()
            == 2,
        "the agent must have been sent back once"
    );
    let worktree = Path::new(attempt.worktree.as_str());
    assert!(worktree.join("a.txt").exists() && worktree.join("fixed.txt").exists());
    assert_eq!(git(&attempt.worktree, &["status", "--porcelain"]).await, "");
}

#[tokio::test]
async fn rejecting_sends_feedback_and_the_task_comes_back_for_review() {
    let turns = vec![
        vec![write("a.txt", "v1\n")],
        vec![write("a.txt", "v2\n"), message("Revised.")],
    ];
    let mut fx = Fixture::new(turns).await;
    let task = fx.task("Review twice");
    let attempt = fx.app.task_start(&task.id).await.unwrap();
    fx.until_column(Column::InReview).await;

    let rejected = fx
        .app
        .attempt_reject(&attempt.id, "Use v2.".to_owned())
        .await
        .unwrap();
    assert_eq!(rejected.state, AttemptState::Running);
    let seen = fx.until_column(Column::InReview).await;
    assert!(seen.contains(&Column::Validating), "{seen:?}");
    assert_eq!(
        fs::read_to_string(Path::new(attempt.worktree.as_str()).join("a.txt")).unwrap(),
        "v2\n"
    );
}

fn permission(tool: &str, input_json: &str) -> Step {
    let tool_use: ToolUseId = "tool-1".to_owned().try_into().unwrap();
    let result = |is_error, output: &str| AgentEvent::ToolResult {
        tool_use: tool_use.clone(),
        output: output.to_owned(),
        is_error,
    };
    Step::Permission {
        request: PermissionRequest {
            request: "perm-1".to_owned().try_into().unwrap(),
            tool: tool.to_owned(),
            description: String::new(),
            input_json: input_json.to_owned(),
            tool_use: Some(tool_use.clone()),
        },
        on_allow: vec![result(false, "allowed")],
        on_deny: vec![result(true, "denied")],
    }
}

#[tokio::test]
async fn edits_inside_the_worktree_are_allowed_without_asking() {
    let script = |worktrees: &Path| {
        let target = worktrees.join("00000000-0000-4000-8000-000000000003/src/lib.rs");
        let input = serde_json::json!({ "file_path": target.to_str().unwrap(), "content": "" });
        vec![vec![permission("Write", &input.to_string())]]
    };
    let mut fx = Fixture::build(script, None).await;
    let task = fx.task("Edit in place");
    let attempt = fx.app.task_start(&task.id).await.unwrap();
    assert!(attempt.worktree.as_str().ends_with("000000000003"));

    fx.until_column(Column::InReview).await;
    let detail = fx.app.attempt_get(&attempt.id).await.unwrap();
    assert_eq!(detail.pending_permissions, []);
    assert!(
        detail.transcript.iter().any(|e| matches!(
            e,
            AgentEvent::ToolResult {
                is_error: false,
                ..
            }
        )),
        "{:?}",
        detail.transcript
    );
}

#[tokio::test]
async fn other_requests_wait_for_a_person_and_their_answer_reaches_the_agent() {
    let turns = vec![vec![permission(
        "Bash",
        r#"{"command":"curl example.com"}"#,
    )]];
    let mut fx = Fixture::new(turns).await;
    let task = fx.task("Needs a decision");
    let attempt = fx.app.task_start(&task.id).await.unwrap();

    let request = fx.until_permission_request().await;
    assert_eq!(request.tool, "Bash");
    assert_eq!(
        fx.app
            .attempt_get(&attempt.id)
            .await
            .unwrap()
            .pending_permissions,
        std::slice::from_ref(&request)
    );
    assert_eq!(fx.column(&task), Column::Building);

    let decision = Decision::Deny {
        message: "No network.".to_owned(),
    };
    fx.app
        .permission_answer(&request.request, decision.clone())
        .await
        .unwrap();
    fx.until_column(Column::InReview).await;

    let detail = fx.app.attempt_get(&attempt.id).await.unwrap();
    assert_eq!(detail.pending_permissions, []);
    assert!(
        detail
            .transcript
            .iter()
            .any(|e| matches!(e, AgentEvent::ToolResult { is_error: true, .. })),
        "{:?}",
        detail.transcript
    );
    let again = fx
        .app
        .permission_answer(&request.request, decision)
        .await
        .unwrap_err();
    assert_eq!(again.kind(), ErrorKind::NotFound);
}

#[tokio::test]
async fn a_task_runs_one_attempt_at_a_time_and_only_reviewed_work_can_be_approved() {
    let mut fx = Fixture::new(vec![vec![permission("Bash", "{}")]]).await;
    let task = fx.task("One at a time");
    let attempt = fx.app.task_start(&task.id).await.unwrap();
    fx.until_permission_request().await;

    assert_eq!(
        fx.app.task_start(&task.id).await.unwrap_err().kind(),
        ErrorKind::Conflict
    );
    assert_eq!(
        fx.app
            .attempt_approve(&attempt.id)
            .await
            .unwrap_err()
            .kind(),
        ErrorKind::Conflict
    );
    assert_eq!(
        fx.app
            .attempt_reject(&attempt.id, "no".to_owned())
            .await
            .unwrap_err()
            .kind(),
        ErrorKind::Conflict
    );
    assert_eq!(fx.attempt(&attempt).state, AttemptState::Running);
}

#[tokio::test]
async fn a_conflicting_approval_fails_and_leaves_the_task_in_review() {
    let mut fx = Fixture::new(vec![vec![write("README.md", "from the agent\n")]]).await;
    let task = fx.task("Edit the readme");
    let attempt = fx.app.task_start(&task.id).await.unwrap();
    fx.until_column(Column::InReview).await;

    fs::write(fx.dir.path().join("repo/README.md"), "from a person\n").unwrap();
    git(&fx.repo, &["commit", "--quiet", "-am", "Edit on main"]).await;

    let error = fx.app.attempt_approve(&attempt.id).await.unwrap_err();
    assert_eq!(error.kind(), ErrorKind::Conflict);
    assert_eq!(fx.attempt(&attempt).state, AttemptState::InReview);
    assert_eq!(fx.column(&task), Column::InReview);
    assert_eq!(git(&fx.repo, &["status", "--porcelain"]).await, "");
    assert!(Path::new(attempt.worktree.as_str()).exists());
}

#[tokio::test]
async fn two_tasks_run_in_parallel_on_one_project() {
    let turns = vec![vec![message("working")]];
    let mut fx = Fixture::new(turns).await;
    let first = fx.task("First");
    let second = fx.task("Second");
    let a = fx.app.task_start(&first.id).await.unwrap();
    let b = fx.app.task_start(&second.id).await.unwrap();
    assert_ne!(a.worktree, b.worktree);
    assert_ne!(a.branch, b.branch);

    for _ in 0..2 {
        fx.until_column(Column::InReview).await;
    }
    assert_eq!(fx.column(&first), Column::InReview);
    assert_eq!(fx.column(&second), Column::InReview);
}

#[tokio::test]
async fn a_restarted_daemon_marks_running_attempts_interrupted_and_can_resume_them() {
    let dir = tempfile::tempdir().unwrap();
    let database = dir.path().join("agt.sqlite");
    let worktrees = dir.path().join("worktrees");
    let before_restart = FakeScript {
        turns: vec![vec![permission("Bash", "{}")]],
    };
    let after_restart = FakeScript {
        turns: vec![vec![write("done.txt", "resumed\n")]],
    };

    let mut fx = Fixture::new(vec![]).await;
    let repo = fx.repo.clone();
    let (task, attempt) = {
        let app = app_over(
            SqliteStore::open(&database).unwrap(),
            before_restart,
            &worktrees,
        );
        fx.events = app.subscribe();
        let project = app.project_open(&repo).await.unwrap();
        let task = app
            .task_create(
                &project.id,
                "Survive a restart".to_owned().try_into().unwrap(),
                "Go.".to_owned(),
                None,
            )
            .unwrap();
        let attempt = app.task_start(&task.id).await.unwrap();
        fx.until_permission_request().await;
        (task, attempt)
    };

    let app = app_over(
        SqliteStore::open(&database).unwrap(),
        after_restart,
        &worktrees,
    );
    fx.events = app.subscribe();
    assert_eq!(app.recover().unwrap(), 1);
    let board = app.board(&task.project).unwrap();
    assert_eq!(board.cards[0].attempts[0].state, AttemptState::Interrupted);
    assert_eq!(board.cards[0].column, Column::Building);
    assert_eq!(app.recover().unwrap(), 0);

    let resumed = app.attempt_resume(&attempt.id).await.unwrap();
    assert_eq!(resumed.state, AttemptState::Running);
    fx.until_column(Column::InReview).await;
    assert!(
        Path::new(attempt.worktree.as_str())
            .join("done.txt")
            .exists()
    );
}
