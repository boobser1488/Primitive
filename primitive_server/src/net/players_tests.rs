use super::*;

/// **A place is stamped with when it was true**: a transform's moment is
/// its sender's clock brought onto this one by the fastest the network has
/// ever carried one -- so two transforms taken 58 ms apart are 58 ms
/// apart here, however the network bunched them on the way -- and a place
/// the server set itself is stamped with the moment it is sent.
#[test]
fn a_place_is_stamped_with_the_moment_it_was_true_and_not_when_it_arrived() {
    let mut moved = Moved::default();
    // Taken at 1000 and 1058 on the sender's clock; the first took 40 ms
    // to arrive and the second 12.
    moved.heard(1000, (1.0, 0.0, 0.0), 5040);
    let first = moved.stamp((1.0, 0.0, 0.0), 5050);
    moved.heard(1058, (2.0, 0.0, 0.0), 5070);
    let second = moved.stamp((2.0, 0.0, 0.0), 5100);
    assert_eq!(second - first, 58 - 28, "the stamps are not the sender's own spacing");
    // ...and once the fastest gap is known, the spacing is the sender's.
    moved.heard(1116, (3.0, 0.0, 0.0), 5140);
    assert_eq!(moved.stamp((3.0, 0.0, 0.0), 5150) - second, 58, "a transform after the fastest one is not 58 ms on");
    // A place the server put them in is stamped now.
    assert_eq!(moved.stamp((9.0, 0.0, 0.0), 6000), 6000);
}

fn state(id: PlayerId, x: f32, z: f32) -> (PlayerId, PlayerState) {
    (
        id,
        PlayerState {
            id,
            x: f64::from(x),
            y: 30.0,
            z: f64::from(z),
            yaw: 0.0,
            pitch: 0.0,
            on_ground: true,
            outfit: primitive_shared::protocol::Outfit::BARE,
            posture: primitive_shared::protocol::Posture::Standing,
            gesture: primitive_shared::protocol::Gesture::default(),
            limp: 0,
            limp_left: false,
            arms: 0, moved_at: 0, skin: 0, free_look: false,
        },
    )
}

#[test]
fn interest_filtering_drops_distant_players_and_yourself() {
    let all = vec![
        state(1, 0.0, 0.0),
        state(2, 10.0, 0.0),
        state(3, 500.0, 0.0),
    ];
    let near = nearby_states(&all, (0.0, 30.0, 0.0), 100.0, 1);
    let ids: Vec<PlayerId> = near.iter().map(|s| s.id).collect();
    assert_eq!(ids, vec![2], "expected only the nearby other player");
}

#[test]
fn per_ip_connection_cap_is_enforced() {
    let registry = Registry::new(100, 2);
    let addr: SocketAddr = "10.0.0.5:1234".parse().unwrap();
    assert!(registry.admit(addr).is_ok());
    assert!(registry.admit(addr).is_ok());
    assert!(
        matches!(registry.admit(addr), Err(AdmissionError::TooManyConnectionsFromIp)),
        "third connection from one IP should be refused"
    );
    registry.release(addr);
    assert!(registry.admit(addr).is_ok(), "slot should free on disconnect");
}

#[test]
fn ids_are_unique() {
    let registry = Registry::new(10, 10);
    let a = registry.allocate_id();
    let b = registry.allocate_id();
    assert_ne!(a, b);
}

#[tokio::test]
async fn a_full_queue_drops_messages_and_eventually_kicks() {
    let (tx, _rx) = mpsc::channel::<Outgoing>(2);
    let (chunk_tx, _chunk_rx) = mpsc::channel::<ChunkPos>(2);
    let handle = PlayerHandle::new(
        1,
        "slowpoke".to_string(),
        "127.0.0.1:1".parse().unwrap(),
        tx,
        chunk_tx,
        4,
        (0.0, 0.0, 0.0),
        AntiCheat::new(
            crate::settings::AntiCheatSettings::default(),
            8,
            (0.0, 0.0, 0.0),
        ),
    );

    // The receiver never reads, so the queue fills immediately.
    for _ in 0..10 {
        handle.send(ServerMessage::Ping { nonce: 1 });
    }
    let (_sent, dropped) = handle.stats();
    assert!(dropped > 0, "messages should have been dropped, not buffered");

    // ... and the client that caused it gets disconnected rather than
    // being allowed to grow the server's memory forever.
    let reason = handle.kicked().await;
    assert!(matches!(reason, DisconnectReason::Other(_)));
}

