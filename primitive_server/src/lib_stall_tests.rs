use super::*;
use primitive_shared::stall::{Offer, Refusal, STOCK, TAKINGS};
use primitive_shared::types::{BLOCK_AIR, BLOCK_FLINT, BLOCK_HIDE, BLOCK_STALL, BLOCK_STONE};

const FLOOR: i32 = 19;
const STALL: (i32, i32, i32) = (2, FLOOR + 1, 2);
const FLINT_FOR_HIDE: Offer = Offer { give: BLOCK_FLINT, give_count: 4, take: BLOCK_HIDE, take_count: 1 };

fn a_stall() -> Arc<Context> {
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
    assert!(ctx.world.set_block(STALL.0, STALL.1, STALL.2, BLOCK_STALL));
    ctx
}

fn a_player(ctx: &Arc<Context>, id: PlayerId) -> (Arc<players::PlayerHandle>, tokio::sync::mpsc::Receiver<players::Outgoing>) {
    let feet = (f64::from(STALL.0) + 0.5, f64::from(FLOOR + 1), f64::from(STALL.2) + 2.5);
    let (tx, rx) = tokio::sync::mpsc::channel(1024);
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
    (handle, rx)
}

/// A stall put down by player 1 with `lots` lots of flint on its counter
/// at four flint for a hide, and the owner's handle.
fn stocked(ctx: &Arc<Context>, lots: u32) -> Arc<players::PlayerHandle> {
    let (owner, rx) = a_player(ctx, 1);
    std::mem::forget(rx);
    stall_placed(ctx, &owner, STALL);
    if lots > 0 {
        ctx.chests.lock().unwrap().edit(STALL, |store| store.add_within(STOCK, BLOCK_FLINT, 4 * lots));
    }
    open_chest(ctx, &owner, STALL);
    stall_offer(ctx, &owner, 0, Some(FLINT_FOR_HIDE));
    assert_eq!(ctx.stalls.lock().unwrap().get(STALL).unwrap().offer(0), Some(FLINT_FOR_HIDE));
    owner
}

fn refusals(rx: &mut tokio::sync::mpsc::Receiver<players::Outgoing>) -> Vec<Refusal> {
    let mut seen = Vec::new();
    while let Ok(message) = rx.try_recv() {
        if let players::Outgoing::Message(ServerMessage::StallRefused { why }) = message {
            seen.push(why);
        }
    }
    seen
}

fn pack_count(handle: &Arc<players::PlayerHandle>, block: primitive_shared::types::BlockId) -> u32 {
    handle.state.lock().unwrap().inventory.count(block)
}

#[test]
fn a_trade_at_a_stall_moves_exactly_the_lot_and_the_price() {
    let ctx = a_stall();
    let _owner = stocked(&ctx, 2);
    let (buyer, _rx) = a_player(&ctx, 2);
    buyer.state.lock().unwrap().inventory.add(BLOCK_HIDE, 3);
    open_chest(&ctx, &buyer, STALL);
    stall_buy(&ctx, &buyer, 0, FLINT_FOR_HIDE);
    assert_eq!(pack_count(&buyer, BLOCK_FLINT), 4);
    assert_eq!(pack_count(&buyer, BLOCK_HIDE), 2);
    let store = ctx.chests.lock().unwrap().contents(STALL);
    assert_eq!(store.count_within(STOCK, BLOCK_FLINT), 4);
    assert_eq!(store.count_within(TAKINGS, BLOCK_HIDE), 1);
}

#[test]
fn two_buyers_racing_for_the_last_lot_are_one_sale_and_one_refusal() {
    let ctx = a_stall();
    let _owner = stocked(&ctx, 1);
    let (first, mut first_rx) = a_player(&ctx, 2);
    let (second, mut second_rx) = a_player(&ctx, 3);
    for buyer in [&first, &second] {
        buyer.state.lock().unwrap().inventory.add(BLOCK_HIDE, 1);
        open_chest(&ctx, buyer, STALL);
    }
    // Both at once, from two threads, as two connections would.
    std::thread::scope(|scope| {
        for buyer in [&first, &second] {
            let ctx = &ctx;
            scope.spawn(move || stall_buy(ctx, buyer, 0, FLINT_FOR_HIDE));
        }
    });
    let won: Vec<bool> = [&first, &second].iter().map(|b| pack_count(b, BLOCK_FLINT) == 4).collect();
    let sales = won.iter().filter(|&&w| w).count();
    assert_eq!(sales, 1, "the last lot was sold {sales} times");
    let loser = if won[0] { &second } else { &first };
    assert_eq!(pack_count(loser, BLOCK_FLINT), 0, "the loser got flint");
    assert_eq!(pack_count(loser, BLOCK_HIDE), 1, "the loser paid for nothing");
    let store = ctx.chests.lock().unwrap().contents(STALL);
    assert_eq!(store.count_within(STOCK, BLOCK_FLINT), 0);
    assert_eq!(store.count_within(TAKINGS, BLOCK_HIDE), 1, "the till took two prices for one lot");
    let told = [refusals(&mut first_rx), refusals(&mut second_rx)].concat();
    assert_eq!(told, vec![Refusal::SoldOut], "the loser was not told why");
}

