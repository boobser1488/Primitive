//! Socket <-> game-loop bridge.
//!
//! Нюанс from the plan: `tokio::sync::mpsc` decouples the socket from the
//! render loop, so a slow server can never stall a frame.
//!
//! New this pass: the **handshake happens before the game starts**. The
//! client sends `Hello` and waits for `Welcome` (or `Rejected`) up front,
//! so a version mismatch or a full server produces a clear message at
//! startup instead of a window that opens onto an empty void.
//!
//! Since protocol sixty the handshake is three steps rather than one:
//! the seal (`primitive_shared::secure`), the check that the server is the
//! one remembered (`net::trust`), and the door -- a server may hold the
//! player there with a window to fill in before `Welcome`, which reaches
//! the interface through a `Lobby`.

use std::time::Duration;

use tokio::net::TcpStream;
use tokio::sync::mpsc;

use primitive_shared::net::{frame_message, read_message, write_frame, write_message};
use primitive_shared::protocol::{
    ClientMessage, DisconnectReason, PlayerId, ServerMessage, PROTOCOL_VERSION,
};
use primitive_shared::secure::{client_handshake, HandshakeError, SecureReader, SecureWriter};
pub use primitive_shared::secure::Login;

/// What the server told us about itself. The client configures itself
/// from this rather than assuming its own settings match the server's.
#[derive(Debug, Clone)]
pub struct WelcomeInfo {
    pub your_id: PlayerId,
    pub server_name: String,
    pub tick_rate_hz: f32,
    pub server_view_distance: i32,
    pub world_seed: u32,
    /// Which generator the server's world came out of. The client builds
    /// its own copy for the foliage tint and the biome readout, and the
    /// seed alone does not say which one to build.
    pub preset: primitive_shared::worldgen::Preset,
    /// ...and where on the planet, which neither of the other two says.
    pub zone: primitive_shared::worldgen::Zone,
    /// ...and at which scale, which none of the three says.
    pub scale: primitive_shared::worldgen::Scale,
    pub spawn: (f64, f64, f64),
    pub time_of_day: f32,
    pub world_days: f32,
    pub day_length_seconds: f32,
    /// ...and, on a planet, how big it is: the fifth thing the client's
    /// generator needs, and what its copy of the date line comes from.
    pub planet: Option<primitive_shared::worldgen::PlanetSize>,
    /// ...and where it was landed from orbit, if it was: the sixth.
    pub landing: Option<(f64, f64)>,
    /// Where the world is cut from its planet, as the server found it.
    /// See `ServerMessage::Welcome::origin`.
    pub origin: Option<primitive_shared::worldgen::WorldOrigin>,
    /// How thick the world's meadow grows. See `ServerMessage::Welcome::grass`.
    pub grass: primitive_shared::meadow::Density,
    /// How many times the server's clock had been set when this player
    /// joined. See `ServerMessage::Welcome::clock_jumps`.
    pub clock_jumps: u32,
}

pub struct NetworkHandle {
    pub from_game: mpsc::Sender<ClientMessage>,
    pub to_game: mpsc::Receiver<Incoming>,
    /// How the server's world closes east to west, set by the game once it
    /// has built its generator from the `Welcome` (`WorldGen::wrap`). Every
    /// position, block and chunk that comes off this handle is moved to the
    /// copy beside the player with it before anything reads it
    /// (`ServerMessage::unwrap_near`) -- see `primitive_shared::wrap` for
    /// why the client keeps its own x as it walked and the server keeps
    /// one range. A plane until told otherwise, which is every world but a
    /// planet's.
    pub wrap: primitive_shared::wrap::Wrap,
    /// **The Rust mods of this client** (`rustmod::ClientHooks`): their
    /// frame and their channels, kept on the socket they talk through so a
    /// process with two clients (a scenario's two players) keeps two sets.
    /// None at all until the game says otherwise.
    pub mods: std::sync::Arc<crate::rustmod::ClientHooks>,
}

