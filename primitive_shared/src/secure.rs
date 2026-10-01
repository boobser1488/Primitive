//! The connection's encryption.
//!
//! Everything after the first two messages is sealed: what is typed into
//! chat, where everybody is, and -- the reason this exists at all -- the
//! passwords that `ClientMessage::Login` and a server's windows carry. On a
//! plain socket every one of those is readable by anyone on the same
//! Wi-Fi, and a password sent that way is a password given away.
//!
//! ## What is used, and what was not
//!
//! **The Noise protocol framework, pattern `NX`, via `snow`:**
//! `Noise_NX_25519_ChaChaPoly_BLAKE2s`. Two messages and it is done: the
//! client sends a fresh key, the server answers with its own fresh key
//! and its permanent one, and from there both directions are sealed with
//! ChaCha20-Poly1305 under keys nobody watching can work out. The server
//! proves it holds its permanent key; the client remembers that key the
//! first time and says so loudly if it ever changes (see
//! `primitive_client::net::trust`).
//!
//! Rejected: **TLS (`rustls`)**. It is the obvious answer and it answers a
//! question this game does not ask. TLS is built around certificates and
//! the authorities that sign them, and a game server run on somebody's
//! spare computer has neither -- so every use of it here would be a
//! self-signed certificate checked by a custom verifier that throws away
//! everything TLS adds over Noise, while still linking a certificate
//! parser and (with the default backend) a C and assembly crypto library
//! that has to be cross-compiled for a phone. Noise's answer to "who is
//! this server" is a bare public key, which is exactly what remembering a
//! server by its key needs and nothing more.
//!
//! Rejected: **`XX`, the pattern suggested first.** It authenticates both
//! sides, and that costs a third message -- another half of a round trip
//! on every join -- and a permanent key on every client that the server
//! would then have to decide what to do with. Who a *player* is is decided
//! after the handshake, by a password or a device key inside the sealed
//! channel (see `primitive_server::net::gate`); a second, parallel kind of
//! identity in the handshake would be one more thing to reset when a
//! phone is lost.
//!
//! Rejected: **anything written here.** The only cryptography in this
//! file is calls into `snow`. Framing the sealed records is the one thing
//! this module does itself, and it does not touch a key.
//!
//! ## How it sits on the socket
//!
//! The first two messages stay plain, because a client from before
//! encryption has to be told it is out of date in words it can read:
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
//! After the handshake the stream of ordinary frames (`net::frame_message`)
//! is cut into records of at most [`MAX_PLAIN`] bytes, each sealed and
//! sent as a two-byte length and the sealed bytes. The frames inside do
//! not know they are sealed, which is why every path that wrote a frame
//! before -- the broadcast that serialises once for everybody, the
//! per-player writer -- is unchanged above this layer.

use std::io;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{ready, Context, Poll};

use snow::StatelessTransportState;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, ReadBuf};

use crate::net::{read_message, write_message, NetError};
use crate::protocol::{ClientMessage, DisconnectReason, ServerMessage, PROTOCOL_VERSION};

/// The one pattern the game speaks.
pub const NOISE_PATTERN: &str = "Noise_NX_25519_ChaChaPoly_BLAKE2s";

/// Mixed into the handshake on both sides, with the protocol version: a
/// handshake between two builds that disagree on what the frames inside
/// mean fails at the handshake rather than at the first frame.
fn prologue() -> Vec<u8> {
    let mut prologue = b"primitive ".to_vec();
    prologue.extend_from_slice(&PROTOCOL_VERSION.to_be_bytes());
    prologue
}

/// The largest sealed record Noise allows, and what is left of it for the
/// game's own bytes once the sixteen-byte tag is taken off.
pub const MAX_RECORD: usize = 65535;
const TAG: usize = 16;
pub const MAX_PLAIN: usize = MAX_RECORD - TAG;

/// What sealing costs a frame on the wire: the record's length and its tag.
/// A chunk of 20 KB pays 18 bytes; a ping pays 18 bytes on 13. See
/// `sealed_size` and the measurement in `CHANGELOG.md`.
pub const RECORD_OVERHEAD: usize = 2 + TAG;

