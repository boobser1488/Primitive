//! One connected client: handshake, read loop, writer task, chunk pump.
//!
//! Task layout per client (three tasks, not one):
//! - **reader** — parses client messages, runs them past the anti-cheat,
//!   applies the survivors. Never writes to the socket.
//! - **writer** — drains the bounded outgoing queue onto the socket. A
//!   client that stops reading backs this up; the queue is bounded, so
//!   the pressure shows up as dropped messages and eventually a kick,
//!   never as unbounded server memory.
//! - **chunk pump** — serves that client's chunk requests at a fixed
//!   budget per tick. Terrain generation is CPU-bound, so it runs on
//!   `spawn_blocking` rather than on an async worker: generating a chunk
//!   inline would block a runtime thread that dozens of other players'
//!   sockets are sharing.
//!
//! Splitting them is what stops one player's problem from becoming
//! everyone's: a huge chunk backlog can't delay movement snapshots, and a
//! stalled socket can't delay the world.

use std::net::SocketAddr;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;

use tokio::io::AsyncWriteExt;
use tokio::net::TcpStream;
use tokio::sync::mpsc;

use primitive_shared::net::{
    decode_message, read_frame_within, read_message_within, write_frame, write_message, NetError,
};
use primitive_shared::protocol::{
    sanitize_chat, sanitize_username, BlockChange, ClientMessage, DisconnectReason, PlayerId,
    ServerMessage, PROTOCOL_VERSION,
};
use primitive_shared::secure::{server_handshake, SecureReader, SecureWriter};
use primitive_shared::inventory::Portion;
use primitive_shared::types::{ChunkPos, Placement, BLOCK_AIR};

use crate::logic::anticheat::{AntiCheat, Verdict};
use crate::net::players::{frame, AdmissionError, Outgoing, PlayerHandle};
use crate::Context;

/// Upper bound on a single batched chunk request, so a malicious client
/// can't hand us a million-entry vector to iterate.
const MAX_CHUNK_REQUEST_BATCH: usize = 2048;

/// Upper bound on one `Craft` message, for the same reason: the count
/// comes off the wire, and the loop it drives holds the player's lock.
const MAX_CRAFTS_PER_REQUEST: u8 = 64;

pub async fn handle_connection(ctx: Arc<Context>, socket: TcpStream, addr: SocketAddr) {
    // Small writes, sent immediately: this is an interactive game, not a
    // bulk transfer, and Nagle's algorithm would add tens of milliseconds
    // to every input.
    let _ = socket.set_nodelay(true);

    if let Err(e) = ctx.registry.admit(addr) {
        let reason = match e {
            AdmissionError::ServerFull => DisconnectReason::ServerFull,
            AdmissionError::TooManyConnectionsFromIp | AdmissionError::TooManyAtTheDoor => {
                DisconnectReason::RateLimited
            }
        };
        let mut socket = socket;
        let _ = write_message(&mut socket, &ServerMessage::Rejected(reason)).await;
        return;
    }

    let outcome = run_connection(Arc::clone(&ctx), socket, addr).await;
    ctx.registry.release(addr);

    if let Err(e) = outcome {
        if ctx.options.logging {
            say!(err ctx.admin.log, "[net] {addr} connection error: {e}")
        }
    }
}

/// One session, from the first byte to the last.
///
/// Departure -- taking the handle out of the registry, telling the
/// plugins and telling everyone else -- happens *here* rather than in
/// the caller, and that is not tidiness either. It used to be the
/// caller's job, keyed off a player id returned on success, and both
/// halves of that were wrong:
///
/// * A connection that ended in an **error** never came back with an id,
///   so nothing ever removed the handle. The player stayed online for
///   ever: in `/list`, in every broadcast, counted against
///   `max_players`, and -- now that a name may only be used once at a
///   time -- holding their own name against themselves for the life of
///   the server.
/// * Even on the happy path, removal waited behind the **writer's drain
///   timeout**, up to two seconds spent letting a socket that has
///   already closed have its say. Somebody whose game crashed sat
///   locked out of their own world for that long.
///
/// Both disappear once the session ends itself: the removal is on the
/// one path every ending goes through.
async fn run_connection(
    ctx: Arc<Context>,
    socket: TcpStream,
    addr: SocketAddr,
) -> Result<(), NetError> {
    let (mut read_half, mut plain_write_half) = socket.into_split();
    let handshake_time = Duration::from_secs_f32(ctx.settings.handshake_timeout_secs);

    // ---- hello, in plain ----
    // Bounded in time: a connection that opens and then says nothing must
    // not hold a slot indefinitely.
    // ...and bounded in size: a hello is tens of bytes, and a longer claim
    // is hung up on unread (`secure::BEFORE_THE_SEAL_MAX`).
    let hello = tokio::time::timeout(
        handshake_time,
        read_message_within::<_, ClientMessage>(
            &mut read_half,
            primitive_shared::secure::BEFORE_THE_SEAL_MAX,
        ),
    )
    .await;

    let protocol_version = match hello {
        Err(_) => {
            let _ = write_message(
                &mut plain_write_half,
                &ServerMessage::Rejected(DisconnectReason::Timeout),
            )
            .await;
            return Ok(());
        }
        Ok(Err(e)) => return Err(e),
        // The name in `Hello` is not read: since sixty it comes sealed, in
        // `Login`. See `PROTOCOL_VERSION`'s sixty.
        Ok(Ok(ClientMessage::Hello { protocol_version, username })) => {
            if let Some(response) = crate::directory::reply(&protocol_version, &username) {
                plain_write_half.write_all(response.as_bytes()).await?;
                return Ok(());
            }
            protocol_version
        }
        Ok(Ok(_)) => {
            // Anything before Hello is a protocol violation, not a
            // message to be helpfully interpreted.
            let _ = write_message(
                &mut plain_write_half,
                &ServerMessage::Rejected(DisconnectReason::Other(
                    "expected Hello as the first message".to_string(),
                )),
            )
            .await;
            return Ok(());
        }
    };

    // In plain, so a client from before encryption reads it. See
    // `primitive_shared::secure`.
    if protocol_version != PROTOCOL_VERSION {
        let _ = write_message(
            &mut plain_write_half,
            &ServerMessage::Rejected(DisconnectReason::ProtocolMismatch {
                server_version: PROTOCOL_VERSION.into(),
            }),
        )
        .await;
        return Ok(());
    }

    // ---- the seal ----
    let transport = match tokio::time::timeout(
        handshake_time,
        server_handshake(&mut read_half, &mut plain_write_half, &ctx.server_key),
    )
    .await
    {
        Ok(Ok(transport)) => transport,
        Ok(Err(e)) => {
            if ctx.options.logging {
                say!(err ctx.admin.log, "[net] {addr} failed the secure handshake: {e}");
            }
            return Ok(());
        }
        Err(_) => return Ok(()),
    };
    let mut write_half = SecureWriter::new(plain_write_half, Arc::clone(&transport));

    // ---- everything the client says, from here on, through one queue ----
    //
    // **A task of its own reading the socket, rather than the session
    // reading it in place**, because the session now has two different
    // things to wait for at once before the player is let in: what the
    // client says, and what a plugin decides (`net::gate::Word`). Waiting
    // for both with `select!` over a read in progress would drop the read
    // whenever the plugin spoke first -- and a frame half read and dropped
    // is a stream that has lost its place for good. Reading into a queue is
    // the shape where nothing is ever half done: the queue's `recv` can be
    // given up and asked again without losing a byte.
    let (incoming_tx, mut incoming) = mpsc::channel::<Result<ClientMessage, NetError>>(64);
    let reader = {
        let mut sealed = SecureReader::new(read_half, transport);
        let mut bytes = ByteAllowance::new(ctx.settings.inbound_bytes_per_second);
        let metrics = Arc::clone(&ctx.metrics);
        tokio::spawn(async move {
            loop {
                // Each frame held to what a client ever sends
                // (`protocol::MAX_CLIENT_FRAME_BYTES`), and paid for in
                // bytes before it is passed on.
                let next = match read_frame_within(&mut sealed, primitive_shared::protocol::MAX_CLIENT_FRAME_BYTES).await {
                    Ok(frame) => {
                        metrics.bytes_in.fetch_add(frame.len() as u64 + 4, Ordering::Relaxed);
                        bytes.spend(frame.len() + 4).await;
                        decode_message::<ClientMessage>(&frame)
                    }
                    Err(e) => Err(e),
                };
                let last = next.is_err();
                if incoming_tx.send(next).await.is_err() || last {
                    break;
                }
            }
        })
    };
    // Whatever way this session ends, the reader goes with it.
    struct StopReading(tokio::task::JoinHandle<()>);
    impl Drop for StopReading {
        fn drop(&mut self) {
            self.0.abort();
        }
    }
    let _stop_reading = StopReading(reader);

    // ---- who this is ----
    let login = tokio::time::timeout(handshake_time, incoming.recv()).await;
    let (username, server_password, device_key, mods) = match login {
        Ok(Some(Ok(ClientMessage::Login {
            username,
            server_password,
            device_key,
            mods,
        }))) => (username, server_password, device_key, mods),
        Ok(Some(Err(e))) => return Err(e),
        Ok(None) => return Ok(()),
        Err(_) => {
            refuse(&mut write_half, DisconnectReason::Timeout).await;
            return Ok(());
        }
        Ok(Some(Ok(_))) => {
            refuse(
                &mut write_half,
                DisconnectReason::Other("expected Login after the handshake".to_string()),
            )
            .await;
            return Ok(());
        }
    };

    // **The mods, first of all**: a client without this server's mods is
    // refused before its password is even looked at, because no password
    // makes the two ends agree on what a block is -- and the answer names
    // every mod that differs, both versions, so the player knows what to
    // install rather than that "something" is wrong (`rustmod::compare`).
    if let Some(why) = crate::rustmod::compare(&ctx.rust.door, &mods) {
        refuse(&mut write_half, DisconnectReason::Mods(why)).await;
        return Ok(());
    }

    // The server's own password, before anything about the name: a
    // stranger without it learns nothing, not even whether a name is taken.
    if let Some(stored) = ctx.server_password.clone() {
        if server_password.is_empty() {
            refuse(&mut write_half, DisconnectReason::ServerPassword { wrong: false }).await;
            return Ok(());
        }
        // Slow on purpose (argon2), so off the runtime's own threads -- and
        // in the process-wide queue every argon2 run waits in
        // (`credentials::ARGON2_AT_ONCE`): a knock per guess from many
        // addresses was a blocking thread and 19 MiB per knock, with
        // nothing counting how many at once.
        let credentials = Arc::clone(&ctx.credentials);
        let ip = addr.ip();
        let check = crate::logic::credentials::off_the_runtime(move || {
            credentials.check_server_password(&stored, ip, &server_password)
        })
        .await
        .unwrap_or(crate::logic::credentials::Check::Wrong);
        use crate::logic::credentials::Check;
        match check {
            Check::Right => {}
            Check::Wrong | Check::NoPassword => {
                refuse(&mut write_half, DisconnectReason::ServerPassword { wrong: true }).await;
                return Ok(());
            }
            Check::Shut(wait_secs) => {
                refuse(&mut write_half, DisconnectReason::TooManyAttempts { wait_secs }).await;
                return Ok(());
            }
        }
    }

    let mut username = sanitize_username(&username);
    // A name with nothing left in it is refused, not given a shared
    // stand-in: see `sanitize_username`. Except in a world of one's own,
    // where there is nobody to share it with and a blank name in the
    // settings should not lock its owner out of their own world.
    if username.is_empty() && ctx.options.local_world {
        username = "player".to_string();
    }
    if username.is_empty() {
        refuse(&mut write_half, DisconnectReason::Other("that name has no letters in it".to_string())).await;
        return Ok(());
    }
    // A name already in the world is refused at the door rather than after
    // a login window: whoever is asking, the answer would be the same.
    if ctx.registry.name_online(&username) {
        refuse(
            &mut write_half,
            DisconnectReason::Other("that name is already logged in".to_string()),
        )
        .await;
        return Ok(());
    }
    // **A banned name, before the door** (`/ban`, `admin::Bans`): a name
    // refused whatever it proves, so there is nothing for a password to
    // change and no reason to make the knock cost an argon2 run.
    if let Some(reason) = ctx.admin.banned(&username) {
        if ctx.options.logging {
            say!(ctx.admin.log, "[auth] refusing {username} from {addr}: banned ({reason})");
        }
        refuse(&mut write_half, DisconnectReason::Banned).await;
        return Ok(());
    }
    let id = ctx.registry.allocate_id();

    // ---- the door ----
    //
    // A device key from a password login lets its device straight in. A
    // name with a password is held at the door whatever the server's
    // settings say -- a password that a server stopped asking for would be
    // a password that keeps nobody out. See `net::gate`.
    let key_ok = !device_key.is_empty() && ctx.credentials.check_device_key(&username, &device_key);
    // Whether this session proved its name, which is what an operator
    // record is believed on (`PlayerHandle::proven`): a device key, or a
    // password checked by the core at the door. A plugin's bare
    // `mark_verified` is a door opened, not a name proved.
    let mut proven = key_ok;
    if !key_ok && (crate::door_is_shut(&ctx) || ctx.credentials.has_password(&username)) {
        match wait_at_door(&ctx, id, &username, addr, &mut incoming, &mut write_half).await? {
            Door::Out => return Ok(()),
            Door::In { by_password } => {
                proven = by_password;
                if by_password {
                    // The device that just typed the password is given a
                    // key, so it does not have to type it again.
                    let key = ctx.credentials.issue_device_key(&username);
                    write_message(&mut write_half, &ServerMessage::DeviceKey { key }).await?;
                }
            }
        }
    }
    let spawn = ctx.world.spawn_point();

    // Who this is, and what they had when they last left. A first visit
    // gets a fresh record at spawn with an empty pack; a returning
    // player gets their own back, at the place they logged out.
    let restored = {
        let mut profiles = ctx.profiles.lock().unwrap_or_else(|e| e.into_inner());
        profiles.restore(&username, spawn, crate::logic::survival::MAX_HEALTH)
    };
    // Where they logged out, if they can still stand there.
    //
    // The world moves under a saved position -- somebody builds on it,
    // sand falls on it, or the generator changes and grows a tree
    // exactly where they were standing -- and coming back *inside* a
    // block is not a cosmetic problem: every direction out of a block
    // you are already in is blocked by that same block, so the player
    // is welded in place and dying does not help. See
    // `World::safe_position`.
    let start = ctx.world.safe_position(restored.position);
    // In the server's range on a planet, whatever the profile said: a body
    // saved before its x was taken round the lap is the same body.
    let start = (ctx.world.wrap().wrap(start.0, primitive_shared::wrap::Row::of(start.2)), start.1, start.2);

    let (tx, mut rx) = mpsc::channel::<Outgoing>(ctx.settings.outgoing_queue_capacity);
    let (chunk_tx, chunk_rx) = mpsc::channel::<ChunkPos>(ctx.settings.chunk_queue_capacity);

    let mut player = PlayerHandle::new(
        id,
        username.clone(),
        addr,
        tx,
        chunk_tx,
        ctx.settings.slow_client_drop_threshold,
        start,
        AntiCheat::new(
            guest_watched(&ctx, addr),
            ctx.settings.view_distance_chunks,
            start,
        )
        .with_wrap(ctx.world.wrap()),
    );
    player.uuid = Some(restored.uuid);
    player.proven = proven;
    {
        // Seeded before anyone can see the handle: the tick loop reads
        // this state, and a player who flickers through spawn with an
        // empty pack before their own arrives is a visible glitch and a
        // window in which their things are briefly not theirs.
        let mut state = player.state.lock().unwrap_or_else(|e| e.into_inner());
        // What a landing costs, through the Rust mods' chain if one wraps
        // it (`rustmod::fall_damage`).
        if !ctx.rust.fall_damage.is_native() {
            state.vitals.fall_chain = Some(Arc::new(ctx.rust.fall_damage.clone()));
        }
        state.yaw = restored.yaw;
        state.pitch = restored.pitch;
        // The figure everybody else sees: the server's to give, the same
        // on every visit here (`protocol::default_skin`). A plugin's
        // `set_skin` can give another once they are in.
        state.skin = primitive_shared::protocol::default_skin(&ctx.server_key.public, restored.uuid.0);
        state.inventory = restored.inventory;
        state.selected_slot = restored.selected_slot;
        state.vitals.set_health(restored.health);
        state.vitals.set_nourishment(restored.nourishment);
        state.equipment = restored.body.equipment.clone();
        state.vitals.set_hydration(restored.body.hydration);
        state.vitals.set_warmth(restored.body.body_c, restored.body.wetness);
        // **Tiredness and wounds, which were saved and never put back.**
        // The profile kept both and this block restored neither, so a
        // player who logged out exhausted with a broken leg came back
        // rested and whole -- the exploit the notes on both fields say
        // saving them exists to close.
        state.vitals.set_fatigue(restored.body.fatigue);
        state.vitals.set_injuries(restored.body.injuries);
        // ...and the illness, for the same reason: "если игрок выходит,
        // отравление проходит" was the third meter a reconnect cleared.
        state.vitals.set_sick_for(restored.body.sick_for);
        // ...and down on the ground, if that is how they left: where they
        // lay (`restore` keeps the place for a body that is down), on the
        // clock they left on. See `profiles::Profile::downed`.
        if let Some((down, words)) = restored.body.downed.clone() {
            state.vitals.lie_down_again(down, words);
        }
        state.injuries_reported = restored.body.injuries;
        state.inventory_dirty = true;
        state.equipment_dirty = true;
        state.discovered = restored.discovered.clone();
        state.bags = restored.bags.clone();
        state.trail = restored.trail.clone();
    }
    let handle = Arc::new(player);
    // One session per identity, decided under the registry's own lock.
    // Two copies of the game logged in under one name are two copies of
    // one rucksack, and tipping both into a chest doubles it -- see
    // `Registry::insert_unique`, which also says why this refuses the
    // newcomer rather than kicking the session already in.
    if !ctx.registry.insert_unique(Arc::clone(&handle)) {
        if ctx.options.logging {
            say!(ctx.admin.log, "[net] refusing {username} from {addr}: already logged in");
        }
        let _ = write_message(
            &mut write_half,
            &ServerMessage::Rejected(DisconnectReason::Other(
                "that name is already logged in".to_string(),
            )),
        )
        .await;
        return Ok(());
    }
    // Not inside somebody already standing there. Every first visit is
    // put on the one spawn column, and the second player of a server used
    // to wake with their eyes in the first one's head. Decided *after*
    // the registry has this player, under `make_room_for`'s lock, so two
    // handshakes finishing together cannot both read an empty spawn.
    let start = crate::make_room_for(&ctx, &handle, start);

    handle.send(ServerMessage::Welcome {
        your_id: id,
        protocol_version: PROTOCOL_VERSION.into(),
        server_name: ctx.settings.server_name.clone(),
        tick_rate_hz: ctx.settings.tick_rate_hz,
        view_distance_chunks: ctx.settings.view_distance_chunks,
        world_seed: ctx.world.seed(),
        preset: ctx.world.preset(),
        zone: ctx.world.zone(),
        scale: ctx.world.scale(),
        // Where *this* player starts, which is where they left off.
        spawn: start,
        time_of_day: ctx.clock.time_of_day(),
        world_days: ctx.clock.world_days(),
        day_length_seconds: ctx.settings.day_length_seconds,
        planet: ctx.world.planet_size(),
        landing: ctx.world.landing(),
        origin: ctx.world.origin().map(Box::new),
        grass: ctx.settings.grass_density,
        clock_jumps: ctx.clock.jumps(),
    });

    // **An operator who proved nothing is told so**, once, on arrival:
    // their record says operator and the server will not believe it from a
    // name alone (`crate::profile_says_operator`). Said rather than left to
    // be found by a refusal, because the person most likely to read it is
    // the real owner on a server whose door was never shut, and what they
    // need to know is what to do.
    if !ctx.options.local_operator && !proven {
        let listed = ctx.profiles.lock().unwrap_or_else(|e| e.into_inner()).is_operator(restored.uuid);
        if listed {
            handle.send(ServerMessage::Chat {
                from: None,
                username: "server".to_string(),
                text: "your name is an operator here but has no password, so you play as an                        ordinary player: anybody could have typed it. To have the rights back,                        /deop the name from the server console, come in and choose a password,                        and /op it again"
                    .to_string(),
            });
            if ctx.options.logging {
                say!(ctx.admin.log, "[auth] {username} is an operator with no password: let in as a player");
            }
        }
    }

    // **A death the server never finished**, finished now: a body saved
    // dead with its things still on it is left where it lay, and the
    // player -- already at the spawn and made whole by `restore` -- joins
    // with nothing. See `Restored::died_at`. After `Welcome`, so the
    // emptied pack and the new mark on the map reach a client that knows
    // which world they are about.
    if let Some(at) = restored.died_at {
        crate::leave_corpse_at(&ctx, &handle, Some(at));
        if ctx.options.logging {
            say!(ctx.admin.log, "[survival] {username} was saved dead; their body is left where they lay");
        }
    }

    // The starting health, so the bar is populated before the player has
    // had a chance to hurt themselves. Everything after this is sent
    // only when the value changes.
    handle.send(ServerMessage::Health {
        current: restored.health,
        max: crate::logic::survival::MAX_HEALTH,
    });
    // ...the hunger bar, for the same reason and with the same
    // contract: sent once here, and after this only when it changes.
    handle.send(ServerMessage::Nourishment {
        fraction: (restored.nourishment / primitive_shared::food::MAX_NOURISHMENT)
            .clamp(0.0, 1.0),
    });
    // ...what the sky is doing, which is world state exactly the way the
    // time of day is. A player who joins into a storm has to *arrive* in
    // one rather than see clear skies until the next roll.
    handle.send(ServerMessage::WeatherSync {
        weather: ctx.sky.lock().unwrap_or_else(|e| e.into_inner()).weather(),
    });
    // ...the two gauges the world drives, on the same contract as the
    // hunger bar: sent once here so a player who logs back in freezing
    // sees that they are freezing, and after this only when they move.
    handle.send(ServerMessage::Body {
        temperature_c: restored.body.body_c,
        comfort: primitive_shared::body::Comfort::of(restored.body.body_c),
        hydration: (restored.body.hydration / primitive_shared::body::MAX_HYDRATION)
            .clamp(0.0, 1.0),
        // ...and how tired they were when they left, which is saved
        // with the rest of the body. See `Vitals::fatigue`.
        fatigue: restored.body.fatigue,
        // Nobody is anybody in particular about comfort on arrival: it is
        // not saved (see `Vitals::grime`), and the first surveys settle it.
        recovery: 1.0,
        // ...and neither are these three, for the same reason: grime and
        // wetness are not in the save, and a diet is counted from meals
        // this session. Sent as "clean, dry and eating nothing" so the
        // health page has numbers to draw from the first frame instead of
        // a page of dashes until the first survey lands.
        wetness: 0.0,
        grime: 0.0,
        diet_groups: 0,
    });
    // ...and what is wrong with them, which is saved for the same reason:
    // a cut still bleeding or a leg half knitted that a reconnect cleared
    // would be an injury nobody carries. Sent whole even when there is
    // nothing, so the mannequin is drawn from the server's answer and not
    // from whatever the last world this client was in left behind.
    handle.send(ServerMessage::Injuries {
        injuries: restored.body.injuries,
    });
    // ...and the (empty) inventory, so the bar is drawn from real state
    // rather than from the client's guess at what it starts with.
    //
    // **Owed whatever the flags say.** The player is on the registry from
    // above `Welcome`, and the tick sends a pack it believes is owed
    // (`resend_owed`) -- so it can send this one in the moment before
    // `Welcome` goes, to a client that throws away everything that is not
    // `Welcome` at the door, and take the flag down with it. Put up here,
    // after `Welcome`, the pack this client keeps is always the one sent
    // now.
    {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        state.inventory_dirty = true;
        state.equipment_dirty = true;
    }
    crate::send_inventory(&handle);
    // ...and what they have on, for the same reason and with the same
    // contract.
    crate::send_equipment(&handle);
    // ...and what they have held, which is the recipe book, and where
    // they can find their way back to. Both after the inventory, so the
    // book a returning player opens first is the one their pack has
    // already added to.
    crate::send_discovered(&handle);
    crate::send_landmarks(&ctx, &handle);
    // ...and the walk this player has made with a map on them, whole:
    // everything after this is a handful of cells at a time as they move.
    crate::send_trail(&handle, true);

    if ctx.options.logging {
        say!(ctx.admin.log, 
            "[net] {username} ({}) connected from {addr} ({} online, {})",
            restored.uuid,
            ctx.registry.len(),
            if restored.returning { "returning" } else { "first visit" },
        );
    }
    ctx.registry.broadcast_except(
        id,
        ServerMessage::PlayerJoined {
            id,
            username: username.clone(),
        },
    );
    // ...and the newcomer is told who is already here. See
    // `ServerMessage::PlayerPresent` for the silence this ends.
    for other in ctx.registry.handles() {
        if other.id != id {
            handle.send(ServerMessage::PlayerPresent {
                id: other.id,
                username: other.username.clone(),
            });
        }
    }
    crate::fire_plugin_hook(
        &ctx,
        "on_join",
        vec![
            crate::logic::plugins::Value::Int(id as i64),
            crate::logic::plugins::Value::Text(username.clone()),
        ],
        None,
    );

    // ---- writer ----
    // Two shapes in the queue, one framing between them: a per-recipient
    // message is serialised here, a broadcast arrives as bytes that were
    // serialised once for everyone. See `Outgoing`.
    let metrics = Arc::clone(&ctx.metrics);
    let writer = async move {
        while let Some(out) = rx.recv().await {
            // Framed here rather than by `write_message`, which is the same
            // two steps, so the bytes going out can be counted without
            // serialising anything twice (`Metrics::bytes_out`).
            let written = match out {
                Outgoing::Message(msg) => match primitive_shared::net::frame_message(&msg) {
                    Ok(frame) => {
                        metrics.bytes_out.fetch_add(frame.len() as u64, Ordering::Relaxed);
                        write_frame(&mut write_half, &frame).await
                    }
                    Err(e) => Err(e),
                },
                Outgoing::Raw(frame) => {
                    metrics.bytes_out.fetch_add(frame.len() as u64, Ordering::Relaxed);
                    write_frame(&mut write_half, &frame).await
                }
            };
            if written.is_err() {
                break;
            }
        }
        // Best-effort: let the peer see the close rather than a reset.
        let _ = write_half.shutdown().await;
    };

    // ---- chunk pump ----
    let tasks = bad_engine_server::session::SessionTasks::start(writer, chunk_pump(
        Arc::clone(&ctx),
        Arc::clone(&handle),
        chunk_rx,
    ));

    // ---- reader, racing against any kick request ----
    let read_result = tokio::select! {
        result = read_loop(Arc::clone(&ctx), Arc::clone(&handle), &mut incoming) => result,
        reason = handle.kicked() => {
            if ctx.options.logging {
                say!(ctx.admin.log, "[net] kicking {username} (#{id}): {reason}");
            }
            ctx.metrics.kicks.fetch_add(1, Ordering::Relaxed);
            // Try to tell them why before the socket closes. The queue may
            // be full (that's often *why* they're being kicked), so this
            // is genuinely best-effort.
            handle.send(ServerMessage::Kick(reason));
            tokio::time::sleep(Duration::from_millis(100)).await;
            Ok(())
        }
    };

    // Their pack and their place of exit, the moment the connection is
    // over -- not after the teardown below. Waiting costs seconds (the
    // writer's queue only closes once the registry drops its handle),
    // and someone who reconnects inside that window would be restored
    // from a profile that had not been written yet.
    //
    // **Off the horse first**, so what is written is feet on the ground
    // beside it (`horses::dismount`) and not the saddle: a rider who left in
    // the saddle came back standing in the middle of their own horse, a
    // metre and a half up.
    crate::horses::dismount(&ctx, &handle, None);
    // **A player who leaves while on the ground stays on it.** They used to
    // die as they went (`give_up` here), so a body that collapsed from
    // exhaustion and quit came back at the spawn with its pack in a corpse
    // -- the owner's "вышел и зашёл -- появился на спавне". The profile now
    // keeps the ground and the clock (`profiles::Profile::downed`), and the
    // next join lays them down where they were.
    crate::store_profile(&ctx, &handle);
    // ...and a first visit that did nothing is not kept: see
    // `Profiles::forget_if_idle`.
    if let Some(uuid) = handle.uuid {
        let spawn = ctx.world.spawn_point();
        ctx.profiles.lock().unwrap_or_else(|e| e.into_inner()).forget_if_idle(uuid, spawn);
    }
    // ...and off the oars of any raft, which would otherwise keep a rower
    // nobody can reach: nobody else could take them until the raft broke.
    crate::rafts::forget(&ctx, id);
    crate::horses::forget(&ctx, id);

    // ...and out of the registry immediately after, for the same reason
    // and one more. Until this happens the player is still online as far
    // as everything else on the server is concerned: they answer to
    // `/list`, they count against `max_players`, and they hold their own
    // name against a reconnect. See this function's own note.
    // What they were standing at, read before the registry forgets them:
    // `tell_chest_lid` counts who is at the chest *now*, so it has to be
    // asked after the leaver is out of the count and cannot be asked what
    // they were at afterwards.
    let was_at_chest = handle.state.lock().unwrap_or_else(|e| e.into_inner()).open_chest;
    if ctx.registry.remove(id).is_some() {
        crate::fire_plugin_hook(
            &ctx,
            "on_leave",
            vec![
                crate::logic::plugins::Value::Int(id as i64),
                crate::logic::plugins::Value::Text(username.clone()),
            ],
            None,
        );
        if ctx.options.logging {
            let (sent, dropped) = handle.stats();
            say!(ctx.admin.log, 
                "[net] {username} (#{id}, {addr}) disconnected after {:.0}s -- sent {sent}, dropped {dropped}",
                handle.joined_at.elapsed().as_secs_f32()
            );
        }
        ctx.registry.broadcast(ServerMessage::PlayerLeft { id });
        // ...and the lid of whatever they were rummaging in comes down,
        // unless somebody else is still at it. A chest left standing open by
        // a player whose connection dropped is open until the chunk is
        // loaded again, and a world unloaded that way never is.
        if let Some(at) = was_at_chest {
            crate::tell_chest_lid(&ctx, at);
        }
    }

    tasks.finish(move || drop(handle), Duration::from_secs(2)).await;

    read_result
}

