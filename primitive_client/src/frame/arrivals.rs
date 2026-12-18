//! What the server says, applied: `drain_network` and everything a
//! message can turn into on this side -- a block changed, a chunk
//! arrived, a sound, a burst of particles, a door swinging, ice cracking.
//!
//! Arrivals are drained once a frame, at the top, so everything after
//! reads one consistent world; and a computer that slept is noticed
//! here (`hold_the_world`), because the first thing it does on waking is
//! read a socket that has been dead for an hour.

use crate::*;

/// **A sheet of ice gave way at `at`**: the glass breaking, in the bank's
/// own words (`audio::Material::Glass` is what ice already was). One function
/// for the game's `drain_network` and the scenario's mirror of it, which is
/// how a scenario can say the crack was heard.
pub(crate) fn ice_cracked(audio: &audio::Audio, at: &(f64, f64, f64)) {
    audio.play_at(
        audio::Sfx::Material(audio::Impact::Break, audio::Material::Glass),
        glam::DVec3::new(at.0, at.1, at.2),
        1.0,
        1.0,
    );
}

/// A world frame this far behind the last one was not a slow frame: the
/// game was not running -- minimised, backgrounded, asleep.
pub(crate) const GAME_WAS_NOT_RUNNING: Duration = Duration::from_secs(2);

/// How soon after waking a lost session is joined again by itself. Long
/// enough for the server's kick to arrive and be read; short enough that
/// a session lost for some other reason later is not.
pub(crate) const WOKE_RECONNECT_WINDOW: Duration = Duration::from_secs(15);

/// Holds the embedded server still while the world frame is not running,
/// and lets it go when it is.
///
/// **The frame is the only thing that answers the server**: it drains the
/// socket, answers the keepalive and sends where the player is. A frame
/// that is not running -- no surface on a backgrounded activity, a
/// minimised window whose swapchain will not hand out an image, a window
/// the platform has stopped asking to redraw -- is a client the server
/// times out after `client_timeout_secs`, and that was the failure screen
/// the player came back to. In singleplayer that server is ours, so it is
/// told to wait (`Server::set_paused`) rather than the frame being taught
/// to half-run without a picture.
///
/// Rejected: draining the socket from the idle loop. It would keep a
/// remote session alive through a minimised window, but it is a second
/// copy of the frame's forty-argument `drain_network` call that has to be
/// kept in step with the first, and on Android it would still not run --
/// the loop blocks without a surface, deliberately. A remote session that
/// does time out is joined again on waking instead (`WOKE_RECONNECT_WINDOW`).
///
/// Half a second before holding, so that one refused image (a resize, a
/// monitor change) does not stop the world's clock for a frame.
pub(crate) fn hold_the_world(local_server: Option<&primitive_server::Server>, since_last_frame: Duration) {
    let Some(server) = local_server else { return };
    let hold = since_last_frame > Duration::from_millis(500);
    if server.is_paused() != hold {
        server.set_paused(hold);
    }
}