#[test]
fn a_price_changed_under_the_buyers_hand_is_refused_and_nothing_moves() {
    let ctx = a_stall();
    let owner = stocked(&ctx, 2);
    let (buyer, mut rx) = a_player(&ctx, 2);
    buyer.state.lock().unwrap().inventory.add(BLOCK_HIDE, 5);
    open_chest(&ctx, &buyer, STALL);
    let dearer = Offer { take_count: 5, ..FLINT_FOR_HIDE };
    stall_offer(&ctx, &owner, 0, Some(dearer));
    stall_buy(&ctx, &buyer, 0, FLINT_FOR_HIDE);
    assert_eq!(refusals(&mut rx), vec![Refusal::OfferChanged]);
    assert_eq!(pack_count(&buyer, BLOCK_HIDE), 5);
    assert_eq!(pack_count(&buyer, BLOCK_FLINT), 0);
}

#[test]
fn nobody_but_the_owner_can_price_stock_or_empty_a_stall() {
    let ctx = a_stall();
    let _owner = stocked(&ctx, 2);
    let (stranger, mut rx) = a_player(&ctx, 2);
    stranger.state.lock().unwrap().inventory.add(BLOCK_STONE, 5);
    open_chest(&ctx, &stranger, STALL);
    stall_offer(&ctx, &stranger, 0, Some(Offer { give_count: 1, ..FLINT_FOR_HIDE }));
    chest_move(&ctx, &stranger, (Side::Chest, 0), (Side::Pack, 5), primitive_shared::inventory::Portion::Whole);
    chest_bulk_move(&ctx, &stranger, false);
    chest_move(&ctx, &stranger, (Side::Pack, 0), (Side::Chest, 3), primitive_shared::inventory::Portion::Whole);
    assert_eq!(pack_count(&stranger, BLOCK_FLINT), 0, "a stranger took goods off the counter");
    assert_eq!(pack_count(&stranger, BLOCK_STONE), 5, "a stranger stocked somebody else's stall");
    assert_eq!(ctx.stalls.lock().unwrap().get(STALL).unwrap().offer(0), Some(FLINT_FOR_HIDE));
    let told = refusals(&mut rx);
    assert!(!told.is_empty() && told.iter().all(|&why| why == Refusal::NotYours), "{told:?}");
}

#[test]
fn the_owner_stocks_the_counter_but_cannot_put_anything_in_the_till() {
    let ctx = a_stall();
    let owner = stocked(&ctx, 0);
    owner.state.lock().unwrap().inventory.add(BLOCK_STONE, 5);
    let from = owner.state.lock().unwrap().inventory.slots().iter().position(|s| s.is_some_and(|s| s.block == BLOCK_STONE)).unwrap();
    chest_move(&ctx, &owner, (Side::Pack, from as u8), (Side::Chest, TAKINGS.start as u8), primitive_shared::inventory::Portion::Whole);
    assert_eq!(pack_count(&owner, BLOCK_STONE), 5, "the till took something by hand");
    chest_move(&ctx, &owner, (Side::Pack, from as u8), (Side::Chest, STOCK.start as u8), primitive_shared::inventory::Portion::Whole);
    assert_eq!(ctx.chests.lock().unwrap().contents(STALL).count_within(STOCK, BLOCK_STONE), 5);
}

#[test]
fn the_owner_takes_a_stall_down_into_their_pack_and_anybody_else_breaks_it_open() {
    // The owner's break: everything home, nothing on the floor.
    let ctx = a_stall();
    let owner = stocked(&ctx, 2);
    stall_broken(&ctx, &owner, STALL);
    spill_chest(&ctx, STALL);
    assert_eq!(pack_count(&owner, BLOCK_FLINT), 8, "the owner's goods did not come home");
    assert!(ctx.stalls.lock().unwrap().get(STALL).is_none(), "the stall outlived its block");

    // A stranger's: the goods spill, and not into the stranger's pack.
    let ctx = a_stall();
    let _owner = stocked(&ctx, 2);
    let (stranger, _rx) = a_player(&ctx, 2);
    stall_broken(&ctx, &stranger, STALL);
    assert!(ctx.chests.lock().unwrap().holds_anything(STALL), "a stranger's break emptied the counter");
    spill_chest(&ctx, STALL);
    assert_eq!(pack_count(&stranger, BLOCK_FLINT), 0);
    assert!(!ctx.chests.lock().unwrap().holds_anything(STALL));
    assert!(ctx.stalls.lock().unwrap().get(STALL).is_none());
}

#[test]
fn a_stall_survives_a_save_round_trip_with_its_offers_stock_and_takings() {
    let ctx = a_stall();
    let _owner = stocked(&ctx, 3);
    let (buyer, _rx) = a_player(&ctx, 2);
    buyer.state.lock().unwrap().inventory.add(BLOCK_HIDE, 1);
    open_chest(&ctx, &buyer, STALL);
    stall_buy(&ctx, &buyer, 0, FLINT_FOR_HIDE);

    let dir = std::env::temp_dir().join(format!("primitive_stall_save_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    crate::stores::save_stores(&ctx, &dir, crate::stores::Occasion::Command);

    let mut chests = containers::Chests::new();
    let mut stalls = stalls::Stalls::new();
    chests.load(&dir).expect("chests");
    stalls.load(&dir).expect("stalls");
    let store = chests.contents(STALL);
    assert_eq!(store.count_within(STOCK, BLOCK_FLINT), 8, "the counter came back wrong");
    assert_eq!(store.count_within(TAKINGS, BLOCK_HIDE), 1, "the till came back wrong");
    let stall = stalls.get(STALL).expect("the stall's record did not come back");
    assert_eq!(stall.owner, "player1");
    assert_eq!(stall.offer(0), Some(FLINT_FOR_HIDE));
    let _ = std::fs::remove_dir_all(&dir);
}
