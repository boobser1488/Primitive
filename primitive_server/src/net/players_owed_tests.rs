//! **What a full queue refused reaches the client once there is room**,
//! through the door a full queue is (`PlayerHandle::fall_behind`) and the
//! tick's own `resend_owed`. The ledger's rules are `net::owed`'s tests;
//! these are the wiring -- a send refused, the tick, and what is on the
//! queue after it.

use super::*;
use primitive_shared::protocol::BlockChange;

/// A player on the test world with the chunk at the origin loaded on both
/// sides, a queue wide enough to hear everything sent again, and the
/// context `resend_owed` reads the world from.
fn owing_player() -> (Arc<crate::Context>, Arc<PlayerHandle>, mpsc::Receiver<Outgoing>) {
    let ctx = crate::test_context(
        crate::settings::ServerSettings { world_preset: primitive_shared::worldgen::Preset::Test, ..Default::default() },
        crate::RunOptions::embedded(),
    );
    let origin = ChunkPos { x: 0, z: 0 };
    ctx.world.insert(ctx.world.generate(origin));
    let (tx, rx) = mpsc::channel::<Outgoing>(256);
    let (chunk_tx, crx) = mpsc::channel::<ChunkPos>(8);
    // Kept alive: a dropped receiver closes the queue.
    std::mem::forget(crx);
    let handle = Arc::new(PlayerHandle::new(
        1,
        "behind".to_string(),
        "127.0.0.1:1".parse().unwrap(),
        tx,
        chunk_tx,
        1000,
        (4.5, 40.0, 4.5),
        AntiCheat::new(crate::settings::AntiCheatSettings::default(), 8, (4.5, 40.0, 4.5)),
    ));
    {
        let mut state = handle.state.lock().unwrap();
        state.loaded_chunks.insert(origin);
        // A fresh join is owed its pack and clothes; these tests are about
        // everything else.
        state.inventory_dirty = false;
        state.equipment_dirty = false;
    }
    (ctx, handle, rx)
}

/// Everything in the queue, as the bytes the writer would put on the wire.
fn wire(rx: &mut mpsc::Receiver<Outgoing>) -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    while let Ok(next) = rx.try_recv() {
        out.push(match next {
            Outgoing::Message(message) => frame(&message).expect("unframeable").to_vec(),
            Outgoing::Raw(bytes) => bytes.to_vec(),
        });
    }
    out
}

fn tick(ctx: &Arc<crate::Context>, handle: &Arc<PlayerHandle>) {
    crate::resend_owed(ctx, std::slice::from_ref(handle));
}

