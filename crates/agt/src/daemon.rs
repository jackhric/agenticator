use std::path::Path;

use agt_daemon::{ProviderChoice, run_daemon};
use anyhow::Result;
use tokio::signal::unix::{SignalKind, signal};

async fn stop_signal() -> Result<()> {
    let mut terminate = signal(SignalKind::terminate())?;
    tokio::select! {
        result = tokio::signal::ctrl_c() => result?,
        _ = terminate.recv() => {}
    }
    Ok(())
}

pub(crate) async fn run(data_dir: &Path, provider: &ProviderChoice) -> Result<()> {
    let (stopped_tx, stopped) = tokio::sync::oneshot::channel();
    tokio::spawn(async move {
        let _receiver_gone = stopped_tx.send(stop_signal().await);
    });
    let shutdown = async {
        let _signal_task_gone = stopped.await;
    };
    Ok(run_daemon(data_dir, provider, shutdown).await?)
}
