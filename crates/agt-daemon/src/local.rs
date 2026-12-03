use std::fs::{self, DirBuilder, Permissions};
use std::io;
use std::os::unix::fs::{DirBuilderExt as _, PermissionsExt as _};
use std::path::{Path, PathBuf};

use agt_client::local::{DaemonInfo, INFO_FILE, SOCKET_FILE};
use agt_core::agent::AgentProvider;
use agt_domain::hosts::HostPath;
use agt_store::SqliteStore;
use tokio::net::UnixListener;

use crate::app::{App, Config};
use crate::error::AppError;
use crate::ids::UuidIds;
use crate::provider::{AnyProvider, ProviderChoice};
use crate::server::serve;

const DATABASE_FILE: &str = "agt.sqlite";
const WORKTREES_DIR: &str = "worktrees";

#[derive(Debug, thiserror::Error)]
pub enum DaemonError {
    #[error("{path}: {source}")]
    DataDir { path: PathBuf, source: io::Error },
    #[error("{0}")]
    Provider(String),
    #[error(transparent)]
    App(#[from] AppError),
}

/// Opens the database in `data_dir`, recovers interrupted attempts and serves
/// local clients until `shutdown` resolves.
pub async fn run_daemon(
    data_dir: &Path,
    provider: &ProviderChoice,
    shutdown: impl Future<Output = ()>,
) -> Result<(), DaemonError> {
    let data_dir_error = |source| DaemonError::DataDir {
        path: data_dir.to_owned(),
        source,
    };
    fs::create_dir_all(data_dir).map_err(data_dir_error)?;
    let data_dir = data_dir.canonicalize().map_err(data_dir_error)?;
    let worktrees = data_dir.join(WORKTREES_DIR).to_string_lossy().into_owned();
    let config = Config {
        worktrees: HostPath::try_from(worktrees).map_err(AppError::from)?,
    };

    let store = SqliteStore::open(&data_dir.join(DATABASE_FILE)).map_err(AppError::from)?;
    let provider = AnyProvider::load(provider).map_err(DaemonError::Provider)?;
    let app = App::new(store, provider, Box::new(UuidIds), config)?;
    app.recover()?;
    run_local(app, &data_dir, shutdown)
        .await
        .map_err(data_dir_error)
}

/// `sockaddr_un` holds 108 bytes on Linux and 104 on macOS, including the NUL.
const MAX_SOCKET_PATH: usize = 100;
const OWNER_ONLY_DIR: u32 = 0o700;
const OWNER_ONLY_FILE: u32 = 0o600;

fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// The socket lives in the data directory unless that makes its path too long
/// to bind. Then it goes in a private directory under the system temp
/// directory, named after the data directory. Clients find it either way
/// through `daemon.json`.
fn socket_path(data_dir: &Path) -> io::Result<(PathBuf, Option<PathBuf>)> {
    let preferred = data_dir.join(SOCKET_FILE);
    if preferred.as_os_str().len() <= MAX_SOCKET_PATH {
        return Ok((preferred, None));
    }
    let name = format!(
        "agt-{:016x}",
        fnv1a(data_dir.as_os_str().as_encoded_bytes())
    );
    let runtime_dir = std::env::temp_dir().join(name);
    match DirBuilder::new().mode(OWNER_ONLY_DIR).create(&runtime_dir) {
        Err(error) if error.kind() != io::ErrorKind::AlreadyExists => return Err(error),
        Ok(()) | Err(_) => {}
    }
    // Fails if another user created the directory first, which is what we want.
    fs::set_permissions(&runtime_dir, Permissions::from_mode(OWNER_ONLY_DIR))?;
    let socket = runtime_dir.join(SOCKET_FILE);
    if socket.as_os_str().len() > MAX_SOCKET_PATH {
        return Err(io::Error::other(format!(
            "no socket path short enough: {} is over {MAX_SOCKET_PATH} bytes",
            socket.display()
        )));
    }
    Ok((socket, Some(runtime_dir)))
}

/// Serves clients on a Unix socket until `shutdown` resolves. The socket and
/// the directory holding it are accessible to the current user only; the
/// daemon opens no network port.
pub async fn run_local<P: AgentProvider + 'static>(
    app: App<P>,
    data_dir: &Path,
    shutdown: impl Future<Output = ()>,
) -> io::Result<()> {
    DirBuilder::new()
        .recursive(true)
        .mode(OWNER_ONLY_DIR)
        .create(data_dir)?;
    fs::set_permissions(data_dir, Permissions::from_mode(OWNER_ONLY_DIR))?;

    let (socket, runtime_dir) = socket_path(data_dir)?;
    match fs::remove_file(&socket) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
        Ok(()) | Err(_) => {}
    }
    let listener = UnixListener::bind(&socket)?;
    fs::set_permissions(&socket, Permissions::from_mode(OWNER_ONLY_FILE))?;

    let info = DaemonInfo {
        pid: std::process::id(),
        socket: socket.clone(),
        version: env!("CARGO_PKG_VERSION").to_owned(),
    };
    let info_file = data_dir.join(INFO_FILE);
    fs::write(
        &info_file,
        serde_json::to_vec_pretty(&info).map_err(io::Error::other)?,
    )?;

    tokio::pin!(shutdown);
    let served = loop {
        tokio::select! {
            accepted = listener.accept() => match accepted {
                Ok((stream, _)) => {
                    let (reader, writer) = stream.into_split();
                    tokio::spawn(serve(app.clone(), reader, writer));
                }
                Err(error) => break Err(error),
            },
            () = &mut shutdown => break Ok(()),
        }
    };

    let _already_gone = fs::remove_file(&info_file);
    let _already_gone = fs::remove_file(&socket);
    if let Some(runtime_dir) = runtime_dir {
        let _not_empty = fs::remove_dir(runtime_dir);
    }
    served
}
