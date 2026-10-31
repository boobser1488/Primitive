use super::*;
use primitive_shared::types::{BLOCK_AIR, BLOCK_CHEST, BLOCK_STONE};

const FLOOR: i32 = 19;
const CHEST: (i32, i32, i32) = (2, FLOOR + 1, 2);

/// A world with the origin chunk loaded and a chest standing on a stone
/// floor in it.
fn a_room_with_a_chest() -> Arc<Context> {
    let ctx = test_context(ServerSettings::default(), RunOptions::embedded());
    ctx.world.insert(ctx.world.generate(ChunkPos { x: 0, z: 0 }));
    for x in 0..5 {
        for z in 0..6 {
            for y in 0..primitive_shared::types::CHUNK_SIZE_Y as i32 {
                let block = if y <= FLOOR { BLOCK_STONE } else { BLOCK_AIR };
                assert!(ctx.world.set_block(x, y, z, block));
            }
        }
    }
    assert!(ctx.world.set_block(CHEST.0, CHEST.1, CHEST.2, BLOCK_CHEST));
    ctx
}

/// A player standing at `feet`, in the registry, and subscribed to the
/// origin chunk if `sees` -- which is what "can see the chest" is to the
/// server.
fn a_player(
    ctx: &Arc<Context>,
    id: PlayerId,
    feet: (f64, f64, f64),
    sees: bool,
) -> (Arc<players::PlayerHandle>, tokio::sync::mpsc::Receiver<players::Outgoing>) {
    let (tx, rx) = tokio::sync::mpsc::channel(256);
    let (chunk_tx, chunk_rx) = tokio::sync::mpsc::channel(8);
    std::mem::forget(chunk_rx);
    let handle = Arc::new(players::PlayerHandle::new(
        id,
        format!("player{id}"),
        "127.0.0.1:1".parse().unwrap(),
        tx,
        chunk_tx,
        10_000,
        feet,
        crate::logic::anticheat::AntiCheat::new(crate::settings::AntiCheatSettings::default(), 8, feet),
    ));
    assert!(ctx.registry.insert_unique(Arc::clone(&handle)));
    if sees {
        ctx.registry.subscribe(id, ChunkPos { x: 0, z: 0 });
    }
    (handle, rx)
}

/// Every lid message in a queue, drained.
fn lids(rx: &mut tokio::sync::mpsc::Receiver<players::Outgoing>) -> Vec<((i32, i32, i32), bool)> {
    let mut seen = Vec::new();
    while let Ok(message) = rx.try_recv() {
        if let players::Outgoing::Message(ServerMessage::ChestLid { x, y, z, open }) = message {
            seen.push(((x, y, z), open));
        }
    }
    seen
}

#[test]
fn a_lid_that_goes_up_or_down_is_told_to_everybody_who_can_see_the_chest_and_nobody_else() {
    let ctx = a_room_with_a_chest();
    let feet = (f64::from(CHEST.0) + 0.5, f64::from(FLOOR + 1), f64::from(CHEST.2) + 2.5);
    let (opener, mut opener_rx) = a_player(&ctx, 1, feet, true);
    let (_watcher, mut watcher_rx) = a_player(&ctx, 2, (4.5, f64::from(FLOOR + 1), 4.5), true);
    let (_stranger, mut stranger_rx) = a_player(&ctx, 3, (900.5, 40.0, 900.5), false);

    open_chest(&ctx, &opener, CHEST);
    assert_eq!(opener.state.lock().unwrap().open_chest, Some(CHEST), "the chest did not open");
    assert_eq!(lids(&mut opener_rx), vec![(CHEST, true)], "the opener was not told the lid went up");
    assert_eq!(lids(&mut watcher_rx), vec![(CHEST, true)], "somebody watching was not told the lid went up");
    assert!(lids(&mut stranger_rx).is_empty(), "a player who cannot see the chest was told about its lid");

    // Walking away shuts it, for the same people.
    opener.state.lock().unwrap().open_chest = None;
    tell_chest_lid(&ctx, CHEST);
    assert_eq!(lids(&mut opener_rx), vec![(CHEST, false)]);
    assert_eq!(lids(&mut watcher_rx), vec![(CHEST, false)], "somebody watching saw the lid stay up");
    assert!(lids(&mut stranger_rx).is_empty());
}

#[test]
fn a_chest_open_before_somebody_arrives_is_told_to_them_with_the_chunk() {
    // The other half of "everybody who can see it": a player whose chunk
    // arrives -- walking up, or the chunk loaded again -- while somebody
    // is already at the chest.
    let ctx = a_room_with_a_chest();
    let feet = (f64::from(CHEST.0) + 0.5, f64::from(FLOOR + 1), f64::from(CHEST.2) + 2.5);
    let (opener, _opener_rx) = a_player(&ctx, 1, feet, true);
    let (other, _other_rx) = a_player(&ctx, 2, feet, true);
    assert!(open_lids_in(&ctx, ChunkPos { x: 0, z: 0 }).is_empty(), "a shut chest was said to be open");

    open_chest(&ctx, &opener, CHEST);
    let said = |ctx: &Arc<Context>| -> Vec<((i32, i32, i32), bool)> {
        open_lids_in(ctx, ChunkPos { x: 0, z: 0 })
            .into_iter()
            .filter_map(|message| match message {
                ServerMessage::ChestLid { x, y, z, open } => Some(((x, y, z), open)),
                _ => None,
            })
            .collect()
    };
    assert_eq!(said(&ctx), vec![(CHEST, true)], "the chunk goes out without its open lid");
    // Two at one chest are one lid, and another chunk has none of it.
    other.state.lock().unwrap().open_chest = Some(CHEST);
    assert_eq!(said(&ctx).len(), 1, "two players at one chest were sent as two lids");
    assert!(open_lids_in(&ctx, ChunkPos { x: 1, z: 0 }).is_empty(), "a lid was sent with the wrong chunk");
    // ...and a lid nobody is at is not sent at all.
    opener.state.lock().unwrap().open_chest = None;
    other.state.lock().unwrap().open_chest = None;
    assert!(said(&ctx).is_empty(), "a chest nobody is at went out open");
}