/// **What one client may send, in bytes**, and the wait when it has sent
/// more.
///
/// The anticheat counts *messages* a second, and a message can be anything
/// up to the frame cap: two hundred of them a second at sixty-four
/// kilobytes is twelve megabytes a second to decrypt and decode, from one
/// connection. Counted in bytes, a client over its share is not kicked --
/// a burst of chunk requests or a mod's message is not misbehaviour -- it
/// is simply read later: the reader waits, the socket fills, and TCP slows
/// the sender down at no cost to anybody else.
struct ByteAllowance {
    per_second: f64,
    left: f64,
    last: tokio::time::Instant,
}

impl ByteAllowance {
    fn new(per_second: u32) -> Self {
        // Never below one largest frame a second, or a frame at the cap
        // would wait for ever.
        let per_second = f64::from(per_second.max(primitive_shared::protocol::MAX_CLIENT_FRAME_BYTES));
        Self { per_second, left: per_second, last: tokio::time::Instant::now() }
    }

    async fn spend(&mut self, bytes: usize) {
        let now = tokio::time::Instant::now();
        let earned = now.duration_since(self.last).as_secs_f64() * self.per_second;
        self.last = now;
        // A second's worth may be sent at once, and no more saved up.
        self.left = (self.left + earned).min(self.per_second) - bytes as f64;
        if self.left < 0.0 {
            tokio::time::sleep(Duration::from_secs_f64(-self.left / self.per_second)).await;
        }
    }
}

/// Says why, sealed, and lets the caller hang up. Best-effort: a client
/// that has already gone is not owed an explanation.
async fn refuse<W: tokio::io::AsyncWrite + Unpin>(writer: &mut W, reason: DisconnectReason) {
    let _ = write_message(writer, &ServerMessage::Rejected(reason)).await;
}

/// What somebody at the door may say: ten messages a second, forty at once.
const DOOR_MESSAGES_PER_SECOND: f32 = 10.0;
const DOOR_MESSAGE_BURST: f32 = 40.0;

/// How a wait at the door ended.
enum Door {
    In {
        /// The core checked a password for this connection and it was
        /// right -- the condition for handing the device a key.
        by_password: bool,
    },
    Out,
}

/// The lobby: somebody who has said a name, held until a plugin lets them
/// in, shows them out, or the clock runs out. See `net::gate` for why
/// they are held here and not in the world.
async fn wait_at_door<W: tokio::io::AsyncWrite + Unpin>(
    ctx: &Arc<Context>,
    id: PlayerId,
    username: &str,
    addr: SocketAddr,
    incoming: &mut mpsc::Receiver<Result<ClientMessage, NetError>>,
    writer: &mut W,
) -> Result<Door, NetError> {
    use crate::logic::plugins::Value;
    use crate::net::gate::{allowed_before_entry, Word};

    // Nobody to ask -- a name with a password on a server whose login
    // plugin has been taken away. Waiting would only be a slower no.
    if !crate::door_wants_a_plugin(ctx) {
        if ctx.options.logging {
            say!(ctx.admin.log, "[auth] {username} has a password and no plugin is here to ask for it");
        }
        refuse(writer, DisconnectReason::NotVerified).await;
        return Ok(Door::Out);
    }

    let (pending, mut words) = ctx.gate.arrive(id, username.to_string(), addr);
    // Off the door however this ends, error and early return included.
    struct Leave<'a>(&'a crate::net::gate::Gate, PlayerId);
    impl Drop for Leave<'_> {
        fn drop(&mut self) {
            self.0.leave(self.1);
        }
    }
    let _leave = Leave(&ctx.gate, id);

    if ctx.options.logging {
        say!(ctx.admin.log, "[auth] {username} (#{id}) is at the door, from {addr}");
    }
    crate::fire_plugin_hook(
        ctx,
        "on_join_unverified",
        vec![Value::Int(id as i64), Value::Text(username.to_string())],
        None,
    );

    let deadline = tokio::time::Instant::now()
        + Duration::from_secs_f32(ctx.settings.verification_timeout_secs);
    // **Counted at the door, as in the world.** In the world every message
    // passes the anticheat's count first; at the door nothing counted them,
    // and a client could pour keepalives and unread messages at it as fast
    // as the socket took them. Somebody at a login window says a few
    // things a minute; the burst covers what a client had in flight before
    // it saw the window.
    let mut allowance = primitive_shared::form::Allowance::new(DOOR_MESSAGES_PER_SECOND, DOOR_MESSAGE_BURST);
    let mut last_message = tokio::time::Instant::now();
    loop {
        tokio::select! {
            word = words.recv() => match word {
                Some(Word::Send(message)) => write_message(writer, &message).await?,
                Some(Word::Verified) => {
                    if ctx.options.logging {
                        say!(ctx.admin.log, "[auth] {username} (#{id}) is let in");
                    }
                    return Ok(Door::In {
                        by_password: pending.password_ok.load(Ordering::Acquire),
                    });
                }
                Some(Word::Refuse(reason)) => {
                    if ctx.options.logging {
                        say!(ctx.admin.log, "[auth] {username} (#{id}) is shown out: {reason}");
                    }
                    refuse(writer, reason).await;
                    return Ok(Door::Out);
                }
                // `pending` holds the sender, so this cannot close first.
                None => return Ok(Door::Out),
            },
            next = incoming.recv() => {
                let message = match next {
                    Some(Ok(message)) => message,
                    Some(Err(_)) | None => return Ok(Door::Out),
                };
                let now = tokio::time::Instant::now();
                let dt = now.duration_since(last_message).as_secs_f32();
                last_message = now;
                if !allowance.take(dt) {
                    if ctx.options.logging {
                        say!(ctx.admin.log, "[auth] {username} (#{id}) flooded the door and is shown out");
                    }
                    refuse(writer, DisconnectReason::RateLimited).await;
                    return Ok(Door::Out);
                }
                if !allowed_before_entry(&message) {
                    // Not an error and not a kick: a client may well have a
                    // message in flight from before it saw the window. It
                    // is simply not read.
                    continue;
                }
                match message {
                    ClientMessage::FormSubmit { id: form, button, values } => {
                        answer_form(ctx, id, &pending.form, username, form, button, values);
                    }
                    ClientMessage::FormClosed { id: form } => {
                        closed_form(ctx, id, &pending.form, form);
                    }
                    ClientMessage::Disconnect => return Ok(Door::Out),
                    _ => {}
                }
            }
            _ = tokio::time::sleep_until(deadline) => {
                if ctx.options.logging {
                    say!(ctx.admin.log, "[auth] {username} (#{id}) waited too long at the door");
                }
                refuse(writer, DisconnectReason::NotVerified).await;
                return Ok(Door::Out);
            }
            _ = ctx.shutdown_requested() => {
                refuse(writer, DisconnectReason::ServerShutdown).await;
                return Ok(Door::Out);
            }
        }
    }
}

/// An answer to a server's window, from anybody -- at the door or in the
/// world. Checked against the window it claims to answer, logged with its
/// passwords masked, and handed to the plugins.
fn answer_form(
    ctx: &Arc<Context>,
    player: PlayerId,
    slot: &std::sync::Mutex<crate::net::gate::FormSlot>,
    username: &str,
    form: String,
    button: Option<u16>,
    values: Vec<primitive_shared::form::FormValue>,
) {
    use crate::logic::plugins::Value;
    use primitive_shared::form::{FormElement, FormValue, InputKind};
    let (answer, refused) = {
        let mut slot = slot.lock().unwrap_or_else(|e| e.into_inner());
        let answer = slot.answer(form, button, values);
        (answer, slot.refused)
    };
    let answer = match answer {
        Ok(answer) => answer,
        Err(problem) => {
            // **The first refusal in words, then only a count**: one line
            // per refused answer was one line per message a client chose to
            // send, written to the operator's log as fast as it arrived.
            if ctx.options.logging && (refused == 1 || refused.is_power_of_two()) {
                say!(ctx.admin.log, "[forms] an answer from {username} was refused ({refused} so far): {problem}");
            }
            return;
        }
    };
    if ctx.options.logging {
        // **The only way an answer is ever written down**, so that a server
        // being debugged does not write its players' passwords into its log.
        say!(ctx.admin.log, 
            "[forms] {username} sent {:?}: {}",
            answer.id,
            primitive_shared::form::describe_values(&answer.elements, &answer.values)
        );
    }
    let values: Vec<Value> = answer
        .values
        .into_iter()
        .zip(&answer.elements)
        .map(|(value, element)| match value {
            FormValue::None => Value::Unit,
            FormValue::Text(text) => match element {
                FormElement::Input { kind: InputKind::Secret, .. } => Value::Secret(text),
                _ => Value::Text(text),
            },
            FormValue::Bool(b) => Value::Bool(b),
            FormValue::Number(n) => Value::Float(n as f64),
            FormValue::Choice(c) => Value::Int(c as i64),
        })
        .collect();
    crate::fire_plugin_hook(
        ctx,
        "on_form_submit",
        vec![
            Value::Int(player as i64),
            Value::Text(answer.id),
            Value::Int(answer.button.map_or(-1, |b| b as i64)),
            Value::List(values),
        ],
        None,
    );
}

/// The player closed a server's window without sending it.
fn closed_form(
    ctx: &Arc<Context>,
    player: PlayerId,
    slot: &std::sync::Mutex<crate::net::gate::FormSlot>,
    form: String,
) {
    let was_open = slot.lock().unwrap_or_else(|e| e.into_inner()).closed_by_player(&form);
    if was_open {
        crate::fire_plugin_hook(
            ctx,
            "on_form_closed",
            vec![
                crate::logic::plugins::Value::Int(player as i64),
                crate::logic::plugins::Value::Text(form),
            ],
            None,
        );
    }
}

