pub mod affected;
pub mod arch;
pub mod codegen;
pub mod workspace;

use std::io::{self, Read as _, Write as _};
use std::path::PathBuf;

use anyhow::{Context as _, Result, bail};
use clap::{Parser, Subcommand};

#[derive(Debug, Parser)]
#[command(name = "xtask")]
struct Cli {
    #[command(subcommand)]
    command: Task,
}

#[derive(Debug, Subcommand)]
enum Task {
    ArchCheck,
    Affected {
        /// Changed paths relative to the repository root. Read from stdin when omitted.
        paths: Vec<PathBuf>,
    },
    Gen,
}

fn main() -> Result<()> {
    match Cli::parse().command {
        Task::ArchCheck => {
            let ws = workspace::load()?;
            let violations = arch::check(&ws.dependency_graph());
            if violations.is_empty() {
                writeln!(io::stdout(), "arch-check: {} crates ok", ws.members.len())?;
                return Ok(());
            }
            for violation in &violations {
                writeln!(io::stderr(), "arch-check: {violation}")?;
            }
            bail!("{} layering violation(s)", violations.len())
        }
        Task::Affected { paths } => {
            let paths = if paths.is_empty() {
                let mut input = String::new();
                io::stdin()
                    .read_to_string(&mut input)
                    .context("reading stdin")?;
                input
                    .lines()
                    .filter(|l| !l.trim().is_empty())
                    .map(PathBuf::from)
                    .collect()
            } else {
                paths
            };
            let ws = workspace::load()?;
            let flags = affected::select(&ws, &paths).flags();
            writeln!(io::stdout(), "{flags}")?;
            Ok(())
        }
        Task::Gen => codegen::run(),
    }
}
