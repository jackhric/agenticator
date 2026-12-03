use std::io::ErrorKind as IoErrorKind;
use std::process::Stdio;

use agt_core::process::{CommandSpec, Output, ProcessError, ProcessSpawner};
use tokio::io::AsyncWriteExt as _;
use tokio::process::Command;

#[derive(Debug, Clone, Copy, Default)]
pub struct TokioSpawner;

impl ProcessSpawner for TokioSpawner {
    async fn run(&self, spec: CommandSpec) -> Result<Output, ProcessError> {
        let io_error = |error: std::io::Error| {
            if error.kind() == IoErrorKind::NotFound {
                ProcessError::NotFound {
                    program: spec.program.clone(),
                }
            } else {
                ProcessError::Io {
                    program: spec.program.clone(),
                    reason: error.to_string(),
                }
            }
        };

        let mut command = Command::new(&spec.program);
        command
            .args(&spec.args)
            .envs(spec.env.iter().map(|(k, v)| (k, v)))
            .stdin(if spec.stdin.is_some() {
                Stdio::piped()
            } else {
                Stdio::null()
            })
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        if let Some(cwd) = &spec.cwd {
            command.current_dir(cwd.as_str());
        }

        let mut child = command.spawn().map_err(io_error)?;
        if let (Some(input), Some(mut stdin)) = (&spec.stdin, child.stdin.take()) {
            stdin.write_all(input).await.map_err(io_error)?;
            stdin.shutdown().await.map_err(io_error)?;
        }
        let output = child.wait_with_output().await.map_err(io_error)?;
        Ok(Output {
            code: output.status.code(),
            stdout: output.stdout,
            stderr: output.stderr,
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
}