/// **The anticheat a connection is watched by**: the server's, and on for a
/// guest of a world opened to the network (`Server::open_to_network`)
/// whatever the world says. A world inside the game turns it off because
/// the client and the server are one program and one person
/// (`ClientSettings::singleplayer_server`); a guest is neither.
pub(crate) fn guest_watched(ctx: &Context, addr: std::net::SocketAddr) -> crate::settings::AntiCheatSettings {
    let mut settings = ctx.settings.anticheat.clone();
    if ctx.options.local_world && !addr.ip().is_loopback() {
        settings.enabled = true;
    }
    settings
}

/// What authority this connection's commands carry, by
/// `commands::permission_for` -- the rule the chat path and the give
/// menu's question both go through.
fn permission_of(ctx: &Arc<Context>, handle: &Arc<PlayerHandle>) -> crate::logic::commands::Permission {
    let profile_says = crate::profile_says_operator(ctx, handle);
    crate::logic::commands::permission_for(crate::host_by_switch(ctx, handle.addr), profile_says)
}

async fn read_loop(
    ctx: Arc<Context>,
    handle: Arc<PlayerHandle>,
    incoming: &mut mpsc::Receiver<Result<ClientMessage, NetError>>,
) -> Result<(), NetError> {
    // **On a planet, every x a client names is taken into the server's own
    // range at the door** (`primitive_shared::wrap`), before the rate limit,
    // the anticheat or any handler reads it: a client walks on past the date
    // line in numbers that keep growing, and the chest it opens there is the
    // chest every other player opens at the same place.
    let wrap = ctx.world.wrap();
    loop {
        let Some(next) = incoming.recv().await else {
            return Ok(());
        };
        let mut msg: ClientMessage = match next {
            Ok(m) => m,
            Err(NetError::Io(e))
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::UnexpectedEof
                        | std::io::ErrorKind::ConnectionReset
                        | std::io::ErrorKind::BrokenPipe
                ) =>
            {
                return Ok(());
            }
            Err(e) => return Err(e),
        };
        msg.wrap_into(wrap);

        ctx.metrics.messages_in.fetch_add(1, Ordering::Relaxed);
        handle.touch();

        // Global rate limit first: it's the cheapest check, and it's the
        // one that has to hold when everything else is under attack.
        {
            let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
            if let Verdict::Kick(reason) = state.anticheat.check_message() {
                drop(state);
                handle.request_kick(DisconnectReason::AntiCheat(reason));
                return Ok(());
            }
        }

        // **A body on the ground has hands and nothing else.** It can eat,
        // drink, dress a wound, get into its pack and a chest beside it,
        // put a coat on and strike a spark -- what the crawl is for. It
        // cannot dig, build, fight, fish, ride or work at a bench. Refused
        // here, once, rather than by forty handlers each asking; see
        // `barred_while_downed` for the list and why it is a whole match.
        if barred_while_downed(&msg) {
            let downed = {
                let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
                state.vitals.is_downed()
            };
            if downed {
                continue;
            }
        }

        // **One message is one step of the game, and a save is taken between
        // steps** (`stores::Still`): a stack moved from a pack into a chest
        // is in one store's picture or the other's, never both. Let go at the
        // end of the iteration, before the next message is awaited.
        //
        // **Not for chat**, which is where `/save` is typed: a save run from
        // inside a message would wait for a still moment its own message
        // was holding up. A command is an operator's, and the ones that move
        // things move them under the stores' own locks.
        let _one_step = (!matches!(msg, ClientMessage::Chat(_))).then(|| ctx.still.enter());

        match msg {
            ClientMessage::Hello { .. } => {
                // A second Hello mid-session is nonsense; treat it as a
                // protocol error rather than re-running the handshake.
                handle.request_kick(DisconnectReason::Other(
                    "duplicate handshake".to_string(),
                ));
                return Ok(());
            }

            ClientMessage::RequestChunk(pos) => {
                request_chunk(&ctx, &handle, pos);
            }

            ClientMessage::RequestChunks(list) => {
                if list.len() > MAX_CHUNK_REQUEST_BATCH {
                    handle.request_kick(DisconnectReason::AntiCheat(format!(
                        "chunk request batch of {} entries",
                        list.len()
                    )));
                    return Ok(());
                }
                for pos in list {
                    if !request_chunk(&ctx, &handle, pos) {
                        break; // kicked or rate-limited; stop early
                    }
                }
            }

            ClientMessage::SetBlock {
                global_x,
                global_y,
                global_z,
                block_id,
            } => {
                if !set_block_from_client(&ctx, &handle, (global_x, global_y, global_z), block_id) {
                    return Ok(());
                }
            }

            ClientMessage::UpdateTransform {
                x,
                y,
                z,
                yaw,
                pitch,
                on_ground,
                sequence,
            } => {
                // **A sleeper is not moved by their own keys.** The
                // client has been told it is asleep and stops
                // predicting (`ServerMessage::Asleep`), but a message
                // already in flight -- or a client that ignores the
                // message -- must not walk the body out of the bed. So
                // the transform is dropped here rather than corrected
                // twenty times a second, which is what the first
                // version did and what made a sleeping player vibrate.
                //
                // Deliberately silent: this is not a violation and the
                // player is not cheating, they are asleep.
                //
                // ...and nor is a rower, for the same reason: the server keeps
                // their body on the raft's seat (`rafts::tick`), and a
                // transform from a client that has not yet heard it has the
                // oars would pull the rower off the stern and back, a tick at
                // a time.
                //
                // ...and nor is a rider just stood down, whose saddle's
                // transforms were already on their way (`horses::STALE_SADDLE`).
                let pinned = {
                    let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
                    let from_the_saddle = state.left_saddle.is_some_and(|(saddle, at)| {
                        at.elapsed() < crate::horses::STALE_SADDLE
                            && (x - saddle.0).hypot(z - saddle.2) < crate::horses::STALE_SADDLE_REACH
                            && (y - saddle.1).abs() < crate::horses::STALE_SADDLE_HEIGHT
                    });
                    // ...and nor is the dead, whose body is where they died:
                    // the corpse is in that column (`corpse_cell`) and the
                    // figure everybody sees is drawn over it from this
                    // position. A client that went on stepping a dead body
                    // -- every client did, "gravity still applies" -- walked
                    // it off the corpse with the river and the last push of
                    // the blow, and the friend who came for the things found
                    // the figure a block or two from the box that opens.
                    // The respawn puts them somewhere else and resets the
                    // anti-cheat there, so nothing waits on this position.
                    state.sleeping_in.is_some() || state.rowing.is_some() || from_the_saddle || state.vitals.is_dead()
                };
                if pinned {
                    continue;
                }
                // **A rider's transform is judged and moves nothing.** The
                // body is the saddle of the server's horse (`horses::tick`);
                // what the client says is where the saddle of *its* horse is,
                // and the anti-cheat reads that path with a mounted allowance
                // (`AntiCheat::set_mounted`). A gallop is inside it; a rider
                // whose saddle climbs into the sky is not, and is put off the
                // horse and back where the server has them.
                let riding = handle.state.lock().unwrap_or_else(|e| e.into_inner()).riding.is_some();
                if riding {
                    let verdict = {
                        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
                        let verdict = ctx.rust.judge_move.call(
                            crate::rustmod::native_judge_move,
                            &mut state.anticheat,
                            x,
                            y,
                            z,
                            on_ground,
                            sequence,
                            &ctx.world,
                        );
                        if verdict.is_allowed() {
                            if yaw.is_finite() {
                                state.yaw = yaw;
                            }
                            if pitch.is_finite() {
                                state.pitch = pitch;
                            }
                        }
                        verdict
                    };
                    match verdict {
                        Verdict::Allow => {}
                        Verdict::Reject { reason, .. } => {
                            ctx.metrics.anticheat_flags.fetch_add(1, Ordering::Relaxed);
                            crate::horses::dismount(&ctx, &handle, None);
                            let at = handle.state.lock().unwrap_or_else(|e| e.into_inner()).position;
                            handle.send(ServerMessage::PositionCorrection { x: at.0, y: at.1, z: at.2, reason });
                        }
                        Verdict::Kick(reason) => {
                            ctx.metrics.anticheat_flags.fetch_add(1, Ordering::Relaxed);
                            handle.request_kick(DisconnectReason::AntiCheat(reason));
                            return Ok(());
                        }
                    }
                    continue;
                }
                // The cell the feet left and the one they came into, when
                // they differ: the owner's `player_moved_cell`, heard below
                // with the lock let go. Compared here, inside the lock that
                // already has both positions, so it costs two floors a
                // transform and nothing at all to a server with no rule.
                let mut stepped = None;
                // Whether the body was on the ground at its last accepted
                // transform and how high, read before this one overwrites
                // them: the push off a jump is the one thing that is a
                // difference of the two (`logic::thin_ice`).
                let was: (bool, f64);
                let verdict = {
                    let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
                    was = (state.on_ground, state.position.1);
                    // A body on the ground is judged as a crawl
                    // (`AntiCheat::set_crawling`), read here from the same
                    // vitals that downed it so the two cannot disagree.
                    let crawling = state.vitals.is_downed();
                    state.anticheat.set_crawling(crawling);
                    // ...and a body under more than it can move with is
                    // judged as rooted (`AntiCheat::set_rooted`), weighed
                    // here off the server's own pack and armour so a stack
                    // just thrown down frees the very next step.
                    let carried = state.inventory.total_weight() + state.equipment.weight();
                    state.anticheat.set_rooted(
                        primitive_shared::load::burden(carried) == primitive_shared::load::Burden::Immovable,
                    );
                    // ...and facing the way this transform says, which is
                    // what a move backwards is measured from
                    // (`anticheat::BACKING_SPEED`).
                    state.anticheat.set_facing(yaw);
                    // Through the mods' chain (`rustmod::judge_move`): the
                    // server's half of a player's physics. With nothing
                    // wrapped it is `check_transform` itself.
                    let verdict = ctx.rust.judge_move.call(
                        crate::rustmod::native_judge_move,
                        &mut state.anticheat,
                        x,
                        y,
                        z,
                        on_ground,
                        sequence,
                        &ctx.world,
                    );
                    if verdict.is_allowed() {
                        // A world position is a client saying its feet are
                        // not on a raft's deck any more.
                        state.aboard = None;
                        let floor = |p: (f64, f64, f64)| (p.0.floor() as i32, p.1.floor() as i32, p.2.floor() as i32);
                        let (from, to) = (floor(state.position), floor((x, y, z)));
                        if from != to {
                            stepped = Some((from, to));
                        }
                        state.position = (x, y, z);
                        // ...and when it was true, for everybody else's
                        // playback of the walk (`players::Moved`).
                        state.moved.heard(sequence, (x, y, z), crate::net::players::server_ms());
                        // **Only a number is a direction.** The anti-cheat
                        // judges x, y and z and nothing else, so a modified
                        // client's NaN or infinite yaw was stored as it came
                        // -- and from here it is the aim of everything the
                        // player throws (`drop_from_slot`) and the head of
                        // their body in every other player's snapshot. A
                        // look that is not a number keeps the last one.
                        if yaw.is_finite() {
                            state.yaw = yaw;
                        }
                        if pitch.is_finite() {
                            state.pitch = pitch;
                        }
                        state.on_ground = on_ground;
                    }
                    verdict
                };

                // Only positions the anti-cheat accepted feed the fall
                // tracker. Letting a rejected one through would mean a
                // client could claim a 60-block drop it never made and
                // then be "killed" by it -- or, more usefully to a
                // cheat, claim to be on the ground forever and never
                // fall at all.
                if verdict.is_allowed() {
                    // Water half a block up the cell, which is the line
                    // the mesher draws and the collider swims in rather
                    // than a second opinion about it.
                    //
                    // **It no longer sorts a puddle from a pool, and it
                    // is not supposed to.** This was written when a
                    // cell's depth was visible, to keep the film left by
                    // a receding puddle from being a free landing pad
                    // anywhere water had ever been. `surface_height` is
                    // the same for every depth now, on purpose -- a sea
                    // with a staircase in it is worse than a shallow
                    // cell that catches you -- so an eighth-deep cell
                    // answers yes here, exactly as it is drawn. Asking
                    // the depth instead would put the server's answer
                    // somewhere the player cannot see it, which is the
                    // one thing `fluid` exists to prevent.
                    //
                    // Kept as `covers` rather than simplified to
                    // `is_liquid` because the question is the honest one
                    // and the day a drop past half a block ever means
                    // something, this is already asking it.
                    //
                    // **And how deep it is**, counted down from the feet: a
                    // fall into water is broken by its depth
                    // (`survival::water_cushion`), and a cell of it over rock
                    // breaks nothing. Counted only as far as the depth that
                    // takes a fall whole, so a lake costs eight lookups.
                    //
                    // **From the surface, not from the feet.** It was counted
                    // down from the feet, and the feet a transform names are
                    // wherever the body had got to when it was sent: a fall
                    // from a cliff meets the water at twenty blocks a second,
                    // and a client sending twenty transforms a second names
                    // the feet a block or more under the surface on the first
                    // one in. Four cells of lake then read as three -- a
                    // third of the fall charged, or not, by which frame the
                    // transform happened to leave on. So the cells of water
                    // over the feet are counted too: the depth of the water
                    // the body went into, whatever moment it was asked at.
                    let water_depth = {
                        let (bx, by, bz) = (x.floor() as i32, y.floor() as i32, z.floor() as i32);
                        let wet = |dy: i32| {
                            ctx.world
                                .wet_block(bx, by - dy, bz)
                                .is_some_and(|block| primitive_shared::fluid::covers(block, 0.5))
                        };
                        let most = crate::logic::survival::DEEP_ENOUGH_TO_DIVE_INTO as i32;
                        let below = (0..most).take_while(|&dy| wet(dy)).count() as i32;
                        let above = if below > 0 { (1..=most).take_while(|&up| wet(-up)).count() as i32 } else { 0 };
                        (below + above).min(most) as u32
                    };
                    // ...and whether the feet came down on the point of a
                    // stalagmite, out of the server's own world for the same
                    // reason: a drop onto one cuts (`dripstone`). Read before
                    // the player's lock, like the water.
                    let on_spike = primitive_shared::dripstone::spike_under((x, y, z), |bx, by, bz| {
                        ctx.world.cached_block(bx, by, bz).unwrap_or(primitive_shared::types::BLOCK_AIR)
                    });
                    // ...and whether the body is among the points of a stake,
                    // on the same terms (`spikes`).
                    let half = f64::from(primitive_shared::geometry::PLAYER_HALF_WIDTH);
                    let among_stakes = primitive_shared::spikes::touches(
                        [x - half, y, z - half],
                        [x + half, y + f64::from(primitive_shared::geometry::PLAYER_HEIGHT), z + half],
                        |bx, by, bz| ctx.world.cached_block(bx, by, bz).unwrap_or(primitive_shared::types::BLOCK_AIR),
                    );
                    let staked = {
                        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
                        if state.flying {
                            crate::logic::survival::Outcome::Unchanged
                        } else {
                            state.vitals.on_stakes(among_stakes, x, z, std::time::Instant::now())
                        }
                    };
                    // Heard by everybody near, the victim included, before the
                    // health is told: `Unchanged` is the only answer that
                    // means no point went in. At the knee, where a stake is.
                    if staked != crate::logic::survival::Outcome::Unchanged {
                        crate::broadcast_staked(&ctx, (x, y + 0.5, z));
                    }
                    crate::report_vitals(&ctx, &handle, staked);
                    let outcome = {
                        let mut state =
                            handle.state.lock().unwrap_or_else(|e| e.into_inner());
                        // Weight comes straight out of the inventory the
                        // server is holding, so there is nothing here for
                        // a client to assert or for the two sides to
                        // disagree about.
                        let carried = state.inventory.total_weight() + state.equipment.weight();
                        state.vitals.set_carried_weight(carried);
                        state.vitals.set_on_spike(on_spike);
                        if state.flying {
                            // A flyer is not falling, however far below
                            // them the ground is. Cleared rather than
                            // merely not accumulated, so the drop that
                            // starts when flight is withdrawn is
                            // measured from where it was withdrawn --
                            // see `set_flight`.
                            state.vitals.clear_fall();
                            crate::logic::survival::Outcome::Unchanged
                        } else {
                            // Ground the server cannot see is no landing
                            // (`AntiCheat::take_ground_seen`): "standing"
                            // over air keeps the fall's peak as a jump does.
                            let landed = on_ground && state.anticheat.take_ground_seen() != Some(false);
                            state.vitals.on_transform(y as f32, landed, water_depth)
                        }
                    };
                    // **A fall that hurt tips out every open jug of water in
                    // the pack** (`seal`); a sealed one rides it.
                    if outcome != crate::logic::survival::Outcome::Unchanged {
                        crate::logic::seals::tipped_by_a_fall(&ctx, &handle);
                    }
                    crate::report_vitals(&ctx, &handle, outcome);
                    // **And the ice under the feet** (`logic::thin_ice`): a
                    // sheet gives way under the body's weight, a push off it
                    // or a landing on it, whichever is pressing now.
                    let (landing, mass, flying) = {
                        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
                        let carried = state.inventory.total_weight() + state.equipment.weight();
                        (state.vitals.take_landing(), primitive_shared::ice::BODY_KG + carried, state.flying)
                    };
                    let press = if flying {
                        None
                    } else if let Some(blocks) = landing {
                        Some(crate::logic::thin_ice::Press::Landing(blocks))
                    } else if was.0 && !on_ground && y > was.1 + 0.02 {
                        Some(crate::logic::thin_ice::Press::PushingOff)
                    } else if on_ground {
                        Some(crate::logic::thin_ice::Press::Standing)
                    } else {
                        None
                    };
                    if let Some(press) = press {
                        // A push off is the sheet the body *left*: the feet are
                        // already above it.
                        let feet = if press == crate::logic::thin_ice::Press::PushingOff { (x, was.1, z) } else { (x, y, z) };
                        crate::logic::thin_ice::weigh(&ctx, feet, mass, press);
                    }
                }
                if let Some((from, to)) = stepped {
                    crate::game::rules::moved_cell(&ctx, &handle, from, to);
                }

                match verdict {
                    Verdict::Allow => {}
                    Verdict::Reject { reason, correction } => {
                        ctx.metrics.anticheat_flags.fetch_add(1, Ordering::Relaxed);
                        if let Some(pos) = correction {
                            let mut state =
                                handle.state.lock().unwrap_or_else(|e| e.into_inner());
                            state.position = pos;
                            state.anticheat.reset_to(pos);
                            // A rubber-band can move a player several
                            // blocks downwards. Without this, being
                            // corrected would arrive as fall damage.
                            //
                            // **...but only when it puts them on the
                            // ground.** Cleared whatever, any refused move
                            // was a parachute: a client falling off a cliff
                            // sent one bad transform a block above the
                            // bottom, was put back where it last was -- in
                            // the air, a block above the bottom -- and the
                            // whole drop was forgotten (the audit's B1).
                            // Put back in the air, the fall goes on from
                            // its peak.
                            let half = primitive_shared::geometry::PLAYER_HALF_WIDTH;
                            if crate::logic::anticheat::ground_seen_at(&ctx.world, pos, half) != Some(false) {
                                state.vitals.clear_fall();
                            }
                            drop(state);
                            handle.send(ServerMessage::PositionCorrection {
                                x: pos.0,
                                y: pos.1,
                                z: pos.2,
                                reason: reason.clone(),
                            });
                        }
                        if ctx.options.logging {
                            say!(ctx.admin.log, "[anticheat] {} (#{}) {}", handle.username, handle.id, reason);
                        }
                    }
                    Verdict::Kick(reason) => {
                        ctx.metrics.anticheat_flags.fetch_add(1, Ordering::Relaxed);
                        handle.request_kick(DisconnectReason::AntiCheat(reason));
                        return Ok(());
                    }
                }
            }

            // **"Am I an operator?"** The give menu asks before it draws
            // itself and again every time the journal is opened: `/op`
            // takes effect on the next command, so an answer settled at
            // the handshake would go on being wrong for the rest of the
            // session. Cheap enough to ask that often -- one lock of the
            // profiles, and only when a player opens a screen.
            ClientMessage::AmIAnOperator => {
                let yes = matches!(
                    permission_of(&ctx, &handle),
                    crate::logic::commands::Permission::Operator
                );
                handle.send(ServerMessage::Operator { yes });
            }

            // The handshake and the login happen once, before this loop.
            // Saying either again is a client that has lost track of where
            // it is, and the same nonsense a second `Hello` is.
            ClientMessage::Handshake(_) | ClientMessage::Login { .. } => {
                handle.request_kick(DisconnectReason::Other("duplicate handshake".to_string()));
                return Ok(());
            }

            // A native mod's own channel (`rustmod`): its handler, or
            // nothing. **Called right here, in order**, on this player's own
            // task: two messages a mod sends are handled in the order it sent
            // them, which a handler moved onto a pool would not promise. What
            // that costs is that a handler must be quick -- the same rule the
            // C mods' events live under.
            ClientMessage::Mod { channel, bytes } => {
                crate::rustmod::deliver(&ctx, handle.id, &channel, &bytes);
            }

            // A server's window, answered or closed in the world. The same
            // path as at the door, against the player's own slot.
            ClientMessage::FormSubmit { id, button, values } => {
                answer_form(&ctx, handle.id, &handle.form, &handle.username, id, button, values);
            }
            ClientMessage::FormClosed { id } => {
                closed_form(&ctx, handle.id, &handle.form, id);
            }

            ClientMessage::Chat(text) => {
                let verdict = {
                    let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
                    state.anticheat.check_chat()
                };
                match verdict {
                    Verdict::Kick(reason) => {
                        handle.request_kick(DisconnectReason::AntiCheat(reason));
                        return Ok(());
                    }
                    Verdict::Reject { .. } => continue,
                    Verdict::Allow => {}
                }
                let text = sanitize_chat(&text);
                if text.is_empty() {
                    continue;
                }

                // Plugins get a veto on chat: that's how a mute or a
                // word filter is written.
                if !crate::fire_plugin_hook(
                    &ctx,
                    "on_chat",
                    vec![
                        crate::logic::plugins::Value::Int(handle.id as i64),
                        crate::logic::plugins::Value::Text(text.clone()),
                    ],
                    None,
                ) {
                    continue;
                }

                // A chat line starting with '/' is a command, not chat --
                // same parser and same permission check as the console,
                // just at player level.
                if text.starts_with('/') {
                    if ctx.options.logging {
                        say!(ctx.admin.log, "[command] <{}> {text}", handle.username);
                    }
                    // Looked up per command rather than remembered from
                    // the handshake, so a player who is made an operator
                    // mid-session has the rights on their very next line
                    // instead of on their next login -- and one who is
                    // demoted loses them just as promptly, which is the
                    // half that has to be immediate.
                    let permission = permission_of(&ctx, &handle);
                    for reply in crate::run_command(&ctx, &text, permission, Some(handle.id)) {
                        handle.send(ServerMessage::Chat {
                            from: None,
                            username: "server".to_string(),
                            text: reply,
                        });
                    }
                    continue;
                }
                if ctx.options.logging {
                    say!(ctx.admin.log, "[chat] <{}> {text}", handle.username);
                }
                ctx.registry.broadcast(ServerMessage::Chat {
                    from: Some(handle.id),
                    username: handle.username.clone(),
                    text,
                });
            }

            ClientMessage::RequestExtensions => {
                // On the chat bucket rather than a bucket of its own.
                // The two are the same kind of ask -- a thing a player
                // does by hand, a few times a session -- and building
                // this list takes both extension locks, which is the
                // last pair a flood should be able to reach.
                let verdict = {
                    let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
                    state.anticheat.check_chat()
                };
                match verdict {
                    Verdict::Kick(reason) => {
                        handle.request_kick(DisconnectReason::AntiCheat(reason));
                        return Ok(());
                    }
                    Verdict::Reject { .. } => continue,
                    Verdict::Allow => {}
                }
                handle.send(ServerMessage::Extensions(crate::extension_list(&ctx)));
            }

            ClientMessage::Pong { nonce } => {
                // `touch()` above already kept the connection alive; the
                // nonce is the player's ping, for whoever watches the
                // server (`admin::Admin::pong`).
                if let Some(ms) = ctx.admin.pong(nonce) {
                    handle.rtt_ms.store(ms, Ordering::Relaxed);
                }
            }

            ClientMessage::SelectSlot { slot } => {
                // Through `select_slot` rather than straight into the
                // field, so that a mod hears about the player's own
                // change and about its own on the same terms. See
                // `crate::select_slot`.
                crate::select_slot(&ctx, &handle, slot as usize);
            }

            // The four rearrange-my-pack messages all end the same way:
            // do it, mark the inventory dirty whatever the answer was,
            // and push the result back. Dirty even when nothing moved,
            // so a client whose screen disagrees with the server is put
            // straight by the next click rather than staying wrong.
            ClientMessage::MoveSlots { from, to } => {
                {
                    let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
                    state.inventory.move_or_merge(from as usize, to as usize);
                    state.inventory_dirty = true;
                }
                crate::send_inventory(&handle);
            }

            ClientMessage::SplitSlot { from, to } => {
                {
                    let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
                    state.inventory.split_into(from as usize, to as usize);
                    state.inventory_dirty = true;
                }
                crate::send_inventory(&handle);
            }

            ClientMessage::SplitSomeSlot { from, to, count } => {
                {
                    let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
                    state.inventory.split_some_into(from as usize, to as usize, u32::from(count));
                    state.inventory_dirty = true;
                }
                crate::send_inventory(&handle);
            }

            ClientMessage::QuickMoveSlot { slot } => {
                {
                    let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
                    state.inventory.quick_move(slot as usize);
                    state.inventory_dirty = true;
                }
                crate::send_inventory(&handle);
            }

            ClientMessage::SortInventory => {
                {
                    let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
                    state.inventory.sort_storage();
                    state.inventory_dirty = true;
                }
                crate::send_inventory(&handle);
            }

            ClientMessage::SortChest => {
                crate::chest_sort(&ctx, &handle);
            }

            ClientMessage::DropSlot { slot, whole_stack } => {
                crate::drop_from_slot(&ctx, &handle, slot as usize, whole_stack);
            }

            ClientMessage::Craft { index, times } => {
                // **Through `craft_for`, which is also what a mod
                // calls.** The whole of the rule lives there: the fire
                // is checked against the *server's* copy of where the
                // player is standing -- a client that decided for itself
                // would be a client that smelts bronze in a meadow --
                // and the mods are asked before anything is spent.
                //
                // Bounded here rather than there, because the bound is
                // about *this* caller: a loop whose length a client
                // picks is a loop a client can make expensive, and a mod
                // is native code in this process that is not
                // second-guessed.
                let crafts = crate::craft_for(
                    &ctx,
                    &handle,
                    index as usize,
                    times.min(MAX_CRAFTS_PER_REQUEST) as u32,
                );
                // Nothing *ran*, rather than nothing was made: a click
                // that shattered its flint ran, and `craft_for` has
                // already said so -- "cannot make that" on top of it
                // would be two messages for one blow, and the wrong one.
                if crafts.ran() == 0 && !crafts.told {
                    handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::CannotMakeThat });
                }
            }

            ClientMessage::OpenChest {
                global_x,
                global_y,
                global_z,
            } => {
                crate::open_chest(&ctx, &handle, (global_x, global_y, global_z));
            }

            ClientMessage::CloseChest => {
                handle.state.lock().unwrap_or_else(|e| e.into_inner()).open_bags = None;
                // The mod API's `ContainerClosed` promises "closed it, or was
                // made to", and it used to fire only when the block went: a
                // mod counting who stands at a chest saw every player open it
                // and none of them ever walk away.
                let closed = handle.state.lock().unwrap_or_else(|e| e.into_inner()).open_chest.take();
                if let Some(at) = closed {
                    crate::container_closed(&ctx, handle.id, at);
                    // ...and the lid comes down for everyone who can see it,
                    // unless somebody else is still at the chest.
                    crate::tell_chest_lid(&ctx, at);
                }
            }

            ClientMessage::OpenStation {
                global_x,
                global_y,
                global_z,
            } => {
                crate::open_station(&ctx, &handle, (global_x, global_y, global_z));
            }

            ClientMessage::StationBegin { job } => {
                crate::station_begin(&ctx, &handle, job);
            }

            ClientMessage::StationRun { presses } => {
                crate::station_run(&ctx, &handle, presses);
            }

            ClientMessage::CloseStation => {
                crate::close_station(&handle);
            }

            ClientMessage::OpenWork {
                global_x,
                global_y,
                global_z,
            } => {
                crate::open_work(&ctx, &handle, (global_x, global_y, global_z));
            }

            ClientMessage::WorkDone { strokes } => {
                crate::work_done(&ctx, &handle, strokes);
            }

            ClientMessage::ChestMove { from, to, half } => {
                let portion = if half { Portion::Half } else { Portion::Whole };
                crate::chest_move(&ctx, &handle, from, to, portion);
            }

            ClientMessage::ChestMoveSome { from, to, count } => {
                crate::chest_move(&ctx, &handle, from, to, Portion::Exactly(u32::from(count)));
            }

            ClientMessage::ChestQuickMove { side, slot } => {
                crate::chest_quick_move(&ctx, &handle, side, slot);
            }

            ClientMessage::ChestMoveKind { side, slot } => {
                crate::chest_move_kind(&ctx, &handle, side, slot);
            }

            ClientMessage::ChestBulkMove { to_chest } => {
                crate::chest_bulk_move(&ctx, &handle, to_chest);
            }

            ClientMessage::Attack { target } => {
                crate::melee_attack(&ctx, &handle, target, None);
            }

            ClientMessage::AttackEntity { target } => {
                crate::attack_animal(&ctx, &handle, target, None);
            }

            // The same two, with where the eye was looking: the server casts
            // it at its own copy of the target and names the part itself.
            // See `hit`.
            ClientMessage::AttackAimed { target, aim } => {
                crate::melee_attack(&ctx, &handle, target, finite(aim));
            }

            ClientMessage::AttackEntityAimed { target, aim } => {
                crate::attack_animal(&ctx, &handle, target, finite(aim));
            }

            // What the arms are doing: a wind-up begun, a shield raised, a
            // string drawn and let go. Each is an intention the server makes
            // true or refuses; see `logic::fight`.
            ClientMessage::WindUp => crate::logic::fight::wind_up(&handle),
            ClientMessage::Guard { up } => crate::logic::fight::guard(&handle, up),
            // A head turned on its own: drawn by everybody else, decided by
            // nobody -- there is nothing in it to refuse.
            ClientMessage::FreeLook { on } => handle.state.lock().unwrap_or_else(|e| e.into_inner()).free_look = on,
            ClientMessage::Draw { drawing } => crate::logic::fight::draw(&handle, drawing),
            ClientMessage::Loose { aim } => {
                if let Some(aim) = finite(aim) {
                    crate::logic::fight::loose(&ctx, &handle, aim);
                } else {
                    crate::logic::fight::draw(&handle, false);
                }
            }
            // A throw: everything but the aim and how hard is the server's
            // own (`fight::throw`), the power is held to a whole throw
            // there, and an aim that is not a direction is no throw at all.
            ClientMessage::Throw { aim, power } => {
                if let Some(aim) = finite(aim) {
                    crate::logic::fight::throw(&ctx, &handle, aim, power);
                }
            }
            // The client's word on its stamina tank, which can only lower the
            // server's own copy (`fight::Fighter::breath_said`).
            ClientMessage::Breath { left } => {
                let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
                let recovery = state.vitals.recovery();
                state.fight.breath_said(std::time::Instant::now(), recovery, left);
            }
            // A pull against a python's coils, counted from the rim of the
            // hold only (`struggle_against_the_coils`).
            ClientMessage::Struggle => crate::struggle_against_the_coils(&ctx, &handle),

            // Only the figure other people see; nothing in the world moves
            // on it. See `ClientMessage::Digging`.
            ClientMessage::Digging { digging } => {
                let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
                state.digging_until = digging
                    .then(|| std::time::Instant::now() + super::players::DIGGING_LAPSES_AFTER);
            }

            // A plant, or a pot with its plant, dug up whole: the start is
            // remembered and the finish judged against it. See
            // `logic::garden::uproot`.
            ClientMessage::Uproot { global_x, global_y, global_z, finish } => {
                crate::logic::garden::uproot(&ctx, &handle, (global_x, global_y, global_z), finish);
            }

            ClientMessage::Eat { slot } => {
                crate::eat_from_slot(&ctx, &handle, slot as usize);
            }

            // A hand reaching for one thing on the ground, or for an arrow
            // in a tree. See `crate::pick_up`.
            ClientMessage::PickUp { entity } => {
                crate::pick_up(&ctx, &handle, entity);
            }

            ClientMessage::TreatInjury { slot, part } => {
                crate::treat_from_slot(&handle, slot as usize, part as usize);
            }

            ClientMessage::UseBlock {
                global_x,
                global_y,
                global_z,
            } => {
                // What was clicked, read before the game answers it: a fire
                // put out or a carcass cut is a different block afterwards,
                // and the rule asked about the one the player touched.
                let clicked = ctx.world.cached_block(global_x, global_y, global_z).unwrap_or(BLOCK_AIR);
                crate::use_block(&ctx, &handle, (global_x, global_y, global_z));
                crate::game::rules::right_clicked(&ctx, &handle, (global_x, global_y, global_z), clicked);
            }

            // **Fishing.** The throw, the strike, the hand on the reel and
            // the line taken out of the water. Every one of them is judged
            // against the cast the server is holding, never against what the
            // client says is happening -- see `crate::cast_line` and
            // `crate::strike_line`.
            ClientMessage::CastLine { power } => {
                crate::cast_line(&ctx, &handle, power);
            }

            ClientMessage::Strike => {
                crate::strike_line(&ctx, &handle);
            }

            ClientMessage::Reel { pulling } => {
                crate::reel_line(&ctx, &handle, pulling);
            }

            ClientMessage::ReelIn => {
                crate::reel_in_line(&ctx, &handle);
            }

            ClientMessage::StandUp => {
                crate::stand_up(&ctx, &handle, None);
            }

            ClientMessage::UseRaft { raft } => {
                crate::rafts::use_raft(&ctx, &handle, raft);
            }

            ClientMessage::Mount { horse } => {
                crate::horses::mount(&ctx, &handle, horse);
            }

            ClientMessage::Dismount => {
                crate::horses::dismount(&ctx, &handle, None);
            }

            ClientMessage::Rein { horse, forward, turn, gait, jump } => {
                crate::horses::rein(&ctx, &handle, horse, forward, turn, gait, jump);
            }

            ClientMessage::OpenBags { horse } => {
                crate::horses::open_bags(&ctx, &handle, horse);
            }

            ClientMessage::Row { raft, stroke, turn } => {
                crate::rafts::row(&ctx, &handle, raft, stroke, turn);
            }

            ClientMessage::Trim { raft, angle } => {
                crate::rafts::trim(&ctx, &handle, raft, angle);
            }

            // The sequence is not checked here: a deck transform is judged
            // against the deck (`rafts::deck`), not against the speed budget
            // the sequence exists to protect from replays.
            ClientMessage::Deck {
                raft,
                x,
                y,
                z,
                yaw,
                pitch,
                on_ground,
                sequence: _,
            } => {
                crate::rafts::deck(&ctx, &handle, raft, [x as f32, y as f32, z as f32], yaw, pitch, on_ground);
            }

            ClientMessage::PileLog {
                global_x,
                global_y,
                global_z,
            } => {
                crate::pile_log(&ctx, &handle, (global_x, global_y, global_z));
            }

            ClientMessage::SetDown {
                global_x,
                global_y,
                global_z,
            } => {
                crate::set_down_item(&ctx, &handle, (global_x, global_y, global_z));
            }

            ClientMessage::Equip { slot } => {
                crate::equip_from_slot(&ctx, &handle, slot as usize);
            }

            ClientMessage::Unequip { slot } => {
                crate::unequip_slot(&ctx, &handle, slot as usize);
            }

            // Neither of these takes the context: pouring dry goods
            // about inside one pack changes nothing outside it, so
            // there is no world to reach and no hook to fire.
            ClientMessage::PourIntoJug { from, jug } => {
                crate::pour_into_jug(&handle, from as usize, jug as usize);
            }

            ClientMessage::EmptyJug { slot } => {
                crate::empty_jug(&handle, slot as usize);
            }

            // A seal, put on in the pack and broken in the pack or the hand
            // (`logic::seals`).
            ClientMessage::SealJug { from, jug } => {
                crate::logic::seals::seal_jug(&handle, from as usize, jug as usize);
            }

            ClientMessage::BreakSeal { slot } => {
                crate::logic::seals::break_seal(&ctx, &handle, slot as usize);
            }

            // The cleaver into the butcher's table, or out of it
            // (`logic::butchery::cleaver_at_table`).
            ClientMessage::Cleaver { global_x, global_y, global_z } => {
                crate::logic::butchery::cleaver_at_table(&ctx, &handle, (global_x, global_y, global_z));
            }

            // Two notes through the lips, and a body made small
            // (`acts::calls`).
            ClientMessage::Whistle => {
                crate::whistle(&ctx, &handle, std::time::Instant::now());
            }
            ClientMessage::Crouch { down } => {
                crate::crouch(&handle, down);
            }

            // A paste dropped on a garment in the pack (`acts::grinding`).
            ClientMessage::Dye { paste, garment } => {
                crate::dye_garment(&ctx, &handle, paste as usize, garment as usize);
            }

            // A hare carried home and cut in the pack (`butcher_in_pack`).
            ClientMessage::ButcherInPack { carcass, blade } => {
                crate::butcher_in_pack(&ctx, &handle, carcass as usize, blade as usize);
            }

            ClientMessage::TakeFromJug { jug, to, half } => {
                let portion = if half { Portion::Half } else { Portion::Whole };
                crate::take_from_jug(&handle, jug as usize, to as usize, portion);
            }

            ClientMessage::TakeSomeFromJug { jug, to, count } => {
                crate::take_from_jug(&handle, jug as usize, to as usize, Portion::Exactly(u32::from(count)));
            }

            ClientMessage::Respawn => {
                // Ignored unless they are actually dead, so a client
                // cannot use this as a free teleport home.
                //
                // **...or down**, where the same key is letting go: dead now,
                // with the words of whatever put them there, and the death
                // screen's own respawn after it. The key a player already
                // reaches for at the end, rather than a new one to learn for
                // a moment nobody practises.
                let (dead, downed) = {
                    let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
                    (state.vitals.is_dead(), state.vitals.is_downed())
                };
                if dead {
                    crate::respawn_player(&ctx, &handle);
                } else if downed {
                    crate::give_up(&ctx, &handle);
                }
            }

            ClientMessage::Dig {
                global_x,
                global_y,
                global_z,
                face,
            } => {
                dig_one_slice(&ctx, &handle, (global_x, global_y, global_z), face);
            }

            ClientMessage::TendAnimal { animal } => {
                crate::tend_animal(&ctx, &handle, animal);
            }

            ClientMessage::Build { global_x, global_y, global_z, along_x } => {
                build_in_place(&ctx, &handle, (global_x, global_y, global_z), along_x);
            }

            ClientMessage::HelpUp { target } => {
                crate::help_up(&ctx, &handle, target);
            }

            ClientMessage::Blaze { global_x, global_y, global_z } => {
                crate::cut_blaze(&ctx, &handle, (global_x, global_y, global_z));
            }

            ClientMessage::NameMark { global_x, global_y, global_z, name } => {
                crate::name_mark(&handle, (global_x, global_y, global_z), &name);
            }

            ClientMessage::ForgetMark { global_x, global_y, global_z } => {
                crate::forget_mark(&handle, (global_x, global_y, global_z));
            }

            ClientMessage::Disconnect => return Ok(()),
        }
    }
}

