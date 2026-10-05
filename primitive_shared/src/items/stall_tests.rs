use super::*;
use crate::inventory::Stack;
use crate::types::{BLOCK_COBBLESTONE, BLOCK_FLINT, BLOCK_HIDE, BLOCK_STICK};

const FLINT_FOR_HIDE: Offer = Offer { give: BLOCK_FLINT, give_count: 4, take: BLOCK_HIDE, take_count: 1 };

fn stall_with(flint: u32) -> Inventory {
    let mut store = Inventory::chest();
    store.add_within(STOCK, BLOCK_FLINT, flint);
    store
}

fn pack_with(block: BlockId, count: u32) -> Inventory {
    let mut pack = Inventory::new();
    pack.add(block, count);
    pack
}

#[test]
fn an_offer_taken_moves_exactly_the_goods_both_ways() {
    let mut store = stall_with(10);
    let mut pack = pack_with(BLOCK_HIDE, 3);
    assert_eq!(trade(&FLINT_FOR_HIDE, &mut store, &mut pack), Ok(()));
    assert_eq!(pack.count(BLOCK_FLINT), 4, "the buyer did not get the lot");
    assert_eq!(pack.count(BLOCK_HIDE), 2, "the buyer did not pay exactly the price");
    assert_eq!(store.count_within(STOCK, BLOCK_FLINT), 6, "the counter did not give up exactly the lot");
    assert_eq!(store.count_within(TAKINGS, BLOCK_HIDE), 1, "the till did not get exactly the price");
    // And nothing was made or lost anywhere else.
    assert_eq!(store.count(BLOCK_FLINT) + pack.count(BLOCK_FLINT), 10);
    assert_eq!(store.count(BLOCK_HIDE) + pack.count(BLOCK_HIDE), 3);
}

#[test]
fn a_buyer_without_enough_of_the_price_gets_nothing_and_keeps_what_they_had() {
    let mut store = stall_with(10);
    let offer = Offer { take_count: 2, ..FLINT_FOR_HIDE };
    let mut pack = pack_with(BLOCK_HIDE, 1);
    let (store_before, pack_before) = (store.clone(), pack.clone());
    assert_eq!(trade(&offer, &mut store, &mut pack), Err(Refusal::CannotPay));
    assert_eq!(store.slots(), store_before.slots(), "a refused trade touched the stall");
    assert_eq!(pack.slots(), pack_before.slots(), "a refused trade touched the pack");
}

#[test]
fn a_counter_short_of_a_whole_lot_sells_nothing() {
    let mut store = stall_with(3);
    let mut pack = pack_with(BLOCK_HIDE, 1);
    assert_eq!(trade(&FLINT_FOR_HIDE, &mut store, &mut pack), Err(Refusal::SoldOut));
    assert_eq!(pack.count(BLOCK_HIDE), 1);
    assert_eq!(store.count(BLOCK_FLINT), 3);
}

#[test]
fn a_full_till_refuses_the_trade_whole() {
    let mut store = stall_with(10);
    for slot in TAKINGS {
        store.put_in_slot(slot, Stack::new(BLOCK_COBBLESTONE, crate::inventory::MAX_STACK));
    }
    let mut pack = pack_with(BLOCK_HIDE, 1);
    let (store_before, pack_before) = (store.clone(), pack.clone());
    assert_eq!(trade(&FLINT_FOR_HIDE, &mut store, &mut pack), Err(Refusal::TillFull));
    assert_eq!(store.slots(), store_before.slots());
    assert_eq!(pack.slots(), pack_before.slots());
}

#[test]
fn a_pack_with_no_room_for_the_goods_pays_nothing() {
    let mut store = stall_with(10);
    // Every square full of sticks but one holding two hides: paying one
    // leaves the other in its square, so nothing is freed for the flint.
    let mut pack = Inventory::new();
    for slot in 0..pack.slots().len() {
        pack.put_in_slot(slot, Stack::new(BLOCK_STICK, crate::types::stack_limit(BLOCK_STICK)));
    }
    pack.take_slot(0);
    pack.put_in_slot(0, Stack::new(BLOCK_HIDE, 2));
    let offer = Offer { take_count: 1, ..FLINT_FOR_HIDE };
    let (store_before, pack_before) = (store.clone(), pack.clone());
    assert_eq!(trade(&offer, &mut store, &mut pack), Err(Refusal::NoRoom));
    assert_eq!(store.slots(), store_before.slots(), "the till kept a price for goods never handed over");
    assert_eq!(pack.slots(), pack_before.slots());
}

#[test]
fn a_worn_tool_sold_off_a_stall_arrives_as_worn_as_it_was() {
    use crate::types::BLOCK_STONE_AXE;
    let mut store = Inventory::chest();
    store.put_in_slot(STOCK.start, Stack::worn(BLOCK_STONE_AXE, 1, 17));
    let offer = Offer { give: BLOCK_STONE_AXE, give_count: 1, take: BLOCK_HIDE, take_count: 1 };
    let mut pack = pack_with(BLOCK_HIDE, 1);
    assert_eq!(trade(&offer, &mut store, &mut pack), Ok(()));
    let axe = pack.slots().iter().flatten().find(|s| s.block == BLOCK_STONE_AXE).expect("no axe");
    assert_eq!(axe.damage, 17, "the stall mended the axe");
}

#[test]
fn only_the_counter_takes_things_by_hand() {
    assert!(STOCK.clone().all(|slot| accepts(slot, BLOCK_FLINT)));
    assert!(!TAKINGS.clone().any(|slot| accepts(slot, BLOCK_FLINT)), "the till can be filled by hand");
    assert!(!accepts(TAKINGS.end, BLOCK_FLINT));
}

#[test]
fn a_price_of_nothing_or_of_no_known_thing_is_not_an_offer() {
    assert!(FLINT_FOR_HIDE.is_valid());
    assert!(!Offer { take_count: 0, ..FLINT_FOR_HIDE }.is_valid());
    assert!(!Offer { give_count: MAX_LOT + 1, ..FLINT_FOR_HIDE }.is_valid());
    assert!(!Offer { take: BLOCK_AIR, ..FLINT_FOR_HIDE }.is_valid());
    assert!(!Offer { give: 0x3ff, ..FLINT_FOR_HIDE }.is_valid());
}
