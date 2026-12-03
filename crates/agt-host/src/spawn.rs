use std::io::ErrorKind as IoErrorKind;
use std::process::Stdio;

use agt_core::process::{Child, CommandSpec, Exit, Output, ProcessError, ProcessSpawner};
use tokio::io::{AsyncBufReadExt as _, AsyncReadExt as _, AsyncWriteExt as _, BufReader};
use tokio::process::Command;
use tokio::sync::{mpsc, oneshot};

const LINE_BUFFER: usize = 256;
const STDERR_LIMIT: u64 = 64 * 1024;

#[derive(Debug, Clone, Copy, Default)]
pub struct TokioSpawner;

fn io_error(program: &str, error: &std::io::Error) -> ProcessError {
    if error.kind() == IoErrorKind::NotFound {
        ProcessError::NotFound {
            program: program.to_owned(),
        }
    } else {
        ProcessError::Io {
            program: program.to_owned(),
            reason: error.to_string(),
        }
    }
}

fn command(spec: &CommandSpec, stdin: Stdio) -> Command {
    let mut command = Command::new(&spec.program);
    command
        .args(&spec.args)
        .stdin(stdin)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    for (name, _) in std::env::vars_os() {
        let inherited = name.to_string_lossy();
        if spec
            .env_remove_prefixes
            .iter()
            .any(|prefix| inherited.starts_with(prefix.as_str()))
        {
            command.env_remove(&name);
        }
    }
    command.envs(spec.env.iter().map(|(k, v)| (k, v)));
    if let Some(cwd) = &spec.cwd {
        command.current_dir(cwd.as_str());
    }
    command
}

impl ProcessSpawner for TokioSpawner {
    async fn run(&self, spec: CommandSpec) -> Result<Output, ProcessError> {
        let fail = |error: std::io::Error| io_error(&spec.program, &error);
        let stdin = if spec.stdin.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        };
        let mut child = command(&spec, stdin).spawn().map_err(fail)?;
        if let (Some(input), Some(mut stdin)) = (&spec.stdin, child.stdin.take()) {
            stdin.write_all(input).await.map_err(fail)?;
            stdin.shutdown().await.map_err(fail)?;
        }
        let output = child.wait_with_output().await.map_err(fail)?;
        Ok(Output {
            code: output.status.code(),
            stdout: output.stdout,
            stderr: output.stderr,
        })
    }

    fn spawn(&self, spec: CommandSpec) -> Result<Child, ProcessError> {
        let mut child = command(&spec, Stdio::piped())
            .spawn()
            .map_err(|error| io_error(&spec.program, &error))?;
        let (stdin_tx, mut stdin_rx) = mpsc::channel::<String>(LINE_BUFFER);
        let (stdout_tx, stdout_rx) = mpsc::channel::<String>(LINE_BUFFER);
        let (exit_tx, exit_rx) = oneshot::channel();

        if let Some(mut stdin) = child.stdin.take() {
            tokio::spawn(async move {
                while let Some(line) = stdin_rx.recv().await {
                    let written = async {
                        stdin.write_all(line.as_bytes()).await?;
                        stdin.write_all(b"\n").await?;
                        stdin.flush().await
                    };
                    if written.await.is_err() {
                        break;
                    }
                }
            });
        }

        if let Some(stdout) = child.stdout.take() {
            let lines_tx = stdout_tx.clone();
            tokio::spawn(async move {
                let mut lines = BufReader::new(stdout).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    if lines_tx.send(line).await.is_err() {
                        break;
                    }
                }
            });
        }

        let stderr = child.stderr.take();
        tokio::spawn(async move {
            let stderr_task = tokio::spawn(async move {
                let mut text = String::new();
                if let Some(stderr) = stderr {
                    let _read = stderr.take(STDERR_LIMIT).read_to_string(&mut text).await;
                }
                text
            });
            let status = tokio::select! {
                status = child.wait() => status,
                () = stdout_tx.closed() => {
                    let _killed = child.kill().await;
                    child.wait().await
                }
            };
            drop(stdout_tx);
            let stderr = stderr_task.await.unwrap_or_default();
            let _receiver_gone = exit_tx.send(Exit {
                code: status.ok().and_then(|s| s.code()),
                stderr: stderr.trim_end().to_owned(),
            });
        });

        Ok(Child {
            stdin: stdin_tx,
            stdout: stdout_rx,
            exit: exit_rx,
        })
    }
}