/// How many bytes `plain` bytes become on the wire.
pub fn sealed_size(plain: usize) -> usize {
    let records = plain.div_ceil(MAX_PLAIN).max(1);
    plain + records * RECORD_OVERHEAD
}

/// A server's permanent key.
///
/// The private half never leaves the server's own folder; the public half
/// is what every client remembers it by.
#[derive(Clone)]
pub struct ServerKey {
    pub private: [u8; 32],
    pub public: [u8; 32],
}

impl std::fmt::Debug for ServerKey {
    // Never the private half, not even in a panic message.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "ServerKey({})", fingerprint(&self.public))
    }
}

impl ServerKey {
    /// A fresh key, from the operating system's randomness.
    pub fn generate() -> Self {
        let builder = snow::Builder::new(NOISE_PATTERN.parse().expect("the pattern is a constant"));
        let pair = builder.generate_keypair().expect("the system has no randomness to give");
        let mut private = [0u8; 32];
        let mut public = [0u8; 32];
        private.copy_from_slice(&pair.private);
        public.copy_from_slice(&pair.public);
        Self { private, public }
    }
}

/// A public key as a person compares it: twelve bytes of its BLAKE2s
/// hash, in six groups of four.
///
/// Short on purpose. A player told "the server's key has changed" is asked
/// to compare this with what the server's owner reads out from their own
/// console, and forty-eight digits nobody will read. Ninety-six bits of
/// hash is still past anything a forger can search for. What the client
/// *stores* is the whole key, not this, so the comparison the program makes
/// is never the shortened one.
pub fn fingerprint(public: &[u8; 32]) -> String {
    use blake2::{Blake2s256, Digest};
    let digest = Blake2s256::digest(public);
    let hex = to_hex(&digest[..12]);
    hex.as_bytes()
        .chunks(4)
        .map(|c| std::str::from_utf8(c).unwrap_or(""))
        .collect::<Vec<_>>()
        .join("-")
}

pub fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn from_hex(text: &str) -> Option<Vec<u8>> {
    let text = text.trim();
    if !text.len().is_multiple_of(2) {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(text.get(i..i + 2)?, 16).ok())
        .collect()
}

/// A key the length of a Curve25519 key, or nothing.
pub fn key_from_hex(text: &str) -> Option<[u8; 32]> {
    from_hex(text)?.try_into().ok()
}

/// Fresh random bytes from the operating system, for salts and device keys.
pub fn random_bytes<const N: usize>() -> [u8; N] {
    let mut bytes = [0u8; N];
    getrandom::fill(&mut bytes).expect("the system has no randomness to give");
    bytes
}

/// Both directions' keys, shared by the reading and writing halves.
///
/// The *stateless* transport, because the two halves of one connection
/// live in two different tasks: the reader and the writer on the server,
/// the read loop and the send loop on the client. The stateful one keeps
/// both directions' counters in one value that only `&mut` can touch, and
/// sharing that would put a lock on every frame in both directions. Here
/// each half counts its own messages, which is all the counters are.
pub type Transport = Arc<StatelessTransportState>;

fn crypto_error(e: snow::Error) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, format!("sealed record refused: {e}"))
}

/// The writing half: takes the game's frames, sends sealed records.
pub struct SecureWriter<W> {
    inner: W,
    transport: Transport,
    nonce: u64,
    /// Bytes written and not yet sealed.
    plain: Vec<u8>,
    /// Records sealed and not yet all the way onto the socket.
    sealed: Vec<u8>,
    sent: usize,
}

impl<W> SecureWriter<W> {
    pub fn new(inner: W, transport: Transport) -> Self {
        Self {
            inner,
            transport,
            nonce: 0,
            plain: Vec::new(),
            sealed: Vec::new(),
            sent: 0,
        }
    }

