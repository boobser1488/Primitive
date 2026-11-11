//! The connection's encryption.
//!
//! Everything after the first two messages is sealed: what is typed into
//! chat, where everybody is, and -- the reason this exists at all -- the
//! passwords a login and a server's windows carry. On a plain socket every
//! one of those is readable by anyone on the same Wi-Fi, and a password
//! sent that way is a password given away.
//!
//! ## What is used, and what was not
//!
//! **The Noise protocol framework, pattern `NX`, via `snow`:**
//! `Noise_NX_25519_ChaChaPoly_BLAKE2s`. Two messages and it is done: the
//! client sends a fresh key, the server answers with its own fresh key
//! and its permanent one, and from there both directions are sealed with
//! ChaCha20-Poly1305 under keys nobody watching can work out. The server
//! proves it holds its permanent key; the client remembers that key the
//! first time and says so loudly if it ever changes (see [`crate::trust`]).
//!
//! Rejected: **TLS (`rustls`)**. It is the obvious answer and it answers a
//! question a voxel game's server does not ask. TLS is built around certificates and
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
//! channel (`bad_engine_server::credentials`); a second, parallel kind of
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
//! client -> hello (its version)                          plain frame
//! client -> offer(-> e)                                  plain frame
//! server -> a refusal and close                          plain frame, or
//! server -> answer(<- e, ee, s, es)                      plain frame
//! ...everything after this, both ways, sealed...
//! client -> who it is: a name, a password, a device key
//! ```
//!
//! An old client says hello with its old number and reads a plain refusal
//! back. An old *server* reads the new hello, refuses the number and never
//! looks at the handshake frame behind it. Who is joining goes after the
//! seal, so a listener does not even learn that.
//!
//! **The four messages are the game's** ([`Handshake`], coupling j of the
//! engine's plan): which variant of its own client enum says hello and
//! carries the offer, which of its server enum carries the answer or the
//! refusal, and what the prologue mixes in. The engine owns the order of
//! the frames, the Noise calls between them and the records after them; a
//! game's bytes on the wire are its enums' bytes, unchanged. This lived in
//! the game until Bad Engine step 10a-ii, naming its `ClientMessage` and
//! `ServerMessage`; it was cut at a trait rather than by making the
//! messages generic (`ServerMessage<G>`), which would move every tag of
//! every message the game sends.
//!
//! After the handshake the stream of ordinary frames
//! (`bad_engine_core::net::frame_message`) is cut into records of at most
//! [`MAX_PLAIN`] bytes, each sealed and sent as a two-byte length and the
//! sealed bytes. The frames inside do not know they are sealed, which is
//! why every path that writes a frame -- a broadcast serialised once for
//! everybody, a per-player writer -- is unchanged above this layer.

use std::io;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{ready, Context, Poll};

use bad_engine_core::net::{read_message, read_message_within, write_message, NetError};
use serde::de::DeserializeOwned;
use serde::Serialize;
use snow::StatelessTransportState;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, ReadBuf};

/// The one pattern spoken.
pub const NOISE_PATTERN: &str = "Noise_NX_25519_ChaChaPoly_BLAKE2s";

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

/// The game's side of the door: its messages, and what both ends mix into
/// the handshake.
///
/// **Four constructors and readers; the order is the engine's.** The
/// client says [`hello`](Self::hello) and [`offer`](Self::offer)s its
/// fresh key; the server reads the offer back out of its own message
/// ([`offered`](Self::offered)) and [`answer`](Self::answer)s; the client
/// reads that ([`answered`](Self::answered)), which may instead be a
/// refusal in the game's own words. Reading the hello -- its protocol
/// number, a full server -- and refusing it are the game's too, so
/// [`server_handshake`] starts after it.
///
/// Rejected: **a `Wire` trait of raw bytes** the engine would serialise
/// the four messages through. The frames are the game's enums framed by
/// the core's `read_message`/`write_message`, which are generic over any
/// serde type already; a trait of bytes would be a second framing to keep
/// in step with the first. Rejected too: **an engine-owned enum of four
/// handshake messages** sent beside the game's -- two message types on one
/// stream, and the game's first two tags would change, which is a protocol
/// bump for nothing a player could see.
pub trait Handshake {
    /// What a client sends.
    type Client: Serialize + DeserializeOwned + std::fmt::Debug;
    /// What a server sends.
    type Server: Serialize + DeserializeOwned + std::fmt::Debug;
    /// Why a server refuses, in words a client can show.
    type Refusal;

    /// Mixed into the handshake on both sides: a handshake between two
    /// builds that disagree on what the frames inside mean fails at the
    /// handshake rather than at the first frame. A game puts its name and
    /// its protocol number here.
    fn prologue() -> Vec<u8>;
    /// The plain hello that goes first, saying which version this is.
    fn hello() -> Self::Client;
    /// The client's half of the handshake, as the game's message.
    fn offer(noise: Vec<u8>) -> Self::Client;
    /// The client's half read back out of a message -- or the message, as
    /// it came, when it is anything else.
    fn offered(message: Self::Client) -> Result<Vec<u8>, Self::Client>;
    /// The server's half of the handshake, as the game's message.
    fn answer(noise: Vec<u8>) -> Self::Server;
    /// What a client makes of the server's first word.
    fn answered(message: Self::Server) -> Answered<Self::Server, Self::Refusal>;
}