/// **Every argument is a piece of the frame's own state**, and that is
/// why there are so many of them.
///
/// This is the seam between the socket and the game: a message arrives
/// and lands in the chunk map, the light map, the inventory, the death
/// screen, the chat, the player's body. Naming them one by one is what
/// makes the borrow checker prove, at the call site, that the frame is
/// not handing the same thing to two places at once.
///
/// Bundling them into a `struct Frame<'a>` was tried and reverted: it
/// moves the same fields behind one more name, the borrows become
/// whole-struct rather than per-field, and the loop that owns them then
/// cannot touch any of them while this runs. That is a real loss of
/// checking in exchange for a shorter signature.
#[allow(clippy::too_many_arguments)]
pub(crate) fn drain_network(
    net: &mut network::NetworkHandle,
    chunks: &mut ChunkManager,
    light: &mut LightMap,
    sky: &mut Sky,
    my_id: PlayerId,
    player: &mut Player,
    remote_players: &mut RemotePlayers,
    entities: &mut entities::Entities,
    arrivals: &mut Arrivals,
    urgent: &mut VecDeque<ChunkPos>,
    dirty_set: &mut MeshQueueSet,
    versions: &mut HashMap<ChunkPos, u64>,
    debug_stats: &mut DebugStats,
    // Set when the session has ended, and why. The caller tears it down
    // and shows this on the menu.
    disconnected: &mut Option<String>,
    inventory: &mut Inventory,
    // Needed here so a snapshot can cancel a pick-up it invalidates --
    // see `InventoryScreen::sync`.
    inventory_screen: &mut inventory_screen::InventoryScreen,
    mining: &mut mining::Mining,
    // Chips fly off a block the moment the server says it is gone.
    particles: &mut engine::particles::Particles,
    health: &mut f32,
    max_health: &mut f32,
    recent_health: &mut f32,
    // How much air is left, 0..1. Only ever below 1 under water.
    breath: &mut f32,
    // How thick the smoke is where the eyes are, 0..1.
    smoke: &mut f32,
    // How full the player is, 0..1.
    nourishment: &mut f32,
    // How warm and how watered. See the declaration in `run`.
    body: &mut ui::hud::BodyGauges,
    // Whether the player is asleep, and the dark that follows it.
    // Server-owned: while they are, the client stops simulating the body
    // at all, because the server has stopped listening to it. See
    // `ServerMessage::Asleep`.
    sleep: &mut logic::posture::Sleep,
    // Sitting, lying or standing, as the server last said. See
    // `ServerMessage::Posture` and `logic::posture`.
    resting: &mut logic::posture::Resting,
    // What the player has on.
    equipment: &mut primitive_shared::inventory::Equipment,
    // What the sky is doing, for the renderer and the debug panel.
    weather: &mut primitive_shared::weather::Weather,
    shake: &mut shake::Shake,
    stamina: &mut stamina::Stamina,
    // Set while the player is dead, and what killed them.
    death: &mut death::DeathScreen,
    // The chest the player has open, and what is in it.
    chest_screen: &mut chest_screen::ChestScreen,
    // The anvil or wheel the player has open, and the run on it.
    station_screen: &mut station_screen::StationScreen,
    // The last thing the server refused, for the HUD to show.
    notice: &mut Option<(String, Instant)>,
    // The interface language, for the lines this loop writes into
    // `notice` itself rather than passing on from the server -- the heat
    // warnings (`hud::heat_notice`).
    language: ui::lang::Language,
    // Everything anyone said, including the server.
    chat: &mut chat::Chat,
    // Whether the ground under the player exists yet. Cleared by every
    // teleport, and that is not housekeeping -- see `respawn_gate`.
    world_ready: &mut bool,
    // A block coming apart makes a noise as well as chips, and the
    // messages carrying damage, death and chat are where those are
    // heard.
    audio: &Audio,
    soundscape: &mut Soundscape,
    // Where the extensions list lands. The menu is the only thing that
    // reads it, and it arrives here because this is where every other
    // answer from the server does.
    menu: &mut ui::menu::Menu,
    // What the map and the recipe book are drawn from: the server's word
    // on what was held and where the bags are, and every edit, which
    // may have changed what the top of a column is.
    journal: &mut ui::journal::Journal,
    // The line in the water, as the server last described it. See
    // `ServerMessage::Line` and `logic::fishing`.
    fishing_float: &mut Option<logic::fishing::Float>,
    // The shield and the bow: a blow taken, a flinch seen, an arrow heard.
    arms: &mut logic::arms::Arms,
    // The world's climate, for the colour of a felled crown as it falls
    // (`mesh::tint_in_the_world`).
    worldgen: &primitive_shared::worldgen::WorldGen,
) {
    use tokio::sync::mpsc::error::TryRecvError;

    // **The logs of a tree whose fall is over**, held back while it was in
    // the air (`tree_fall`), are written first: on the frame the picture has
    // them down.
    for change in entities.falls.release(Instant::now()) {
        let at = (change.global_x, change.global_y, change.global_z);
        game::block_changed(at, chunks.block_at(at.0, at.1, at.2), change.block_id);
        journal.explored.note_edit(change.global_x, change.global_z);
        apply_change(chunks, light, arrivals, urgent, dirty_set, versions, change);
        let pos = ChunkPos::from_global(change.global_x, change.global_z).0;
        entities.falls.note_written(&change, versions.get(&pos).copied().unwrap_or(0));
    }

    loop {
        let msg = match net.to_game.try_recv() {
            // Just queue it. Integrating a chunk means lighting it,
            // which is far too expensive to do for every chunk that
            // happens to be sitting in the socket buffer this frame.
            // It is already packed -- see `network::Incoming`.
            Ok(network::Incoming::Chunk(mut chunk)) => {
                debug_stats.network_messages_in_this_second += 1;
                // On a planet, the copy of the chunk beside the player: the
                // server names it in its own range, and a player who walked
                // over the date line asked for it a lap on. See
                // `primitive_shared::wrap`.
                let near = (player.position.x.floor() as i32).div_euclid(primitive_shared::types::CHUNK_SIZE_X as i32);
                chunk.pos.x = net.wrap.near_chunk(chunk.pos.x, primitive_shared::wrap::Row::chunk(chunk.pos.z), near);
                // Mark it satisfied immediately, or the retry logic will
                // keep asking for a chunk that's already in the queue.
                chunks.note_arrival(chunk.pos);
                arrivals.push(*chunk);
                continue;
            }
            // ...and every position in a message, for the chunk's reason,
            // before anything reads it.
            Ok(network::Incoming::Message(mut msg)) => {
                msg.unwrap_near(net.wrap, player.position.x);
                msg
            }
            Err(TryRecvError::Empty) => break,
            // The socket task is gone: the server closed the connection
            // or the network dropped. Without this the client sat in a
            // frozen world forever, with no chunks and no explanation.
            Err(TryRecvError::Disconnected) => {
                if disconnected.is_none() {
                    *disconnected = Some("connection lost".to_string());
                }
                break;
            }
        };
        debug_stats.network_messages_in_this_second += 1;
        // **The arms' three, read by the arms**: what a blow did to this
        // body, who near flinched, what an arrow went into. See
        // `logic::arms::Arms::told`.
        // ...and a flinch is somebody's body: the figure or the animal jerks
        // the struck part away.
        if let ServerMessage::Flinch { player, entity, part, blocked } = msg {
            let part = primitive_shared::injury::Part::from_index(usize::from(part)).unwrap_or(primitive_shared::injury::Part::Torso);
            if let Some(id) = player.filter(|&id| id != my_id) {
                remote_players.flinch(id, part, blocked);
            }
            if let Some(id) = entity {
                entities.flinch(id, part);
            }
        }
        if arms.told(&msg, Instant::now()) {
            continue;
        }
        match msg {
            // The network thread turns every one of these into
            // `Incoming::Chunk` before it gets here. Handled rather than
            // left to a catch-all, so a chunk that ever does arrive this
            // way is packed and kept instead of silently becoming a hole.
            ServerMessage::ChunkData(chunk) => {
                chunks.note_arrival(chunk.pos);
                arrivals.push(primitive_shared::packed::PackedChunk::pack(&chunk));
            }

            ServerMessage::TreeFall(fall) => {
                // Heard before the cells it clears (`fell_tree`), so the
                // world still holds the tree that stood: its pieces fall
                // joined as they were (`tree_fall`).
                entities.falls.start(
                    *fall,
                    Instant::now(),
                    |block, cell| engine::mesh::tint_in_the_world(worldgen, block, cell),
                    |(x, y, z)| chunks.block_at(x, y, z),
                );
            }

            // A felled tree's log, come before the picture of the fall has it
            // down: kept until it does (`tree_fall`).
            ServerMessage::BlockUpdate(change) if entities.falls.hold(&change, Instant::now()) => {}

            ServerMessage::BlockUpdate(change) => {
                mining.confirm_placement(&change, Instant::now());
                let at = (change.global_x, change.global_y, change.global_z);
                let turf = turf_under_my_break(chunks, &change, game::is_my_break(at));
                game::block_changed(at, chunks.block_at(at.0, at.1, at.2), change.block_id);
                burst_for(particles, chunks, &change);
                sound_for(audio, soundscape, chunks, &change);
                entities.on_block_placed(
                    change.global_x,
                    change.global_y,
                    change.global_z,
                    change.block_id,
                );
                journal.explored.note_edit(change.global_x, change.global_z);
                apply_change(chunks, light, arrivals, urgent, dirty_set, versions, change);
                let pos = ChunkPos::from_global(change.global_x, change.global_z).0;
                entities.falls.note_written(&change, versions.get(&pos).copied().unwrap_or(0));
                if let Some(turf) = turf {
                    apply_change(chunks, light, arrivals, urgent, dirty_set, versions, turf);
                }
            }

            ServerMessage::BlockUpdates(changes) => {
                for change in changes {
                    if entities.falls.hold(&change, Instant::now()) {
                        continue;
                    }
                    mining.confirm_placement(&change, Instant::now());
                    let at = (change.global_x, change.global_y, change.global_z);
                    let turf = turf_under_my_break(chunks, &change, game::is_my_break(at));
                    game::block_changed(at, chunks.block_at(at.0, at.1, at.2), change.block_id);
                    burst_for(particles, chunks, &change);
                    sound_for(audio, soundscape, chunks, &change);
                    entities.on_block_placed(
                        change.global_x,
                        change.global_y,
                        change.global_z,
                        change.block_id,
                    );
                    journal.explored.note_edit(change.global_x, change.global_z);
                    apply_change(chunks, light, arrivals, urgent, dirty_set, versions, change);
                    let pos = ChunkPos::from_global(change.global_x, change.global_z).0;
                    entities.falls.note_written(&change, versions.get(&pos).copied().unwrap_or(0));
                    if let Some(turf) = turf {
                        apply_change(chunks, light, arrivals, urgent, dirty_set, versions, turf);
                    }
                }
            }

            // The tick, not the clock: see `RemotePlayers::apply_snapshot`.
            ServerMessage::Snapshot { tick, states } => {
                remote_players.apply_snapshot(tick, &states, Some(my_id));
            }

            // What everybody else is told about this player: the body under
            // the eye is dressed from it (`logic::own_body`).
            ServerMessage::YourFigure(state) => remote_players.set_own_state(state),

            ServerMessage::Entities { tick, states } => {
                // The horse under this client, as the server has it: what the
                // prediction is eased toward (`Horseback::server_saw`).
                let tick_seconds = entities.tick_duration().as_secs_f32();
                if let Some(riding) = entities.horseback.as_mut() {
                    riding.server_saw(tick, tick_seconds, &states);
                }
                // The tick, not the clock: see `Entities::apply_snapshot`
                // for why measuring the gap between arrivals made
                // animals spin.
                entities.apply_snapshot(tick, &states);
            }

            ServerMessage::PlayerJoined { id, username } => {
                chat.note(&format!("{username} joined"), Instant::now());
                if id != my_id {
                    println!("[chat] {username} joined");
                    // Tab finishes the names of who is here.
                    chat.know_name(&username);
                    remote_players.on_join(id, username);
                }
            }

            // Already here when this client came: a name, and no "joined".
            ServerMessage::PlayerPresent { id, username } => {
                if id != my_id {
                    chat.know_name(&username);
                    remote_players.on_join(id, username);
                }
            }

            ServerMessage::PlayerLeft { id } => {
                if let Some(name) = remote_players.name_of(id) {
                    println!("[chat] {name} left");
                    chat.note(&format!("{name} left"), Instant::now());
                    chat.forget_name(name);
                }
                remote_players.remove(id);
            }

            ServerMessage::Chat { from, username, text } => {
                println!("[chat] <{username}> {text}");
                // **The give menu's own answer, taken out before the log
                // sees it.** A command sent from a screen is answered the
                // way a typed one is -- there is no protocol message for
                // it -- and the answer belongs on that screen: a player
                // who is not an operator has to be told *there*, or the
                // menu reads as broken. Letting it through as well would
                // put refusals back in the chat log, which is exactly
                // what "Отказы больше не пишутся в чат" took out. Only
                // ever true while the menu is waiting for one, so a
                // typed `/time` still answers into the log.
                // `continue` and not `return`: this is one message of a
                // drain, and leaving early would drop everything still
                // queued behind it.
                if from.is_none() && journal.take_server_note(&text) {
                    continue;
                }
                audio.play(audio::Sfx::Message);
                match from {
                    // By id and not by name: two players may be called
                    // the same thing on a server that allows it, and a
                    // log that highlighted by name would show one of
                    // them the other's lines as their own.
                    Some(id) => chat.said(&username, id == my_id, &text, Instant::now()),
                    // `from: None` is the server speaking in its own
                    // name -- command replies, deaths, join and leave
                    // notices.
                    None => chat.note(&text, Instant::now()),
                }
            }

            ServerMessage::Extensions(list) => {
                // Straight onto the menu, which is the only thing that
                // reads it. Arrives unsolicited only in the sense that
                // the player asked a few frames ago -- see
                // `Action::OpenExtensions`.
                println!("[extensions] {} loaded", list.items.len());
                menu.set_extensions(list);
            }

            ServerMessage::Discovered { kinds } => {
                // Repaired on the way in: a list off a socket is a claim.
                let known = primitive_shared::discovery::Discovered::from_kinds(kinds);
                // ...and the pack's making page, whose grid shows what this
                // player knows how to make (`InventoryScreen::set_known`).
                inventory_screen.set_known(known.clone());
                journal.set_discovered(known);
            }

            ServerMessage::Landmarks { spawn, bags } => {
                journal.landmarks = logic::map::Landmarks {
                    spawn: Some(spawn),
                    bags,
                };
            }

            // **Where this player has walked with a map on them**, and
            // what they wrote down. The server's answer and the only one:
            // nothing on this side ever adds a cell. See `logic::map`.
            ServerMessage::Trail { cells, marks, whole } => {
                journal.explored.trail_arrived(cells, marks, whole);
            }

            ServerMessage::TimeSync { time_of_day, world_days, jumps, .. } => {
                sky.on_server_sync(time_of_day, world_days, jumps);
            }

            ServerMessage::Flight { enabled, speed } => {
                // Only ever obeyed, never decided. See
                // `Player::flying` and the protocol note on this
                // message. Printed rather than shown on the HUD:
                // whatever granted it has a player to talk to and will
                // have said so in its own words.
                if enabled != player.flying {
                    println!(
                        "[flight] {}",
                        if enabled { "granted" } else { "withdrawn" }
                    );
                }
                player.set_flying(enabled, speed);
            }

            ServerMessage::PositionCorrection { x, y, z, reason } => {
                // The server is authoritative: snap, don't argue.
                //
                // ...but say so. Being moved somewhere you did not ask to
                // go is the most alarming thing that can happen to a
                // player, and the reason was going to stderr -- a console
                // nobody running the game has open. "It teleports me at
                // walls" is a bug report that could have been "it says
                // *sustained speed above 12 b/s* when I hit a wall",
                // which is the same sentence with the answer in it.
                eprintln!("[anticheat] position corrected: {reason}");
                *notice = Some((format!("moved back: {reason}"), Instant::now()));
                player.teleport(glam::DVec3::new(x, y, z));
                respawn_gate(chunks, x, z, world_ready);
                debug_stats.corrections_received += 1;
            }

            ServerMessage::Ping { nonce } => {
                net.send(ClientMessage::Pong { nonce });
                debug_stats.network_messages_out_this_second += 1;
            }

            // Something taken up off the ground, by this player or one near:
            // the hand and the thing, where it lay. See `frame::arms::picked_up`.
            ServerMessage::PickedUp { block, at, .. } => {
                frame::arms::picked_up(audio, block, glam::DVec3::new(at.0, at.1, at.2));
            }

            // Somebody whistled -- or this player did, and hears it: the
            // sound where it came from, and the mark at the edge
            // (`ui::whistle`).
            ServerMessage::Whistled { by, at } => {
                remote_players.whistles.hear(audio, by, glam::DVec3::new(at.0, at.1, at.2), my_id);
            }

            // A stroke of a pestle counted, here or at a bowl nearby: the
            // pestle goes round and the bowl's contents with it
            // (`logic::mortar`).
            ServerMessage::Pounded { at, done, of } => {
                chunks.mortars.heard(at, done, of);
            }
            // How far each side of a roast is (`logic::spit`).
            ServerMessage::Roasting { at, sides } => {
                chunks.spits.heard(at, sides);
            }

            ServerMessage::InventoryState { inventory: mut state } => {
                // Repaired before it is trusted: slot counts and stack
                // limits change between versions, and this arrived over
                // a wire.
                state.sanitize();
                // **No sound for the pack growing.** It used to play the
                // pick-up whenever the pack had more in it with the screens
                // shut, which could only be something walked over. Nothing
                // is walked up now; a thing taken up is said by the server,
                // where it lay (`ServerMessage::PickedUp`), and a pack that
                // grows for any other reason -- a fish off the line, a
                // trade -- has a sound of its own.
                *inventory = state;
                // A pick-up in progress is only a slot index, and this
                // may have just changed what is in it.
                inventory_screen.sync(inventory);
                chest_screen.sync_with(inventory);
                // ...and whether there is a map in the bag, which is the
                // whole of whether the map page exists. Read off the
                // server's copy of the pack, here, because this is the one
                // message every change to it arrives by -- a hide dropped,
                // traded, burnt or lost with a body all come through here.
                journal.set_carries_map(primitive_shared::trail::carries_map(inventory));
            }

            // ---- the anvil and the potter's wheel ----
            //
            // Three answers and no state: the screen is a bar and a list, and
            // everything that is *true* -- what the run cost, what it made,
            // how it went -- lives on the server and arrives as the pack.
            ServerMessage::StationOpen { game, tolerance } => {
                // **On the answer, not on the click** -- the chest's own
                // rule, and for the chest's reason: the server decides
                // whether there is a hammer in the hand, and a sound
                // played when the player clicked would be a workshop
                // opening for somebody it then refused.
                audio.play(audio::Sfx::StationOpen);
                station_screen.show(game, tolerance);
            }
            ServerMessage::StationBegun { seed } => {
                station_screen.begun(seed);
            }
            ServerMessage::StationResult { verdict, made } => {
                station_screen.finished(verdict, made);
            }

            // ---- the hide on its frame ----
            //
            // The station's three answers, for a piece worked by hand: the
            // seed it is laid out from, a blow that stopped it, and what it
            // came to. The skin on the frame and the pack follow in their own
            // messages, as a run's nails do.
            ServerMessage::WorkOpen { work: _, seed, skin, slip } => {
                audio.play(audio::Sfx::StationOpen);
                station_screen.show_work(seed, skin, slip);
            }
            ServerMessage::WorkInterrupted => {
                // Handed in at once: the server stopped counting at the
                // blow, and every frame waited is a stroke it will drop.
                if let Some(intent) = station_screen.work_knocked_off() {
                    crate::send_station_intent(intent, station_screen, net, debug_stats, audio);
                }
            }
            ServerMessage::WorkEnded { ending } => {
                station_screen.work_judged(ending);
            }

            // ---- the line in the water ----
            //
            // **The float is the server's**, phase and all: the bite is a
            // moment the player has a second and a half to answer, and a
            // client that worked it out for itself would be answering its
            // own guess. What this side keeps is how it is *drawn* -- the
            // bob, the tremble, the splash -- see `logic::fishing`, whose
            // `told` is also what a scenario hears.
            ServerMessage::Line {
                float,
                phase,
                strain,
                liveliness,
                run,
            } => {
                let fish_now = inventory.count(primitive_shared::types::BLOCK_RAW_FISH);
                let rod_slot = || {
                    (0..primitive_shared::inventory::HOTBAR_SLOTS)
                        .find(|&slot| {
                            inventory.block_in(slot).map(primitive_shared::types::block_kind)
                                == Some(primitive_shared::types::BLOCK_FISHING_ROD)
                        })
                        .unwrap_or(0)
                };
                let said = |msg| Some((language.text(msg).to_string(), Instant::now()));
                match logic::fishing::told(fishing_float, float, phase, strain, liveliness, run, fish_now, rod_slot) {
                    logic::fishing::Told::Nothing => {}
                    logic::fishing::Told::Landed(gone) => {
                        let at = gone.position(|x, y, z| chunks.block_at(x, y, z));
                        let at = glam::Vec3::new(at.0, at.1, at.2);
                        particles.catch_splash(at);
                        audio.play(audio::Sfx::Splash);
                    }
                    logic::fishing::Told::Parted(_) => *notice = said(ui::lang::Msg::FishingLineGone),
                    logic::fishing::Told::BaitEaten => *notice = said(ui::lang::Msg::FishingBaitTaken),
                }
            }

            // **A fish broke the surface** somewhere this player can see:
            // a ring, or a fish in the air and the splash it falls back
            // into, and the small sound of either where it happened. See
            // `ServerMessage::FishRise` for why this is the server's to say.
            ServerMessage::FishRise { x, y, z, leap } => {
                let at = glam::Vec3::new(x, y, z);
                if leap {
                    particles.leap(at);
                    audio.play_at(audio::Sfx::Splash, at.as_dvec3(), 0.35, 1.3);
                } else {
                    particles.rise_ring(at);
                    audio.play_at(audio::Sfx::FloatPlop, at.as_dvec3(), 0.3, 0.8);
                }
            }

            ServerMessage::ChestState {
                global_x,
                global_y,
                global_z,
                inventory: mut contents,
                kind,
                hearth,
                rack,
            } => {
                contents.sanitize();
                // Not for a container the player shut and has not asked
                // for since: an update already in the socket when they
                // pressed Escape is not an answer. See
                // `ChestScreen::dismissed`.
                if !chest_screen.wants_state_for((global_x, global_y, global_z)) {
                    continue;
                }
                // The answer to "open that chest" is also what opens the
                // screen: showing an empty one for a round trip would be
                // showing something a player will act on.
                // The block is passed along so the screen can call itself
                // a backpack rather than a chest -- the message says
                // where, and only the world says what.
                chest_screen.show(
                    (global_x, global_y, global_z),
                    contents,
                    // A horse's bags are not in a cell: the screen is told
                    // what it is by the kind, which is all there is to say.
                    if kind == primitive_shared::protocol::ContainerKind::Saddlebags {
                        Some(primitive_shared::types::BLOCK_SADDLEBAGS)
                    } else {
                        chunks.block_at(global_x, global_y, global_z)
                    },
                    kind,
                    hearth,
                    rack,
                );
                chest_screen.sync_with(inventory);
            }

            ServerMessage::ChestClosed => {
                // Broken, or walked away from. Either way there is
                // nothing to look at any more.
                chest_screen.close();
            }

            // A refusal or a piece of news as a code (`notice`), said in the
            // player's language where every refusal lands. A refusal also
            // ends a station run, as the `Error` arm's does: the server ended
            // it when it refused.
            ServerMessage::Notice { what } => {
                if !what.is_news() {
                    station_screen.run_refused();
                }
                *notice = Some((language.text(ui::lang::Msg::Notice(what)).to_string(), Instant::now()));
            }

            // The same, with the numbers it counts. A pit's progress goes to
            // the log, where it always went; a refusal to the banner, where
            // every refusal goes. See `ServerMessage::Said`.
            ServerMessage::Said { said, to_log } => {
                let text = ui::lang::said(language, &said);
                if to_log {
                    chat.note(&text, Instant::now());
                } else {
                    if !said.what.is_news() {
                        station_screen.run_refused();
                    }
                    *notice = Some((text, Instant::now()));
                }
            }

            ServerMessage::Breath { fraction } => {
                *breath = fraction.clamp(0.0, 1.0);
            }

            ServerMessage::Smoke { thickness } => {
                *smoke = if thickness.is_finite() { thickness.clamp(0.0, 1.0) } else { 0.0 };
                body.smoke = *smoke;
            }

            // The place, for the health page. Cleaned like everything off a
            // socket: a NaN would print in the middle of a page of numbers.
            ServerMessage::Shelter { reading } => {
                let clean = |v: f32, fallback: f32| if v.is_finite() { v } else { fallback };
                body.shelter = primitive_shared::shelter::Reading {
                    air_c: clean(reading.air_c, primitive_shared::body::NEUTRAL_C).clamp(-80.0, 80.0),
                    draught: clean(reading.draught, 0.0).clamp(0.0, 1.0),
                    keeps_out: clean(reading.keeps_out, 0.0).clamp(0.0, 1.0),
                    ..reading
                };
            }

            // A fish on the bank, by name, in the player's words. The splash
            // and the count in the pack are the `Line` message's; this is only
            // the telling. See `ServerMessage::Caught`.
            ServerMessage::Caught { species, size } => {
                // The size as the label in front of the name, never as an
                // adjective on it: see `Msg::FishingCaughtBig`.
                let label = match primitive_shared::fishing::Size::of_code(size) {
                    primitive_shared::fishing::Size::Small => ui::lang::Msg::FishingCaughtSmall,
                    primitive_shared::fishing::Size::Middling => ui::lang::Msg::FishingCaught,
                    primitive_shared::fishing::Size::Big => ui::lang::Msg::FishingCaughtBig,
                };
                *notice = Some((
                    format!("{}: {}", language.text(label), ui::names::animal(species, language)),
                    Instant::now(),
                ));
            }

            // **A sheet of ice gave way**: the glass breaking, where it was.
            // The block change that comes with it is silent on purpose
            // (`on_block_change`), because a thaw writes the same one.
            ServerMessage::IceCracked { at } => ice_cracked(audio, &at),
            // Somebody -- this player, another, or an animal at the
            // palisade -- run onto sharpened stakes. Placed, even for the
            // victim: at their own knee it is as good as in their head, and
            // one path means a player cannot hear it where nobody else does.
            // The blow itself is still `Hurt`, off `Health`; this is what the
            // blow was.
            ServerMessage::Staked { at } => {
                audio.play_at(audio::Sfx::Staked, glam::DVec3::new(at.0, at.1, at.2), 0.9, 1.0);
            }

            // Read by the arms above, and never reaching here.
            ServerMessage::Struck { .. }
            | ServerMessage::Flinch { .. }
            | ServerMessage::ArrowStruck { .. }
            | ServerMessage::Exerted { .. } => {}

            // A rack refused something because it is the other rack's work.
            // Said here, in the player's language, where every refusal
            // lands (the banner the `Error` arm writes).
            ServerMessage::Held { at, reach, freed } => {
                told_held(player, language, notice, at, reach, freed);
            }

            ServerMessage::RackRefused { rack } => {
                let line = match rack {
                    primitive_shared::rack::Trade::Larder => ui::lang::Msg::LarderRefusesSkins,
                    primitive_shared::rack::Trade::Skins => ui::lang::Msg::FrameRefusesFood,
                };
                *notice = Some((language.text(line).to_string(), Instant::now()));
            }

            ServerMessage::ChestLid { x, y, z, open } => {
                // The lid changes hands between the mesh and the frame here
                // and nowhere else (`ChunkManager::note_chest_lid`), so the
                // chunk is meshed again on exactly the frames it does --
                // urgently, because it is a chest somebody is standing at
                // and the lid does not start to swing until that mesh lands
                // (`ChunkManager::note_meshed_lids`).
                if chunks.note_chest_lid((x, y, z), open) {
                    let pos = ChunkPos::from_world(x, z);
                    bump_version(versions, pos);
                    mark_urgent(urgent, dirty_set, pos);
                }
                // ...and it is heard where it is. **Not by whoever opened
                // it**: their own screen plays the same sound as it opens
                // (`chest_was_open`), and playing it here as well is the
                // chest that creaks twice.
                if chest_screen.at() != Some((x, y, z)) {
                    let sfx = if open { audio::Sfx::ChestOpen } else { audio::Sfx::ChestClose };
                    audio.play_at_block(sfx, (x, y, z), 0.9, 1.0);
                }
            }

            ServerMessage::SetDownItem { x, y, z, item } => {
                // What lies in a cell a hand set something down in. Drawn by
                // the frame, not the mesher (`entities::build_set_down_into`),
                // so there is no chunk to mesh again.
                chunks.note_set_down((x, y, z), item);
            }

            // The water a chunk's holders hold (`primitive_shared::held`): kept
            // beside the chunk, and the chunk meshed again for it.
            ServerMessage::HeldWater { chunk, cells, whole } => {
                chunks.apply_held(chunk, &cells, whole);
                bump_version(versions, chunk);
                mark_urgent(urgent, dirty_set, chunk);
            }

            ServerMessage::PitPottery { x, y, z, pieces } => {
                // What is in a pit kiln, for the mesher to draw each piece as
                // itself -- see `ChunkManager::pit_pottery`. The chunk is
                // meshed again, urgently: it is a pit somebody is standing
                // over, putting things in.
                chunks.note_pit_pottery((x, y, z), pieces);
                let pos = ChunkPos::from_world(x, z);
                bump_version(versions, pos);
                mark_urgent(urgent, dirty_set, pos);
            }

            ServerMessage::Nourishment { fraction } => {
                *nourishment = fraction.clamp(0.0, 1.0);
            }

            ServerMessage::Body {
                temperature_c,
                comfort,
                hydration,
                fatigue,
                recovery,
                wetness,
                grime,
                diet_groups,
            } => {
                // Comfort itself is never sent; what it is worth to the
                // breath is, because stamina is predicted here.
                stamina.set_recovery(recovery);
                // ...and the same number is kept for the health page,
                // which shows comfort as this multiplier rather than as a
                // hidden score. Clamped like everything else off a
                // socket: a NaN would print as "NaN" in the middle of a
                // page of numbers.
                let clean = |v: f32, fallback: f32| if v.is_finite() { v } else { fallback };
                body.recovery = clean(recovery, 1.0).clamp(0.0, 4.0);
                body.wetness = clean(wetness, 0.0).clamp(0.0, 1.0);
                body.grime = clean(grime, 0.0).clamp(0.0, 1.0);
                body.diet_groups = diet_groups.min(4);
                // Sanitised on the way in like everything else off a
                // socket: a NaN here would put a gauge at an
                // unpredictable width and, worse, would compare false
                // against every threshold.
                body.temperature_c = if temperature_c.is_finite() {
                    temperature_c
                } else {
                    primitive_shared::body::NEUTRAL_C
                };
                // Said on the crossing, from the server's own band, so the
                // words and the gauge cannot disagree about when it
                // happened. See `hud::heat_notice` for which crossings
                // speak and `hud::heat_notice_allowed` for why a body
                // sitting on a line does not make the strip chatter.
                if let Some(line) = ui::hud::heat_notice(body.comfort, comfort) {
                    let now = Instant::now();
                    if ui::hud::heat_notice_allowed(line, notice.as_ref(), language, now) {
                        notice.replace((language.text(line).to_string(), now));
                    }
                }
                body.comfort = comfort;
                body.hydration = if hydration.is_finite() {
                    hydration.clamp(0.0, 1.0)
                } else {
                    1.0
                };
                body.fatigue = if fatigue.is_finite() {
                    fatigue.clamp(0.0, 1.0)
                } else {
                    0.0
                };
            }

            // **Every wound, whole, and a limp is predicted from it.** The
            // client applies a broken leg's pace, a broken arm's slower dig
            // and the lost sprint itself (see the `speed_scale` and the
            // mining step), because a server that refused the difference
            // would drag a limping player back twenty times a second. The
            // same value is what the mannequin in the pack is drawn from.
            //
            // Said on the change, in the player's language, from
            // `mannequin::notice` -- which used to be two hard-coded English
            // lines about a leg, one of them telling a player with a broken
            // leg to "get home and sleep", advice this change made wrong.
            ServerMessage::Injuries { mut injuries } => {
                // Off a socket, so repaired before anything reads it.
                injuries.sanitize();
                if let Some(line) = ui::mannequin::notice(&body.injuries, &injuries) {
                    notice.replace((language.text(line).to_string(), Instant::now()));
                }
                body.injuries = injuries;
            }

            // **Asleep, and the client stops predicting.** The server
            // ignores a sleeper's transforms, so a client that went on
            // walking the body would send positions nobody reads and
            // draw a player who is not where the world says they are.
            // **Sat down, lay down or got up**, and where the body was put
            // to do it. Not a correction -- see the message -- so no notice
            // about being moved: the camera coming down onto the stool is
            // the notice.
            // **The oars, taken or let go.** What turns the movement keys into
            // strokes, and starts or stops predicting the raft (see
            // `Entities::steer`). The `Posture` beside it moves the body.
            ServerMessage::Oars { raft } => {
                entities.steer(raft);
            }
            // **On a horse or off it**, and what it has in it. The first names
            // the horse and starts the prediction where the server has it; the
            // ones after it, twice a second, only correct the wind
            // (`Horseback::told`). The `Posture` beside the first has already
            // put the body on the saddle.
            ServerMessage::Mounted { horse, at, yaw, wind, fettle } => match horse {
                Some(id) => match entities.horseback.as_mut().filter(|h| h.horse == id) {
                    Some(riding) => riding.told(wind, fettle),
                    None => {
                        // **A horse takes a rider with a snort**: the one
                        // moment a player is sure to be standing beside
                        // one, and the sound a horse makes of a weight
                        // settling on its back. Heard by nobody else, who
                        // has only the animal's calm voice to go on.
                        if let Some(snort) = audio::bank::voice_of(primitive_shared::animals::Species::Horse, audio::bank::Cry::Idle) {
                            audio.play_at(snort, glam::DVec3::new(at.0, at.1 + 1.2, at.2), 0.6, 1.0);
                        }
                        entities.horseback = Some(logic::horseback::Horseback::new(
                            id,
                            glam::DVec3::new(at.0, at.1, at.2),
                            yaw,
                            wind,
                            fettle,
                        ));
                    }
                },
                None => {
                    entities.horseback = None;
                    entities.set_ridden(None);
                }
            },
            ServerMessage::Posture { posture, at, yaw } => {
                // The block the body was put on, for whether the seat has a
                // front to face (`Resting::from_wire`). A seat's top is the
                // body's feet, so the cell is the one a hair below them.
                let seat = at.and_then(|(x, y, z)| {
                    chunks.block_at(x.floor() as i32, (y - 0.01).floor() as i32, z.floor() as i32)
                });
                *resting = logic::posture::Resting::from_wire(posture, yaw, seat);
                if let Some((x, y, z)) = at {
                    player.teleport(glam::DVec3::new(x, y, z));
                    respawn_gate(chunks, x, z, world_ready);
                }
            }

            // **Asleep or awake, and the screen follows.** This used to put
            // "asleep -- press any key to get up" and then "awake" in the
            // notice, in English, fifty milliseconds apart. The dark says the
            // first now (`ui::sleep`), in the player's language, and the
            // morning is said once the dark has lifted -- see the frame loop.
            ServerMessage::Asleep { asleep } => {
                sleep.set_asleep(asleep);
            }

            ServerMessage::EquipmentState { equipment: worn } => {
                *equipment = worn;
                // Repaired rather than trusted, on the same terms the
                // pack is: this came off a socket, and a garment filed
                // against the wrong body part would be drawn in the
                // wrong square.
                equipment.sanitize();
                // The pack screen asks it whether a worn square has two
                // layers to open into under a finger.
                inventory_screen.set_worn(equipment);
            }

            ServerMessage::WeatherSync { weather: new } => {
                *weather = new;
            }

            // Prints in the ground, a batch at a time: see `logic::tracks`.
            ServerMessage::Tracks(prints) => entities.tracks.receive(&prints, net.wrap),

            // **A bolt: the light now, the noise when it gets here.**
            // Two systems and one message, which is the whole of what
            // makes a strike read as a distance rather than as an
            // effect -- see `ServerMessage::Lightning` and
            // `lightning::THUNDER_SPEED`. What the bolt *did* to the
            // world arrives separately, as the block changes it made.
            ServerMessage::Lightning { at } => {
                sky.strike();
                soundscape.lightning(glam::DVec3::new(at.0, at.1, at.2), player.position);
            }

            // **The ground moved, or is about to**: the pebbles, the dust,
            // the rumble and the shaking, at the strength the server says
            // this player feels. What moved arrives as block changes. See
            // `logic::ground`, which the scenarios read the same arm through.
            ServerMessage::Upheaval { told } => {
                logic::ground::told(&told, player.position, shake, particles, audio);
            }

            ServerMessage::Health { current, max } => {
                *max_health = max;
                if current < *health {
                    // Took a hit. The bar keeps the old value as the
                    // ghost that drains away, and the view is kicked in
                    // proportion -- both exist so damage is noticed
                    // rather than merely recorded.
                    *recent_health = recent_health.max(*health);
                    shake.on_damage(*health - current);
                    soundscape.on_hurt(audio, *health - current);
                    game::damaged(*health - current);
                    // **No blood here any more.** This drew a burst at
                    // the chest for every drop in health -- and health
                    // also goes to illness, hunger, thirst and the cold,
                    // a crumb a tick. A raw fish was twenty bursts a
                    // second for as long as it made the player ill, which
                    // a player reported as a fountain of blood. Blood is
                    // `ServerMessage::Blood` now, sent for a blow or an
                    // open cut and for nothing else.
                } else {
                    // Healing has no ghost to leave behind.
                    *recent_health = current;
                }
                *health = current;
            }

            // A blow landed or a cut dripped, on this player or on
            // somebody near -- drawn where the server says, once, for
            // everybody. See the message for why nothing predicts it.
            ServerMessage::Blood { at, drops } => {
                particles.spray(Vec3::new(at.0 as f32, at.1 as f32, at.2 as f32), usize::from(drops));
            }

            // On the ground, or up off it. The clock is counted down here
            // from this reading (`camera.position`'s neighbour in the frame);
            // the server sends another only when something changes it.
            ServerMessage::Downed { down } => {
                // Whatever was half-mined is not half-mined any more. The
                // sound of going down is the health bar's (`on_hurt`): the
                // death's own sound is kept for the death.
                if down.is_some() {
                    mining.reset();
                }
                body.downed = down;
            }

            ServerMessage::Died { cause } => {
                // Off the ground: dead is not downed, and the screen's red
                // gives way to the death screen.
                body.downed = None;
                // Dead is not seated: the server lets go of a seat and a bed
                // at the respawn without a word, and a camera left at seat
                // height would come back into the world at the spawn point
                // looking out of the ground.
                *resting = logic::posture::Resting::Standing;
                println!("[survival] you died: {cause}");
                audio.play(audio::Sfx::Death);
                // An animal's words said again in the player's language; any
                // other cause as the server wrote it. See `names::death_cause`.
                death.open(ui::names::death_cause(&cause, language).into_owned());
                // Whatever was half-mined is not half-mined any more.
                mining.reset();
            }

            ServerMessage::Respawned { x, y, z } => {
                player.teleport(glam::DVec3::new(x, y, z));
                respawn_gate(chunks, x, z, world_ready);
                death.close();
                mining.reset();
                // Coming back winded would mean dying, respawning and
                // immediately being unable to run away from whatever it
                // was.
                stamina.reset();
                // ...and with the shield down, the string slack and the head
                // clear: a body that came back is not in the fight it left.
                arms.reset();
                // ...and coming back holding your breath would mean a
                // meter on screen saying so. The server sends the reading
                // when it changes, but an outgoing queue can drop a
                // message under load, and the one message this would
                // lose is the one that clears the bar.
                *breath = 1.0;
                // ...and whole, before the server says so. The body a
                // player comes back in has no wounds (`Vitals::respawn`),
                // and the message that says it arrives a tick later -- by
                // which time the notice would compare it with the corpse
                // and announce "the bleeding has stopped" to somebody who
                // bled to death. Cleared here, the whole body that arrives
                // is no change at all.
                body.injuries = primitive_shared::injury::Injuries::default();
                body.downed = None;
            }

            // Neither of these is a reason to close the game. They
            // used to be: being kicked from a server, or refused by one,
            // shut the whole client down with the explanation going to a
            // console nobody had open.
            ServerMessage::Kick(reason) => {
                *disconnected = Some(format!("disconnected: {reason}"));
            }

            ServerMessage::Rejected(reason) => {
                *disconnected = Some(format!("refused by the server: {reason}"));
            }

            ServerMessage::Welcome { .. } => {
                // Already consumed during the handshake; a second one is
                // a server bug, not something to act on.
            }

            // A Rust mod's own message, to whichever mod took the channel
            // (`rustmod::ClientHooks::deliver`); nothing for one nobody did.
            ServerMessage::Mod { channel, bytes } => {
                let mods = std::sync::Arc::clone(&net.mods);
                mods.deliver(&mut rustmod::Heard { player: &mut *player, net: &*net }, &channel, &bytes);
            }

            // Whether this player has the give page at all. Asked every
            // time the journal opens -- see `ask_if_operator`.
            ServerMessage::Operator { yes } => journal.set_operator(yes),
            // A server's window, in the world. Onto the menu, which draws it
            // in the server's frame and holds the world while it is up --
            // see the door block at the top of the frame.
            message @ (ServerMessage::OpenForm { .. }
            | ServerMessage::UpdateForm { .. }
            | ServerMessage::CloseForm { .. }) => menu.receive_form(&message),
            // The handshake's own messages, and a device key, belong to the
            // door (`network::connect`) and never arrive after it.
            ServerMessage::Handshake(_) | ServerMessage::DeviceKey { .. } => {}

            // On screen as well as in the log: an error the player
            // caused (nothing in hand, a recipe they cannot make) is a
            // reply to what they just did, and stderr is not where they
            // are looking.
            ServerMessage::Error(e) => {
                eprintln!("server error: {e}");
                // **On the HUD and not in the chat.** Every refusal used to
                // be written into the log as well, so an afternoon of
                // building left a column of "that does not go there" and
                // "you need a better tool for that" over whatever the other
                // players had said -- "удали эти тупые уведомления в чате о
                // том что я что то не так сделал". A refusal is about the
                // gesture just made, and the banner in front of it is where
                // that is read; a typed command's answer is a chat line from
                // the server (`run_command`) and is not this message.
                // ...and a refused run clears the bar, whatever the refusal
                // was. Every station refusal ends the run on the server
                // (`station_run`), so a client left drawing a marker would be
                // drawing a run nobody is judging any more. The words are
                // already in the notice above, which is where every other
                // refusal in the game lands.
                station_screen.run_refused();
                *notice = Some((e, Instant::now()));
            }

            ServerMessage::BodyWorn { x, y, z, worn } => {
                // What a dead player's body has on, for the figure the frame
                // draws it as. Kept whether or not the chunk has been
                // integrated yet -- see `ChunkManager::body_worn`.
                chunks.note_body_worn((x, y, z), worn);
            }
        }
    }
}

