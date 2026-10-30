//! Length-prefixed framing over a stream: four bytes of length, big-endian,
//! then the bincode of one message.
//!
//! The engine owns the frame and never the message (plan section 2j): a
//! game's message enums, their order and their tags are the game's, and
//! they pass through here as any `Serialize` -- so the bytes a game puts on
//! the wire are exactly what they were when this file was the game's.

use serde::{de::DeserializeOwned, Serialize};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

/// FIX: bincode is not self-delimiting over a stream socket — two messages
/// written back to back will arrive as one contiguous byte stream with no
/// boundary. Without explicit framing, the reader can desync (read a
/// truncated or merged message) the moment two writes land in the same
/// TCP segment. We prefix every message with its length.
///
/// The cap every frame is held to unless the reader names a smaller one
/// (`read_message_within`). Sixteen megabytes is room for anything a server
/// sends; it is far more than anything a *client* sends, which is why the
/// server reads its clients with a cap of its own.
pub const MAX_MESSAGE_BYTES: u32 = 16 * 1024 * 1024;

/// How much of a frame is set aside before any of it has arrived.
///
/// **The length in front of a frame is a claim, and it used to be paid in
/// full up front**: four bytes saying sixteen megabytes were sixteen
/// megabytes allocated and zeroed before the first byte of them came -- on
/// a server, from anybody who could open a socket, as many times over as
/// they had sockets. Now a frame grows as its bytes arrive, so what it
/// costs is what was actually sent.
const FIRST_ALLOCATION: usize = 16 * 1024;

#[derive(Debug)]
pub enum NetError {
    Io(std::io::Error),
    Codec(bincode::Error),
    MessageTooLarge(u32),
}

impl From<std::io::Error> for NetError {
    fn from(e: std::io::Error) -> Self {
        NetError::Io(e)
    }
}

impl From<bincode::Error> for NetError {
    fn from(e: bincode::Error) -> Self {
        NetError::Codec(e)
    }
}

impl std::fmt::Display for NetError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            NetError::Io(e) => write!(f, "io error: {e}"),
            NetError::Codec(e) => write!(f, "codec error: {e}"),
            NetError::MessageTooLarge(n) => write!(f, "message too large: {n} bytes"),
        }
    }
}

impl std::error::Error for NetError {}

/// Serialises a message into its full on-the-wire form: the four-byte
/// length prefix followed by the bincode payload.
///
/// This is *the* definition of the framing. `write_message` goes through
/// it, and so does the server's broadcast path, which serialises a
/// message once and hands the same bytes to every recipient -- the two
/// paths cannot drift, because there is only one.
pub fn frame_message<T>(msg: &T) -> Result<Vec<u8>, NetError>
where
    T: Serialize,
{
    let payload = bincode::serialize(msg)?;
    let len = payload.len() as u32;
    let mut frame = Vec::with_capacity(4 + payload.len());
    frame.extend_from_slice(&len.to_be_bytes());
    frame.extend_from_slice(&payload);
    Ok(frame)
}

/// Writes bytes that `frame_message` already shaped. The prefix is part
/// of the frame, so this is a plain write -- nothing here to disagree
/// with what `write_message` would have produced.
pub async fn write_frame<W>(writer: &mut W, frame: &[u8]) -> Result<(), NetError>
where
    W: AsyncWriteExt + Unpin,
{
    writer.write_all(frame).await?;
    writer.flush().await?;
    Ok(())
}

pub async fn write_message<W, T>(writer: &mut W, msg: &T) -> Result<(), NetError>
where
    W: AsyncWriteExt + Unpin,
    T: Serialize,
{
    let frame = frame_message(msg)?;
    write_frame(writer, &frame).await
}

/// Reads one framed message, up to [`MAX_MESSAGE_BYTES`].
pub async fn read_message<R, T>(reader: &mut R) -> Result<T, NetError>
where
    R: AsyncReadExt + Unpin,
    T: DeserializeOwned,
{
    read_message_within(reader, MAX_MESSAGE_BYTES).await
}

/// Reads one framed message no longer than `max` bytes. A longer claim is
/// refused before any of it is read: the caller knows what it expects to
/// hear, and a server expecting a hello has no use for sixteen megabytes.
pub async fn read_message_within<R, T>(reader: &mut R, max: u32) -> Result<T, NetError>
where
    R: AsyncReadExt + Unpin,
    T: DeserializeOwned,
{
    let payload = read_frame_within(reader, max).await?;
    decode_message(&payload)
}

/// The message in a payload `read_frame_within` read.
pub fn decode_message<T: DeserializeOwned>(payload: &[u8]) -> Result<T, NetError> {
    Ok(bincode::deserialize(payload)?)
}