/// What the socket hands the game loop.
///
/// **A chunk is packed here, on the network thread, and arrives at the
/// frame already in the form it is kept in.** The client keeps chunks a
/// section at a time (`primitive_shared::packed`), and packing one walks
/// all 65,536 of its cells. There were three places to do that:
///
/// * in `drain_network`, on the main thread and outside every budget --
///   a burst of chunks in the socket would be a burst of frame time;
/// * in `integrate_chunks`, inside the chunk budget, which would then
///   admit fewer chunks a frame and fill the world in more slowly;
/// * **here**, where the decoder has just built the flat chunk anyway,
///   on a runtime thread the frame never waits for.
///
/// One channel for both, rather than a second one for chunks, because
/// order is meaning: a block update that follows a chunk on the wire is
/// an edit *to* that chunk, and a separate queue drained first or second
/// would apply it to a chunk that is not there yet -- and then the chunk
/// would arrive without it.
///
/// Boxed, because a packed chunk carries its sixteen section headers
/// inline -- six hundred bytes -- and an enum is the size of its largest
/// variant: every ping and every block update in the channel would have
/// paid for them.
pub enum Incoming {
    Chunk(Box<primitive_shared::packed::PackedChunk>),
    Message(ServerMessage),
}

/// Why a framed message of `frame_len` bytes may not be sent, if it may not:
/// past the cap a server reads (`protocol::MAX_CLIENT_FRAME_BYTES`).
pub fn too_large_to_send(msg: &ClientMessage, frame_len: usize) -> Option<String> {
    let cap = primitive_shared::protocol::MAX_CLIENT_FRAME_BYTES as usize;
    let payload = frame_len.saturating_sub(4);
    if payload <= cap {
        return None;
    }
    // The variant's name only: the message itself may be the megabyte.
    let debug = format!("{msg:?}");
    let kind: String = debug.chars().take_while(|c| c.is_alphanumeric()).take(32).collect();
    Some(format!(
        "not sending {kind}: {payload} bytes, and a server reads at most {cap} -- it would hang up"
    ))
}

impl NetworkHandle {
    /// Fire-and-forget send. Returns false if the queue is full, which
    /// for movement updates is fine (the next one supersedes it anyway).
    pub fn send(&self, msg: ClientMessage) -> bool {
        self.from_game.try_send(msg).is_ok()
    }
}

pub struct Connection {
    pub handle: NetworkHandle,
    pub welcome: WelcomeInfo,
    /// The key the server proved it holds -- what `trust::Keyring`
    /// remembers it by after a first connection.
    pub server_key: [u8; 32],
    /// A key for this device, if the server handed one out on the way in
    /// (after a password typed into its login window). See
    /// `ServerMessage::DeviceKey`.
    pub device_key: Option<String>,
}

/// Which key the server has to show.
#[derive(Debug, Clone, Copy)]
pub enum Trust {
    /// Whatever it shows, the first time (`None`); the key remembered
    /// from last time after that. See `trust` for what happens when the
    /// two differ.
    Remembered(Option<[u8; 32]>),
    /// Exactly this one: a world this process started itself, whose key
    /// it was handed in-process. Nothing to remember and nothing to ask --
    /// the same sealed path as a server across the world, without the
    /// ceremony that only makes sense for one.
    Exactly([u8; 32]),
}

/// Why a connection did not end in a world.
#[derive(Debug)]
pub enum ConnectError {
    /// The server at this address shows a different key from the one
    /// remembered. Nothing was sent to it.
    KeyChanged { remembered: [u8; 32], offered: [u8; 32] },
    /// The server said no, and why.
    Refused(DisconnectReason),
    /// Anything else: no answer, a broken handshake, a closed socket.
    Failed(String),
}

impl std::fmt::Display for ConnectError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ConnectError::KeyChanged { remembered, offered } => write!(
                f,
                "the server's key has changed (remembered {}, now {})",
                primitive_shared::secure::fingerprint(remembered),
                primitive_shared::secure::fingerprint(offered)
            ),
            ConnectError::Refused(reason) => write!(f, "server refused the connection: {reason}"),
            ConnectError::Failed(why) => f.write_str(why),
        }
    }
}

/// The server's windows before the world: the connecting task's end.
///
/// **A pair of queues between the task that is connecting and the frame
/// that is drawing**, because a login window arrives in the middle of the
/// handshake -- after the seal, before `Welcome` -- and has to be drawn
/// and answered by the interface while the connection is still somebody
/// else's to finish. Without one of these, a server that asks who you are
/// is a server the client cannot join; with it, the window is drawn by the
/// same menu that draws every other screen (`ui::menu::Screen::ServerForm`).
pub struct Lobby {
    to_ui: mpsc::UnboundedSender<ServerMessage>,
    from_ui: mpsc::UnboundedReceiver<ClientMessage>,
}