/// Applies a confirmed block change. Everything it dirties goes on the
/// **urgent** queue: a block edit is something the player is looking at
/// right now, and the sand simulation's updates are visible motion.
/// The un-integrated chunk queue, plus an index of which positions are
/// in it.
///
/// The index exists for `apply_change`: every block update asks "is this
/// edit for a chunk still waiting in the queue?", and the answer is
/// almost always no. Asking with a scan of the whole queue was
/// O(changes × arrivals) exactly when both are large -- terrain
/// streaming in while the sand and water simulations are running -- so
/// the common no is now a hash probe.
#[derive(Default)]
pub(crate) struct Arrivals {
    /// Packed, like everything the client keeps: a burst of streaming
    /// can leave hundreds waiting here, and at 131 KB a flat chunk that
    /// was tens of megabytes of queue.
    pub(crate) queue: VecDeque<primitive_shared::packed::PackedChunk>,
    /// How many queued chunks sit at each position -- a count rather
    /// than a set because a re-requested chunk can be queued twice.
    pub(crate) index: HashMap<ChunkPos, u32>,
}

impl Arrivals {
    pub(crate) fn push(&mut self, chunk: primitive_shared::packed::PackedChunk) {
        *self.index.entry(chunk.pos).or_insert(0) += 1;
        self.queue.push_back(chunk);
    }