/// What a downed body may not ask for. See the refusal in `read_loop`.
///
/// **Every message by name, and no `_` arm**, for `Species::death_cause`'s
/// reason: a message added tomorrow is a compile error here, and whoever
/// adds it decides whether a body on the ground can do it -- rather than a
/// new gesture that a downed player can use because nobody thought to ask.
fn barred_while_downed(msg: &ClientMessage) -> bool {
    match msg {
        // Keeping the connection and the world alive.
        ClientMessage::Hello { .. }
        | ClientMessage::RequestChunk(_)
        | ClientMessage::RequestChunks(_)
        | ClientMessage::UpdateTransform { .. }
        | ClientMessage::AmIAnOperator
        | ClientMessage::Chat(_)
        | ClientMessage::RequestExtensions
        | ClientMessage::Pong { .. }
        // ...and the breath, which a body on the ground is still getting
        // back, and which can only ever cost the one who says it.
        | ClientMessage::Breath { .. }
        // ...and the pull against a python's coils: a body on the ground in
        // them is still being squeezed, and writhing is what it has left.
        | ClientMessage::Struggle
        // ...and the hand-in of work already done at a frame: a blow that put
        // the body down knocked the knife off first (`interrupt_work`), and
        // what was scraped before it is still the player's to be judged on.
        | ClientMessage::WorkDone { .. }
        // A mod's own message: the game cannot know what it is, and the mod
        // that took the channel decides what a downed body may say on it.
        | ClientMessage::Mod { .. }
        | ClientMessage::Disconnect
        | ClientMessage::Handshake(_)
        | ClientMessage::Login { .. }
        // A server's window is not something a body does: a downed player
        // can still answer one, the way they can still chat.
        | ClientMessage::FormSubmit { .. }
        | ClientMessage::FormClosed { .. }
        // **A whistle from the grass** is what a downed body has left to
        // call a friend with, and the minute it is down is the minute it
        // is for.
        | ClientMessage::Whistle
        // The pack, and a chest or a corpse within reach: the bandage is
        // somewhere in there, and so is the coat. Crafting too -- a bandage
        // torn from cloth with twenty seconds left is the decision this
        // whole state exists to ask.
        | ClientMessage::SelectSlot { .. }
        | ClientMessage::MoveSlots { .. }
        | ClientMessage::SplitSlot { .. }
        | ClientMessage::SplitSomeSlot { .. }
        | ClientMessage::QuickMoveSlot { .. }
        | ClientMessage::SortInventory
        | ClientMessage::SortChest
        | ClientMessage::DropSlot { .. }
        | ClientMessage::Craft { .. }
        | ClientMessage::OpenChest { .. }
        | ClientMessage::CloseChest
        | ClientMessage::ChestMove { .. }
        | ClientMessage::ChestMoveSome { .. }
        | ClientMessage::ChestQuickMove { .. }
        | ClientMessage::ChestMoveKind { .. }
        | ClientMessage::ChestBulkMove { .. }
        | ClientMessage::Equip { .. }
        | ClientMessage::Unequip { .. }
        | ClientMessage::PourIntoJug { .. }
        // ...and a seal, put on or broken: the pack's, like the pour.
        | ClientMessage::SealJug { .. }
        | ClientMessage::BreakSeal { .. }
        | ClientMessage::EmptyJug { .. }
        | ClientMessage::TakeFromJug { .. }
        | ClientMessage::TakeSomeFromJug { .. }
        // What saves a body is put into it or onto it.
        | ClientMessage::Eat { .. }
        // ...or reached for: the dressing dropped beside them is the one
        // within an arm of a body on the ground, and dragging it in is
        // what a downed player would do first.
        | ClientMessage::PickUp { .. }
        | ClientMessage::TreatInjury { .. }
        // A river to drink from, a spark for the hearth beside them. Beds
        // and seats are refused in `use_block` itself.
        | ClientMessage::UseBlock { .. }
        // **Writing on your own map**, which a body on the ground may do:
        // neither of these touches the world -- one names a mark that is
        // already there, the other rubs out one that is not -- and a player
        // spending their last half minute labelling the place they went
        // down is doing the most reasonable thing in the game.
        | ClientMessage::NameMark { .. }
        | ClientMessage::ForgetMark { .. }
        // Letting go.
        | ClientMessage::Respawn => false,
        ClientMessage::SetBlock { .. }
        | ClientMessage::Dig { .. }
        // ...and nobody on the ground digs a bush up by its roots.
        | ClientMessage::Uproot { .. }
        | ClientMessage::Build { .. }
        | ClientMessage::PileLog { .. }
        | ClientMessage::SetDown { .. }
        | ClientMessage::Attack { .. }
        | ClientMessage::AttackEntity { .. }
        | ClientMessage::AttackAimed { .. }
        | ClientMessage::AttackEntityAimed { .. }
        // ...and nobody on the ground raises a shield, winds up or draws a
        // bow: a body that cannot swing cannot do any of the three.
        | ClientMessage::WindUp
        | ClientMessage::Guard { .. }
        // ...nor looks round over a shoulder: a body on the ground lies
        // where it fell.
        | ClientMessage::FreeLook { .. }
        | ClientMessage::Draw { .. }
        | ClientMessage::Loose { .. }
        // ...nor throws anything: the arm that would throw is the arm the
        // body is dragging itself along with.
        | ClientMessage::Throw { .. }
        // ...nor takes a hare apart in the pack: a cut is two hands' work,
        // and the bandage is what those hands are for.
        | ClientMessage::ButcherInPack { .. }
        // ...nor drives a cleaver into a table or wrenches one out.
        | ClientMessage::Cleaver { .. }
        // ...nor works dye into a tunic: two hands and a bowl's worth of it.
        | ClientMessage::Dye { .. }
        | ClientMessage::Digging { .. }
        | ClientMessage::OpenStation { .. }
        | ClientMessage::StationBegin { .. }
        | ClientMessage::StationRun { .. }
        | ClientMessage::CloseStation
        // ...nor scrapes a hide: a body on the ground has no reach to a frame.
        // `WorkDone` is not here: it is the hand-in of work already done,
        // and a player knocked down at the frame still hands it in.
        | ClientMessage::OpenWork { .. }
        | ClientMessage::CastLine { .. }
        | ClientMessage::Strike
        | ClientMessage::Reel { .. }
        | ClientMessage::ReelIn
        | ClientMessage::StandUp
        | ClientMessage::UseRaft { .. }
        | ClientMessage::Row { .. }
        | ClientMessage::Trim { .. }
        | ClientMessage::Deck { .. }
        | ClientMessage::Mount { .. }
        | ClientMessage::Dismount
        | ClientMessage::Rein { .. }
        | ClientMessage::OpenBags { .. }
        | ClientMessage::TendAnimal { .. }
        // ...and nobody knifes a tree from the floor.
        | ClientMessage::Blaze { .. }
        // Nobody on the ground lifts anybody else off it.
        | ClientMessage::HelpUp { .. }
        // ...nor crouches: a body on its belly is lower than a crouch
        // already, and the flag would outlive the fall.
        | ClientMessage::Crouch { .. } => true,
    }
}