/// ...and the interface's end.
pub struct LobbyUi {
    pub from_server: mpsc::UnboundedReceiver<ServerMessage>,
    pub to_server: mpsc::UnboundedSender<ClientMessage>,
}

pub fn lobby() -> (Lobby, LobbyUi) {
    let (to_ui, from_server) = mpsc::unbounded_channel();
    let (to_server, from_ui) = mpsc::unbounded_channel();
    (Lobby { to_ui, from_ui }, LobbyUi { from_server, to_server })
}

/// How long a server's login window may take to be answered, from this
/// side. The server has its own, shorter limit (`verification_timeout_secs`)
/// and is the one that should end the wait; this only stops a client hung
/// on a server that never answers anything.
const LOBBY_PATIENCE: Duration = Duration::from_secs(15 * 60);

pub async fn connect(
    addr: &str,
    login: &Login,
    trust: Trust,
    lobby: Option<Lobby>,
) -> Result<Connection, ConnectError> {
    let socket = tokio::time::timeout(Duration::from_secs(10), TcpStream::connect(addr))
        .await
        .map_err(|_| ConnectError::Failed(format!("timed out connecting to {addr}")))?
        .map_err(|e| ConnectError::Failed(format!("could not connect to {addr}: {e}")))?;
    let _ = socket.set_nodelay(true);
    let (mut read_half, mut write_half) = socket.into_split();

    // ---- the seal ----
    let (transport, server_key) = tokio::time::timeout(
        Duration::from_secs(10),
        client_handshake(&mut read_half, &mut write_half),
    )
    .await
    .map_err(|_| ConnectError::Failed("server did not answer the handshake".to_string()))?
    .map_err(|e| match e {
        HandshakeError::Rejected(reason) => ConnectError::Refused(reason),
        other => ConnectError::Failed(other.to_string()),
    })?;

    // ---- is this the server it was last time? ----
    // Before anything secret is sent: the server password and the device
    // key are in `Login`, and a server showing the wrong key never gets it.
    match trust {
        Trust::Exactly(expected) if expected != server_key => {
            return Err(ConnectError::Failed(
                "the local world answered with a key that is not its own".to_string(),
            ));
        }
        Trust::Remembered(Some(remembered)) if remembered != server_key => {
            return Err(ConnectError::KeyChanged { remembered, offered: server_key });
        }
        _ => {}
    }

    let mut write_half = SecureWriter::new(write_half, std::sync::Arc::clone(&transport));
    let (to_game_tx, mut to_game_rx) = mpsc::channel::<Incoming>(1024);
    let (from_game_tx, mut from_game_rx) = mpsc::channel::<ClientMessage>(256);

    // Incoming: server -> game loop, from the moment the seal is on.
    //
    // **Started before `Welcome`, not after it**, because before `Welcome`
    // there are now two things to wait for at once -- what the server says
    // and what the player answers in its window -- and waiting for both
    // over a read in progress would drop the read whenever the player
    // answered first. A queue is the shape where giving up a wait loses
    // nothing; the pre-world loop below reads the same queue the game will.
    let mut read_half = SecureReader::new(read_half, transport);
    tokio::spawn(async move {
        // Not a `while let`: the error arm logs and breaks, which is a
        // third thing to do rather than a pattern that failed to match.
        #[allow(clippy::while_let_loop)]
        loop {
            match read_message::<_, ServerMessage>(&mut read_half).await {
                Ok(msg) => {
                    // Structure before the game loop ever sees it. See
                    // `well_formed`.
                    if let Err(complaint) = well_formed(&msg) {
                        eprintln!("[net] discarding a malformed message: {complaint}");
                        continue;
                    }
                    // Only after `well_formed`: packing refuses a chunk
                    // of the wrong length, and it is that check which
                    // makes the refusal unreachable. See `Incoming`.
                    let incoming = match msg {
                        ServerMessage::ChunkData(chunk) => {
                            Incoming::Chunk(Box::new(primitive_shared::packed::PackedChunk::pack(&chunk)))
                        }
                        other => Incoming::Message(other),
                    };
                    if to_game_tx.send(incoming).await.is_err() {
                        break; // game loop went away
                    }
                }
                Err(_) => break, // connection closed or desynced
            }
        }
    });

    write_message(&mut write_half, &login.message())
        .await
        .map_err(|e| ConnectError::Failed(format!("login send failed: {e}")))?;

    // ---- the door: windows, a device key, and then the world or a no ----
    let mut lobby = lobby;
    let mut device_key = None;
    let patience = if lobby.is_some() { LOBBY_PATIENCE } else { Duration::from_secs(10) };
    let deadline = tokio::time::Instant::now() + patience;
    let welcome = loop {
        let answer = async {
            match lobby.as_mut() {
                Some(lobby) => lobby.from_ui.recv().await,
                None => std::future::pending().await,
            }
        };
        let next = tokio::select! {
            next = to_game_rx.recv() => next,
            answer = answer => {
                // The interface let go of its end: the player cancelled
                // while the window was up. Nothing is waiting for this
                // connection any more.
                let Some(message) = answer else {
                    return Err(ConnectError::Failed("the connection was abandoned".to_string()));
                };
                write_message(&mut write_half, &message)
                    .await
                    .map_err(|e| ConnectError::Failed(format!("answer send failed: {e}")))?;
                continue;
            }
            _ = tokio::time::sleep_until(deadline) => {
                return Err(ConnectError::Failed("server did not answer the handshake".to_string()));
            }
        };
        let message = match next {
            Some(Incoming::Message(message)) => message,
            Some(Incoming::Chunk(_)) => continue,
            None => return Err(ConnectError::Failed("the server closed the connection".to_string())),
        };
        match message {
            ServerMessage::Welcome { .. } => break message,
            ServerMessage::Rejected(reason) => return Err(ConnectError::Refused(reason)),
            ServerMessage::DeviceKey { key } => device_key = Some(key),
            ServerMessage::OpenForm { .. } | ServerMessage::UpdateForm { .. } | ServerMessage::CloseForm { .. } => {
                match &lobby {
                    Some(lobby) => {
                        let _ = lobby.to_ui.send(message);
                    }
                    None => {
                        return Err(ConnectError::Failed(
                            "the server asks for a window to be filled in before the world, and \
                             nothing here can draw one"
                                .to_string(),
                        ))
                    }
                }
            }
            // Nothing else is sent to somebody at the door; whatever it was,
            // it is not the answer being waited for.
            _ => {}
        }
    };

    let welcome = match welcome {
        ServerMessage::Welcome {
            your_id,
            protocol_version,
            server_name,
            tick_rate_hz,
            view_distance_chunks,
            world_seed,
            preset,
            zone,
            scale,
            spawn,
            time_of_day,
            world_days,
            day_length_seconds,
            planet,
            landing,
            origin,
            grass,
            clock_jumps,
        } => {
            if protocol_version != PROTOCOL_VERSION {
                return Err(ConnectError::Failed(format!(
                    "protocol mismatch: server speaks v{protocol_version}, this client v{PROTOCOL_VERSION}"
                )));
            }
            WelcomeInfo {
                your_id,
                server_name,
                tick_rate_hz,
                server_view_distance: view_distance_chunks,
                world_seed,
                preset,
                zone,
                scale,
                spawn,
                time_of_day,
                world_days,
                day_length_seconds,
                planet,
                landing,
                origin: origin.map(|origin| *origin),
                grass,
                clock_jumps,
            }
        }
        _ => unreachable!("the loop above breaks only on Welcome"),
    };

    // Outgoing: game loop -> server.
    tokio::spawn(async move {
        while let Some(msg) = from_game_rx.recv().await {
            let is_disconnect = matches!(msg, ClientMessage::Disconnect);
            let Ok(frame) = frame_message(&msg) else { continue };
            // **Not sent, and said, rather than sent and hung up on.** A
            // server hangs up on a frame past `MAX_CLIENT_FRAME_BYTES`, and
            // the player would see the whole connection drop for one message
            // nothing honest makes -- a mod's oversized one, say. The line
            // names the message and both sizes.
            if let Some(why) = too_large_to_send(&msg, frame.len()) {
                eprintln!("[net] {why}");
                continue;
            }
            if write_frame(&mut write_half, &frame).await.is_err() || is_disconnect {
                break;
            }
        }
    });

    Ok(Connection {
        handle: NetworkHandle {
            from_game: from_game_tx,
            to_game: to_game_rx,
            wrap: primitive_shared::wrap::Wrap::PLANE,
            mods: crate::rustmod::ClientHooks::none(),
        },
        welcome,
        server_key,
        device_key,
    })
}