    pub(crate) fn pop(&mut self) -> Option<primitive_shared::packed::PackedChunk> {
        let chunk = self.queue.pop_front()?;
        if let Some(count) = self.index.get_mut(&chunk.pos) {
            *count -= 1;
            if *count == 0 {
                self.index.remove(&chunk.pos);
            }
        }
        Some(chunk)
    }

    /// The queued chunk at `pos`, if any -- the probe is the fast path,
    /// the scan behind it runs only on a hit.
    pub(crate) fn get_mut(&mut self, pos: ChunkPos) -> Option<&mut primitive_shared::packed::PackedChunk> {
        if !self.index.contains_key(&pos) {
            return None;
        }
        self.queue.iter_mut().find(|c| c.pos == pos)
    }

    pub(crate) fn clear(&mut self) {
        self.queue.clear();
        self.index.clear();
    }

    pub(crate) fn len(&self) -> usize {
        self.queue.len()
    }
}

#[allow(clippy::too_many_arguments)]
/// A handful of chips where a block used to be.
///
/// **Read before the change is applied**, because what the burst is made
/// of is the block that *was* there -- afterwards the cell holds air and
/// there is nothing to take a texture from. Only for a cell that
/// actually emptied: a placement is a block arriving, and blocks do not
/// arrive in a shower of themselves.
pub(crate) fn burst_for(
    particles: &mut engine::particles::Particles,
    chunks: &ChunkManager,
    change: &primitive_shared::protocol::BlockChange,
) {
    // **The grass cut off a turf flies** (`garden::MOWN`), though the cell
    // did not empty: the mow is the one change of a block into the same
    // block that a player made happen with a swing, and the only thing it
    // changed on screen was one face's picture -- and on a phone, which
    // draws no blades, a picture a shade off the one it replaced.
    if let Some(was) = chunks.block_at(change.global_x, change.global_y, change.global_z) {
        if primitive_shared::garden::mown(was) == Some(change.block_id) {
            particles.grass_cut((change.global_x, change.global_y, change.global_z), primitive_shared::dig::left(was), was);
            return;
        }
    }
    if !primitive_shared::types::is_air(change.block_id) {
        return;
    }
    let Some(was) = chunks.block_at(change.global_x, change.global_y, change.global_z) else {
        return;
    };
    if primitive_shared::types::is_air(was) || primitive_shared::types::is_liquid(was) {
        return;
    }
    let cell = (change.global_x, change.global_y, change.global_z);
    // **A thing set down throws chips of the thing**, not of its cell's id.
    // `BLOCK_SET_DOWN` has no picture of its own -- the item is drawn from
    // what the server said lies there -- so its chips were the missing
    // texture's magenta and black.
    let was = if primitive_shared::types::is_set_down(was) {
        match chunks.set_down_items().find(|&(at, _, _)| at == cell) {
            Some((_, _, item)) => item,
            None => return,
        }
    } else {
        was
    };
    particles.block_broken(cell, was);
}