/// How long one swing at `block` takes with what this player holds, as the
/// client's mining bar counts it (`dig::swing_seconds_made`), or `None` for
/// something the hand in it does not dig at all -- which the break path
/// refuses on its own terms.
fn swing_in_hand(state: &super::players::PlayerRuntime, block: primitive_shared::types::BlockId) -> Option<f32> {
    let held = state.inventory.slots().get(state.selected_slot).copied().flatten();
    let seconds = primitive_shared::dig::swing_seconds_made(block, held.map(|stack| stack.block), held.map(|stack| stack.quality()).unwrap_or_default())?;
    // **Mittens are held to here, not only on the client's bar**
    // (`equipment::MITTEN_WORK`): a client that left the factor out would
    // otherwise dig in mittens at bare-handed speed, and the cost that makes
    // them a choice would be one a modified client did not pay.
    Some(if state.equipment.in_slot(primitive_shared::equipment::Slot::Hands).is_some() {
        seconds / primitive_shared::equipment::MITTEN_WORK
    } else {
        seconds
    })
}

/// How many times a break claims a thing of several cells whose other cells
/// changed under it while the cell swung at did not (`set_block_from_client`).
/// What does that is a repaint of a rack's goods (`refresh_rack_block`), a
/// write a cell, so a second read nearly always finds the thing still; a few
/// is a bound, not a number anybody should reach. (A door swung changes the
/// cell swung at as well, and is refused as a rival is.)
const CLAIM_TRIES: usize = 4;

