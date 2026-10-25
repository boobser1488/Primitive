//! Length-prefixed framing over a stream.
//!
//! **The frame is the engine's** (`bad_engine_core::net`, Bad Engine step
//! 4) and the messages are the game's: `protocol` says what is sent, and
//! this is how it is wrapped, re-exported so `net::write_message` is the
//! path it always was. The bytes did not move -- the wire-bytes gate frames
//! every message through here.

pub use bad_engine_core::net::*;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::ServerMessage;

    /// The pre-serialised broadcast path and the per-message path must
    /// put identical bytes on the wire. This is the property the whole
    /// arrangement rests on: a client cannot tell which path a message
    /// took, so the two producing different frames would be a silent
    /// protocol fork. The engine holds it for any message; this holds it
    /// for one of the game's real ones, which is what a client reads.
    #[tokio::test]
    async fn a_prebuilt_frame_matches_what_write_message_sends() {
        let msg = ServerMessage::TimeSync {
            tick: 12345,
            time_of_day: 0.25,
            world_days: 7.25,
            jumps: 2,
        };
        let frame = frame_message(&msg).expect("framing failed");

        let mut written: Vec<u8> = Vec::new();
        write_message(&mut written, &msg).await.expect("write failed");
        assert_eq!(frame, written, "the two send paths framed differently");

        let mut raw: Vec<u8> = Vec::new();
        write_frame(&mut raw, &frame).await.expect("write failed");
        assert_eq!(raw, written, "writing a prebuilt frame altered it");

        // ...and the frame is a real message, not merely self-consistent.
        let mut cursor = std::io::Cursor::new(written);
        let back: ServerMessage = read_message(&mut cursor).await.expect("read failed");
        assert!(matches!(back, ServerMessage::TimeSync { tick: 12345, .. }));
    }
}