    /// Seals everything waiting into whole records.
    ///
    /// **Records end where a flush is, not where a frame is.** `write_frame`
    /// flushes after every frame, so in practice a record is a frame -- but
    /// a frame of a megabyte is sixteen records, and a writer that wrote
    /// half a frame and flushed would send half a frame, which the reader
    /// joins back up because it reads bytes and not records.
    fn seal_waiting(&mut self) -> io::Result<()> {
        let mut at = 0;
        while at < self.plain.len() {
            let end = (at + MAX_PLAIN).min(self.plain.len());
            let start = self.sealed.len();
            self.sealed.resize(start + 2 + (end - at) + TAG, 0);
            let written = self
                .transport
                .write_message(self.nonce, &self.plain[at..end], &mut self.sealed[start + 2..])
                .map_err(crypto_error)?;
            self.nonce += 1;
            self.sealed[start..start + 2].copy_from_slice(&(written as u16).to_be_bytes());
            self.sealed.truncate(start + 2 + written);
            at = end;
        }
        self.plain.clear();
        Ok(())
    }
}

impl<W: AsyncWrite + Unpin> SecureWriter<W> {
    fn poll_send_sealed(&mut self, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        while self.sent < self.sealed.len() {
            let n = ready!(Pin::new(&mut self.inner).poll_write(cx, &self.sealed[self.sent..]))?;
            if n == 0 {
                return Poll::Ready(Err(io::ErrorKind::WriteZero.into()));
            }
            self.sent += n;
        }
        self.sealed.clear();
        self.sent = 0;
        Poll::Ready(Ok(()))
    }
}

impl<W: AsyncWrite + Unpin> AsyncWrite for SecureWriter<W> {
    fn poll_write(self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &[u8]) -> Poll<io::Result<usize>> {
        let this = self.get_mut();
        if this.plain.len() >= MAX_PLAIN {
            this.seal_waiting()?;
        }
        ready!(this.poll_send_sealed(cx))?;
        let room = MAX_PLAIN - this.plain.len();
        let n = room.min(buf.len());
        this.plain.extend_from_slice(&buf[..n]);
        Poll::Ready(Ok(n))
    }

    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        let this = self.get_mut();
        this.seal_waiting()?;
        ready!(this.poll_send_sealed(cx))?;
        Pin::new(&mut this.inner).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        ready!(self.as_mut().poll_flush(cx))?;
        Pin::new(&mut self.get_mut().inner).poll_shutdown(cx)
    }
}

/// The reading half: takes sealed records, hands back the game's bytes.
pub struct SecureReader<R> {
    inner: R,
    transport: Transport,
    nonce: u64,
    /// Bytes off the socket that are not yet a whole record.
    sealed: Vec<u8>,
    /// One opened record, and how much of it has been read.
    plain: Vec<u8>,
    taken: usize,
}

impl<R> SecureReader<R> {
    pub fn new(inner: R, transport: Transport) -> Self {
        Self {
            inner,
            transport,
            nonce: 0,
            sealed: Vec::new(),
            plain: Vec::new(),
            taken: 0,
        }
    }

    /// Opens the record at the front of `sealed`, if a whole one is there.
    ///
    /// **A record that does not open ends the connection.** It is either a
    /// byte changed on the way -- which is what the tag is there to catch
    /// -- or a stream that lost its place, and neither has a next frame
    /// worth reading.
    fn open_one(&mut self) -> io::Result<bool> {
        if self.sealed.len() < 2 {
            return Ok(false);
        }
        let len = u16::from_be_bytes([self.sealed[0], self.sealed[1]]) as usize;
        if len < TAG {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "a sealed record shorter than its tag"));
        }
        if self.sealed.len() < 2 + len {
            return Ok(false);
        }
        self.plain.resize(len, 0);
        let opened = self
            .transport
            .read_message(self.nonce, &self.sealed[2..2 + len], &mut self.plain)
            .map_err(crypto_error)?;
        self.nonce += 1;
        self.plain.truncate(opened);
        self.taken = 0;
        self.sealed.drain(..2 + len);
        Ok(true)
    }
}