/// What a client finds where the server's half of the handshake should be.
#[derive(Debug)]
pub enum Answered<M, R> {
    /// The server's half.
    Answer(Vec<u8>),
    /// A refusal in the game's own words: an old version, a full server.
    Refused(R),
    /// Anything else, as it came.
    Other(M),
}

/// Why a handshake did not end in a sealed connection.
#[derive(Debug)]
pub enum HandshakeError<R> {
    /// The server said no, in words: an old version, a full server.
    Rejected(R),
    Net(NetError),
    /// The keys did not work out: a corrupted or forged handshake.
    Crypto(String),
    /// The other side said something that is not part of a handshake.
    Unexpected(String),
}

impl<R: std::fmt::Display> std::fmt::Display for HandshakeError<R> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            HandshakeError::Rejected(reason) => write!(f, "server refused the connection: {reason}"),
            HandshakeError::Net(e) => write!(f, "{e}"),
            HandshakeError::Crypto(e) => write!(f, "the secure handshake failed: {e}"),
            HandshakeError::Unexpected(e) => write!(f, "unexpected handshake reply: {e}"),
        }
    }
}

impl<R: std::fmt::Display + std::fmt::Debug> std::error::Error for HandshakeError<R> {}

impl<R> From<NetError> for HandshakeError<R> {
    fn from(e: NetError) -> Self {
        HandshakeError::Net(e)
    }
}

impl<R> From<snow::Error> for HandshakeError<R> {
    fn from(e: snow::Error) -> Self {
        HandshakeError::Crypto(e.to_string())
    }
}

/// The client's half of the handshake: says hello, offers its fresh key,
/// and comes back with the sealing keys and the server's permanent public
/// key -- which the caller must then check against what it remembers.
pub async fn client_handshake<H, R, W>(
    reader: &mut R,
    writer: &mut W,
) -> Result<(Transport, [u8; 32]), HandshakeError<H::Refusal>>
where
    H: Handshake,
    R: AsyncReadExt + Unpin,
    W: AsyncWriteExt + Unpin,
{
    let prologue = H::prologue();
    let mut noise = snow::Builder::new(NOISE_PATTERN.parse().expect("the pattern is a constant"))
        .prologue(&prologue)?
        .build_initiator()?;
    let mut buf = vec![0u8; 1024];
    let n = noise.write_message(&[], &mut buf)?;
    write_message(writer, &H::hello()).await?;
    write_message(writer, &H::offer(buf[..n].to_vec())).await?;

    let reply = match H::answered(read_message::<_, H::Server>(reader).await?) {
        Answered::Answer(bytes) => bytes,
        Answered::Refused(reason) => return Err(HandshakeError::Rejected(reason)),
        Answered::Other(other) => return Err(HandshakeError::Unexpected(format!("{other:?}"))),
    };
    noise.read_message(&reply, &mut buf)?;
    let server = noise
        .get_remote_static()
        .and_then(|key| <[u8; 32]>::try_from(key).ok())
        .ok_or_else(|| HandshakeError::Crypto("the server sent no key".into()))?;
    let transport = noise.into_stateless_transport_mode()?;
    Ok((Arc::new(transport), server))
}

/// The longest frame a server reads before the seal: the plain hello (a
/// number, and in a game's old clients a name) and the client's half of
/// the handshake (a key and a few bytes of Noise; the responder reads it
/// into a kilobyte below).
///
/// **Anything longer is a stranger's claim, refused unread.** These frames
/// come from anybody who can open a socket, before anything about them is
/// known, and they were read with the sixteen-megabyte cap meant for
/// chunks -- a few bytes of length each holding the connection open and
/// asking for that much memory.
pub const BEFORE_THE_SEAL_MAX: u32 = 4 * 1024;

/// The server's half, after the game has read the hello and checked its
/// version: reads the client's fresh key and answers with its own two.
pub async fn server_handshake<H, R, W>(
    reader: &mut R,
    writer: &mut W,
    key: &ServerKey,
) -> Result<Transport, HandshakeError<H::Refusal>>
where
    H: Handshake,
    R: AsyncReadExt + Unpin,
    W: AsyncWriteExt + Unpin,
{
    let first = match H::offered(read_message_within::<_, H::Client>(reader, BEFORE_THE_SEAL_MAX).await?) {
        Ok(bytes) => bytes,
        Err(other) => return Err(HandshakeError::Unexpected(format!("{other:?}"))),
    };
    let prologue = H::prologue();
    let mut noise = snow::Builder::new(NOISE_PATTERN.parse().expect("the pattern is a constant"))
        .prologue(&prologue)?
        .local_private_key(&key.private)?
        .build_responder()?;
    let mut buf = vec![0u8; 1024];
    noise.read_message(&first, &mut buf)?;
    let n = noise.write_message(&[], &mut buf)?;
    write_message(writer, &H::answer(buf[..n].to_vec())).await?;
    Ok(Arc::new(noise.into_stateless_transport_mode()?))
}

#[cfg(test)]
#[path = "secure_tests.rs"]
mod tests;
