//! The connection's encryption: Bad Engine's (`bad_engine_net::secure`,
//! since step 10a-ii), spoken in this game's messages.
//!
//! The engine has the Noise handshake, the sealed records, the server's
//! key and its fingerprint, and why Noise and not TLS, and `NX` and not
//! `XX`. What is the game's is here: which of its messages say hello and
//! carry the two halves of the handshake, what a refusal is, what the
//! prologue mixes in -- and what a client says once the seal is on
//! (`Login`).
//!
//! ```text
//! client -> Hello { protocol_version, username: "" }     plain frame
//! client -> Handshake(-> e)                              plain frame
//! server -> Rejected(ProtocolMismatch) and close         plain frame, or
//! server -> Handshake(<- e, ee, s, es)                   plain frame
//! ...everything after this, both ways, sealed...
//! client -> Login { username, server_password, device_key }
//! server -> Welcome, or Rejected(reason)
//! ```
//!
//! An old client says `Hello` with its old number and reads a plain
//! `Rejected` back, which is what it always did. An old *server* reads the
//! new `Hello`, refuses the number and never looks at the handshake frame
//! behind it. The name is not in the plain `Hello` any more: it goes in
//! `Login`, sealed, so a listener does not even learn who is joining.
//!
//! **Every name that was here still is**, re-exported or kept with the
//! signature it had: `client_handshake(reader, writer)` and
//! `server_handshake(reader, writer, key)` are the engine's over
//! [`Door`], and `HandshakeError` is the engine's with this game's
//! refusal in it. Nothing that calls them changed, and the frames on the
//! wire are this game's enums' bytes as they were (`engine_gates`'
//! `wire_bytes` holds them).

use tokio::io::{AsyncReadExt, AsyncWriteExt};

use crate::net::{write_message, NetError};
use crate::protocol::{ClientMessage, DisconnectReason, ServerMessage, PROTOCOL_VERSION};

pub use bad_engine_net::secure::{
    fingerprint, from_hex, key_from_hex, random_bytes, sealed_size, to_hex, Answered, SecureReader, SecureStream,
    SecureWriter, ServerKey, Transport, BEFORE_THE_SEAL_MAX, MAX_PLAIN, MAX_RECORD, NOISE_PATTERN, RECORD_OVERHEAD,
};

/// Why a handshake did not end in a sealed connection -- the engine's,
/// with this game's refusal (`DisconnectReason`) in it.
pub type HandshakeError = bad_engine_net::secure::HandshakeError<DisconnectReason>;

/// This game's side of the engine's handshake: which of its messages are
/// the four frames, and what the prologue says.
pub struct Door;

impl bad_engine_net::secure::Handshake for Door {
    type Client = ClientMessage;
    type Server = ServerMessage;
    type Refusal = DisconnectReason;

    /// Mixed into the handshake on both sides, with the protocol version: a
    /// handshake between two builds that disagree on what the frames inside
    /// mean fails at the handshake rather than at the first frame. The word
    /// is the crate's old name and stays it: a new word here is a handshake
    /// no older build can finish, which is a protocol bump nobody asked for.
    fn prologue() -> Vec<u8> {
        let mut prologue = b"primitive ".to_vec();
        prologue.extend_from_slice(PROTOCOL_VERSION.as_bytes());
        prologue
    }

    /// The name is empty: it goes in `Login`, after the seal.
    fn hello() -> ClientMessage {
        ClientMessage::Hello {
            protocol_version: PROTOCOL_VERSION.into(),
            username: String::new(),
        }
    }

    fn offer(noise: Vec<u8>) -> ClientMessage {
        ClientMessage::Handshake(noise)
    }

    fn offered(message: ClientMessage) -> Result<Vec<u8>, ClientMessage> {
        match message {
            ClientMessage::Handshake(bytes) => Ok(bytes),
            other => Err(other),
        }
    }

    fn answer(noise: Vec<u8>) -> ServerMessage {
        ServerMessage::Handshake(noise)
    }

    fn answered(message: ServerMessage) -> Answered<ServerMessage, DisconnectReason> {
        match message {
            ServerMessage::Handshake(bytes) => Answered::Answer(bytes),
            ServerMessage::Rejected(reason) => Answered::Refused(reason),
            other => Answered::Other(other),
        }
    }
}

/// The client's half of the handshake: says `Hello`, offers its fresh key,
/// and comes back with the sealing keys and the server's permanent public
/// key -- which the caller must then check against what it remembers.
pub async fn client_handshake<R, W>(reader: &mut R, writer: &mut W) -> Result<(Transport, [u8; 32]), HandshakeError>
where
    R: AsyncReadExt + Unpin,
    W: AsyncWriteExt + Unpin,
{
    bad_engine_net::secure::client_handshake::<Door, _, _>(reader, writer).await
}

/// The server's half, after it has read `Hello` and checked its version:
/// reads the client's fresh key and answers with its own two.
pub async fn server_handshake<R, W>(reader: &mut R, writer: &mut W, key: &ServerKey) -> Result<Transport, HandshakeError>
where
    R: AsyncReadExt + Unpin,
    W: AsyncWriteExt + Unpin,
{
    bad_engine_net::secure::server_handshake::<Door, _, _>(reader, writer, key).await
}

/// What a client says, sealed, once the handshake is done.
#[derive(Debug, Clone, Default)]
pub struct Login {
    pub username: String,
    /// The server's own password, or empty.
    pub server_password: String,
    /// The key this device was given last time, or empty.
    pub device_key: String,
    /// The native Rust mods that must be on both ends (`rustmod::Side::Both`),
    /// sorted: what the server compares with its own.
    pub mods: Vec<crate::rustmod::ModTag>,
}

impl Login {
    pub fn named(username: &str) -> Self {
        Self {
            username: username.to_string(),
            ..Self::default()
        }
    }

    pub fn message(&self) -> ClientMessage {
        ClientMessage::Login {
            username: self.username.clone(),
            server_password: self.server_password.clone(),
            device_key: self.device_key.clone(),
            mods: self.mods.clone(),
        }
    }
}

/// Connects, seals and logs in, and hands back the stream and the server's
/// key, **without reading the answer**: what comes next may be `Welcome`,
/// a `Rejected`, or a window to fill in before either.
///
/// For tests and tools that drive a server from code. The game's own
/// client does the same steps in `net::network`, where it also has to
/// decide whether to trust the key.
pub async fn connect(
    address: &str,
    login: &Login,
) -> Result<(SecureStream<tokio::net::TcpStream>, [u8; 32]), HandshakeError> {
    let mut socket = tokio::net::TcpStream::connect(address)
        .await
        .map_err(|e| HandshakeError::Net(NetError::Io(e)))?;
    let _ = socket.set_nodelay(true);
    let (transport, server_key) = {
        let (mut read, mut write) = socket.split();
        client_handshake(&mut read, &mut write).await?
    };
    let mut stream = SecureStream::new(socket, transport);
    write_message(&mut stream, &login.message()).await?;
    Ok((stream, server_key))
}

#[cfg(test)]
#[path = "secure_tests.rs"]
mod tests;