/// **Every state a client keeps a picture of reaches it once the queue that
/// refused it has room again**, as the very bytes that were refused -- one
/// of each kept kind of `net::owed`, each refused, held while the queue is
/// still full, and sent exactly once when it is not. The cells and the
/// correction, which go again as the server has them *now*, are below.
#[test]
fn every_state_a_full_queue_refused_reaches_the_client_once_there_is_room() {
    use primitive_shared::protocol::{ContainerKind, Posture};
    let (ctx, handle, mut rx) = owing_player();
    handle.state.lock().unwrap().station = Some(crate::StationSeat {
        at: (1, 40, 1),
        game: primitive_shared::minigame::Game::Anvil,
        tolerance: 0.1,
        run: None,
        piece: None,
        honing: None,
    });
    let states: Vec<(&str, ServerMessage)> = vec![
        ("a death", ServerMessage::Died { cause: "fell".to_string() }),
        ("a respawn", ServerMessage::Respawned { x: 1.0, y: 40.0, z: 1.0 }),
        ("health", ServerMessage::Health { current: 7.0, max: 20.0 }),
        ("breath", ServerMessage::Breath { fraction: 1.0 }),
        ("nourishment", ServerMessage::Nourishment { fraction: 0.4 }),
        (
            "the body",
            ServerMessage::Body {
                temperature_c: 30.0,
                comfort: primitive_shared::body::Comfort::Cold,
                hydration: 0.5,
                fatigue: 0.2,
                recovery: 1.0,
                wetness: 0.9,
                grime: 0.1,
                diet_groups: 2,
            },
        ),
        ("wounds", ServerMessage::Injuries { injuries: Default::default() }),
        ("getting up", ServerMessage::Downed { down: None }),
        ("waking", ServerMessage::Asleep { asleep: false }),
        ("a posture", ServerMessage::Posture { posture: Posture::Sitting, at: Some((1.5, 40.0, 1.5)), yaw: 1.0 }),
        (
            "getting off a horse",
            ServerMessage::Mounted {
                horse: None,
                at: (1.0, 40.0, 1.0),
                yaw: 0.0,
                wind: 0.0,
                fettle: primitive_shared::horse::Fettle::FRESH,
            },
        ),
        ("letting go of the oars", ServerMessage::Oars { raft: None }),
        ("the coils letting go", ServerMessage::Held { at: None, reach: 1.0, freed: 0.0 }),
        ("flight", ServerMessage::Flight { enabled: false, speed: 12.0 }),
        (
            "a chest's contents",
            ServerMessage::ChestState {
                global_x: 2,
                global_y: 40,
                global_z: 2,
                inventory: primitive_shared::inventory::Inventory::new(),
                kind: ContainerKind::Chest,
                hearth: None,
                rack: None,
            },
        ),
        ("a chest shut", ServerMessage::ChestClosed),
        ("a station opening", ServerMessage::StationOpen { game: primitive_shared::minigame::Game::Anvil, tolerance: 0.1 }),
        ("a run begun", ServerMessage::StationBegun { seed: 4 }),
        ("a line", ServerMessage::Line { float: None, phase: 0, strain: 0, liveliness: 0, run: 0 }),
        ("the way back", ServerMessage::Landmarks { spawn: (0, 40, 0), bags: vec![(3, 40, 3)] }),
        ("a walk", ServerMessage::Trail { cells: vec![(1, 2)], marks: Vec::new(), whole: false }),
        ("what has been held", ServerMessage::Discovered { kinds: vec![1, 2, 3] }),
        ("smoke", ServerMessage::Smoke { thickness: 0.0 }),
        ("the room", ServerMessage::Shelter { reading: Default::default() }),
        ("the weather", ServerMessage::WeatherSync { weather: primitive_shared::weather::Weather::Rain }),
        ("their own figure", ServerMessage::YourFigure(handle.player_state())),
        ("a window", ServerMessage::OpenForm { id: "w".to_string(), title: "t".to_string(), elements: Vec::new() }),
        ("breath spent", ServerMessage::Exerted { spent: 3.0 }),
        ("a lid", ServerMessage::ChestLid { x: 2, y: 40, z: 2, open: false }),
        ("a body's clothes", ServerMessage::BodyWorn { x: 3, y: 40, z: 3, worn: [0; primitive_shared::equipment::POSITIONS] }),
        ("a pit's pots", ServerMessage::PitPottery { x: 5, y: 40, z: 5, pieces: Vec::new() }),
        ("a thing set down", ServerMessage::SetDownItem { x: 6, y: 40, z: 6, item: 0 }),
    ];
    for (what, message) in states {
        handle.fall_behind(true);
        assert!(!handle.send(message.clone()), "{what}: the door did not refuse");
        tick(&ctx, &handle);
        assert!(wire(&mut rx).is_empty(), "{what}: sent again into a queue with no room");
        handle.fall_behind(false);
        tick(&ctx, &handle);
        let refused = frame(&message).expect("unframeable").to_vec();
        assert_eq!(wire(&mut rx), vec![refused], "{what}: not sent again as it was refused");
        assert!(!handle.owes(), "{what}: still owed after it went");
        tick(&ctx, &handle);
        assert!(wire(&mut rx).is_empty(), "{what}: sent twice");
    }
}

/// **A cell a client missed is sent as the world has it when there is
/// room**, not as the message that was lost said it: two changes refused,
/// the second undoing the first, is the cell as it stands.
#[test]
fn a_block_refused_is_sent_again_as_the_world_has_it_now() {
    use primitive_shared::types::BLOCK_COBBLESTONE;
    let (ctx, handle, mut rx) = owing_player();
    let cell = (3, 60, 3);
    let was = ctx.world.cached_block(cell.0, cell.1, cell.2).expect("the chunk is loaded");
    handle.fall_behind(true);
    assert!(ctx.world.set_block(cell.0, cell.1, cell.2, BLOCK_COBBLESTONE));
    handle.send(ServerMessage::BlockUpdate(BlockChange { global_x: 3, global_y: 60, global_z: 3, block_id: BLOCK_COBBLESTONE }));
    handle.fall_behind(false);
    tick(&ctx, &handle);
    match rx.try_recv() {
        Ok(Outgoing::Message(ServerMessage::BlockUpdates(changes))) => {
            assert_eq!(changes.len(), 1);
            assert_eq!(changes[0].block_id, BLOCK_COBBLESTONE, "the cell sent again is not the cell");
        }
        _ => panic!("the block the queue refused was never sent again"),
    }
    // Refused again, and the world put back before there was room: what
    // goes is what stands, not what the lost message said.
    handle.fall_behind(true);
    handle.send(ServerMessage::BlockUpdate(BlockChange { global_x: 3, global_y: 60, global_z: 3, block_id: BLOCK_COBBLESTONE }));
    assert!(ctx.world.set_block(cell.0, cell.1, cell.2, was));
    handle.fall_behind(false);
    tick(&ctx, &handle);
    match rx.try_recv() {
        Ok(Outgoing::Message(ServerMessage::BlockUpdates(changes))) => assert_eq!(changes[0].block_id, was),
        _ => panic!("the second refusal was never made good"),
    }
    // A chunk the client let go of is not owed: it comes back whole.
    handle.fall_behind(true);
    handle.send(ServerMessage::BlockUpdate(BlockChange { global_x: 40, global_y: 60, global_z: 3, block_id: 7 }));
    handle.fall_behind(false);
    tick(&ctx, &handle);
    assert!(rx.try_recv().is_err(), "a cell of a chunk the client does not hold was sent");
    assert!(!handle.owes());
}