/// `ClientMessage::SetBlock`: a block put down or broken, decided against the
/// server's own copy of the cell and the pack. Answers false when the player
/// was kicked and the connection should stop reading.
///
/// **Its own function rather than an arm of `read_loop`** so that a test can
/// call it from two threads at once: the double break it guards against
/// (`World::replace_block`) is a race, and a race is only proven by running it.
pub(crate) fn set_block_from_client(
    ctx: &Arc<Context>,
    handle: &Arc<PlayerHandle>,
    (global_x, global_y, global_z): (i32, i32, i32),
    block_id: primitive_shared::types::BlockId,
) -> bool {
    // **A pad goes in as a cutting, whatever stage was named**
    // (`opuntia::as_planted`): the stage is the one thing a
    // placement may not choose, and a client that named a clump
    // in fruit would be planting a harvest.
    let block_id = primitive_shared::opuntia::as_planted(block_id);
    // What a break breaks, read before the player's lock, in the order the
    // rest of the file keeps.
    let was = (block_id == BLOCK_AIR).then(|| ctx.world.cached_block(global_x, global_y, global_z)).flatten();
    let verdict = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        match state.anticheat.check_block_edit(global_x, global_y, global_z, block_id) {
            // **...and a break is a swing, timed** (`AntiCheat::check_dig_time`).
            Verdict::Allow => match was.and_then(|was| swing_in_hand(&state, was)) {
                Some(seconds) => state.anticheat.check_dig_time(seconds),
                None => Verdict::Allow,
            },
            other => other,
        }
    };
    match verdict {
        Verdict::Allow => {}
        Verdict::Reject { reason, .. } => {
            ctx.metrics.anticheat_flags.fetch_add(1, Ordering::Relaxed);
            // The reason is for an operator and goes to the log; the
            // player is told the world put it back, in their words.
            say!(err ctx.admin.log, "[anticheat] {} edit refused: {reason}", handle.id);
            handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::EditPutBack });
            // Tell the client what's actually there, so a
            // refused edit doesn't leave it desynced.
            if let Some(actual) = ctx.world.cached_block(global_x, global_y, global_z) {
                handle.send(ServerMessage::BlockUpdate(BlockChange {
                    global_x,
                    global_y,
                    global_z,
                    block_id: actual,
                }));
            }
            return true;
        }
        Verdict::Kick(reason) => {
            ctx.metrics.anticheat_flags.fetch_add(1, Ordering::Relaxed);
            handle.request_kick(DisconnectReason::AntiCheat(reason));
            return false;
        }
    }

    // Plugin veto. Placement and breaking are separate
    // hooks because protection plugins almost always want
    // to treat them differently.
    let hook = if block_id == BLOCK_AIR {
        "on_block_break"
    } else {
        "on_block_place"
    };
    let mut hook_args = vec![
        crate::logic::plugins::Value::Int(handle.id as i64),
        crate::logic::plugins::Value::Int(global_x as i64),
        crate::logic::plugins::Value::Int(global_y as i64),
        crate::logic::plugins::Value::Int(global_z as i64),
    ];
    if block_id != BLOCK_AIR {
        hook_args.push(crate::logic::plugins::Value::Int(block_id as i64));
    }
    if !crate::fire_plugin_hook(
        ctx,
        hook,
        hook_args,
        Some(vec![(global_x, global_y, global_z)]),
    ) {
        handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::PluginRefused });
        if let Some(actual) = ctx.world.cached_block(global_x, global_y, global_z) {
            handle.send(ServerMessage::BlockUpdate(BlockChange {
                global_x,
                global_y,
                global_z,
                block_id: actual,
            }));
        }
        return true;
    }

    // **Earth over a stack laid in a hole buries it**
    // (`logic::caches`). Before the rest of the placement,
    // which would refuse a cell with something already in it,
    // and after the anticheat and the mods, which a burial
    // answers to as any placement does. Nobody stands in a hole
    // a hand's width of earth goes into, so the "inside people"
    // check below has nothing to ask.
    if block_id != BLOCK_AIR
        && crate::logic::caches::buries_here(ctx, (global_x, global_y, global_z), block_id)
    {
        crate::logic::caches::bury_from_hand(ctx, handle, (global_x, global_y, global_z), block_id);
        return true;
    }

    // **A bundle or a pot goes into a hole and nowhere else**
    // (`cache`): standing on a floor it is a little chest that
    // costs a hide, and the chest already exists. Before anything
    // is spent, the way every refusal here is.
    if primitive_shared::cache::is_holder(block_id)
        && !primitive_shared::cache::is_hole(|x, y, z| ctx.world.cached_block(x, y, z), (global_x, global_y, global_z))
    {
        handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::CacheGoesInAHole });
        if let Some(actual) = ctx.world.cached_block(global_x, global_y, global_z) {
            handle.send(ServerMessage::BlockUpdate(BlockChange { global_x, global_y, global_z, block_id: actual }));
        }
        return true;
    }

    // Authoritative "no building inside people" check. The
    // client refuses this locally too, but a modified client
    // could suffocate someone (or trap themselves in a way
    // the server would then have to fix), so the rule lives
    // here as well.
    if block_id != BLOCK_AIR {
        if let Some(occupant) = ctx.registry.player_occupying_block(
            global_x,
            global_y,
            global_z,
            block_id,
        ) {
            // Not the other player's name: a refusal is about the
            // gesture, and a name is the one thing no row in the
            // client's tables could put into the player's language.
            handle.send(ServerMessage::Notice {
                what: if occupant.id == handle.id {
                    primitive_shared::notice::Notice::NotInsideYourself
                } else {
                    primitive_shared::notice::Notice::NotInsideSomebody
                },
            });
            if let Some(actual) = ctx.world.cached_block(global_x, global_y, global_z) {
                handle.send(ServerMessage::BlockUpdate(BlockChange {
                    global_x,
                    global_y,
                    global_z,
                    block_id: actual,
                }));
            }
            return true;
        }
    }

    // Rock, ore and standing timber cannot be taken apart
    // with bare hands, and the server is where that is true.
    //
    // The client already refuses to start swinging at one,
    // so an honest player never sends this; a modified one
    // would otherwise quarry a hillside by asking politely.
    //
    // **What is in the selected slot is part of the
    // question** now that there are tools. The server reads
    // it from its own copy of the inventory rather than
    // taking the client's word for what it is holding: a
    // claimed iron pick would otherwise be the cheapest one
    // in the game.
    if block_id == BLOCK_AIR {
        let target = ctx
            .world
            .cached_block(global_x, global_y, global_z)
            .unwrap_or(BLOCK_AIR);
        let held = {
            let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
            let slot = state.selected_slot;
            state.inventory.block_in(slot)
        };
        if target != BLOCK_AIR
            && !primitive_shared::types::is_breakable_with(target, held)
        {
            handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::NeedBetterTool });
            return true;
        }
    }

    // Nothing that needs the ground may be hung in the air.
    //
    // The generator has always refused to plant grass on
    // rock, and mining the ground out from under a plant has
    // taken the plant with it since collapse existed -- but
    // *placing* one had no such rule, so a player could
    // build a tuft of grass into the sky by hand. Three
    // places asking the same question and one of them not
    // asking it at all.
    //
    // Checked before the item is spent, so a refusal costs
    // nothing.
    // **A spit is set up over a fire**, and told so when it is not
    // (`spit_wants_fire`) -- before the support rule below, which would
    // refuse it as "needs solid ground", and the ground is not its want.
    if crate::spit_wants_fire(ctx, handle, block_id, (global_x, global_y, global_z)) {
        return true;
    }
    if primitive_shared::types::needs_support(block_id) {
        // Not `y - 1`: a bracket fungus is held by the trunk
        // beside it. See `types::support_at`.
        let (dx, dy, dz) = primitive_shared::types::support_at(block_id);
        let holding = ctx
            .world
            .cached_block(global_x + dx, global_y + dy, global_z + dz)
            .unwrap_or(BLOCK_AIR);
        // ...and a pad is planted, not stacked
        // (`opuntia::refuses_planting_on`).
        if !primitive_shared::types::can_grow_on(block_id, holding)
            || primitive_shared::opuntia::refuses_planting_on(block_id, holding)
        {
            handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::NeedsSolidGround });
            return true;
        }
    }

    // **A torch is not set up with its wad under water**
    // (`wildfire::drowns_where_placed`): refused, and nothing spent,
    // rather than put up out. Silent, as the client's own refusal is --
    // the water at the wall is the reason, in plain sight.
    if primitive_shared::wildfire::drowns_where_placed(block_id, (global_x, global_y, global_z), |x, y, z| {
        ctx.world.cached_block(x, y, z)
    }) == Some(true)
    {
        if let Some(actual) = ctx.world.cached_block(global_x, global_y, global_z) {
            handle.send(ServerMessage::BlockUpdate(BlockChange { global_x, global_y, global_z, block_id: actual }));
        }
        return true;
    }

    // **A plant goes into the ground only with its root on**
    // (`garden::plantable`). Asked of what is in the *hand*, not of
    // the id asked for: a client holding a cut flower could name a
    // rooted one, and the stage bits are the one thing it may not
    // invent. Before anything is spent.
    if block_id != BLOCK_AIR && primitive_shared::garden::transplantable(block_id) {
        let rooted = {
            let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
            state.inventory.block_in(state.selected_slot).is_some_and(primitive_shared::garden::is_rooted)
        };
        if !rooted {
            handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::NoRootToPlant });
            if let Some(actual) = ctx.world.cached_block(global_x, global_y, global_z) {
                handle.send(ServerMessage::BlockUpdate(BlockChange {
                    global_x,
                    global_y,
                    global_z,
                    block_id: actual,
                }));
            }
            return true;
        }
    }

    // **A pot carried with its plant is put down as the pot and
    // the plant over it** (`BLOCK_POTTED_PLANT`), so the plant
    // needs the cell over the pot: free, and nobody's head in it.
    // Asked of the stack in the hand, whose word says what grows
    // in it; before anything is spent, for the bed's reason.
    let potted = (block_id != BLOCK_AIR
        && primitive_shared::types::block_kind(block_id) == primitive_shared::types::BLOCK_POTTED_PLANT)
        .then(|| {
            let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
            state
                .inventory
                .slots()
                .get(state.selected_slot)
                .copied()
                .flatten()
                .and_then(|stack| primitive_shared::garden::potted_contents(&stack))
        });
    if let Some(Some((plant, _))) = potted {
        let over = (global_x, global_y + 1, global_z);
        let free = ctx
            .world
            .cached_block(over.0, over.1, over.2)
            .is_some_and(|b| primitive_shared::types::layer_placement(b, plant).is_some());
        let occupied = ctx.registry.player_occupying_block(over.0, over.1, over.2, plant).is_some()
            || ctx
                .registry
                .player_occupying_block(global_x, global_y, global_z, primitive_shared::types::BLOCK_PLANTER)
                .is_some();
        if !free || occupied {
            handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::PotNeedsRoom });
            return true;
        }
    }

    // **A bed takes two cells**, and the second has to pass
    // every test the first just did: somewhere to go, ground
    // under it, and nobody standing in it. Asked before the
    // item is spent for the same reason as the rest, and
    // refused with the reason -- the cell that is in the way is
    // the one the player is not looking at. See `types::BED_HEAD`.
    // **A lean-to takes fifteen** (`lean_to::cells_from_mouth`):
    // the cell clicked is its mouth, and the hut runs back from it
    // three long, three wide and two high over the front two rows.
    // Every cell free and nobody in it, and a whole floor under
    // every cell of the ground row -- a hut half over a ditch is a
    // roof with a hole in it. Asked before the bed's question,
    // which would ask the same of one cell of the fifteen, and
    // before the item is spent.
    if block_id != BLOCK_AIR && primitive_shared::lean_to::is_lean_to(block_id) {
        let mouth_floor = ctx.world.cached_block(global_x, global_y - 1, global_z).unwrap_or(BLOCK_AIR);
        let mut blocked = !primitive_shared::types::has_full_top(mouth_floor);
        for (cell, shape) in primitive_shared::lean_to::partners((global_x, global_y, global_z), block_id) {
            let free = ctx
                .world
                .cached_block(cell.0, cell.1, cell.2)
                .is_some_and(|b| primitive_shared::types::layer_placement(b, shape).is_some());
            let occupied = ctx.registry.player_occupying_block(cell.0, cell.1, cell.2, shape).is_some();
            let footed = cell.1 != global_y || {
                let under = ctx.world.cached_block(cell.0, cell.1 - 1, cell.2).unwrap_or(BLOCK_AIR);
                primitive_shared::types::has_full_top(under)
            };
            if !free || occupied || !footed {
                blocked = true;
                break;
            }
        }
        if blocked {
            handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::LeanToNeedsRoom });
            return true;
        }
    }

    if block_id != BLOCK_AIR && !primitive_shared::lean_to::is_lean_to(block_id) {
        if let Some((head_at, head)) = primitive_shared::types::bed_partner(
            (global_x, global_y, global_z),
            block_id,
        ) {
            let there = ctx.world.cached_block(head_at.0, head_at.1, head_at.2);
            let under = ctx
                .world
                .cached_block(head_at.0, head_at.1 - 1, head_at.2)
                .unwrap_or(BLOCK_AIR);
            let free = there.is_some_and(|b| {
                primitive_shared::types::layer_placement(b, head).is_some()
            });
            let occupied = ctx
                .registry
                .player_occupying_block(head_at.0, head_at.1, head_at.2, head)
                .is_some();
            if !free || occupied || !primitive_shared::types::can_grow_on(head, under) {
                handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::BedNeedsRoom });
                return true;
            }
            // ...and both halves at one height (`geometry::standing_level`):
            // a bed half on a lip is a bed with one end in the air.
            let ground = |x: i32, y: i32, z: i32| ctx.world.cached_block(x, y, z).unwrap_or(BLOCK_AIR);
            if !primitive_shared::geometry::standing_level([(global_x, global_y, global_z), head_at], ground) {
                handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::BedUneven });
                return true;
            }
        }
    }

    // **A drying rack takes four**: two cells along its ridge and
    // two high (`types::rack_cells`). Asked on the same terms as
    // the bed's second cell, and before the rack is spent -- a
    // frame that ate the item and then found a wall in the way
    // would be a rack nobody got back.
    if block_id != BLOCK_AIR && primitive_shared::rack::is_rack(block_id) {
        let mut blocked = false;
        for (cell, shape) in primitive_shared::types::rack_partners(
            (global_x, global_y, global_z),
            block_id,
        ) {
            let free = ctx
                .world
                .cached_block(cell.0, cell.1, cell.2)
                .is_some_and(|b| primitive_shared::types::layer_placement(b, shape).is_some());
            let occupied = ctx
                .registry
                .player_occupying_block(cell.0, cell.1, cell.2, shape)
                .is_some();
            // Ground under the far pair, as under the near one.
            let footed = primitive_shared::types::rack_is_top(shape) || {
                let under = ctx
                    .world
                    .cached_block(cell.0, cell.1 - 1, cell.2)
                    .unwrap_or(BLOCK_AIR);
                primitive_shared::types::can_grow_on(shape, under)
            };
            if !free || occupied || !footed {
                blocked = true;
                break;
            }
        }
        if blocked {
            handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::RackNeedsRoom });
            return true;
        }
        // ...and its two columns at one height, for the bed's reason.
        let ground = |x: i32, y: i32, z: i32| ctx.world.cached_block(x, y, z).unwrap_or(BLOCK_AIR);
        let feet = primitive_shared::types::rack_partners((global_x, global_y, global_z), block_id)
            .into_iter()
            .map(|(cell, _)| cell)
            .filter(|cell| cell.1 == global_y)
            .chain(std::iter::once((global_x, global_y, global_z)));
        if !primitive_shared::geometry::standing_level(feet, ground) {
            handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::RackUneven });
            return true;
        }
    }

    // **A standing torch takes two cells too**, the pole and the
    // flame a cell over it: the second has to be free and nobody's
    // head in it. What is under the pole was asked above
    // (`needs_support`, and `can_grow_on`'s flat-ground rule).
    // **...and a door**, its top half a cell over the one put
    // down, on the same terms (`types::door_partner`). The floor
    // under the lower half was asked above.
    if let Some((top_at, top)) =
        primitive_shared::wildfire::standing_torch_partner((global_x, global_y, global_z), block_id)
            .filter(|_| primitive_shared::types::block_kind(block_id) == primitive_shared::types::BLOCK_STANDING_TORCH)
            .or_else(|| {
                primitive_shared::types::door_partner((global_x, global_y, global_z), block_id)
                    .filter(|_| primitive_shared::types::block_kind(block_id) == primitive_shared::types::BLOCK_DOOR)
            })
    {
        let free = ctx
            .world
            .cached_block(top_at.0, top_at.1, top_at.2)
            .is_some_and(|b| primitive_shared::types::layer_placement(b, top).is_some());
        let occupied = ctx
            .registry
            .player_occupying_block(top_at.0, top_at.1, top_at.2, top)
            .is_some();
        if !free || occupied {
            let what = if primitive_shared::types::is_door(block_id) {
                primitive_shared::notice::Notice::DoorNeedsRoom
            } else {
                primitive_shared::notice::Notice::TorchNeedsRoom
            };
            handle.send(ServerMessage::Notice { what });
            return true;
        }
    }

    // The inventory decides what an edit costs and what it
    // yields. This is the whole point of the inventory being
    // server-side: a placement spends a real block, and a
    // break produces a real one, neither on the client's word.
    let was = ctx.world.cached_block(global_x, global_y, global_z);
    // What a loose material is allowed to become here, and
    // whether it costs anything. See `layer_placement`.
    let layering = if block_id == BLOCK_AIR {
        Placement::Thicken // costs nothing; breaking never does
    } else {
        match primitive_shared::types::layer_placement(
            was.unwrap_or(BLOCK_AIR),
            block_id,
        ) {
            Some(verdict) => verdict,
            None => {
                handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::DoesNotGoThere });
                if let Some(actual) = was {
                    handle.send(ServerMessage::BlockUpdate(BlockChange {
                        global_x,
                        global_y,
                        global_z,
                        block_id: actual,
                    }));
                }
                return true;
            }
        }
    };
    // **The owner's rules are asked last, and before anything is
    // spent** (`game::rules`' note): after every question of the
    // game's own above -- so a rule's reason is never shown for
    // what was really the anticheat or a bed with no room -- and
    // before the tool's wear or the block out of the pack, so a
    // refusal costs nothing. Told the way the refusals above are:
    // the reason in the banner, and the cell as it really is, so
    // the client's predicted break or placement is put back.
    let refused = if block_id == BLOCK_AIR {
        match was.filter(|&b| b != BLOCK_AIR) {
            Some(target) => {
                let held = {
                    let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
                    state.inventory.block_in(state.selected_slot)
                };
                crate::game::rules::may_break(ctx, handle, (global_x, global_y, global_z), target, held)
            }
            None => None,
        }
    } else {
        crate::game::rules::may_place(ctx, handle, (global_x, global_y, global_z), block_id)
    };
    if let Some(why) = refused {
        crate::game::rules::tell_refused(handle, &why);
        if let Some(actual) = was {
            handle.send(ServerMessage::BlockUpdate(BlockChange {
                global_x,
                global_y,
                global_z,
                block_id: actual,
            }));
        }
        return true;
    }
    // The wear field of whatever a placement spends. Zero for
    // every placeable block but one: a jug keeps what has been
    // poured into it there (`inventory::jug_contents`), and a
    // placement that forgot it set down an empty jug and
    // deleted the grain.
    let mut spent_damage = 0;
    // ...and the thing itself, to give back whole if the write
    // fails: a green log refunded as a seasoned one, or a wet one
    // as dry, would be the refusal doing the drying.
    let mut spent_block = primitive_shared::types::block_kind(block_id);
    // What the break was made with, for the nettle's sting after
    // the drop (`crate::sting_from_nettle`). Read before the wear,
    // so a knife that broke on the stroke still cut the stalk.
    let mut cut_with = None;
    if block_id == BLOCK_AIR {
        // Breaking. Nothing is credited here -- the drop
        // goes into the world and is picked up by hand
        // (`crate::pick_up`), but for a crop, which the
        // reaper's other hand gathers (below).
        //
        // **What it costs is the tool.** One swing off
        // whatever is in the selected slot, and if that was
        // the last swing the tool is gone and the player is
        // told so -- a tool that vanished silently would read
        // as an inventory bug. Spent here, on the server,
        // against the server's copy of what is held: wear a
        // client could decline to report is wear that never
        // happens.
        let (wear, was_holding, tool_slot) = {
            let mut state =
                handle.state.lock().unwrap_or_else(|e| e.into_inner());
            let slot = state.selected_slot;
            // Read before the wear, because a tool that
            // broke is not in the slot any more and
            // `Event::ToolBroke` has to be able to say what
            // it was.
            let was_holding = state.inventory.block_in(slot).unwrap_or(0);
            // **Nothing there, nothing worn.** A cell another
            // player broke a moment before, or one this client
            // had not heard was gone yet, is a swing at air --
            // and it used to cost the pick a stroke all the same.
            let struck = ctx
                .world
                .cached_block(global_x, global_y, global_z)
                .is_some_and(|b| b != BLOCK_AIR);
            let wear = if struck {
                state.inventory.wear_tool(slot)
            } else {
                primitive_shared::inventory::Wear::None
            };
            state.inventory_dirty |=
                !matches!(wear, primitive_shared::inventory::Wear::None);
            (wear, was_holding, slot)
        };
        cut_with = (was_holding != 0).then_some(was_holding);
        match wear {
            primitive_shared::inventory::Wear::None => {}
            primitive_shared::inventory::Wear::Worn => {
                crate::send_inventory(handle);
            }
            primitive_shared::inventory::Wear::Broke => {
                crate::send_inventory(handle);
                handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::ToolBroke });
                crate::tool_broke(ctx, handle.id, was_holding, tool_slot);
            }
        }
    } else if matches!(layering, Placement::Thicken) {
        // Thickening material the cell was already paid for
        // (see `types::layer_placement`), so it costs
        // nothing -- but you still have to be *holding* the
        // stuff. Free is not the same as out of nothing: a
        // modified client that skipped this could fill in
        // every drift in the world with an empty pack.
        let carrying = {
            let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
            let slot = state.selected_slot;
            state.inventory.block_in(slot)
                == Some(primitive_shared::types::block_kind(block_id))
        };
        if !carrying {
            handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::NotCarryingThat });
            // The pack as it is, for the reason below.
            owe_the_pack(handle);
            return true;
        }
    } else {
        // What comes out of the pack is the thing the
        // placement was made from (`types::spends`): a log
        // however the player chose to lay it and however green
        // it was, wet or dry as it is in the hand.
        let spent = {
            let mut state =
                handle.state.lock().unwrap_or_else(|e| e.into_inner());
            let slot = state.selected_slot;
            let (held, damage) = state
                .inventory
                .slots()
                .get(slot)
                .copied()
                .flatten()
                .map_or((0, 0), |stack| (stack.block, stack.damage));
            if primitive_shared::types::spends(held, block_id) && state.inventory.take_from(slot, 1) == 1
            {
                state.inventory_dirty = true;
                spent_damage = damage;
                spent_block = held;
                true
            } else {
                false
            }
        };
        if !spent {
            handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::NotCarryingThat });
            // **...and the pack as it really is.** A client asks
            // to set down only what its bar shows in the hand,
            // so a refusal here is a bar that is wrong -- and the
            // refusal alone left it wrong: the block stayed in
            // the square, and every click after it was told the
            // same thing about the same block.
            owe_the_pack(handle);
            return true;
        }
        crate::send_inventory(handle);
    }

    // What actually goes into the cell.
    //
    // The same thing the client asked for, except for the
    // one block that is *harvested* rather than removed: a
    // berry bush that has been picked leaves the bush behind
    // (see `blocks::BlockDef::leaves_behind`). Worked out
    // here rather than inside `set_block`, because every
    // other caller of that -- the falling sand, the water,
    // the fires going out -- means exactly what it says.
    // ...and two more that are put down as something else: a plant
    // dug up with its root goes into the ground as the plain plant,
    // its wilting clock stopped (`garden::planted`), and a pot
    // carried with its plant goes down as the pot, at the earth's
    // own fertility, with the plant written over it below.
    let pot_holds = potted
        .is_some()
        .then(|| {
            primitive_shared::garden::potted_contents(&primitive_shared::inventory::Stack::worn(
                primitive_shared::types::BLOCK_POTTED_PLANT,
                1,
                spent_damage,
            ))
        })
        .flatten();
    // **The water a holder held** (`held`), read before the write
    // takes it: a hollow log broken out of a pool leaves the pool.
    let was_held = was
        .filter(|&b| primitive_shared::held::holds(b))
        .and_then(|_| ctx.world.held_water(global_x, global_y, global_z))
        .unwrap_or(0);
    let written = if block_id == BLOCK_AIR && was_held > 0 {
        primitive_shared::held::left_behind(was_held)
    } else if block_id == BLOCK_AIR {
        // **A thing broken out of the snow leaves the snow it
        // stood in** (`drift::left_behind`), level with the
        // field round it, rather than a pit its shape.
        match primitive_shared::types::block_residue(was.unwrap_or(BLOCK_AIR)) {
            BLOCK_AIR => primitive_shared::drift::left_behind(was.unwrap_or(BLOCK_AIR), |dx, dy, dz| {
                ctx.world.cached_block(global_x + dx, global_y + dy, global_z + dz).unwrap_or(BLOCK_AIR)
            }),
            residue => residue,
        }
    } else if potted.is_some() {
        primitive_shared::garden::pot_at(pot_holds.map_or(0, |(_, level)| level))
    } else {
        primitive_shared::garden::planted(block_id)
    };
    // **A ruin chest nobody has opened is filled before the
    // cell changes**, or it would spill nothing: once the
    // break is written the cell counts as edited, which is
    // what says a chest's seal is already broken. See
    // `unseal_ruin_chest`.
    if was.is_some_and(primitive_shared::types::is_container) {
        crate::unseal_ruin_chest(ctx, (global_x, global_y, global_z));
    }
    // **Written only over the block every check above was made against**
    // (`World::replace_block`). This was an unconditional write, and two
    // breaks of one cell from two connections in the same instant both read
    // the chest, both passed, both wrote air -- and both went on below to
    // drop it: one placed station, two in the grass. Whoever's write lands
    // second finds the cell changed, is paid nothing, and is shown the cell.
    //
    // **...and every other cell of the thing, in the same write**
    // (`World::replace_blocks`, `crate::structure_rest`). A bed, a door, a
    // rack, a lean-to is one thing in several cells, and a break at any of
    // them drops the thing and takes the rest. This claimed only the cell
    // swung at, and two players at the two ends of one bed each claimed
    // their own end, each won, each dropped a bed -- and each then found the
    // other end already gone. Claimed together, the second finds its own end
    // taken by the first and is paid nothing.
    //
    // A cell of the rest that changed while its own did not -- a rack's goods
    // repainted by the drying in between -- is no rival, and the rest is
    // read again and the claim made again, a few times; a rival takes the
    // cell swung at too, and that ends it.
    let here = (global_x, global_y, global_z);
    // A cell in no loaded chunk was read as air by every check above; the
    // write holds it to that.
    let expected_here = was.unwrap_or(BLOCK_AIR);
    let mut rest = Vec::new();
    let mut landed = false;
    for _ in 0..CLAIM_TRIES {
        rest = match was {
            Some(broken) if block_id == BLOCK_AIR => crate::structure_rest(ctx, here, broken),
            // **A block put into one half of a tall plant takes the plant**:
            // the half it is written over is pressed out like any tuft
            // (`types::layer_placement`), and the other half went with it
            // nowhere -- a stone set in high grass wore the grass's seed
            // heads on its top. Claimed in the same write, as a break takes
            // a bed's other end.
            Some(broken) if primitive_shared::types::is_tall_plant(broken) => crate::structure_rest(ctx, here, broken),
            _ => Vec::new(),
        };
        landed = if rest.is_empty() {
            ctx.world.replace_block(global_x, global_y, global_z, expected_here, written)
        } else {
            let cells: Vec<_> = std::iter::once((here, expected_here, written))
                .chain(rest.iter().map(|&(cell, there, ours)| (cell, there, if ours { BLOCK_AIR } else { there })))
                .collect();
            ctx.world.replace_blocks(&cells)
        };
        if landed || rest.is_empty() || ctx.world.cached_block(global_x, global_y, global_z) != Some(expected_here) {
            break;
        }
    }
    if !landed {
        if (0..primitive_shared::types::CHUNK_SIZE_Y as i32).contains(&global_y) {
            // The cell, and the rest of the thing the client may have taken
            // down with it on its own screen.
            for (x, y, z) in std::iter::once(here).chain(rest.iter().map(|&(cell, _, _)| cell)) {
                if let Some(actual) = ctx.world.cached_block(x, y, z) {
                    handle.send(ServerMessage::BlockUpdate(BlockChange { global_x: x, global_y: y, global_z: z, block_id: actual }));
                }
            }
        } else {
            handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::PastTheEdge });
        }
        // The block was already taken out of the pack, so it
        // has to go back in. Refusing after spending is how
        // players quietly lose things. Nothing was spent on
        // a layer added to material already in the cell, so
        // there is nothing to give back for one.
        if block_id != BLOCK_AIR && matches!(layering, Placement::Fresh) {
            let mut state =
                handle.state.lock().unwrap_or_else(|e| e.into_inner());
            // `add_worn`: what goes back is the jug of grain
            // that came out, not a new empty one.
            state.inventory.add_worn(spent_block, 1, spent_damage);
            state.inventory_dirty = true;
            drop(state);
            crate::send_inventory(handle);
        }
        return true;
    }
    ctx.metrics.block_edits.fetch_add(1, Ordering::Relaxed);
    // The other half of a tall plant a block was put into, taken in the
    // claim above; told here. (A break tells its own further down.)
    if block_id != BLOCK_AIR {
        crate::rest_taken(ctx, &rest);
    }
    // **A container set down starts empty**: whatever a store already held
    // at this cell belonged to nothing standing there -- a move that raced
    // the last chest's break, a save from a build that lost a block -- and
    // is spilled, not inherited. Left, it was a full chest for whoever
    // happened to set one down here next. (A jug's own placement does this
    // for itself: `set_down_vessel`.)
    if block_id != BLOCK_AIR
        && primitive_shared::types::is_container(written)
        && !primitive_shared::types::opens_as_vessel(written)
    {
        let orphan = ctx.chests.lock().unwrap_or_else(|e| e.into_inner()).take((global_x, global_y, global_z));
        if let Some(orphan) = orphan {
            let centre = (global_x as f32 + 0.5, global_y as f32 + 0.5, global_z as f32 + 0.5);
            crate::spill_inventory(ctx, &orphan, centre);
        }
    }
    // **A holder laid in water keeps the water** (`held::kept_from`):
    // a hollow log put down in a pool is full of the pool, and one
    // put down anywhere else is written dry, so what generation
    // would read off the blocks (`held::generated`) never decides
    // a log a player laid.
    // ...and a handful on a heap in a trench keeps the trench's water over
    // the thicker heap, as much as still fits (`held::kept_in`).
    if block_id != BLOCK_AIR && primitive_shared::held::holds(written) {
        let kept = primitive_shared::held::kept_in(was.unwrap_or(BLOCK_AIR), was_held, written);
        ctx.world.set_held_water(global_x, global_y, global_z, kept);
    }
    // A jug set down takes what was poured into it along, into
    // the container store at its cell. After the write, so a
    // refused placement never leaves grain in a cell with no
    // jug in it.
    if block_id != BLOCK_AIR && primitive_shared::types::opens_as_vessel(written) {
        crate::set_down_vessel(ctx, (global_x, global_y, global_z), spent_damage);
    }
    // The plant a carried pot held, over the pot, checked free
    // above. After the write, for the jug's reason.
    if let Some((plant, _)) = pot_holds {
        let over = (global_x, global_y + 1, global_z);
        if ctx.world.set_block(over.0, over.1, over.2, plant) {
            crate::broadcast_block(ctx, over, plant);
            let mut sim = ctx.falling.lock().unwrap_or_else(|e| e.into_inner());
            sim.on_block_changed(over.0, over.1, over.2);
            drop(sim);
            crate::notify_mechanics(ctx, over.0, over.1, over.2);
        }
    }
    // **A block put on a lip packs the lip whole under it**
    // (`types::packs_a_lip`): a stone stood a quarter over the
    // turf with daylight under it. After the write, for the jug's
    // reason.
    if block_id != BLOCK_AIR {
        let below = (global_x, global_y - 1, global_z);
        if let Some(packed) = ctx
            .world
            .cached_block(below.0, below.1, below.2)
            .and_then(|ground| primitive_shared::types::packs_a_lip(written, ground))
        {
            if ctx.world.set_block(below.0, below.1, below.2, packed) {
                crate::broadcast_block(ctx, below, packed);
                let mut sim = ctx.falling.lock().unwrap_or_else(|e| e.into_inner());
                sim.on_block_changed(below.0, below.1, below.2);
                drop(sim);
                crate::notify_mechanics(ctx, below.0, below.1, below.2);
            }
        }
    }
    // **A wet thing put down starts drying where it stands**, on
    // the wet walls' clock (`logic::walls`; `wet`, "Put down wet").
    if block_id != BLOCK_AIR && primitive_shared::wet::is_wet(written) {
        ctx.walls.lock().unwrap_or_else(|e| e.into_inner()).lay((global_x, global_y, global_z));
    }
    // Noted for hunger: an accepted edit is what the server
    // counts as this player working. See `last_edit`.
    {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        state.last_edit = Some(std::time::Instant::now());
        // **Digging dirties.** Loose ground broken by this
        // player is on their hands; mud and dung thrice over.
        // Here, off the server's own `was`, rather than a flag
        // the client sends. See `comfort::step_grime`.
        if block_id == BLOCK_AIR {
            if let Some(broken) = was {
                use primitive_shared::types::{block_kind, BLOCK_DUNG, BLOCK_MUD};
                let kind = block_kind(broken);
                if kind == BLOCK_MUD || kind == BLOCK_DUNG {
                    state.vitals.soil(primitive_shared::comfort::GRIME_PER_FILTHY_BLOCK);
                } else if primitive_shared::blocks::definition(broken).matter
                    == primitive_shared::blocks::Matter::Loose
                {
                    state.vitals.soil(primitive_shared::comfort::GRIME_PER_LOOSE_BLOCK);
                }
            }
        }
        // A block set down is a short swing everybody near sees.
        // A break is not one more gesture: the swinging that led
        // up to it is `digging`, already on the snapshot.
        if block_id != BLOCK_AIR {
            state.gesture.made(primitive_shared::protocol::Action::Place);
        }
    }

    if block_id == BLOCK_AIR {
        if let Some(broken) = was {
            // Dung cleared off a furrow is dug into it. See
            // `manure_the_furrow_under`.
            if primitive_shared::types::block_kind(broken) == primitive_shared::types::BLOCK_DUNG {
                crate::manure_the_furrow_under(ctx, (global_x, global_y, global_z));
            }
            // **Turf that was under a stone is crushed, not a
            // lawn.** Worldgen sets boulders and trunks on turf,
            // and the mesher grows blades on any turf with air
            // over it -- so the moment the rock came away a meadow
            // stood where it had been: "ломаю камень, а на месте
            // него вырастает трава". Mown is what turf without
            // light looks like here (`garden::MOWN`): bare, and
            // greening back on the turf's own clock.
            //
            // **Under anything that pressed it, not only a
            // block with a full top** (`garden::presses_the_turf`):
            // that rule caught the boulder and missed the pebble,
            // the flint and the stone set down -- the stones a
            // player breaks most -- and the grass still came up
            // under them. **Nor only under a stone**: a flower, a
            // fern, a twig or a bush taken off it left a lawn of
            // blades that gave nothing to a swing. The client
            // mows the same turf the moment it hears the break
            // (`turf_under_my_break`), so the lawn does not stand
            // for the frame between the two messages either.
            if primitive_shared::garden::presses_the_turf(broken) {
                let under = (global_x, global_y - 1, global_z);
                if let Some(crushed) =
                    ctx.world.cached_block(under.0, under.1, under.2).and_then(primitive_shared::garden::mown)
                {
                    if ctx.world.set_block(under.0, under.1, under.2, crushed) {
                        crate::broadcast_block(ctx, under, crushed);
                    }
                }
            }
            // A fire taken apart stops burning, whatever it
            // had left. Before the drop, so the map is
            // straight even if the drop path bails.
            if primitive_shared::types::is_hearth(broken) {
                ctx.fires
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .extinguish((global_x, global_y, global_z));
            }
            // A chest goes with what is inside it. Emptied
            // *after* the block is gone, so the stacks land
            // in a cell that is now air rather than inside
            // the block they came out of.
            // **Except a jug**, whose contents go back *into*
            // the jug that drops rather than onto the floor
            // beside it -- `spawn_block_drop` below folds them
            // (see `pick_up_vessel`), and spilling first would
            // leave it nothing to fold.
            // ...but a jug of water set down is knocked over
            // first, while its store still holds it: see
            // `tip_out_water`.
            if primitive_shared::types::is_set_down(broken) {
                crate::tip_out_water(ctx, broken, (global_x, global_y, global_z));
            }
            // **A rack's store is at its anchor** (`types::rack_anchor`), the
            // cell it was put down in, whichever cell it is opened at -- and
            // was spilled from the cell swung at, so a rack broken at any of
            // its other three cells spilled nothing and left its hide in a
            // store under the air. Every other container is its own anchor.
            let store_at = if primitive_shared::rack::is_rack(broken) {
                primitive_shared::types::rack_anchor(here, broken)
            } else {
                here
            };
            if primitive_shared::types::is_container(broken)
                && !primitive_shared::types::opens_as_vessel(broken)
            {
                crate::spill_chest(ctx, store_at);
            }
            // ...and a rack goes with whatever was stretched
            // on it -- which the line above already did, a
            // rack being a container. What is left is how
            // far along it was. A half-dry skin spills as a
            // skin, so breaking a rack costs the time and
            // never the hide.
            if crate::drying::is_rack(broken) {
                crate::forget_rack(ctx, store_at);
            }
            // ...and a pit kiln or a log pile gives back what
            // went into it, which is not in its table row (see
            // `logic::pits::Pits::broken`).
            if primitive_shared::pit::is_pit_kiln(broken) || primitive_shared::pit::is_log_pile(broken) {
                crate::spill_pit(ctx, (global_x, global_y, global_z), broken);
            }
            // A nettle cut with a knife gives its bast instead of
            // its fibre (`types::strips_bast`).
            // **A crop reaped goes into the reaper's pack**
            // (`crate::reaped_into_the_pack`): dropped exactly as
            // any plant's drop is, and taken up before it lands.
            // Only what this drop put down, by id: see `gather_the_harvest`.
            let dropped = if crate::strip_nettle(ctx, broken, cut_with, (global_x, global_y, global_z)) {
                Vec::new()
            } else {
                crate::spawn_block_drop(ctx, broken, (global_x, global_y, global_z))
            };
            #[cfg(test)]
            crate::interleave::here("break: the drop is down");
            // So does a pebble or a stick taken off the ground
            // (`crate::picked_into_the_pack`).
            if crate::reaped_into_the_pack(broken) || crate::picked_into_the_pack(broken) {
                crate::gather_the_harvest(ctx, handle, &dropped, (global_x, global_y, global_z));
            }
            // ...and a tuft pulled takes the grass round it: the
            // turf it stood in is mown (`logic::garden::mow_under`),
            // or the meadow's blades would fill the hole it left.
            if crate::logic::garden::is_a_tuft(broken) {
                crate::logic::garden::mow_under(ctx, (global_x, global_y, global_z));
            }
            // ...and the other half of a bed went with it,
            // giving nothing: the half broken gave the bed.
            // (And the other half of a tall plant, the same way.)
            // Taken in the claim above; told here.
            crate::rest_taken(ctx, &rest);
            // ...and a nettle pulled up bare-handed stings.
            crate::sting_from_nettle(handle, broken, cut_with);
            // ...and a hand in a wild hive is stung, less if it
            // held a torch or the tree was smoked (`bees`).
            crate::sting_from_bees(ctx, handle, broken, (global_x, global_y, global_z), cut_with);
        }
    } else if primitive_shared::lean_to::is_lean_to(written) {
        // The hut's other fourteen cells, checked free above.
        for (cell, shape) in primitive_shared::lean_to::partners((global_x, global_y, global_z), written) {
            if ctx.world.set_block(cell.0, cell.1, cell.2, shape) {
                crate::broadcast_block(ctx, cell, shape);
                let mut sim = ctx.falling.lock().unwrap_or_else(|e| e.into_inner());
                sim.on_block_changed(cell.0, cell.1, cell.2);
                drop(sim);
                crate::notify_mechanics(ctx, cell.0, cell.1, cell.2);
            }
        }
    } else if primitive_shared::rack::is_rack(written) {
        // The rack's other three cells, checked free above.
        for (cell, shape) in
            primitive_shared::types::rack_partners((global_x, global_y, global_z), written)
        {
            if ctx.world.set_block(cell.0, cell.1, cell.2, shape) {
                crate::broadcast_block(ctx, cell, shape);
                let mut sim = ctx.falling.lock().unwrap_or_else(|e| e.into_inner());
                sim.on_block_changed(cell.0, cell.1, cell.2);
                drop(sim);
                crate::notify_mechanics(ctx, cell.0, cell.1, cell.2);
            }
        }
    } else if let Some((head_at, head)) =
        primitive_shared::types::bed_partner((global_x, global_y, global_z), written).or_else(|| {
            // ...or the flame over a standing torch's pole, on the
            // bed's terms: checked free above.
            primitive_shared::wildfire::standing_torch_partner((global_x, global_y, global_z), written)
                .filter(|_| primitive_shared::types::block_kind(written) == primitive_shared::types::BLOCK_STANDING_TORCH)
        })
        .or_else(|| {
            // ...or a door's top half over its lower one.
            primitive_shared::types::door_partner((global_x, global_y, global_z), written)
                .filter(|_| primitive_shared::types::block_kind(written) == primitive_shared::types::BLOCK_DOOR)
        })
    {
        // The head half, behind the foot the player put down.
        // Checked free above, before the bed was spent.
        if ctx.world.set_block(head_at.0, head_at.1, head_at.2, head) {
            crate::broadcast_block(ctx, head_at, head);
            let mut sim = ctx.falling.lock().unwrap_or_else(|e| e.into_inner());
            sim.on_block_changed(head_at.0, head_at.1, head_at.2);
            drop(sim);
            crate::notify_mechanics(ctx, head_at.0, head_at.1, head_at.2);
        }
    }

    // **A torch put on a wall burns on with what it had in the
    // hand** (`types::BLOCK_WALL_TORCH`): the wear the placement
    // spent is the fibre already gone, so the wall is not a way
    // to a fresh wad.
    if primitive_shared::types::block_kind(written) == primitive_shared::types::BLOCK_WALL_TORCH {
        let wear = primitive_shared::inventory::Stack::worn(spent_block, 1, spent_damage).wear();
        ctx.wildfire
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .light_torch((global_x, global_y, global_z), primitive_shared::wildfire::torch_seconds_from_wear(spent_block, wear));
    }

    // **A tree comes down with its own base.** Before the
    // sand, because felling *is* a set of block changes and
    // everything that watches cells should hear about them
    // in the same order it hears about any other edit -- see
    // `crate::fell_tree`.
    crate::fell_tree(ctx, (global_x, global_y, global_z), Some(handle));
    // ...and a palm's crown with its heart, or with the top of
    // the trunk the heart sat on. See `drop_unheld_palm_crown`.
    crate::drop_unheld_palm_crown(ctx, (global_x, global_y, global_z));
    // ...and any other crown the cut left joined to no wood: a
    // bough taken off, a trunk cut down from the top. See
    // `drop_orphaned_crown`.
    // A placement removed no branch. Treating its cell as a cut made the
    // previous leaf of a player's hedge fall as the next leaf was placed.
    if block_id == BLOCK_AIR && was.is_some_and(|b| crate::logic::felling::is_wood(b) || primitive_shared::types::is_canopy(b)) {
        crate::drop_orphaned_crown(ctx, (global_x, global_y, global_z));
    }

    // Sand above or at this cell may now be unsupported.
    // The falling blocks let go before the mechanics are told:
    // see `Context::upheaval` for the lock order and the hang it
    // prevents.
    {
        let mut sim = ctx.falling.lock().unwrap_or_else(|e| e.into_inner());
        sim.on_block_changed(global_x, global_y, global_z);
    }
    crate::notify_mechanics(ctx, global_x, global_y, global_z);

    // Only players who actually have this chunk loaded, via
    // the reverse index -- not a scan of every player -- and
    // the mods, which `broadcast_block` is the choke point
    // for. This was the subscriber loop written out inline,
    // which is how `Event::BlockChanged` came to be declared
    // and never fired: there were four places a cell changed
    // and not one of them said so.
    crate::broadcast_block(ctx, (global_x, global_y, global_z), written);
    let (chunk_pos, _, _) = ChunkPos::from_global(global_x, global_z);

    // Whatever was growing on this cell may have just lost
    // the ground under it -- dig out the dirt and the tuft
    // of grass on top comes with it, rather than hanging in
    // the air. Same chunk by construction (straight up), so
    // it goes to the same subscribers.
    for fallen in crate::collapse_unsupported(ctx, global_x, global_y, global_z) {
        for subscriber in ctx.registry.subscribers(chunk_pos) {
            subscriber.send(ServerMessage::BlockUpdate(fallen));
        }
    }

    // **A cairn goes on the placer's own map**, if they were
    // carrying one when they piled it. Here, at the end of the
    // successful path, rather than where the placement is
    // decided: everything above can still refuse, and a mark
    // written for an edit that was put back would be a mark on
    // a cairn that is not there. See `crate::note_mark`.
    crate::note_mark(handle, (global_x, global_y, global_z), written);

    // **The owner's rules hear the edit last**, for the cairn's
    // reason: everything above could still have refused, and a
    // rule that dropped a pebble for a stone that was put back
    // would be a pebble out of nothing.
    crate::game::rules::edited(
        ctx,
        handle,
        (global_x, global_y, global_z),
        was.unwrap_or(BLOCK_AIR),
        written,
    );
    true
}

