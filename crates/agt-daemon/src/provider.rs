use std::fs;
use std::path::PathBuf;
use std::str::FromStr;

use agt_core::agent::{AgentProvider, AgentRun, ProviderError, ProviderStatus, SessionSpec};
use agt_domain::agents::{Capabilities, ProviderId};
use agt_host::TokioSpawner;
use agt_provider_claude::{ClaudeConfig, ClaudeProvider};
use agt_testkit::provider::{FakeProvider, FakeScript};

/// Which agent the daemon runs, as given on the command line: `claude`, or
/// `fake:<script.json>` to replay a scripted session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProviderChoice {
    Claude,
    Fake(PathBuf),
}

impl FromStr for ProviderChoice {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.split_once(':') {
            None if s == "claude" => Ok(Self::Claude),
            Some(("fake", path)) if !path.is_empty() => Ok(Self::Fake(PathBuf::from(path))),
            _ => Err(format!(
                "unknown provider {s:?}; use `claude` or `fake:<script.json>`"
            )),
        }
    }
}

#[derive(Debug, Clone)]
pub enum AnyProvider {
    Claude(ClaudeProvider<TokioSpawner>),
    Fake(FakeProvider),
}

impl AnyProvider {
    pub fn load(choice: &ProviderChoice) -> Result<Self, String> {
        match choice {
            ProviderChoice::Claude => Ok(Self::Claude(ClaudeProvider::new(
                TokioSpawner,
                ClaudeConfig::default(),
            ))),
            ProviderChoice::Fake(path) => {
                let text = fs::read_to_string(path)
                    .map_err(|e| format!("reading {}: {e}", path.display()))?;
                let script: FakeScript = serde_json::from_str(&text)
                    .map_err(|e| format!("parsing {}: {e}", path.display()))?;
                Ok(Self::Fake(FakeProvider::new(script)))
            }
        }
    }
}

impl AgentProvider for AnyProvider {
    fn id(&self) -> ProviderId {
        match self {
            Self::Claude(provider) => provider.id(),
            Self::Fake(provider) => provider.id(),
        }
    }

    fn capabilities(&self) -> Capabilities {
        match self {
            Self::Claude(provider) => provider.capabilities(),
            Self::Fake(provider) => provider.capabilities(),
        }
    }

    async fn probe(&self) -> Result<ProviderStatus, ProviderError> {
        match self {
            Self::Claude(provider) => provider.probe().await,
            Self::Fake(provider) => provider.probe().await,
        }
    }

    fn start(&self, spec: SessionSpec) -> Result<AgentRun, ProviderError> {
        match self {
            Self::Claude(provider) => provider.start(spec),
            Self::Fake(provider) => provider.start(spec),
        }
    }

    fn resume(&self, spec: SessionSpec) -> Result<AgentRun, ProviderError> {
        match self {
            Self::Claude(provider) => provider.resume(spec),
            Self::Fake(provider) => provider.resume(spec),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn provider_choices_parse() {
        assert_eq!("claude".parse(), Ok(ProviderChoice::Claude));
        assert_eq!(
            "fake:/tmp/script.json".parse(),
            Ok(ProviderChoice::Fake(PathBuf::from("/tmp/script.json")))
        );
        for bad in ["", "fake", "fake:", "gpt", "claude:x"] {
            assert!(bad.parse::<ProviderChoice>().is_err(), "{bad}");
        }
    }

    #[test]
    fn a_missing_or_malformed_script_is_reported_with_its_path() {
        let missing = ProviderChoice::Fake(PathBuf::from("/no/such/script.json"));
        assert!(
            AnyProvider::load(&missing)
                .unwrap_err()
                .contains("/no/such/script.json")
        );
    }
}