impl<R: AsyncRead + Unpin> AsyncRead for SecureReader<R> {
    fn poll_read(self: Pin<&mut Self>, cx: &mut Context<'_>, out: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
        let this = self.get_mut();
        loop {
            if this.taken < this.plain.len() {
                let n = (this.plain.len() - this.taken).min(out.remaining());
                out.put_slice(&this.plain[this.taken..this.taken + n]);
                this.taken += n;
                return Poll::Ready(Ok(()));
            }
            if this.open_one()? {
                continue;
            }
            let mut chunk = [0u8; 16 * 1024];
            let mut buf = ReadBuf::new(&mut chunk);
            ready!(Pin::new(&mut this.inner).poll_read(cx, &mut buf))?;
            if buf.filled().is_empty() {
                // The far end closed. Between records that is an ordinary
                // goodbye; in the middle of one it is a cut.
                return if this.sealed.is_empty() {
                    Poll::Ready(Ok(()))
                } else {
                    Poll::Ready(Err(io::ErrorKind::UnexpectedEof.into()))
                };
            }
            this.sealed.extend_from_slice(buf.filled());
        }
    }
}

/// Both halves of one sealed connection in one value, for code that never
/// splits the socket -- the tests, mostly, which read and write one stream
/// with `net::read_message` and `net::write_message` exactly as they did
/// before there was anything to seal.
pub struct SecureStream<S> {
    reader: SecureReader<tokio::io::ReadHalf<S>>,
    writer: SecureWriter<tokio::io::WriteHalf<S>>,
}

impl<S: AsyncRead + AsyncWrite> SecureStream<S> {
    pub fn new(stream: S, transport: Transport) -> Self {
        let (read, write) = tokio::io::split(stream);
        Self {
            reader: SecureReader::new(read, Arc::clone(&transport)),
            writer: SecureWriter::new(write, transport),
        }
    }
}

impl<S: AsyncRead + AsyncWrite> AsyncRead for SecureStream<S> {
    fn poll_read(self: Pin<&mut Self>, cx: &mut Context<'_>, out: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.get_mut().reader).poll_read(cx, out)
    }
}

impl<S: AsyncRead + AsyncWrite> AsyncWrite for SecureStream<S> {
    fn poll_write(self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &[u8]) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.get_mut().writer).poll_write(cx, buf)
    }
    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.get_mut().writer).poll_flush(cx)
    }
    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.get_mut().writer).poll_shutdown(cx)
    }
}

/// Why a handshake did not end in a sealed connection.
#[derive(Debug)]
pub enum HandshakeError {
    /// The server said no, in words: an old version, a full server.
    Rejected(DisconnectReason),
    Net(NetError),
    /// The keys did not work out: a corrupted or forged handshake.
    Crypto(String),
    /// The other side said something that is not part of a handshake.
    Unexpected(String),
}

impl std::fmt::Display for HandshakeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            HandshakeError::Rejected(reason) => write!(f, "server refused the connection: {reason}"),
            HandshakeError::Net(e) => write!(f, "{e}"),
            HandshakeError::Crypto(e) => write!(f, "the secure handshake failed: {e}"),
            HandshakeError::Unexpected(e) => write!(f, "unexpected handshake reply: {e}"),
        }
    }
}

impl std::error::Error for HandshakeError {}

impl From<NetError> for HandshakeError {
    fn from(e: NetError) -> Self {
        HandshakeError::Net(e)
    }
}

impl From<snow::Error> for HandshakeError {
    fn from(e: snow::Error) -> Self {
        HandshakeError::Crypto(e.to_string())
    }
}

/// The client's half of the handshake: says `Hello`, offers its fresh key,
/// and comes back with the sealing keys and the server's permanent public
/// key -- which the caller must then check against what it remembers.
pub async fn client_handshake<R, W>(
    reader: &mut R,
    writer: &mut W,
) -> Result<(Transport, [u8; 32]), HandshakeError>
where
    R: AsyncReadExt + Unpin,
    W: AsyncWriteExt + Unpin,
{
    let prologue = prologue();
    let mut noise = snow::Builder::new(NOISE_PATTERN.parse().expect("the pattern is a constant"))
        .prologue(&prologue)?
        .build_initiator()?;
    let mut buf = vec![0u8; 1024];
    let n = noise.write_message(&[], &mut buf)?;
    write_message(
        writer,
        &ClientMessage::Hello {
            protocol_version: PROTOCOL_VERSION,
            username: String::new(),
        },
    )
    .await?;
    write_message(writer, &ClientMessage::Handshake(buf[..n].to_vec())).await?;

    let reply = match read_message::<_, ServerMessage>(reader).await? {
        ServerMessage::Handshake(bytes) => bytes,
        ServerMessage::Rejected(reason) => return Err(HandshakeError::Rejected(reason)),
        other => return Err(HandshakeError::Unexpected(format!("{other:?}"))),
    };
    noise.read_message(&reply, &mut buf)?;
    let server = noise
        .get_remote_static()
        .and_then(|key| <[u8; 32]>::try_from(key).ok())
        .ok_or_else(|| HandshakeError::Crypto("the server sent no key".into()))?;
    let transport = noise.into_stateless_transport_mode()?;
    Ok((Arc::new(transport), server))
}

