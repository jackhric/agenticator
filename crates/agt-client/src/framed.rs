//! Frames over tokio streams. Both ends of a connection use this.

use std::io;

use agt_protocol::frame::{FrameDecoder, FrameTooLarge, encode};
use tokio::io::{AsyncRead, AsyncReadExt as _, AsyncWrite, AsyncWriteExt as _};

const READ_CHUNK: usize = 8 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum FrameError {
    #[error(transparent)]
    TooLarge(#[from] FrameTooLarge),
    #[error("the connection closed in the middle of a frame")]
    Truncated,
    #[error(transparent)]
    Io(#[from] io::Error),
}

#[derive(Debug)]
pub struct FrameReader<R> {
    reader: R,
    decoder: FrameDecoder,
}

impl<R: AsyncRead + Unpin> FrameReader<R> {
    pub fn new(reader: R) -> Self {
        Self {
            reader,
            decoder: FrameDecoder::default(),
        }
    }

    /// `None` when the peer closed the connection between frames.
    pub async fn next(&mut self) -> Result<Option<Vec<u8>>, FrameError> {
        let mut chunk = [0_u8; READ_CHUNK];
        loop {
            if let Some(frame) = self.decoder.next_frame()? {
                return Ok(Some(frame));
            }
            let read = self.reader.read(&mut chunk).await?;
            let Some(bytes) = chunk.get(..read).filter(|bytes| !bytes.is_empty()) else {
                return if self.decoder.is_empty() {
                    Ok(None)
                } else {
                    Err(FrameError::Truncated)
                };
            };
            self.decoder.push(bytes);
        }
    }
}

pub async fn write_frame<W: AsyncWrite + Unpin>(
    writer: &mut W,
    payload: &[u8],
) -> Result<(), FrameError> {
    writer.write_all(&encode(payload)?).await?;
    writer.flush().await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn frames_cross_a_stream_and_end_cleanly() {
        let (mut near, far) = tokio::io::duplex(16);
        let writer = tokio::spawn(async move {
            write_frame(&mut near, b"first").await.unwrap();
            write_frame(&mut near, &[9; 5000]).await.unwrap();
        });
        let mut reader = FrameReader::new(far);
        assert_eq!(reader.next().await.unwrap().unwrap(), b"first");
        assert_eq!(reader.next().await.unwrap().unwrap(), vec![9; 5000]);
        writer.await.unwrap();
        assert!(reader.next().await.unwrap().is_none());
    }

    #[tokio::test]
    async fn a_connection_cut_inside_a_frame_is_an_error() {
        let (mut near, far) = tokio::io::duplex(64);
        near.write_all(&[0, 0, 0, 10, 1, 2]).await.unwrap();
        drop(near);
        let mut reader = FrameReader::new(far);
        assert!(matches!(reader.next().await, Err(FrameError::Truncated)));
    }
}
