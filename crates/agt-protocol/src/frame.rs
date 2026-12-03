//! Framing: each message is a 4-byte big-endian length, then that many bytes
//! of JSON. This module does no IO, so any transport can use it.

use agt_domain::kernel::ErrorKind;

pub const MAX_FRAME_LEN: usize = 16 * 1024 * 1024;
const HEADER_LEN: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("frame of {len} bytes exceeds the {MAX_FRAME_LEN}-byte limit")]
pub struct FrameTooLarge {
    pub len: usize,
}

impl FrameTooLarge {
    #[must_use]
    pub const fn kind(&self) -> ErrorKind {
        ErrorKind::Invalid
    }
}

pub fn encode(payload: &[u8]) -> Result<Vec<u8>, FrameTooLarge> {
    let len = payload.len();
    let header = u32::try_from(len)
        .ok()
        .filter(|_| len <= MAX_FRAME_LEN)
        .ok_or(FrameTooLarge { len })?;
    let mut frame = Vec::with_capacity(HEADER_LEN + len);
    frame.extend_from_slice(&header.to_be_bytes());
    frame.extend_from_slice(payload);
    Ok(frame)
}

/// Feed it bytes as they arrive, in any chunking, and take whole frames out.
#[derive(Debug, Default)]
pub struct FrameDecoder {
    buffer: Vec<u8>,
}

impl FrameDecoder {
    pub fn push(&mut self, bytes: &[u8]) {
        self.buffer.extend_from_slice(bytes);
    }

    pub fn next_frame(&mut self) -> Result<Option<Vec<u8>>, FrameTooLarge> {
        let Some((header, rest)) = self.buffer.split_first_chunk::<HEADER_LEN>() else {
            return Ok(None);
        };
        let len = usize::try_from(u32::from_be_bytes(*header)).unwrap_or(usize::MAX);
        if len > MAX_FRAME_LEN {
            return Err(FrameTooLarge { len });
        }
        let Some(payload) = rest.get(..len) else {
            return Ok(None);
        };
        let payload = payload.to_vec();
        self.buffer.drain(..HEADER_LEN + len);
        Ok(Some(payload))
    }

    /// True when the stream ended between frames, not inside one.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.buffer.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_survive_any_chunking() {
        let messages: [&[u8]; 4] = [b"{}", b"", b"{\"jsonrpc\":\"2.0\"}", &[7; 300]];
        let stream: Vec<u8> = messages.iter().flat_map(|m| encode(m).unwrap()).collect();
        for chunk_size in [1, 2, 3, 5, 64, stream.len()] {
            let mut decoder = FrameDecoder::default();
            let mut frames = Vec::new();
            for chunk in stream.chunks(chunk_size) {
                decoder.push(chunk);
                while let Some(frame) = decoder.next_frame().unwrap() {
                    frames.push(frame);
                }
            }
            assert_eq!(frames, messages, "chunk size {chunk_size}");
            assert!(decoder.is_empty());
        }
    }

    #[test]
    fn a_partial_frame_is_not_empty() {
        let mut decoder = FrameDecoder::default();
        decoder.push(&encode(b"hello").unwrap()[..6]);
        assert_eq!(decoder.next_frame().unwrap(), None);
        assert!(!decoder.is_empty());
    }

    #[test]
    fn oversized_frames_are_refused_in_both_directions() {
        let too_long = vec![0; MAX_FRAME_LEN + 1];
        assert_eq!(
            encode(&too_long),
            Err(FrameTooLarge {
                len: MAX_FRAME_LEN + 1
            })
        );
        assert!(encode(&too_long[..MAX_FRAME_LEN]).is_ok());

        let mut decoder = FrameDecoder::default();
        decoder.push(&u32::MAX.to_be_bytes());
        let error = decoder.next_frame().unwrap_err();
        assert_eq!(error.kind(), ErrorKind::Invalid);
    }
}
