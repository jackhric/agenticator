//! Finding and reaching the daemon on this machine.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use agt_protocol::events::EventEnvelope;
use serde::{Deserialize, Serialize};
use tokio::net::UnixStream;
use tokio::sync::mpsc;

use crate::Client;

pub const INFO_FILE: &str = "daemon.json";
pub const SOCKET_FILE: &str = "daemon.sock";

/// What a running daemon writes into its data directory so clients can find it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DaemonInfo {
    pub pid: u32,
    pub socket: PathBuf,
    pub version: String,
}

impl DaemonInfo {
    pub fn read(data_dir: &Path) -> io::Result<Self> {
        let text = fs::read_to_string(data_dir.join(INFO_FILE))?;
        serde_json::from_str(&text).map_err(io::Error::other)
    }
}

/// Connects to the daemon whose data directory is `data_dir`.
pub async fn connect(data_dir: &Path) -> io::Result<(Client, mpsc::Receiver<EventEnvelope>)> {
    let info = DaemonInfo::read(data_dir)?;
    let (reader, writer) = UnixStream::connect(&info.socket).await?.into_split();
    Ok(Client::connect(reader, writer))
}
