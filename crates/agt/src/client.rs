use std::path::Path;
use std::time::Duration;

use agt_client::{Client, ClientError};
use agt_domain::agents::Decision;
use agt_domain::hosts::HostPath;
use agt_domain::work::Column;
use agt_protocol::events::{Event, EventEnvelope};
use agt_protocol::methods::{
    AttemptApprove, AttemptGet, AttemptRef, AttemptReject, AttemptRejectParams, AttemptResume,
    BoardSubscribe, BoardSubscribeParams, DaemonHello, HelloParams, Method, PermissionAnswer,
    PermissionAnswerParams, ProjectList, ProjectOpen, ProjectOpenParams, ProtocolVersion,
    TaskCreate, TaskCreateParams, TaskStart, TaskStartParams,
};
use anyhow::{Context as _, Result, anyhow, bail};
use serde::de::DeserializeOwned;
use tokio::sync::mpsc;
use tokio::time::timeout;

use crate::{AttemptCommand, Command, PermissionArgs, ProjectCommand, TaskCommand, print_json};

/// Parses a command-line string into a domain type, with the type's own error message.
fn parse<T: DeserializeOwned>(what: &str, value: &str) -> Result<T> {
    serde_json::from_value(serde_json::Value::String(value.to_owned()))
        .with_context(|| format!("invalid {what}"))
}

async fn call<M: Method>(client: &Client, params: &M::Params) -> Result<M::Result> {
    client.call::<M>(params).await.map_err(|error| match error {
        ClientError::Rpc(error) => anyhow!("{} ({:?})", error.message, error.data.kind),
        other @ (ClientError::Protocol(_) | ClientError::Frame(_) | ClientError::Closed) => {
            anyhow!(other)
        }
    })
}

async fn show<M: Method>(client: &Client, params: &M::Params) -> Result<()>
where
    M::Result: serde::Serialize,
{
    print_json(&call::<M>(client, params).await?)
}

pub(crate) async fn run(data_dir: &Path, command: Command) -> Result<()> {
    let (client, events) = agt_client::local::connect(data_dir)
        .await
        .with_context(|| {
            format!(
                "no daemon is running for {} (start one with `agt daemon`)",
                data_dir.display()
            )
        })?;
    let hello = HelloParams {
        protocol: ProtocolVersion::CURRENT,
    };
    call::<DaemonHello>(&client, &hello).await?;

    match command {
        Command::Project(ProjectCommand::Open { dir }) => {
            let dir = dir
                .canonicalize()
                .with_context(|| format!("resolving {}", dir.display()))?;
            let root = HostPath::try_from(dir.to_string_lossy().into_owned())?;
            show::<ProjectOpen>(&client, &ProjectOpenParams { root }).await
        }
        Command::Project(ProjectCommand::List) => show::<ProjectList>(&client, &()).await,
        Command::Task(TaskCommand::Create {
            project,
            title,
            prompt,
            base,
        }) => {
            let params = TaskCreateParams {
                project: parse("project id", &project)?,
                title: parse("title", &title)?,
                prompt,
                base: base
                    .as_deref()
                    .map(|base| parse("base branch", base))
                    .transpose()?,
            };
            show::<TaskCreate>(&client, &params).await
        }
        Command::Task(TaskCommand::Start { task }) => {
            let task = parse("task id", &task)?;
            show::<TaskStart>(&client, &TaskStartParams { task }).await
        }
        Command::Task(TaskCommand::Wait {
            project,
            task,
            column,
            timeout_secs,
        }) => {
            let wanted: Column = parse("column", &column)?;
            let waiting = wait_for_column(&client, events, &project, &task, wanted);
            timeout(Duration::from_secs(timeout_secs), waiting)
                .await
                .map_err(|_| {
                    anyhow!("task {task} did not reach {column} within {timeout_secs} s")
                })?
        }
        Command::Attempt(command) => attempt(&client, command).await,
        Command::Board { project } => {
            let project = parse("project id", &project)?;
            show::<BoardSubscribe>(&client, &BoardSubscribeParams { project }).await
        }
        Command::Permission(PermissionArgs {
            request,
            allow,
            deny,
        }) => {
            let decision = match deny {
                Some(message) if !allow => Decision::Deny { message },
                Some(_) | None => Decision::Allow,
            };
            let params = PermissionAnswerParams {
                request: parse("request id", &request)?,
                decision,
            };
            show::<PermissionAnswer>(&client, &params).await
        }
        Command::Daemon { .. } | Command::Proxy | Command::Mcp => bail!("not a client command"),
    }
}

async fn attempt(client: &Client, command: AttemptCommand) -> Result<()> {
    let by_id = |attempt: &str| -> Result<AttemptRef> {
        Ok(AttemptRef {
            attempt: parse("attempt id", attempt)?,
        })
    };
    match command {
        AttemptCommand::Show { attempt } => show::<AttemptGet>(client, &by_id(&attempt)?).await,
        AttemptCommand::Approve { attempt } => {
            show::<AttemptApprove>(client, &by_id(&attempt)?).await
        }
        AttemptCommand::Resume { attempt } => {
            show::<AttemptResume>(client, &by_id(&attempt)?).await
        }
        AttemptCommand::Reject { attempt, feedback } => {
            let params = AttemptRejectParams {
                attempt: parse("attempt id", &attempt)?,
                feedback,
            };
            show::<AttemptReject>(client, &params).await
        }
    }
}

async fn wait_for_column(
    client: &Client,
    mut events: mpsc::Receiver<EventEnvelope>,
    project: &str,
    task: &str,
    wanted: Column,
) -> Result<()> {
    let params = BoardSubscribeParams {
        project: parse("project id", project)?,
    };
    let board = call::<BoardSubscribe>(client, &params).await?;
    let card = board
        .cards
        .into_iter()
        .find(|card| card.task.id.as_str() == task);
    let mut card = card.with_context(|| format!("project {project} has no task {task}"))?;
    loop {
        if card.column == wanted {
            return print_json(&card);
        }
        let envelope = events
            .recv()
            .await
            .context("the daemon closed the connection")?;
        if let Event::CardChanged { card: changed, .. } = envelope.event
            && changed.task.id == card.task.id
        {
            card = changed;
        }
    }
}
