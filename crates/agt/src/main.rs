use std::io::{self, Write as _};
use std::path::PathBuf;

use agt_daemon::ProviderChoice;
use anyhow::{Context as _, Result, bail};
use clap::{Args, Parser, Subcommand};

#[cfg(unix)]
mod client;
#[cfg(unix)]
mod daemon;

#[derive(Debug, Parser)]
#[command(
    name = "agt",
    version,
    about = "Agenticator: run coding agents in git worktrees"
)]
struct Cli {
    /// Where the daemon keeps its database, socket and worktrees.
    #[arg(long, global = true, env = "AGT_DATA_DIR")]
    data_dir: Option<PathBuf>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Run the daemon in the foreground.
    Daemon {
        /// `claude`, or `fake:<script.json>` to replay a scripted agent.
        #[arg(long, default_value = "claude")]
        provider: ProviderChoice,
    },
    #[command(subcommand)]
    Project(ProjectCommand),
    #[command(subcommand)]
    Task(TaskCommand),
    #[command(subcommand)]
    Attempt(AttemptCommand),
    /// Show a project's board.
    Board { project: String },
    /// Answer an agent's permission request.
    Permission(PermissionArgs),
    /// Not implemented yet.
    Proxy,
    /// Not implemented yet.
    Mcp,
}

#[derive(Debug, Subcommand)]
enum ProjectCommand {
    /// Register the git repository that contains a folder.
    Open {
        dir: PathBuf,
    },
    List,
}

#[derive(Debug, Subcommand)]
enum TaskCommand {
    Create {
        #[arg(long)]
        project: String,
        #[arg(long)]
        title: String,
        #[arg(long)]
        prompt: String,
        /// Branch to start from and merge into. Defaults to the project's branch.
        #[arg(long)]
        base: Option<String>,
    },
    /// Start an agent on the task.
    Start { task: String },
    /// Block until the task's card is in a column.
    Wait {
        project: String,
        task: String,
        /// One of: backlog, building, validating, `in_review`, ready, archived.
        #[arg(long)]
        column: String,
        #[arg(long, default_value_t = 600)]
        timeout_secs: u64,
    },
}

#[derive(Debug, Subcommand)]
enum AttemptCommand {
    /// The attempt, its transcript, pending permission requests and diff.
    Show { attempt: String },
    /// Merge the attempt into its base branch.
    Approve { attempt: String },
    /// Send the attempt back to the agent.
    Reject {
        attempt: String,
        #[arg(long)]
        feedback: String,
    },
    /// Continue an interrupted attempt.
    Resume { attempt: String },
}

#[derive(Debug, Args)]
struct PermissionArgs {
    request: String,
    #[arg(long, conflicts_with = "deny")]
    allow: bool,
    /// Refuse, with a message the agent sees.
    #[arg(long, required_unless_present = "allow")]
    deny: Option<String>,
}

#[expect(
    clippy::disallowed_methods,
    reason = "the binary's wiring is where the environment is read, once"
)]
fn default_data_dir() -> Result<PathBuf> {
    if let Ok(data_home) = std::env::var("XDG_DATA_HOME")
        && !data_home.is_empty()
    {
        return Ok(PathBuf::from(data_home).join("agt"));
    }
    let home = std::env::var("HOME").context("set --data-dir or AGT_DATA_DIR: HOME is not set")?;
    Ok(PathBuf::from(home).join(".local/share/agt"))
}

fn print_json<T: serde::Serialize>(value: &T) -> Result<()> {
    let mut stdout = io::stdout().lock();
    serde_json::to_writer_pretty(&mut stdout, value)?;
    writeln!(stdout)?;
    Ok(())
}

#[cfg(unix)]
async fn run(cli: Cli) -> Result<()> {
    let data_dir = match cli.data_dir {
        Some(dir) => dir,
        None => default_data_dir()?,
    };
    match cli.command {
        Command::Daemon { provider } => daemon::run(&data_dir, &provider).await,
        Command::Proxy => bail!("`agt proxy` is not implemented yet"),
        Command::Mcp => bail!("`agt mcp` is not implemented yet"),
        command @ (Command::Project(_)
        | Command::Task(_)
        | Command::Attempt(_)
        | Command::Board { .. }
        | Command::Permission(_)) => client::run(&data_dir, command).await,
    }
}

#[cfg(not(unix))]
async fn run(_cli: Cli) -> Result<()> {
    bail!("agt does not run on this platform yet; Windows support comes with named pipes")
}

#[tokio::main]
async fn main() -> Result<()> {
    run(Cli::parse()).await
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
    fn permission_needs_exactly_one_decision() {
        assert!(Cli::try_parse_from(["agt", "permission", "r1", "--allow"]).is_ok());
        assert!(Cli::try_parse_from(["agt", "permission", "r1", "--deny", "no"]).is_ok());
        assert!(Cli::try_parse_from(["agt", "permission", "r1"]).is_err());
        assert!(
            Cli::try_parse_from(["agt", "permission", "r1", "--allow", "--deny", "no"]).is_err()
        );
    }

    #[test]
    fn the_provider_flag_is_validated() {
        assert!(Cli::try_parse_from(["agt", "daemon", "--provider", "fake:s.json"]).is_ok());
        assert!(Cli::try_parse_from(["agt", "daemon", "--provider", "nope"]).is_err());
    }
}