/// Reads one frame's payload, no longer than `max` bytes, without reading
/// what is in it -- for a caller that counts the bytes before it decodes.
/// The payload grows as it arrives (see [`FIRST_ALLOCATION`]).
pub async fn read_frame_within<R>(reader: &mut R, max: u32) -> Result<Vec<u8>, NetError>
where
    R: AsyncReadExt + Unpin,
{
    let mut len_buf = [0u8; 4];
    reader.read_exact(&mut len_buf).await?;
    let len = u32::from_be_bytes(len_buf);
    if len > max.min(MAX_MESSAGE_BYTES) {
        return Err(NetError::MessageTooLarge(len));
    }
    let mut payload = Vec::with_capacity((len as usize).min(FIRST_ALLOCATION));
    (&mut *reader).take(u64::from(len)).read_to_end(&mut payload).await?;
    if payload.len() != len as usize {
        return Err(NetError::Io(std::io::ErrorKind::UnexpectedEof.into()));
    }
    Ok(payload)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;

    /// Any message will do: the framing never looks inside one. A game
    /// keeps its own copy of this test that sends one of its real messages.
    #[derive(Debug, PartialEq, Serialize, Deserialize)]
    enum Message {
        Hello,
        Clock { tick: u64, time_of_day: f32, days: f64, jumps: u32 },
    }

    /// The pre-serialised broadcast path and the per-message path must
    /// put identical bytes on the wire. This is the property the whole
    /// arrangement rests on: a client cannot tell which path a message
    /// took, so the two producing different frames would be a silent
    /// protocol fork.
    #[tokio::test]
    async fn a_prebuilt_frame_matches_what_write_message_sends() {
        let msg = Message::Clock { tick: 12345, time_of_day: 0.25, days: 7.25, jumps: 2 };
        let frame = frame_message(&msg).expect("framing failed");

        let mut written: Vec<u8> = Vec::new();
        write_message(&mut written, &msg).await.expect("write failed");
        assert_eq!(frame, written, "the two send paths framed differently");

        let mut raw: Vec<u8> = Vec::new();
        write_frame(&mut raw, &frame).await.expect("write failed");
        assert_eq!(raw, written, "writing a prebuilt frame altered it");

        // ...and the frame is a real message, not merely self-consistent.
        let mut cursor = std::io::Cursor::new(written);
        let back: Message = read_message(&mut cursor).await.expect("read failed");
        assert_eq!(back, msg);
        assert_ne!(frame_message(&Message::Hello).expect("framing failed"), frame);
    }

    /// **A length past the cap is refused before anything is allocated**:
    /// the four bytes in front of a message are a claim the sender makes,
    /// and a claim of four gigabytes must cost the reader nothing.
    #[tokio::test]
    async fn a_frame_claiming_more_than_the_cap_is_refused_unread() {
        let mut bytes = (MAX_MESSAGE_BYTES + 1).to_be_bytes().to_vec();
        bytes.extend_from_slice(&[0; 16]);
        let mut cursor = std::io::Cursor::new(bytes);
        let back: Result<Message, _> = read_message(&mut cursor).await;
        assert!(matches!(back, Err(NetError::MessageTooLarge(n)) if n == MAX_MESSAGE_BYTES + 1));
    }

    /// The same for a reader's own, smaller cap -- a server reading a
    /// hello -- and a frame inside it still reads.
    #[tokio::test]
    async fn a_frame_past_the_readers_own_cap_is_refused_and_one_inside_it_reads() {
        let frame = frame_message(&Message::Clock { tick: 1, time_of_day: 0.5, days: 1.0, jumps: 0 }).unwrap();
        let size = frame.len() as u32 - 4;
        let mut cursor = std::io::Cursor::new(frame.clone());
        let back: Result<Message, _> = read_message_within(&mut cursor, size - 1).await;
        assert!(matches!(back, Err(NetError::MessageTooLarge(n)) if n == size));
        let mut cursor = std::io::Cursor::new(frame);
        let back: Message = read_message_within(&mut cursor, size).await.expect("a frame at the cap");
        assert!(matches!(back, Message::Clock { tick: 1, .. }));
    }

    /// **A frame that stops short is an error, not a short message**: the
    /// payload grows as bytes arrive, and running out before the length
    /// said must not hand back what came as if it were all.
    #[tokio::test]
    async fn a_frame_cut_short_is_an_error_and_not_a_shorter_message() {
        let mut bytes = 1000u32.to_be_bytes().to_vec();
        bytes.extend_from_slice(&[0; 10]);
        let mut cursor = std::io::Cursor::new(bytes);
        let back = read_frame_within(&mut cursor, 4096).await;
        assert!(matches!(back, Err(NetError::Io(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof));
    }
}
