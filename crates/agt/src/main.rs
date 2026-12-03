use anyhow::{Result, bail};
use clap::{Parser, Subcommand};

#[derive(Debug, Parser)]
#[command(name = "agt", version, about = "Agenticator")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Clone, Copy, Subcommand)]
enum Command {
    Daemon,
    Proxy,
    Mcp,
}

impl Command {
    const fn name(self) -> &'static str {
        match self {
            Self::Daemon => "daemon",
            Self::Proxy => "proxy",
            Self::Mcp => "mcp",
        }
    }
}

fn run(cli: &Cli) -> Result<()> {
    bail!("`agt {}` is not implemented yet", cli.command.name())
}

fn main() -> Result<()> {
    run(&Cli::parse())
}

#[cfg(test)]
mod tests {
    use clap::CommandFactory as _;

    use super::*;

    #[test]
    fn cli_definition_is_valid() {
        Cli::command().debug_assert();
    }

    #[test]
    fn every_subcommand_reports_not_implemented() {
        for name in ["daemon", "proxy", "mcp"] {
            let cli = Cli::try_parse_from(["agt", name]).unwrap();
            let err = run(&cli).unwrap_err();
            assert!(err.to_string().contains("not implemented"), "{name}");
        }
    }

    #[test]
    fn unknown_subcommand_is_rejected() {
        assert!(Cli::try_parse_from(["agt", "bogus"]).is_err());
    }
}
