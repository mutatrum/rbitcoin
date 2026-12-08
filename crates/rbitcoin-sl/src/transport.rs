//! Async self-framing Cap'n Proto transport for Stratum Local.
//!
//! Delegates wire framing to [`stratum_local::wire::tokio_io`] with write
//! timeouts and dynamic heap encoding buffers.

use std::io;
use std::time::Duration;
use stratum_local::{
    decode_frame, encode_frame, DecodeError, EncodeError, StratumMessage, MAX_FRAME_SIZE,
};
use tokio::io::{AsyncRead, AsyncWrite};

/// Initial heap buffer capacity for encoding ordinary Stratum Local messages.
const INITIAL_ENCODE_CAP: usize = 2048;

/// Read one complete self-framed Stratum Local message into `buf`.
///
/// Returns `Ok(false)` on a clean EOF before the first header byte.
pub async fn read_frame<R: AsyncRead + Unpin>(
    reader: &mut R,
    buf: &mut Vec<u8>,
) -> io::Result<bool> {
    stratum_local::read_frame(reader, buf, MAX_FRAME_SIZE).await
}

/// Write a pre-encoded frame and flush it within `timeout`.
pub async fn write_frame<W: AsyncWrite + Unpin>(
    writer: &mut W,
    frame: &[u8],
    timeout: Duration,
) -> io::Result<()> {
    tokio::time::timeout(timeout, stratum_local::write_frame(writer, frame))
        .await
        .map_err(|_| io::Error::new(io::ErrorKind::TimedOut, "sl: write timed out"))?
}

/// Encode a `StratumMessage` into a freshly allocated self-framed byte vector.
pub fn encode_message(msg: &StratumMessage<'_>) -> io::Result<Vec<u8>> {
    let mut cap = INITIAL_ENCODE_CAP;
    loop {
        let mut buf = vec![0u8; cap];
        match encode_frame(msg, &mut buf) {
            Ok(len) => {
                buf.truncate(len);
                return Ok(buf);
            }
            Err(EncodeError::BufferTooSmall) if cap < MAX_FRAME_SIZE => {
                cap = (cap * 2).min(MAX_FRAME_SIZE);
            }
            Err(e) => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!("sl: encode failed: {e:?}"),
                ));
            }
        }
    }
}

/// Decode a self-framed message from `frame`.
pub fn decode_message(frame: &[u8]) -> io::Result<StratumMessage<'_>> {
    decode_frame(frame).map_err(decode_err_to_io)
}

fn decode_err_to_io(err: DecodeError) -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        format!("sl: wire decode error: {err:?}"),
    )
}