/// The noise a block update makes, if it makes one.
///
/// The twin of [`burst_for`], and it reads the world the same way: the
/// chunk still holds the *old* block when this runs, so a break knows
/// what it broke. `apply_change` is what overwrites it, immediately
/// afterwards.
///
/// Three updates in four make no sound at all, and the filtering is the
/// substance of this function rather than an optimisation:
///
/// * **Water finding its level** sends an update per cell per tick. A
///   stream would be a machine gun of bloops.
/// * **A block set to what it already was** happens whenever the server
///   re-affirms a cell, and is not an event.
/// * **A fire catching** is a block update whose new value is a lit
///   hearth, and it is not the sound of something being put down.
pub(crate) fn sound_for(
    audio: &Audio,
    soundscape: &mut Soundscape,
    chunks: &ChunkManager,
    change: &primitive_shared::protocol::BlockChange,
) {
    use primitive_shared::types as t;

    let cell = (change.global_x, change.global_y, change.global_z);
    let Some(was) = chunks.block_at(cell.0, cell.1, cell.2) else {
        // Out past what this client has loaded. Nothing to hear and
        // nothing to know about what used to be there.
        return;
    };
    if was == change.block_id {
        return;
    }

    if t::is_air(change.block_id) {
        // Water draining away, and air replacing air.
        if t::is_air(was) || t::is_liquid(was) {
            return;
        }
        soundscape.on_block_broken(audio, cell, was);
        return;
    }

    if t::is_liquid(change.block_id) {
        return;
    }
    // **Water freezing is silent.** Frost turns a pond's cells to ice one
    // at a time (`water::Frost`), and each turn arrived here as a block that
    // was not there before -- the placement knock, so a lake icing over
    // at dusk sounded like somebody laying glass tiles across it for an
    // hour. Ice forms without a sound; it is the breaking that is heard.
    if t::is_liquid(was) && matches!(t::block_kind(change.block_id), t::BLOCK_ICE | t::BLOCK_ICE_SHEET) {
        return;
    }
    // ...and a sheet thickening or thinning is the same silence: it is the
    // cold's, and only the sheet giving way under a body is heard
    // (`ServerMessage::IceCracked`).
    if primitive_shared::ice::eighths(was).is_some() && primitive_shared::ice::eighths(change.block_id).is_some() {
        return;
    }
    // A door swung by somebody else: the lid of a chest is the same knock of
    // wood, opening and shutting. Once for the two halves, at the lower one.
    // The swinger's own client heard it when it swung (`door_swing`), and
    // hears nothing here: the server's word arrives as what it already shows.
    if t::is_door(was) && t::block_kind(was) == t::block_kind(change.block_id) {
        if t::block_kind(was) == t::BLOCK_DOOR {
            let sfx = if t::door_is_open(change.block_id) { audio::Sfx::ChestOpen } else { audio::Sfx::ChestClose };
            audio.play_at_block(sfx, cell, 0.9, 1.0);
        }
        return;
    }
    if t::is_burning(change.block_id) && !t::is_burning(was) {
        audio.play_at_block(audio::Sfx::Ignite, cell, 0.9, 1.0);
        return;
    }
    // **A board that burned through is not a board somebody set down.**
    // A burning log or a burning plank ends as its charred self, and that
    // update used to go down the `on_block_placed` path -- so a house
    // burning down sounded like somebody quietly building it, one plank a
    // second. What it is is timber giving way: the crack and the rumble,
    // and no blow in front of it, because nobody swung anything.
    if primitive_shared::wildfire::charred(was) == Some(change.block_id) {
        let middle =
            glam::DVec3::new(f64::from(cell.0) + 0.5, f64::from(cell.1) + 0.5, f64::from(cell.2) + 0.5);
        soundscape.on_gave_way(audio, middle, was);
        return;
    }
    // **A quarter off a block being dug is not a block set down.** It
    // arrives as a change from one rock to less of the same rock, and it
    // went down the path below -- so every slice knocked like a stone laid
    // on a wall. See `dig::took_a_slice`.
    if primitive_shared::dig::took_a_slice(was, change.block_id) {
        soundscape.on_slice_taken(audio, cell, was);
        return;
    }
    // **...and neither is the grass cut off a turf, or the sod lifted off
    // it.** Both arrive as one block turning into another that is not air,
    // and both went down the placement path: a mow was heard as a block of
    // turf being *set down* (`garden::MOWN`), and the sod coming off as a
    // block of earth laid. The mow is the sound of a tuft pulled, because
    // that is what came off; the sod is the soil's quarter, which is the
    // sound a spade in the turf already borrows (`bank::slice_of`).
    if primitive_shared::garden::mown(was) == Some(change.block_id) {
        soundscape.on_mown(audio, cell);
        return;
    }
    if t::block_kind(was) == t::BLOCK_GRASS && t::block_kind(change.block_id) == t::BLOCK_DIRT {
        soundscape.on_slice_taken(audio, cell, was);
        return;
    }
    soundscape.on_block_placed(audio, cell, change.block_id);
}