/// Sends the pack as the server has it, whether or not anything in it
/// changed: the answer to a client that asked to spend something its bar
/// shows and the pack does not hold (`Notice::NotCarryingThat`).
fn owe_the_pack(handle: &Arc<PlayerHandle>) {
    handle.state.lock().unwrap_or_else(|e| e.into_inner()).inventory_dirty = true;
    crate::send_inventory(handle);
}

/// One swing of a dig: takes a slice off the block at `at` from the face
/// the digger is working, and writes what is left back into the world.
///
/// **Everything that happens when a block finally goes is deliberately not
/// here.** The drop, the tool's wear, the grime on the hands, the collapse
/// of what stood on it, the fire it put out, the chest it spilled -- all of
/// that is the `SetBlock` path, and the client sends that message for the
/// last slice (`dig::next_bite` answers `None` for it). A second copy of
/// four hundred lines that has to agree with the first is exactly the kind
/// of drift `primitive_shared` exists to prevent, and it would have been a
/// copy that forgot one thing: the first version of this forgot the
/// falling sand.
///
/// What *is* here is the short list a slice actually needs: the anti-cheat,
/// the tool rule, the write, and telling everyone who can see the cell.
pub(crate) fn dig_one_slice(
    ctx: &Arc<Context>,
    handle: &Arc<PlayerHandle>,
    at: (i32, i32, i32),
    face: (i8, i8, i8),
) {
    use primitive_shared::dig;
    let (global_x, global_y, global_z) = at;
    let Some(side) = dig::Side::from_normal((
        i32::from(face.0),
        i32::from(face.1),
        i32::from(face.2),
    )) else {
        // Not one axial step, so not a face. A client that sends this has
        // not aimed at anything; say nothing and write nothing.
        return;
    };
    let target = ctx
        .world
        .cached_block(global_x, global_y, global_z)
        .unwrap_or(BLOCK_AIR);
    // ...with what stands on it: the turf under a pebble has no grass to mow
    // (`dig::next_bite_under`).
    let over = ctx.world.cached_block(global_x, global_y + 1, global_z).unwrap_or(BLOCK_AIR);
    let Some(next) = dig::next_bite_under(target, side, over) else {
        // Either the cell holds something that comes away whole, or this
        // is the swing that finishes it -- and the client sends `SetBlock`
        // for that. Tell it what is really there so a client that got the
        // count wrong is put straight rather than left grinding at a block
        // the server thinks is gone.
        handle.send(ServerMessage::BlockUpdate(BlockChange {
            global_x,
            global_y,
            global_z,
            block_id: target,
        }));
        return;
    };
    // The same reach, rate and range test every other edit passes, on the
    // id the cell is actually going to hold: a dig is an edit, and a
    // modified client that quarried from across the valley would otherwise
    // have found the one edit nobody checked.
    let verdict = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        match state.anticheat.check_block_edit(global_x, global_y, global_z, next) {
            // A slice is a swing too, timed like the break that ends it.
            Verdict::Allow => match swing_in_hand(&state, target) {
                Some(seconds) => state.anticheat.check_dig_time(seconds),
                None => Verdict::Allow,
            },
            other => other,
        }
    };
    match verdict {
        Verdict::Allow => {}
        Verdict::Reject { reason, .. } => {
            ctx.metrics.anticheat_flags.fetch_add(1, Ordering::Relaxed);
            // The reason is for an operator and goes to the log; the
                        // player is told the world put it back, in their words.
                        say!(err ctx.admin.log, "[anticheat] {} edit refused: {reason}", handle.id);
                        handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::EditPutBack });
            handle.send(ServerMessage::BlockUpdate(BlockChange {
                global_x,
                global_y,
                global_z,
                block_id: target,
            }));
            return;
        }
        Verdict::Kick(reason) => {
            ctx.metrics.anticheat_flags.fetch_add(1, Ordering::Relaxed);
            handle.request_kick(DisconnectReason::AntiCheat(reason));
            return;
        }
    }
    // **The tool rule, against the server's own copy of what is held.**
    // The same question the break path asks, and it has to be asked on
    // *every* slice: without it a bare hand could take three quarters off
    // a granite block and only be refused the last of it.
    let held = {
        let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        let slot = state.selected_slot;
        state.inventory.block_in(slot)
    };
    if !primitive_shared::types::is_breakable_with(target, held) {
        handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::NeedBetterTool });
        return;
    }
    // **The plugin's break hook fires on the first slice and not on the
    // rest.** A protection plugin's answer to "may this player break this
    // cell" cannot change half way through a block, so asking it once --
    // while the cell is still whole, before anything has been taken off
    // it -- is the answer for the whole dig, and a refused wall is never
    // even started on. Asked on every slice it would be four calls and
    // four counted breaks for one block; asked on none, a protected wall
    // could be quarried down to its last quarter before the break path
    // refused it.
    if dig::bite(target).is_none()
        && !crate::fire_plugin_hook(
            ctx,
            "on_block_break",
            vec![
                crate::logic::plugins::Value::Int(handle.id as i64),
                crate::logic::plugins::Value::Int(global_x as i64),
                crate::logic::plugins::Value::Int(global_y as i64),
                crate::logic::plugins::Value::Int(global_z as i64),
            ],
            Some(vec![(global_x, global_y, global_z)]),
        )
    {
        handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::PluginRefused });
        handle.send(ServerMessage::BlockUpdate(BlockChange {
            global_x,
            global_y,
            global_z,
            block_id: target,
        }));
        return;
    }
    // **The owner's rules, on every slice and not only the first** -- unlike
    // the plugin above. A protection plugin's answer is about the cell and
    // cannot change half way through it; a rule's is as often about what is
    // in the hand ("stone only with a pick"), and a rule asked once would
    // let a hand take three quarters off a block before it was ever asked
    // again at the last. After every check of the game's, before the write.
    if let Some(why) = crate::game::rules::may_break(ctx, handle, at, target, held) {
        crate::game::rules::tell_refused(handle, &why);
        handle.send(ServerMessage::BlockUpdate(BlockChange { global_x, global_y, global_z, block_id: target }));
        return;
    }
    // **Over the block that was bitten, or not at all** (`World::replace_block`):
    // two slices of one block in the same instant both read it whole, both
    // wrote the same three quarters, and both dropped the handful below.
    if !ctx.world.replace_block(global_x, global_y, global_z, target, next) {
        // Out of bounds, or the cell is no longer what was bitten; nothing
        // was spent, so nothing to give back -- only the cell to show.
        if let Some(actual) = ctx.world.cached_block(global_x, global_y, global_z) {
            handle.send(ServerMessage::BlockUpdate(BlockChange { global_x, global_y, global_z, block_id: actual }));
        }
        return;
    }
    ctx.metrics.block_edits.fetch_add(1, Ordering::Relaxed);
    {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        state.last_edit = Some(std::time::Instant::now());
    }
    crate::broadcast_block(ctx, (global_x, global_y, global_z), next);
    // **A handful for the quarter**, out of the face that was worked
    // (`build::slice_handful`), where the digger is standing: out of the cell
    // it would pop out of rock still standing in it. Asked of the cell as it
    // was, so the sod peeled off turf is nothing and the first quarter of a
    // soil is a handful of it.
    // **...and the grass mown off a turf is a handful of cut grass to a
    // knife** (`garden::mowing_yield`), and nothing to a hand. The knife pays
    // a swing of wear for it, as it pays for every tuft it cuts -- a mow is
    // the one slice that gives something to an edge, and one that wore
    // nothing would be a fibre press that never went blunt.
    if primitive_shared::garden::mown(target) == Some(next) {
        crate::logic::garden::mowed_by(ctx, handle, (global_x, global_y, global_z), face, held);
        // Seen by everybody near as a blade swept across, not as a chop at
        // the ground (`protocol::Action::Mow`).
        handle.state.lock().unwrap_or_else(|e| e.into_inner()).gesture.made(primitive_shared::protocol::Action::Mow);
    }
    if let Some(handful) = primitive_shared::build::slice_handful(target) {
        let out = (
            global_x as f32 + 0.5 + f32::from(face.0) * 0.7,
            global_y as f32 + 0.5 + f32::from(face.1) * 0.7,
            global_z as f32 + 0.5 + f32::from(face.2) * 0.7,
        );
        ctx.items.lock().unwrap_or_else(|e| e.into_inner()).spawn(
            handful,
            1,
            primitive_shared::geometry::wide(out),
            (0.0, 0.0, 0.0),
            None,
            std::time::Instant::now(),
        );
    }
    // **The cell has changed shape, so everything that reads its shape is
    // told.** A bite is not air, so nothing falls into it -- but the water
    // beside it may now wash the rest of it away (`logic::water`), and a
    // prop or a growing thing next door reads the cell through the same
    // notification every other edit sends.
    {
        let mut sim = ctx.falling.lock().unwrap_or_else(|e| e.into_inner());
        sim.on_block_changed(global_x, global_y, global_z);
    }
    crate::notify_mechanics(ctx, global_x, global_y, global_z);
}