/// **A correction the client never heard puts it where the server has it
/// now**, not where the lost one said.
#[test]
fn a_correction_refused_is_sent_again_to_where_the_body_is_now() {
    let (ctx, handle, mut rx) = owing_player();
    handle.fall_behind(true);
    handle.send(ServerMessage::PositionCorrection { x: 1.0, y: 50.0, z: 1.0, reason: "moved too fast".to_string() });
    // ...and the server has since let them walk on.
    handle.state.lock().unwrap().position = (2.0, 50.0, 2.0);
    handle.fall_behind(false);
    tick(&ctx, &handle);
    match rx.try_recv() {
        Ok(Outgoing::Message(ServerMessage::PositionCorrection { x, z, reason, .. })) => {
            assert_eq!((x, z), (2.0, 2.0), "corrected to a place the server no longer has them");
            assert_eq!(reason, "moved too fast");
        }
        _ => panic!("the correction the queue refused was never sent again"),
    }
}

/// **A broadcast refused is owed like any other send**: a change of sky is
/// serialised once for everybody (`Registry::broadcast`), and bytes cannot
/// be read back, so the message is noted beside them.
#[test]
fn a_broadcast_refused_is_owed_like_a_message_sent_to_one() {
    use primitive_shared::weather::Weather;
    let (ctx, handle, mut rx) = owing_player();
    assert!(ctx.registry.insert_unique(Arc::clone(&handle)));
    handle.fall_behind(true);
    ctx.registry.broadcast(ServerMessage::WeatherSync { weather: Weather::Storm });
    handle.fall_behind(false);
    tick(&ctx, &handle);
    assert!(
        matches!(rx.try_recv(), Ok(Outgoing::Message(ServerMessage::WeatherSync { weather: Weather::Storm }))),
        "the sky the broadcast could not deliver was never sent again"
    );
}

/// **A station screen is not opened for a player no longer at the
/// station**: what is owed of it is dropped once they have left.
#[test]
fn a_station_screen_owed_to_a_player_who_has_left_the_station_is_not_sent() {
    let (ctx, handle, mut rx) = owing_player();
    handle.fall_behind(true);
    handle.send(ServerMessage::StationBegun { seed: 9 });
    handle.fall_behind(false);
    tick(&ctx, &handle);
    assert!(rx.try_recv().is_err(), "a run begun at a station nobody is at was sent");
    assert!(!handle.owes());
}

/// **What is owed goes in the order a client needs it**: the cell before
/// the pack spent on it, the pack before the states.
#[test]
fn what_is_owed_goes_cells_first_then_the_pack_then_the_states() {
    use primitive_shared::types::BLOCK_DIRT;
    let (ctx, handle, mut rx) = owing_player();
    handle.fall_behind(true);
    handle.send(ServerMessage::Health { current: 3.0, max: 20.0 });
    handle.state.lock().unwrap().inventory_dirty = true;
    crate::send_inventory(&handle);
    handle.send(ServerMessage::BlockUpdate(BlockChange { global_x: 1, global_y: 60, global_z: 1, block_id: BLOCK_DIRT }));
    handle.fall_behind(false);
    tick(&ctx, &handle);
    let order: Vec<&str> = std::iter::from_fn(|| rx.try_recv().ok())
        .map(|out| match out {
            Outgoing::Message(ServerMessage::BlockUpdates(_)) => "cells",
            Outgoing::Message(ServerMessage::InventoryState { .. }) => "pack",
            Outgoing::Message(ServerMessage::Health { .. }) => "health",
            _ => "something else",
        })
        .collect();
    assert_eq!(order, ["cells", "pack", "health"]);
}