#[cfg(all(test, unix))]
mod tests {
    use agt_domain::hosts::HostPath;

    use super::*;

    #[tokio::test]
    async fn collects_stdout_stderr_and_exit_code() {
        let spec = CommandSpec::new("sh").args(["-c", "echo out; echo err >&2; exit 3"]);
        let output = TokioSpawner.run(spec).await.unwrap();
        assert_eq!(output.code, Some(3));
        assert!(!output.success());
        assert_eq!(output.stdout, b"out\n");
        assert_eq!(output.stderr, b"err\n");
    }

    #[tokio::test]
    async fn passes_cwd_env_and_stdin() {
        let mut spec = CommandSpec::new("sh")
            .args(["-c", "pwd; echo $AGT_TEST; cat"])
            .cwd(&HostPath::try_from("/").unwrap())
            .env("AGT_TEST", "value");
        spec.stdin = Some(b"from stdin".to_vec());
        let output = TokioSpawner.run(spec).await.unwrap();
        assert!(output.success());
        assert_eq!(output.stdout, b"/\nvalue\nfrom stdin");
    }

    #[tokio::test]
    async fn a_missing_program_is_reported_as_not_found() {
        let error = TokioSpawner
            .run(CommandSpec::new("agt-no-such-program"))
            .await
            .unwrap_err();
        assert_eq!(
            error,
            ProcessError::NotFound {
                program: "agt-no-such-program".to_owned()
            }
        );
    }

    #[tokio::test]
    async fn spawn_exchanges_lines_until_stdin_closes() {
        let spec = CommandSpec::new("sh").args([
            "-c",
            "while read line; do echo \"got $line\"; done; echo bye >&2; exit 4",
        ]);
        let mut child = TokioSpawner.spawn(spec).unwrap();
        child.stdin.send("one".to_owned()).await.unwrap();
        assert_eq!(child.stdout.recv().await.unwrap(), "got one");
        child.stdin.send("two".to_owned()).await.unwrap();
        assert_eq!(child.stdout.recv().await.unwrap(), "got two");

        drop(child.stdin);
        assert_eq!(child.stdout.recv().await, None);
        let exit = child.exit.await.unwrap();
        assert_eq!(
            exit,
            Exit {
                code: Some(4),
                stderr: "bye".to_owned()
            }
        );
    }

    #[tokio::test]
    async fn dropping_stdout_kills_the_child() {
        let child = TokioSpawner
            .spawn(CommandSpec::new("sleep").args(["600"]))
            .unwrap();
        let Child {
            stdin: _stdin,
            stdout,
            exit,
        } = child;
        drop(stdout);
        let exit = exit.await.unwrap();
        assert_eq!(exit.code, None);
    }

    #[tokio::test]
    async fn inherited_variables_can_be_dropped_by_prefix() {
        let mut spec =
            CommandSpec::new("sh").args(["-c", "echo ${HOME:-unset}/${AGT_KEEP:-unset}"]);
        spec.env_remove_prefixes = vec!["HOM".to_owned()];
        let spec = spec.env("AGT_KEEP", "kept");
        let output = TokioSpawner.run(spec).await.unwrap();
        assert_eq!(output.stdout, b"unset/kept\n");
    }

    #[test]
    fn spawn_reports_a_missing_program() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let _guard = runtime.enter();
        let error = TokioSpawner
            .spawn(CommandSpec::new("agt-no-such-program"))
            .unwrap_err();
        assert!(matches!(error, ProcessError::NotFound { .. }));
    }
}