/// One stage of a wall, or one handful of a heap, laid at `at` with what is
/// in the selected slot (`build::lay`).
///
/// **Its own path, not `SetBlock`'s**, for `dig_one_slice`'s reason turned
/// round: a placement spends one of the kind it writes, and a course of brick
/// spends a brick and a trowel of mortar and writes a wall, so the one rule
/// the placement path is built on is the one thing this is not. What it
/// shares with every edit it asks the same way: the reach and the rate, the
/// plugin's placement hook, and nobody standing where the courses go.
pub(crate) fn build_in_place(ctx: &Arc<Context>, handle: &Arc<PlayerHandle>, at: (i32, i32, i32), along_x: bool) {
    use primitive_shared::build;
    let (x, y, z) = at;
    let Some(target) = ctx.world.cached_block(x, y, z) else {
        return; // not loaded; nothing to build on
    };
    let under = ctx.world.cached_block(x, y - 1, z).unwrap_or(BLOCK_AIR);
    let put_straight = |what: primitive_shared::notice::Notice| {
        handle.send(ServerMessage::Notice { what });
        handle.send(ServerMessage::BlockUpdate(BlockChange { global_x: x, global_y: y, global_z: z, block_id: target }));
    };
    let (slot, held, have, mortar) = {
        let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        let slot = state.selected_slot;
        let held = state.inventory.block_in(slot).unwrap_or(BLOCK_AIR);
        // **The pack's, not the square's.** A course of field stone takes
        // two and a wattle three rods, and a player with the last one in the
        // hand and a stack beside it was told they were not carrying enough.
        // Counted by kind, as a recipe counts: the one in the hand is what
        // says which kind.
        let have = if held == BLOCK_AIR { 0 } else { state.inventory.count(held) };
        let mortar = state.inventory.count(primitive_shared::types::BLOCK_MORTAR) > 0;
        (slot, held, have, mortar)
    };
    let laid = match build::lay(target, held, mortar, under, along_x) {
        Ok(laid) => laid,
        Err(reason) => return put_straight(reason),
    };
    if have < laid.spends {
        return put_straight(primitive_shared::notice::Notice::NotCarryingEnough);
    }
    let verdict = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        state.anticheat.check_build(x, y, z)
    };
    match verdict {
        Verdict::Allow => {}
        Verdict::Reject { reason, .. } => {
            ctx.metrics.anticheat_flags.fetch_add(1, Ordering::Relaxed);
            say!(err ctx.admin.log, "[anticheat] {} edit refused: {reason}", handle.id);
            return put_straight(primitive_shared::notice::Notice::EditPutBack);
        }
        Verdict::Kick(reason) => {
            ctx.metrics.anticheat_flags.fetch_add(1, Ordering::Relaxed);
            handle.request_kick(DisconnectReason::AntiCheat(reason));
            return;
        }
    }
    if !crate::fire_plugin_hook(
        ctx,
        "on_block_place",
        vec![
            crate::logic::plugins::Value::Int(handle.id as i64),
            crate::logic::plugins::Value::Int(x as i64),
            crate::logic::plugins::Value::Int(y as i64),
            crate::logic::plugins::Value::Int(z as i64),
            crate::logic::plugins::Value::Int(laid.result as i64),
        ],
        Some(vec![at]),
    ) {
        return put_straight(primitive_shared::notice::Notice::PluginRefused);
    }
    // A course laid round somebody's ankles is a course laid inside them.
    if ctx.registry.player_occupying_block(x, y, z, laid.result).is_some() {
        return put_straight(primitive_shared::notice::Notice::NotInsideSomebody);
    }
    // Spent before the write and given back if the write fails: the order the
    // placement path keeps, for its reason -- refusing after spending is how
    // players quietly lose things.
    {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        // The hand first, then the rest of the pack for what it was short.
        // Counted before either is touched, under the one lock, so the
        // second take cannot come up short after the first has happened.
        let enough = state.inventory.block_in(slot) == Some(held) && state.inventory.count(held) >= laid.spends;
        let spent = enough && {
            let in_hand = state.inventory.count_in(slot).min(laid.spends);
            state.inventory.take_from(slot, in_hand) == in_hand
                && (in_hand == laid.spends || state.inventory.take_exact(held, laid.spends - in_hand))
        };
        let mortared = spent && (!laid.mortar || state.inventory.take_exact(primitive_shared::types::BLOCK_MORTAR, 1));
        if spent && !mortared {
            state.inventory.add(held, laid.spends);
        }
        if !mortared {
            std::mem::drop(state);
            return put_straight(primitive_shared::notice::Notice::NotCarryingEnough);
        }
        state.inventory_dirty = true;
    }
    // **Over the course it was laid on, or not at all** (`World::replace_block`):
    // a wall broken by one player while another laid the next course on it
    // was dropped to the first and put back, a course higher, by the second.
    if !ctx.world.replace_block(x, y, z, target, laid.result) {
        if let Some(actual) = ctx.world.cached_block(x, y, z) {
            handle.send(ServerMessage::BlockUpdate(BlockChange { global_x: x, global_y: y, global_z: z, block_id: actual }));
        }
        {
            let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
            state.inventory.add(held, laid.spends);
            if laid.mortar {
                state.inventory.add(primitive_shared::types::BLOCK_MORTAR, 1);
            }
            // Given back is a change to the pack like any other: without the
            // flag the next save wrote the pack as it was before the refund.
            state.inventory_dirty = true;
        }
        crate::send_inventory(handle);
        return;
    }
    crate::send_inventory(handle);
    ctx.metrics.block_edits.fetch_add(1, Ordering::Relaxed);
    {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        state.last_edit = Some(std::time::Instant::now());
    }
    // **Wet mud starts drying the moment it is on the wall** (`logic::walls`).
    if build::is_wet(laid.result) {
        ctx.walls.lock().unwrap_or_else(|e| e.into_inner()).lay(at);
    }
    crate::broadcast_block(ctx, at, laid.result);
    {
        let mut sim = ctx.falling.lock().unwrap_or_else(|e| e.into_inner());
        sim.on_block_changed(x, y, z);
    }
    crate::notify_mechanics(ctx, x, y, z);
}

/// Returns false if the caller should stop processing further requests
/// (rate-limited or kicked).
fn request_chunk(ctx: &Arc<Context>, handle: &Arc<PlayerHandle>, pos: ChunkPos) -> bool {
    let verdict = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        state.anticheat.check_chunk_request(pos)
    };
    match verdict {
        Verdict::Allow => {
            handle.queue_chunk(pos);
            true
        }
        Verdict::Reject { .. } => {
            ctx.metrics.anticheat_flags.fetch_add(1, Ordering::Relaxed);
            false
        }
        Verdict::Kick(reason) => {
            ctx.metrics.anticheat_flags.fetch_add(1, Ordering::Relaxed);
            handle.request_kick(DisconnectReason::AntiCheat(reason));
            false
        }
    }
}

/// **How much of a player's outgoing queue the chunks leave alone**, in
/// messages: room kept for everything that is play rather than scenery.
///
/// The chunk pump used to fill the queue to the brim and stop only at the
/// refusal -- right for a chunk, which the client asks for again, and wrong
/// for whatever was sent in the same moment: a block update, a notice, the
/// pack after a placement all landed on a full queue and were refused, and
/// none of those is ever asked for again. A client walking into new country,
/// whose reader is busy packing chunks (`network::Incoming`), had its queue
/// full for whole seconds at a time, and an edit made then was the world and
/// the pack on that screen going their own way from the server's.
///
/// Sixty-four: a tick sends a player a handful of messages -- the animals
/// near, the others' moves, a block or two -- and this is several ticks of
/// them on top of a chunk budget. It costs the chunks nothing they need: a
/// queue sixty-four short of full still has four hundred and more chunks in
/// it, which is longer than the client takes to want the next one.
pub(crate) const PLAY_HEADROOM: usize = 64;

/// Serves one player's chunk requests at a fixed budget per tick, and
/// prunes their subscriptions as they walk away from old chunks.
async fn chunk_pump(
    ctx: Arc<Context>,
    handle: Arc<PlayerHandle>,
    mut chunk_rx: mpsc::Receiver<ChunkPos>,
) {
    let mut ticker = tokio::time::interval(ctx.settings.tick_duration());
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut last_pruned_chunk: Option<ChunkPos> = None;
    // Requests taken off the socket that are not in the world yet.
    //
    // The pump used to have no such thing: it took a position and
    // *waited* for terrain, one chunk at a time. Now it hands the whole
    // batch to the generator pool and keeps the positions here until
    // they turn up, which is what lets one player's chunks be made on
    // every spare core at once. See `logic::chunkgen`.
    //
    // Bounded by the same setting that bounds the socket queue behind
    // it, so a client that asks for a continent gets a continent's worth
    // of refusals rather than a growing list.
    let mut waiting: Vec<ChunkPos> = Vec::new();

    loop {
        ticker.tick().await;

        // Everything the client has asked for since the last tick, moved
        // out of the channel in one go. Draining rather than taking a
        // budget's worth: a request is a few bytes on a list, and
        // leaving them in the channel would only mean the generator
        // starts on them later.
        let room = ctx
            .settings
            .chunk_queue_capacity
            .saturating_sub(waiting.len());
        for _ in 0..room {
            match chunk_rx.try_recv() {
                Ok(pos) => waiting.push(pos),
                Err(mpsc::error::TryRecvError::Empty) => break,
                Err(mpsc::error::TryRecvError::Disconnected) => return,
            }
        }

        if !waiting.is_empty() {
            // Nearest first, from where the player actually is. The
            // generator pool orders its whole queue by this, so a join
            // fills in the ground underfoot before the horizon -- and
            // two players standing together share the work rather than
            // doing it twice each.
            let (px, _, pz) = {
                let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
                state.position
            };
            let at = ChunkPos::from_world(px, pz);
            let wrap = ctx.world.wrap();
            ctx.chunks.request_many(waiting.iter().map(|&pos| {
                // Widened *before* the subtraction, not after. `pos` is
                // the client's number, and `(pos.x - at.x) as i64`
                // overflowed the i32 first and only then widened the
                // wreckage -- a panic on this task in a debug build, and
                // a nonsense sort key in release.
                //
                // East the short way round on a planet (`wrap::near_chunk`):
                // the chunk just over the date line is next to the player,
                // not a lap from them at the back of the queue.
                let (dx, dz) = (
                    i64::from(wrap.kept_chunk_east_of(at, pos)),
                    pos.z as i64 - at.z as i64,
                );
                (pos, dx * dx + dz * dz)
            }));
        }

        let mut sent = 0usize;
        let budget = ctx.settings.chunk_send_budget_per_tick;
        // A quarter of the queue at most: an owner who shortened it to the
        // floor the settings allow (sixteen) still gets chunks through.
        let headroom = PLAY_HEADROOM.min(ctx.settings.outgoing_queue_capacity / 4);
        // Whatever is ready, in the order it was asked for. A chunk that
        // is not ready costs one cache probe and stays on the list.
        waiting.retain(|&pos| {
            // ...and not into the room kept for play (`PLAY_HEADROOM`).
            // Asked before the chunk is taken out of the cache, so a chunk
            // held back stays on the list and goes next tick as it is,
            // rather than being dropped and asked for again.
            if sent >= budget || handle.room() <= headroom {
                return true;
            }
            let Some(chunk) = ctx.chunks.take(pos) else {
                return true; // still being made; ask again next tick
            };

            // **Framed here, and the flat copy let go at once.** The cache
            // keeps chunks packed and the protocol carries a flat `Chunk`
            // (run-length encoded on the wire, about 13 KB), so sending
            // one means unpacking it. Queueing the unpacked chunk as a
            // message -- which is what this used to queue, back when it
            // was a reference count into the cache -- would park 131 KB
            // per message in a queue `outgoing_queue_capacity` deep: 67 MB
            // for one client that has fallen behind. The bytes are what
            // the writer task would have produced from it anyway, so the
            // serialising moves here rather than happening twice.
            //
            // Framed before anything is recorded: a chunk that cannot be
            // serialised is a bug, and it must not leave the player
            // subscribed to a chunk they were never sent. The client's
            // retry timer asks for it again.
            let Some(bytes) = crate::net::players::frame_chunk(&chunk) else {
                return false;
            };
            {
                let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
                state.loaded_chunks.insert(pos);
            }
            ctx.registry.subscribe(handle.id, pos);

            // **The water its holders hold, right behind it** (`held`), as the
            // bodies' clothes are below: the chunk's blocks say there is a log,
            // and this says how full it is. Nothing sent is none.
            let held = ctx.world.held_in(pos);
            let held = if held.is_empty() {
                None
            } else {
                frame(&ServerMessage::HeldWater { chunk: pos, cells: held, whole: true })
            };
            if !handle.send_raw(bytes) {
                // Queue full: the client is behind. Drop it and let the
                // client's own retry timer ask again.
                let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
                state.loaded_chunks.remove(&pos);
                drop(state);
                ctx.registry.unsubscribe(handle.id, pos);
                // Stop for this tick: one full queue means the rest of
                // the batch would be dropped too.
                sent = budget;
                return true;
            }
            if let Some(held) = held {
                handle.send_raw(held);
            }
            // What any body in it is wearing, right behind the chunk: the
            // client draws a body it has heard nothing about bare, and a
            // body is in a chunk exactly when that chunk is sent. A
            // palette check per section, so a chunk with no body in it
            // costs a few dozen lookups (`PackedChunk::cells_where`).
            let (base_x, base_z) = (
                pos.x * primitive_shared::types::CHUNK_SIZE_X as i32,
                pos.z * primitive_shared::types::CHUNK_SIZE_Z as i32,
            );
            chunk.cells_where(
                |id| primitive_shared::types::block_kind(id) == primitive_shared::types::BLOCK_CORPSE,
                |x, y, z| {
                    if let Some(message) =
                        crate::body_worn_message(&ctx, (base_x + x as i32, y as i32, base_z + z as i32))
                    {
                        handle.send(message);
                    }
                },
            );
            // ...and what is in every pit kiln in it, on the same terms: a
            // client that has not heard draws plain pots. See
            // `ServerMessage::PitPottery`.
            chunk.cells_where(primitive_shared::pit::is_pit_kiln, |x, y, z| {
                if let Some(message) =
                    crate::pit_pottery_message(&ctx, (base_x + x as i32, y as i32, base_z + z as i32))
                {
                    handle.send(message);
                }
            });
            // ...and what lies in every cell a hand set something down in:
            // a client that has not heard draws nothing there. See
            // `ServerMessage::SetDownItem`.
            chunk.cells_where(primitive_shared::types::is_set_down, |x, y, z| {
                if let Some(message) =
                    crate::set_down_item_message(&ctx, (base_x + x as i32, y as i32, base_z + z as i32))
                {
                    handle.send(message);
                }
            });
            // ...and every lid in it that is standing open: a client that
            // has not heard draws it shut. See `crate::open_lids_in`.
            for message in crate::open_lids_in(&ctx, pos) {
                handle.send(message);
            }
            // ...and the prints in its ground, aged: a player who walks into
            // a snowfield a deer crossed four minutes ago is sent a
            // four-minute trail (`logic::tracks`).
            let prints = ctx.tracks.lock().unwrap_or_else(|e| e.into_inner()).in_chunk(pos);
            if !prints.is_empty() {
                handle.send(ServerMessage::Tracks(prints));
            }
            ctx.metrics.chunks_sent.fetch_add(1, Ordering::Relaxed);
            sent += 1;
            false
        });

        // Prune only when the player actually changes chunk -- otherwise
        // this walks a few hundred entries per player per tick for nothing.
        let (px, _, pz) = {
            let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
            state.position
        };
        let player_chunk = ChunkPos::from_world(px, pz);
        if last_pruned_chunk != Some(player_chunk) {
            last_pruned_chunk = Some(player_chunk);
            let keep = ctx.settings.view_distance_chunks + 2;
            // The short way round on a planet, for the sort's reason above:
            // measured the long way, every chunk over the date line was a lap
            // off and pruned the tick it was sent.
            let wrap = ctx.world.wrap();
            // Requests for terrain the player has walked away from.
            // Dropped rather than served: the client stopped wanting
            // them the moment they left its own radius, and a pump that
            // kept a walking player's whole trail on its list would
            // spend every tick sending chunks nobody is going to draw.
            // ...and taken off the generators' queue, or a teleported
            // player waits behind the chunks of where they were
            // (`ChunkService::forget`).
            waiting.retain(|pos| {
                let wanted = wrap.chunk_distance(player_chunk, *pos) <= keep;
                if !wanted {
                    ctx.chunks.forget(*pos);
                }
                wanted
            });
            let stale: Vec<ChunkPos> = {
                let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
                state
                    .loaded_chunks
                    .iter()
                    .filter(|pos| wrap.chunk_distance(player_chunk, **pos) > keep)
                    .copied()
                    .collect()
            };
            if !stale.is_empty() {
                let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
                for pos in &stale {
                    state.loaded_chunks.remove(pos);
                }
                drop(state);
                for pos in stale {
                    ctx.registry.unsubscribe(handle.id, pos);
                }
            }
        }
    }
}

/// A direction off the wire that is a direction: finite, and not nought.
/// Anything else is a blow sent without a look -- which lands where a roll
/// puts it, as every blow did before there was a look to send.
fn finite(aim: [f32; 3]) -> Option<[f32; 3]> {
    let length = (aim[0] * aim[0] + aim[1] * aim[1] + aim[2] * aim[2]).sqrt();
    (length.is_finite() && length > 1e-4).then_some(aim)
}
