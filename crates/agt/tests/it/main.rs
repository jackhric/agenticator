#![cfg(unix)]
#![expect(
    clippy::unwrap_used,
    clippy::disallowed_methods,
    reason = "an end-to-end test that runs the real binaries"
)]

use std::fs;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

use serde_json::Value;

const AGT: &str = env!("CARGO_BIN_EXE_agt");

struct Daemon(Child);

impl Drop for Daemon {
    fn drop(&mut self) {
        let _already_dead = self.0.kill();
        let _reaped = self.0.wait();
    }
}

fn git(dir: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_owned()
}

fn agt(data_dir: &Path, args: &[&str]) -> Result<Value, String> {
    let output = Command::new(AGT)
        .arg("--data-dir")
        .arg(data_dir)
        .args(args)
        .env_remove("AGT_DATA_DIR")
        .output()
        .unwrap();
    if output.status.success() {
        Ok(serde_json::from_slice(&output.stdout).unwrap())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).into_owned())
    }
}

fn start_daemon(data_dir: &Path, script: &Path) -> Daemon {
    let child = Command::new(AGT)
        .arg("--data-dir")
        .arg(data_dir)
        .args(["daemon", "--provider"])
        .arg(format!("fake:{}", script.display()))
        .stdin(Stdio::null())
        .spawn()
        .unwrap();
    let daemon = Daemon(child);
    let deadline = Instant::now() + Duration::from_secs(20);
    while !data_dir.join("daemon.json").exists() {
        assert!(Instant::now() < deadline, "the daemon did not come up");
        sleep(Duration::from_millis(20));
    }
    daemon
}

#[test]
fn the_cli_drives_a_fake_attempt_from_backlog_to_ready() {
    let dir = tempfile::tempdir().unwrap();
    let repo = dir.path().join("repo");
    fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "--quiet", "--initial-branch=main"]);
    for (key, value) in [
        ("user.name", "Test"),
        ("user.email", "test@example.invalid"),
        ("commit.gpgsign", "false"),
    ] {
        git(&repo, &["config", key, value]);
    }
    fs::write(repo.join("README.md"), "hello\n").unwrap();
    git(&repo, &["add", "--all"]);
    git(&repo, &["commit", "--quiet", "-m", "initial"]);

    let script = dir.path().join("script.json");
    fs::write(
        &script,
        r#"{"turns":[[
            {"step":"write_file","path":"CONTRIBUTING.md","content":"Be kind.\n"},
            {"step":"emit","event":{"type":"message","text":"Wrote the guide."}}
        ]]}"#,
    )
    .unwrap();

    let data_dir = dir.path().join("data");
    let _daemon = start_daemon(&data_dir, &script);

    let project = agt(&data_dir, &["project", "open", repo.to_str().unwrap()]).unwrap();
    let project_id = project["id"].as_str().unwrap();
    assert_eq!(project["default_branch"], "main");

    let task = agt(
        &data_dir,
        &[
            "task",
            "create",
            "--project",
            project_id,
            "--title",
            "Add CONTRIBUTING.md",
            "--prompt",
            "Write one.",
        ],
    )
    .unwrap();
    let task_id = task["id"].as_str().unwrap();

    let attempt = agt(&data_dir, &["task", "start", task_id]).unwrap();
    let attempt_id = attempt["id"].as_str().unwrap();
    assert_eq!(attempt["provider"], "fake");

    let wait = |column: &str| {
        agt(
            &data_dir,
            &[
                "task",
                "wait",
                project_id,
                task_id,
                "--column",
                column,
                "--timeout-secs",
                "30",
            ],
        )
    };
    assert_eq!(wait("in_review").unwrap()["column"], "in_review");

    let detail = agt(&data_dir, &["attempt", "show", attempt_id]).unwrap();
    assert!(detail["diff"].as_str().unwrap().contains("+Be kind."));
    assert!(
        detail["transcript"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["text"] == "Wrote the guide.")
    );

    let merged = agt(&data_dir, &["attempt", "approve", attempt_id]).unwrap();
    assert_eq!(merged["state"], "merged");
    assert_eq!(wait("ready").unwrap()["column"], "ready");

    assert_eq!(
        fs::read_to_string(repo.join("CONTRIBUTING.md")).unwrap(),
        "Be kind.\n"
    );
    let board = agt(&data_dir, &["board", project_id]).unwrap();
    assert_eq!(board["cards"][0]["column"], "ready");

    let error = agt(&data_dir, &["attempt", "approve", attempt_id]).unwrap_err();
    assert!(error.contains("Conflict"), "{error}");
    let error = agt(&data_dir, &["task", "start", "no-such-task"]).unwrap_err();
    assert!(error.contains("NotFound"), "{error}");
}

#[test]
fn the_socket_and_data_directory_are_private_to_the_user() {
    use std::os::unix::fs::PermissionsExt as _;

    let dir = tempfile::tempdir().unwrap();
    let script = dir.path().join("script.json");
    fs::write(&script, r#"{"turns":[]}"#).unwrap();
    let data_dir = dir.path().join("data");
    let _daemon = start_daemon(&data_dir, &script);

    let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(&data_dir), 0o700);
    assert_eq!(mode(&data_dir.join("daemon.sock")), 0o600);
    let info: Value =
        serde_json::from_slice(&fs::read(data_dir.join("daemon.json")).unwrap()).unwrap();
    assert!(info["pid"].as_u64().unwrap() > 0);
}

#[test]
fn a_data_directory_too_deep_for_a_socket_path_still_works() {
    let dir = tempfile::tempdir().unwrap();
    let script = dir.path().join("script.json");
    fs::write(&script, r#"{"turns":[]}"#).unwrap();
    let data_dir = dir.path().join("deep".repeat(30)).join("data");
    assert!(data_dir.as_os_str().len() > 108);
    let daemon = start_daemon(&data_dir, &script);

    let info: Value =
        serde_json::from_slice(&fs::read(data_dir.join("daemon.json")).unwrap()).unwrap();
    let socket = Path::new(info["socket"].as_str().unwrap()).to_owned();
    assert!(socket.as_os_str().len() <= 100, "{}", socket.display());
    assert!(!socket.starts_with(&data_dir));
    assert_eq!(
        agt(&data_dir, &["project", "list"]).unwrap(),
        serde_json::json!([])
    );

    let terminated = Command::new("kill")
        .arg(daemon.0.id().to_string())
        .status()
        .unwrap();
    assert!(terminated.success());
    let deadline = Instant::now() + Duration::from_secs(20);
    while socket.exists() || data_dir.join("daemon.json").exists() {
        assert!(
            Instant::now() < deadline,
            "the daemon did not clean up on SIGTERM"
        );
        sleep(Duration::from_millis(20));
    }
    assert!(
        !socket.parent().unwrap().exists(),
        "the runtime directory must be removed"
    );
}

#[test]
fn commands_explain_when_no_daemon_is_running() {
    let dir = tempfile::tempdir().unwrap();
    let error = agt(dir.path(), &["project", "list"]).unwrap_err();
    assert!(error.contains("no daemon is running"), "{error}");
    assert!(
        agt(dir.path(), &["mcp"])
            .unwrap_err()
            .contains("not implemented")
    );
}