/// A connected player with an empty pack, nothing on, and a queue
/// nobody reads -- everything the outfit tests below need and
/// nothing else.
fn dressed_up() -> Arc<PlayerHandle> {
    let (tx, _rx) = mpsc::channel::<Outgoing>(64);
    let (chunk_tx, _crx) = mpsc::channel::<ChunkPos>(64);
    Arc::new(PlayerHandle::new(
        1,
        "wearer".to_string(),
        "127.0.0.1:1".parse().unwrap(),
        tx,
        chunk_tx,
        1000,
        (0.0, 40.0, 0.0),
        AntiCheat::new(
            crate::settings::AntiCheatSettings::default(),
            8,
            (0.0, 40.0, 0.0),
        ),
    ))
}

#[test]
fn a_helmet_is_in_the_very_next_snapshot_the_wearer_appears_in() {
    // **The property the whole feature rests on.** Everything else
    // the server owns about a body is sent on change; this is read
    // fresh out of the authoritative state every time a snapshot is
    // sampled, so there is no "dirty" flag to forget and no window
    // in which somebody is wearing something nobody can see. See
    // `protocol::Outfit` for why that is worth ten bytes a tick.
    use primitive_shared::equipment::Slot;
    use primitive_shared::inventory::Stack;
    use primitive_shared::types::{BLOCK_AIR, BLOCK_IRON_HELM, BLOCK_STONE_PICKAXE};

    let handle = dressed_up();
    assert!(handle.player_state().outfit.is_bare());

    {
        let mut state = handle.state.lock().unwrap();
        state.equipment.wear(Stack::new(BLOCK_IRON_HELM, 1));
        state.inventory.put_in_slot(0, Stack::new(BLOCK_STONE_PICKAXE, 1));
        state.selected_slot = 0;
    }
    let outfit = handle.player_state().outfit;
    assert_eq!(outfit.worn_in(Slot::Head), BLOCK_IRON_HELM);
    assert_eq!(outfit.holding, BLOCK_STONE_PICKAXE);
    // ...and the slots nobody filled stay empty rather than
    // repeating the helmet down the body.
    assert_eq!(outfit.worn_in(Slot::Chest), BLOCK_AIR);
    assert_eq!(outfit.worn_in(Slot::Legs), BLOCK_AIR);
    assert_eq!(outfit.worn_in(Slot::Feet), BLOCK_AIR);

    // Taking it off is seen just as promptly. A snapshot that only
    // ever *added* garments would leave a player who unequipped in
    // a fight visibly armoured to everyone but themselves.
    {
        let mut state = handle.state.lock().unwrap();
        state.equipment.take(Slot::Head);
    }
    let outfit = handle.player_state().outfit;
    assert_eq!(outfit.worn_in(Slot::Head), BLOCK_AIR);
    assert_eq!(outfit.holding, BLOCK_STONE_PICKAXE, "the hand emptied too");
}

/// **A dead player is seen lying down until they come back**, and on
/// their feet again the moment they do. Nothing in the snapshot used to
/// say so, and the figure stood over its own body on every other screen.
/// Dead outranks the bed and the seat, which a death does not always
/// clear before the next snapshot is sampled.
#[test]
fn a_dead_player_is_seen_fallen_and_a_respawned_one_standing() {
    use primitive_shared::protocol::Posture;
    let handle = dressed_up();
    assert_eq!(handle.player_state().posture, Posture::Standing);
    {
        let mut state = handle.state.lock().unwrap();
        state.sleeping_in = Some((0, 0, 0));
        state.vitals.hurt(1.0e6, "a test");
    }
    assert_eq!(handle.player_state().posture, Posture::Fallen);
    {
        let mut state = handle.state.lock().unwrap();
        state.sleeping_in = None;
        state.vitals.set_health(50.0);
    }
    assert_eq!(handle.player_state().posture, Posture::Standing);
}