/// What swinging the door at `at` changes: that half, and its partner if
/// its partner is standing there -- the server's `swing_door`, asked of the
/// world this client can see, so the prediction is the same two cells the
/// server will write. Never empty: the clicked half comes first.
pub(crate) fn door_swing(
    chunks: &ChunkManager,
    at: (i32, i32, i32),
    block: BlockId,
) -> Vec<primitive_shared::protocol::BlockChange> {
    use primitive_shared::types::{door_partner, door_swung};
    let change = |(x, y, z): (i32, i32, i32), block_id| primitive_shared::protocol::BlockChange {
        global_x: x,
        global_y: y,
        global_z: z,
        block_id,
    };
    let mut changes = vec![change(at, door_swung(block))];
    if let Some((other, expected)) = door_partner(at, block) {
        if chunks.block_at(other.0, other.1, other.2) == Some(expected) {
            changes.push(change(other, door_swung(expected)));
        }
    }
    changes
}

/// **The turf under this player's own break, mown as the break lands.**
///
/// The server mows it (`garden::presses_the_turf`, in `net::connection`)
/// and says so in a message of its own, after the one that empties the
/// cell -- and the meadow grows its blades on any turf with air over it
/// (`engine::meadow`). Between the two messages, if they fell in different
/// frames, a lawn stood where the flower had been: the very blades the fix
/// took away, back for a frame or for as long as the second message took.
/// So the client mows it the moment it hears its own break, by the shared
/// rule the server mows by; the server's message then changes nothing.
///
/// **Only this player's break** (`game::is_my_break`). A flower that burnt
/// or was eaten is taken by the server without a mow, and a client that
/// mowed under it anyway would hold stubble the server never had -- a
/// disagreement no later message would ever correct.
pub(crate) fn turf_under_my_break(
    chunks: &ChunkManager,
    change: &primitive_shared::protocol::BlockChange,
    mine: bool,
) -> Option<primitive_shared::protocol::BlockChange> {
    let (x, y, z) = (change.global_x, change.global_y, change.global_z);
    if !mine || change.block_id != BLOCK_AIR {
        return None;
    }
    let broken = chunks.block_at(x, y, z)?;
    if !primitive_shared::garden::presses_the_turf(broken) {
        return None;
    }
    let mown = chunks.block_at(x, y - 1, z).and_then(primitive_shared::garden::mown)?;
    Some(primitive_shared::protocol::BlockChange { global_x: x, global_y: y - 1, global_z: z, block_id: mown })
}

