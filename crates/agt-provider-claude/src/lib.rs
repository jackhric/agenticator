mod driver;
mod translate;

use agt_core::agent::{AgentProvider, AgentRun, ProviderError, ProviderStatus, SessionSpec};
use agt_core::process::{CommandSpec, ProcessSpawner};
use agt_domain::agents::{Capabilities, ProviderId};

const PROVIDER_ID: &str = "claude";
const MIN_VERSION: (u32, u32, u32) = (2, 1, 334);
const NO_MCP_SERVERS: &str = r#"{"mcpServers":{}}"#;

/// Variables a parent Claude Code session exports. Inherited, they change how
/// the child CLI behaves.
const INHERITED_ENV_TO_DROP: &[&str] = &["CLAUDE", "ANTHROPIC", "MCP_"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClaudeConfig {
    pub program: String,
    /// Passed as `--setting-sources`. `None` leaves the CLI's default, which
    /// loads the user's, project's and local settings.
    pub setting_sources: Option<String>,
}

impl Default for ClaudeConfig {
    fn default() -> Self {
        Self {
            program: "claude".to_owned(),
            setting_sources: None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct ClaudeProvider<S> {
    spawner: S,
    config: ClaudeConfig,
}

enum Launch {
    Start,
    Resume,
}

fn provider_id() -> ProviderId {
    ProviderId::try_from(PROVIDER_ID)
        .unwrap_or_else(|_| unreachable!("PROVIDER_ID is a valid slug"))
}

fn parse_version(output: &str) -> Option<(u32, u32, u32)> {
    let mut parts = output.split_whitespace().next()?.split('.');
    let mut next = || parts.next()?.parse().ok();
    Some((next()?, next()?, next()?))
}

impl<S: ProcessSpawner> ClaudeProvider<S> {
    pub const fn new(spawner: S, config: ClaudeConfig) -> Self {
        Self { spawner, config }
    }

    fn command(&self, spec: &SessionSpec, launch: &Launch) -> CommandSpec {
        let session_flag = match launch {
            Launch::Start => "--session-id",
            Launch::Resume => "--resume",
        };
        let mut command = CommandSpec::new(&self.config.program)
            .args([
                "-p",
                "--input-format",
                "stream-json",
                "--output-format",
                "stream-json",
                "--verbose",
            ])
            .args([
                "--permission-prompts",
                "host",
                "--permission-prompt-tool",
                "stdio",
            ])
            .args(["--strict-mcp-config", "--mcp-config", NO_MCP_SERVERS])
            .args([session_flag, spec.session.as_str()])
            .cwd(&spec.cwd);
        if let Some(model) = &spec.model {
            command = command.args(["--model", model]);
        }
        if let Some(prompt) = &spec.append_system_prompt {
            command = command.args(["--append-system-prompt", prompt]);
        }
        if let Some(sources) = &self.config.setting_sources {
            command = command.args(["--setting-sources", sources]);
        }
        command.env_remove_prefixes = INHERITED_ENV_TO_DROP
            .iter()
            .map(|&p| p.to_owned())
            .collect();
        command
    }

    fn launch(&self, spec: &SessionSpec, launch: &Launch) -> Result<AgentRun, ProviderError> {
        let child = self.spawner.spawn(self.command(spec, launch))?;
        let (run, driver) = AgentRun::channel();
        tokio::spawn(driver::drive(child, driver));
        Ok(run)
    }
}

impl<S: ProcessSpawner> AgentProvider for ClaudeProvider<S> {
    fn id(&self) -> ProviderId {
        provider_id()
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            resume: true,
            permission_requests: true,
            interrupt: true,
        }
    }

    async fn probe(&self) -> Result<ProviderStatus, ProviderError> {
        let mut command = CommandSpec::new(&self.config.program).args(["--version"]);
        command.env_remove_prefixes = INHERITED_ENV_TO_DROP
            .iter()
            .map(|&p| p.to_owned())
            .collect();
        let output = self.spawner.run(command).await?;
        let text = String::from_utf8_lossy(&output.stdout).trim().to_owned();
        let probe_failed = |detail: String| ProviderError::Probe {
            provider: provider_id(),
            detail,
        };
        if !output.success() {
            return Err(probe_failed(format!(
                "--version exited with {:?}",
                output.code
            )));
        }
        let version = parse_version(&text)
            .ok_or_else(|| probe_failed(format!("unrecognised output {text:?}")))?;
        if version < MIN_VERSION {
            let (major, minor, patch) = MIN_VERSION;
            return Err(ProviderError::UnsupportedVersion {
                provider: provider_id(),
                found: text,
                required: format!("{major}.{minor}.{patch}"),
            });
        }
        Ok(ProviderStatus { version: text })
    }

    fn start(&self, spec: SessionSpec) -> Result<AgentRun, ProviderError> {
        self.launch(&spec, &Launch::Start)
    }

    fn resume(&self, spec: SessionSpec) -> Result<AgentRun, ProviderError> {
        self.launch(&spec, &Launch::Resume)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_parse_from_the_cli_banner() {
        assert_eq!(parse_version("2.1.334 (Claude Code)"), Some((2, 1, 334)));
        assert_eq!(parse_version("3.0.0"), Some((3, 0, 0)));
        assert_eq!(parse_version("claude 2.1"), None);
        assert_eq!(parse_version(""), None);
    }
}