#[test]
fn what_a_player_is_holding_follows_the_hotbar_slot_they_selected() {
    // The held block is the *selected* slot rather than slot zero,
    // and it is the same slot a placement spends and mining asks
    // about -- so a player who switches from a pick to a torch is
    // seen to switch. Reading a fixed slot would have been a model
    // that quietly holds whatever is first in the pack.
    use primitive_shared::inventory::Stack;
    use primitive_shared::types::{BLOCK_AIR, BLOCK_STONE_PICKAXE, BLOCK_TORCH};

    let handle = dressed_up();
    {
        let mut state = handle.state.lock().unwrap();
        state.inventory.put_in_slot(0, Stack::new(BLOCK_STONE_PICKAXE, 1));
        state.inventory.put_in_slot(1, Stack::new(BLOCK_TORCH, 4));
        state.selected_slot = 1;
    }
    assert_eq!(handle.player_state().outfit.holding, BLOCK_TORCH);
    {
        handle.state.lock().unwrap().selected_slot = 0;
    }
    assert_eq!(handle.player_state().outfit.holding, BLOCK_STONE_PICKAXE);
    // An empty slot is an empty hand, not the last thing held.
    {
        handle.state.lock().unwrap().selected_slot = 5;
    }
    assert_eq!(handle.player_state().outfit.holding, BLOCK_AIR);
}

#[test]
fn subscriptions_are_cleaned_up_on_disconnect() {
    let registry = Registry::new(10, 10);
    let (tx, _rx) = mpsc::channel::<Outgoing>(8);
    let (chunk_tx, _crx) = mpsc::channel::<ChunkPos>(8);
    let handle = Arc::new(PlayerHandle::new(
        1,
        "a".to_string(),
        "127.0.0.1:1".parse().unwrap(),
        tx,
        chunk_tx,
        100,
        (0.0, 0.0, 0.0),
        AntiCheat::new(
            crate::settings::AntiCheatSettings::default(),
            8,
            (0.0, 0.0, 0.0),
        ),
    ));
    let pos = ChunkPos::new(4, 4);
    handle
        .state
        .lock()
        .unwrap()
        .loaded_chunks
        .insert(pos);
    assert!(registry.insert_unique(Arc::clone(&handle)));
    registry.subscribe(1, pos);
    assert_eq!(registry.subscribers(pos).len(), 1);

    registry.remove(1);
    assert_eq!(registry.subscribers(pos).len(), 0);
    assert_eq!(registry.subscription_count(), 0, "index must not leak entries");
}

/// **A pack the queue refused is still owed, and is sent once there is
/// room.** "у вас этого нет" about a block of earth the bar showed: the
/// snapshot that said it was spent landed on a full queue, the flag that
/// says the client is owed one was already down, and nothing ever sent it
/// again. See `send_inventory` and `resend_owed`.
#[test]
fn a_pack_the_full_queue_refused_is_sent_again_once_the_queue_has_room() {
    use primitive_shared::types::BLOCK_DIRT;
    let ctx = crate::test_context(
        crate::settings::ServerSettings { world_preset: primitive_shared::worldgen::Preset::Test, ..Default::default() },
        crate::RunOptions::embedded(),
    );
    let (tx, mut rx) = mpsc::channel::<Outgoing>(1);
    let (chunk_tx, _crx) = mpsc::channel::<ChunkPos>(8);
    let handle = Arc::new(PlayerHandle::new(
        1,
        "digger".to_string(),
        "127.0.0.1:1".parse().unwrap(),
        tx,
        chunk_tx,
        1000,
        (0.0, 40.0, 0.0),
        AntiCheat::new(crate::settings::AntiCheatSettings::default(), 8, (0.0, 40.0, 0.0)),
    ));
    // The queue full of something else -- in the game, chunks.
    assert!(handle.send(ServerMessage::Ping { nonce: 1 }));
    {
        let mut state = handle.state.lock().unwrap();
        state.inventory.add(BLOCK_DIRT, 1);
        state.inventory_dirty = true;
    }
    crate::send_inventory(&handle);
    assert!(handle.state.lock().unwrap().inventory_dirty, "a pack the queue refused was counted as told");
    // Still full: nothing is tried, so nothing more is counted against them.
    crate::resend_owed(&ctx, std::slice::from_ref(&handle));
    assert!(matches!(rx.try_recv(), Ok(Outgoing::Message(ServerMessage::Ping { .. }))));
    assert!(rx.try_recv().is_err(), "something was sent into a queue that had no room");
    // Room again, and the tick sends what is owed.
    crate::resend_owed(&ctx, std::slice::from_ref(&handle));
    match rx.try_recv() {
        Ok(Outgoing::Message(ServerMessage::InventoryState { inventory })) => {
            assert_eq!(inventory.count(BLOCK_DIRT), 1, "the pack sent again is not the pack");
        }
        _ => panic!("the owed pack was never sent"),
    }
    assert!(!handle.state.lock().unwrap().inventory_dirty, "a pack that went is still owed");
}