/// Is this message shaped the way the rest of the client assumes every
/// message is shaped? `Err` carries what was wrong with it, for the log.
///
/// **Deserialising is not validating.** bincode will happily hand back a
/// `ChunkData` whose block array is one element short of a chunk: it was
/// asked for a `Vec`, and a short `Vec` is a perfectly good `Vec`. Every
/// accessor on `Chunk` then indexes straight into it, so the first read
/// of a block near the top of that column panics -- and a panic here is
/// the game closing, mid-session, on a packet.
///
/// It has to happen before the queue, not at the point of use. The game
/// loop takes chunks off this channel and hands them to the mesher, the
/// lighting and the collider, and "check it wherever you touch it" is
/// three places to remember instead of one -- which is exactly the shape
/// the inventory messages already avoid by calling `sanitize` on arrival.
///
/// Dropped rather than treated as a disconnect. A server that sends one
/// bad chunk is far more likely to be a version drift or a bug than an
/// attack, and closing the session over it would turn a missing chunk
/// into a lost afternoon; the chunk manager will ask for it again. A
/// server that sends nothing but bad chunks produces a client that logs
/// and waits, which is a diagnosable state rather than a crash report.
fn well_formed(msg: &ServerMessage) -> Result<(), String> {
    match msg {
        ServerMessage::ChunkData(chunk) if !chunk.is_well_formed() => Err(format!(
            "chunk ({}, {}) carried {} blocks, not {}",
            chunk.pos.x,
            chunk.pos.z,
            chunk.blocks.len(),
            primitive_shared::types::CHUNK_VOLUME
        )),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use primitive_shared::types::{Chunk, ChunkPos, BLOCK_AIR, BLOCK_STONE, CHUNK_VOLUME};

    fn chunk_of(blocks: usize) -> ServerMessage {
        ServerMessage::ChunkData(std::sync::Arc::new(Chunk {
            pos: ChunkPos::new(3, -4),
            blocks: vec![BLOCK_STONE; blocks],
        }))
    }

    #[test]
    fn a_message_past_what_a_server_reads_is_kept_back_and_named() {
        let cap = primitive_shared::protocol::MAX_CLIENT_FRAME_BYTES as usize;
        let big = ClientMessage::Mod { channel: "maps".into(), bytes: vec![1; cap + 1] };
        let frame = frame_message(&big).unwrap();
        let why = too_large_to_send(&big, frame.len()).expect("a message past the cap was let through");
        assert!(why.contains("Mod") && why.contains(&cap.to_string()), "{why}");
        let small = ClientMessage::Chat("hello".into());
        assert_eq!(too_large_to_send(&small, frame_message(&small).unwrap().len()), None);
    }

    #[test]
    fn a_chunk_of_the_right_size_goes_through() {
        assert!(well_formed(&chunk_of(CHUNK_VOLUME)).is_ok());
    }

    #[test]
    fn a_chunk_of_the_wrong_size_is_refused_rather_than_indexed_into() {
        // Short, long and empty: all three used to reach the mesher, and
        // the first read past the end of the array closed the game.
        for count in [0, CHUNK_VOLUME - 1, CHUNK_VOLUME + 1] {
            let complaint = well_formed(&chunk_of(count))
                .expect_err("a chunk with the wrong number of blocks was accepted");
            // The log has to name the chunk, or an operator has a crash
            // that stopped happening and nothing to look at.
            assert!(complaint.contains("(3, -4)"), "{complaint}");
        }
    }

    #[test]
    fn nothing_else_is_held_up_by_the_check() {
        // A guard on one message must not become a guard on all of
        // them: this runs on every packet the client ever receives.
        assert!(well_formed(&ServerMessage::Ping { nonce: 1 }).is_ok());
        assert!(well_formed(&ServerMessage::ChestClosed).is_ok());
        assert!(well_formed(&ServerMessage::BlockUpdates(Vec::new())).is_ok());
        let _ = BLOCK_AIR;
    }
}