pub(crate) fn apply_change(
    chunks: &mut ChunkManager,
    light: &mut LightMap,
    arrivals: &mut Arrivals,
    urgent: &mut VecDeque<ChunkPos>,
    dirty_set: &mut MeshQueueSet,
    versions: &mut HashMap<ChunkPos, u64>,
    change: primitive_shared::protocol::BlockChange,
) {
    // The edit may land on a chunk that has arrived but hasn't been
    // integrated yet. Applying it to the queued copy keeps it -- without
    // this, edits made during a burst of chunk loading would silently
    // vanish, which is exactly the kind of desync that's miserable to
    // debug later.
    if change.global_y >= 0 && (change.global_y as usize) < primitive_shared::types::CHUNK_SIZE_Y {
        let (pos, lx, lz) = ChunkPos::from_global(change.global_x, change.global_z);
        if let Some(pending) = arrivals.get_mut(pos) {
            pending.set(lx, change.global_y as usize, lz, change.block_id);
            return;
        }
    }

    let Some(pos) = chunks.apply_block_update(
        change.global_x,
        change.global_y,
        change.global_z,
        change.block_id,
    ) else {
        return; // not loaded, or nothing actually changed
    };
    bump_version(versions, pos);
    mark_urgent(urgent, dirty_set, pos);

    // Incremental relight: only the cells this edit actually reaches are
    // recomputed, and only the chunks whose light changed come back.
    for changed in light.set_block(
        &*chunks,
        change.global_x,
        change.global_y,
        change.global_z,
        change.block_id,
    ) {
        mark_urgent(urgent, dirty_set, changed);
    }

    // An edit on a chunk border changes the neighbour's face culling and
    // lighting too -- otherwise breaking a block at the seam leaves a
    // hole you can see straight through into the void.
    let local_x = change.global_x.rem_euclid(16);
    let local_z = change.global_z.rem_euclid(16);
    let dx = if local_x == 0 {
        -1
    } else if local_x == 15 {
        1
    } else {
        0
    };
    let dz = if local_z == 0 {
        -1
    } else if local_z == 15 {
        1
    } else {
        0
    };
    for (ox, oz) in [(dx, 0), (0, dz), (dx, dz)] {
        if ox == 0 && oz == 0 {
            continue;
        }
        let neighbour = ChunkPos::new(pos.x + ox, pos.z + oz);
        if chunks.is_loaded(neighbour) {
            bump_version(versions, neighbour);
            mark_urgent(urgent, dirty_set, neighbour);
        }
    }
}