/// A queue with room for one batch of a long backlog of owed cells sends
/// that one and keeps the rest owed. The batches after the first refusal
/// used to be dropped, and those blocks never reached the client.
#[test]
fn owed_cells_the_queue_had_no_room_for_stay_owed_whether_tried_or_not() {
    use primitive_shared::protocol::BlockChange;
    let (tx, mut rx) = mpsc::channel::<Outgoing>(1);
    let (chunk_tx, _crx) = mpsc::channel::<ChunkPos>(8);
    let handle = Arc::new(PlayerHandle::new(
        1,
        "digger".to_string(),
        "127.0.0.1:1".parse().unwrap(),
        tx,
        chunk_tx,
        1000,
        (0.0, 40.0, 0.0),
        AntiCheat::new(crate::settings::AntiCheatSettings::default(), 8, (0.0, 40.0, 0.0)),
    ));
    // Three batches and one more cell: the queue takes the first.
    let changes: Vec<BlockChange> = (0..(3 * 2048 + 1))
        .map(|i| BlockChange { global_x: i, global_y: 40, global_z: 0, block_id: 0 })
        .collect();
    crate::send_owed_cells(&handle, &changes);
    assert!(matches!(rx.try_recv(), Ok(Outgoing::Message(ServerMessage::BlockUpdates(b))) if b.len() == 2048));
    let owed = handle.take_owed_cells();
    assert_eq!(owed.len(), 2 * 2048 + 1, "cells that never left were dropped");
    assert!(owed.contains(&(3 * 2048, 40, 0)), "the last cell is not owed");
}

/// **A chunk framed from its packed sections is the same bytes as one
/// unpacked and framed by `bincode`** -- over real terrain, a chunk of sky,
/// and a chunk a player has built a hundred kinds of block into (a `Wide`
/// section, and runs that cross from one section into the next). What the
/// wire gate cannot see: it frames one message of each kind, and this is
/// one of them taken by another road.
#[test]
fn a_chunk_framed_from_its_sections_is_the_same_bytes_as_one_framed_flat() {
    use primitive_shared::packed::PackedChunk;
    use primitive_shared::types::{Chunk, ChunkPos, CHUNK_VOLUME};
    let gen = primitive_shared::worldgen::WorldGen::new(4242);
    let (sx, sz) = gen.spawn_column();
    let centre = ChunkPos::from_global(sx, sz).0;
    let mut chunks: Vec<Chunk> = Vec::new();
    for (dx, dz) in [(0, 0), (1, 0), (0, -1), (-3, 2)] {
        chunks.push(gen.generate_chunk(ChunkPos::new(centre.x + dx, centre.z + dz)));
    }
    chunks.push(Chunk { pos: ChunkPos::new(-7, 12), blocks: vec![0; CHUNK_VOLUME] });
    let mut built = gen.generate_chunk(ChunkPos::new(centre.x - 1, centre.z + 1));
    for (i, cell) in built.blocks.iter_mut().enumerate().skip(4000).take(300) {
        *cell = (i % 100) as u16 + 1;
    }
    chunks.push(built);
    for chunk in &chunks {
        let packed = PackedChunk::pack(chunk);
        let direct = frame_chunk(&packed).expect("framed from the sections");
        let flat = frame_chunk_unpacked(&packed).expect("framed flat");
        assert_eq!(&direct[..], &flat[..], "chunk ({}, {}) framed two ways differs", chunk.pos.x, chunk.pos.z);
    }
}