/// The server's half, after it has read `Hello` and checked its version:
/// reads the client's fresh key and answers with its own two.
pub async fn server_handshake<R, W>(
    reader: &mut R,
    writer: &mut W,
    key: &ServerKey,
) -> Result<Transport, HandshakeError>
where
    R: AsyncReadExt + Unpin,
    W: AsyncWriteExt + Unpin,
{
    let first = match read_message::<_, ClientMessage>(reader).await? {
        ClientMessage::Handshake(bytes) => bytes,
        other => return Err(HandshakeError::Unexpected(format!("{other:?}"))),
    };
    let prologue = prologue();
    let mut noise = snow::Builder::new(NOISE_PATTERN.parse().expect("the pattern is a constant"))
        .prologue(&prologue)?
        .local_private_key(&key.private)?
        .build_responder()?;
    let mut buf = vec![0u8; 1024];
    noise.read_message(&first, &mut buf)?;
    let n = noise.write_message(&[], &mut buf)?;
    write_message(writer, &ServerMessage::Handshake(buf[..n].to_vec())).await?;
    Ok(Arc::new(noise.into_stateless_transport_mode()?))
}

/// What a client says, sealed, once the handshake is done.
#[derive(Debug, Clone, Default)]
pub struct Login {
    pub username: String,
    /// The server's own password, or empty.
    pub server_password: String,
    /// The key this device was given last time, or empty.
    pub device_key: String,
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
mod tests {
    use super::*;
    use crate::net::frame_message;

    /// A matched pair of transports, as two ends of a handshake would
    /// leave them, without a socket.
    async fn pair() -> (Transport, Transport, ServerKey, [u8; 32]) {
        let key = ServerKey::generate();
        let (client_end, server_end) = tokio::io::duplex(64 * 1024);
        let (mut cr, mut cw) = tokio::io::split(client_end);
        let (mut sr, mut sw) = tokio::io::split(server_end);
        let server_key = key.clone();
        let server = tokio::spawn(async move {
            let hello: ClientMessage = read_message(&mut sr).await.unwrap();
            assert!(matches!(hello, ClientMessage::Hello { .. }));
            server_handshake(&mut sr, &mut sw, &server_key).await.unwrap()
        });
        let (client, seen) = client_handshake(&mut cr, &mut cw).await.unwrap();
        (client, server.await.unwrap(), key, seen)
    }

    #[tokio::test]
    async fn the_client_learns_the_key_the_server_actually_holds() {
        let (_, _, key, seen) = pair().await;
        assert_eq!(seen, key.public);
    }

    #[tokio::test]
    async fn a_chat_line_is_not_on_the_wire_in_any_form_a_listener_could_read() {
        let (client, server, _, _) = pair().await;
        let secret_line = "meet me at the copper vein at dusk";
        let frame = frame_message(&ClientMessage::Chat(secret_line.to_string())).unwrap();

        let mut wire: Vec<u8> = Vec::new();
        {
            let mut writer = SecureWriter::new(&mut wire, client);
            writer.write_all(&frame).await.unwrap();
            writer.flush().await.unwrap();
        }
        assert!(
            !wire.windows(secret_line.len()).any(|w| w == secret_line.as_bytes()),
            "the line went out readable"
        );
        // ...not even a recognisable piece of it.
        assert!(!wire.windows(8).any(|w| w == &secret_line.as_bytes()[..8]));

        let mut reader = SecureReader::new(std::io::Cursor::new(wire), server);
        let back: ClientMessage = read_message(&mut reader).await.unwrap();
        assert!(matches!(back, ClientMessage::Chat(text) if text == secret_line));
    }

