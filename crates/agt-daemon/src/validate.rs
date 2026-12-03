use std::fs;
use std::io::ErrorKind as IoErrorKind;
use std::path::Path;

use agt_core::process::{CommandSpec, ProcessError, ProcessSpawner};
use agt_domain::hosts::HostPath;
use serde::Deserialize;

pub(crate) const CONFIG_FILE: &str = ".agt.json";
const OUTPUT_TAIL_CHARS: usize = 4000;

#[derive(Debug, Default, Deserialize)]
struct ProjectConfig {
    /// A shell command run in the worktree. Exit code 0 means the work is valid.
    #[serde(default)]
    validate: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Validation {
    Passed,
    /// The project configures no validation command.
    Skipped,
    Failed {
        output: String,
    },
}

fn tail(text: &str) -> String {
    let count = text.chars().count();
    text.chars()
        .skip(count.saturating_sub(OUTPUT_TAIL_CHARS))
        .collect()
}

fn shell(command: &str) -> CommandSpec {
    if cfg!(windows) {
        CommandSpec::new("cmd").args(["/C", command])
    } else {
        CommandSpec::new("sh").args(["-c", command])
    }
}

pub(crate) async fn validate<S: ProcessSpawner>(
    spawner: &S,
    worktree: &HostPath,
) -> Result<Validation, ProcessError> {
    let config = match fs::read_to_string(Path::new(worktree.as_str()).join(CONFIG_FILE)) {
        Ok(text) => match serde_json::from_str::<ProjectConfig>(&text) {
            Ok(config) => config,
            Err(error) => {
                return Ok(Validation::Failed {
                    output: format!("{CONFIG_FILE} is not valid: {error}"),
                });
            }
        },
        Err(error) if error.kind() == IoErrorKind::NotFound => ProjectConfig::default(),
        Err(error) => {
            return Ok(Validation::Failed {
                output: format!("could not read {CONFIG_FILE}: {error}"),
            });
        }
    };
    let Some(command) = config.validate else {
        return Ok(Validation::Skipped);
    };
    let output = spawner.run(shell(&command).cwd(worktree)).await?;
    if output.success() {
        return Ok(Validation::Passed);
    }
    let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&output.stderr));
    Ok(Validation::Failed {
        output: format!(
            "$ {command}\n{}\n(exit code {:?})",
            tail(text.trim_end()),
            output.code
        ),
    })
}

#[cfg(test)]
#[cfg(unix)]
mod tests {
    use agt_host::TokioSpawner;

    use super::*;

    async fn run(config: Option<&str>) -> Validation {
        let dir = tempfile::tempdir().unwrap();
        if let Some(config) = config {
            fs::write(dir.path().join(CONFIG_FILE), config).unwrap();
        }
        let worktree = HostPath::try_from(dir.path().to_str().unwrap()).unwrap();
        validate(&TokioSpawner, &worktree).await.unwrap()
    }

    #[tokio::test]
    async fn no_config_or_no_command_skips() {
        assert_eq!(run(None).await, Validation::Skipped);
        assert_eq!(run(Some("{}")).await, Validation::Skipped);
    }

    #[tokio::test]
    async fn the_command_runs_in_the_worktree() {
        assert_eq!(
            run(Some(r#"{"validate":"test -f .agt.json"}"#)).await,
            Validation::Passed
        );
    }

    #[tokio::test]
    async fn a_failing_command_reports_its_output_and_exit_code() {
        let result = run(Some(
            r#"{"validate":"echo broken; echo details >&2; exit 3"}"#,
        ))
        .await;
        let Validation::Failed { output } = result else {
            panic!("expected a failure, got {result:?}");
        };
        assert!(output.contains("broken"), "{output}");
        assert!(output.contains("details"), "{output}");
        assert!(output.contains("exit code Some(3)"), "{output}");
    }

    #[tokio::test]
    async fn a_malformed_config_fails_validation() {
        assert!(matches!(
            run(Some("{ nope")).await,
            Validation::Failed { .. }
        ));
    }

    #[test]
    fn long_output_keeps_its_end() {
        let text = format!("{}END", "x".repeat(OUTPUT_TAIL_CHARS * 2));
        let kept = tail(&text);
        assert_eq!(kept.chars().count(), OUTPUT_TAIL_CHARS);
        assert!(kept.ends_with("END"));
    }
}
