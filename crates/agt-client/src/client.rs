use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use agt_protocol::events::EventEnvelope;
use agt_protocol::methods::Method;
use agt_protocol::rpc::{Message, ProtocolError, Request, RequestId, Response, RpcError};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::{mpsc, oneshot};

use crate::framed::{FrameError, FrameReader, write_frame};

const BUFFER: usize = 256;

#[derive(Debug, thiserror::Error)]
pub enum ClientError {
    /// The daemon answered with an error.
    #[error(transparent)]
    Rpc(#[from] RpcError),
    #[error(transparent)]
    Protocol(#[from] ProtocolError),
    #[error(transparent)]
    Frame(#[from] FrameError),
    #[error("the connection to the daemon closed")]
    Closed,
}

type Pending = Arc<Mutex<HashMap<RequestId, oneshot::Sender<Response>>>>;

/// A typed JSON-RPC client over any byte stream.
#[derive(Debug)]
pub struct Client {
    outgoing: mpsc::Sender<Vec<u8>>,
    pending: Pending,
    next_id: AtomicU64,
}

impl Client {
    /// Returns the client and the stream of events the daemon pushes.
    /// Must be called inside a tokio runtime.
    pub fn connect<R, W>(reader: R, mut writer: W) -> (Self, mpsc::Receiver<EventEnvelope>)
    where
        R: AsyncRead + Unpin + Send + 'static,
        W: AsyncWrite + Unpin + Send + 'static,
    {
        let (outgoing, mut frames) = mpsc::channel::<Vec<u8>>(BUFFER);
        let (events_tx, events_rx) = mpsc::channel(BUFFER);
        let pending = Pending::default();

        tokio::spawn(async move {
            while let Some(frame) = frames.recv().await {
                if write_frame(&mut writer, &frame).await.is_err() {
                    break;
                }
            }
        });

        let waiting = Arc::clone(&pending);
        tokio::spawn(async move {
            let mut reader = FrameReader::new(reader);
            while let Ok(Some(frame)) = reader.next().await {
                match Message::parse(&frame) {
                    Ok(Message::Response(response)) => {
                        let waiter = waiting
                            .lock()
                            .unwrap_or_else(PoisonError::into_inner)
                            .remove(&response.id);
                        if let Some(waiter) = waiter {
                            let _caller_gone = waiter.send(response);
                        }
                    }
                    Ok(Message::Notification(notification)) => {
                        if let Ok(event) = notification.as_event()
                            && events_tx.send(event).await.is_err()
                        {
                            break;
                        }
                    }
                    Ok(Message::Request(_)) | Err(_) => {}
                }
            }
            // Dropping the waiters makes every in-flight call fail with `Closed`.
            waiting
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clear();
        });

        let client = Self {
            outgoing,
            pending,
            next_id: AtomicU64::new(1),
        };
        (client, events_rx)
    }

    pub async fn call<M: Method>(&self, params: &M::Params) -> Result<M::Result, ClientError> {
        let id = RequestId(self.next_id.fetch_add(1, Ordering::Relaxed));
        let request = Request::new::<M>(id, params)?;
        let frame = serde_json::to_vec(&request).map_err(|source| ProtocolError::Malformed {
            what: "request",
            source,
        })?;

        let (waiter, response) = oneshot::channel();
        self.pending
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(id, waiter);
        if self.outgoing.send(frame).await.is_err() {
            self.pending
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .remove(&id);
            return Err(ClientError::Closed);
        }
        let response = response.await.map_err(|_| ClientError::Closed)?;
        Ok(response.result::<M>()??)
    }
}