    #[tokio::test]
    async fn a_byte_changed_on_the_way_ends_the_connection_rather_than_the_message() {
        let (client, server, _, _) = pair().await;
        let frame = frame_message(&ClientMessage::Chat("give me the axe".to_string())).unwrap();
        let mut wire: Vec<u8> = Vec::new();
        {
            let mut writer = SecureWriter::new(&mut wire, client);
            writer.write_all(&frame).await.unwrap();
            writer.flush().await.unwrap();
        }
        let last = wire.len() - 1;
        wire[last] ^= 0x01;
        let mut reader = SecureReader::new(std::io::Cursor::new(wire), server);
        assert!(read_message::<_, ClientMessage>(&mut reader).await.is_err());
    }

    #[tokio::test]
    async fn a_message_bigger_than_one_record_arrives_whole() {
        // A chunk is twenty kilobytes and a record holds sixty-four, but a
        // message may be up to sixteen megabytes, and one that crosses a
        // record boundary must come out of the far end in one piece.
        let (client, server, _, _) = pair().await;
        let big = "x".repeat(200_000);
        let mut wire: Vec<u8> = Vec::new();
        {
            let mut writer = SecureWriter::new(&mut wire, client);
            for _ in 0..3 {
                write_message(&mut writer, &ClientMessage::Chat(big.clone())).await.unwrap();
            }
        }
        let frame = frame_message(&ClientMessage::Chat(big.clone())).unwrap();
        assert_eq!(wire.len(), 3 * sealed_size(frame.len()), "the overhead is what it says");
        let mut reader = SecureReader::new(std::io::Cursor::new(wire), server);
        for _ in 0..3 {
            let back: ClientMessage = read_message(&mut reader).await.unwrap();
            assert!(matches!(back, ClientMessage::Chat(text) if text.len() == 200_000));
        }
    }

    #[tokio::test]
    async fn a_reply_sealed_by_the_server_opens_on_the_client() {
        let (client, server, _, _) = pair().await;
        let mut wire: Vec<u8> = Vec::new();
        {
            let mut writer = SecureWriter::new(&mut wire, server);
            write_message(&mut writer, &ServerMessage::Ping { nonce: 77 }).await.unwrap();
        }
        let mut reader = SecureReader::new(std::io::Cursor::new(wire), client);
        let back: ServerMessage = read_message(&mut reader).await.unwrap();
        assert!(matches!(back, ServerMessage::Ping { nonce: 77 }));
    }

    #[test]
    fn a_fingerprint_is_six_groups_and_follows_the_key() {
        let a = ServerKey::generate();
        let b = ServerKey::generate();
        let print = fingerprint(&a.public);
        assert_eq!(print.split('-').count(), 6, "{print}");
        assert_eq!(print, fingerprint(&a.public), "the same key, the same print");
        assert_ne!(print, fingerprint(&b.public));
    }

    #[test]
    fn a_key_survives_being_written_as_text() {
        let key = ServerKey::generate();
        assert_eq!(key_from_hex(&to_hex(&key.public)), Some(key.public));
        assert_eq!(key_from_hex("abc"), None);
        assert_eq!(key_from_hex(&"zz".repeat(32)), None);
    }

    #[test]
    fn a_debug_print_of_a_key_never_shows_the_private_half() {
        let key = ServerKey::generate();
        let printed = format!("{key:?}");
        assert!(!printed.contains(&to_hex(&key.private)), "{printed}");
    }

    #[test]
    fn the_overhead_is_eighteen_bytes_a_record() {
        assert_eq!(sealed_size(13), 13 + 18);
        assert_eq!(sealed_size(MAX_PLAIN), MAX_PLAIN + 18);
        assert_eq!(sealed_size(MAX_PLAIN + 1), MAX_PLAIN + 1 + 36);
    }
}
