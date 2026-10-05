use super::*;
use crate::inventory::Stack;
use crate::types::BLOCK_STONE;

fn loaded(hides: u32) -> Inventory {
    let mut contents = Inventory::new();
    if hides > 0 {
        contents.put_in_slot(HIDE_SLOT, Stack::new(BLOCK_HIDE, hides));
    }
    contents
}

#[test]
fn a_haunch_dries_by_the_same_rules_as_a_skin() {
    // The extension point, used: raw meat goes on the frame, dried
    // meat comes off it, and every rule in this file -- one at a
    // time, a full tray stops it -- applies without a word of new
    // code.
    use crate::types::{BLOCK_DRIED_MEAT, BLOCK_RAW_MEAT};
    assert_eq!(cures_into(BLOCK_RAW_MEAT), Some(BLOCK_DRIED_MEAT));
    assert!(accepts(HIDE_SLOT, BLOCK_RAW_MEAT));
    assert!(!accepts(LEATHER_SLOT, BLOCK_DRIED_MEAT));

    let mut contents = Inventory::new();
    contents.put_in_slot(HIDE_SLOT, Stack::new(BLOCK_RAW_MEAT, 2));
    assert_eq!(curing(&contents), Some(BLOCK_DRIED_MEAT));
    assert!(complete(&mut contents));
    assert_eq!(contents.count_in(HIDE_SLOT), 1);
    assert_eq!(contents.count(BLOCK_DRIED_MEAT), 1);
}

#[test]
fn nothing_but_a_skin_goes_on_a_frame() {
    assert!(accepts(HIDE_SLOT, BLOCK_HIDE));
    assert!(!accepts(HIDE_SLOT, BLOCK_STONE));
    // The tray is the rack's, not the player's: filling it by hand
    // is how a rack gets jammed with something it will never move.
    assert!(!accepts(LEATHER_SLOT, BLOCK_LEATHER));
    assert!(!accepts(LEATHER_SLOT, BLOCK_HIDE));
}

#[test]
fn a_skin_cures_into_leather_one_at_a_time() {
    let mut contents = loaded(3);
    assert_eq!(curing(&contents), Some(BLOCK_LEATHER));
    assert!(complete(&mut contents));
    assert_eq!(contents.count_in(HIDE_SLOT), 2, "it took more than one skin");
    assert_eq!(contents.count_in(LEATHER_SLOT), 1);
}

#[test]
fn an_empty_frame_is_curing_nothing() {
    assert_eq!(curing(&loaded(0)), None);
    assert!(!complete(&mut loaded(0)));
}

#[test]
fn the_meat_rack_refuses_a_hide_and_the_frame_refuses_a_fish() {
    use crate::types::{BLOCK_BEAR_HIDE, BLOCK_KELP_FROND, BLOCK_PELT, BLOCK_RAW_FISH, BLOCK_SALTED_MEAT};
    let larder = Trade::of(BLOCK_DRYING_RACK).expect("the big rack plies a trade");
    let frame = Trade::of(BLOCK_HIDE_FRAME).expect("the frame plies a trade");
    assert_eq!((larder, frame), (Trade::Larder, Trade::Skins));
    for skin in [BLOCK_HIDE, BLOCK_PELT, BLOCK_BEAR_HIDE] {
        assert!(!accepts_on(larder, HIDE_SLOT, skin), "the meat rack took a skin ({skin})");
        assert!(accepts_on(frame, HIDE_SLOT, skin), "the frame refused a skin ({skin})");
        assert!(refused_for_its_trade(larder, skin), "the larder said nothing about where {skin} goes");
    }
    for food in [BLOCK_RAW_FISH, BLOCK_RAW_MEAT, BLOCK_SALTED_MEAT, BLOCK_KELP_FROND] {
        assert!(!accepts_on(frame, HIDE_SLOT, food), "the frame took food ({food})");
        assert!(accepts_on(larder, HIDE_SLOT, food), "the larder refused food ({food})");
        assert!(refused_for_its_trade(frame, food));
    }
    // ...and a stone is nobody's work, which is not the refusal with words.
    assert!(!refused_for_its_trade(frame, BLOCK_STONE));
}

#[test]
fn peat_goes_on_neither_rack_but_a_sod_left_on_one_still_finishes() {
    // Peat dries on the ground now. What a save left on a rack is not
    // stranded: the drying asks `cures_into`, which still knows it.
    for trade in [Trade::Larder, Trade::Skins] {
        assert!(!accepts_on(trade, HIDE_SLOT, BLOCK_PEAT), "{trade:?} took peat");
    }
    let mut contents = Inventory::new();
    contents.put_in_slot(HIDE_SLOT, Stack::new(BLOCK_PEAT, 1));
    assert_eq!(curing(&contents), Some(BLOCK_DRIED_PEAT));
}

#[test]
fn everything_that_cures_but_peat_has_exactly_one_rack() {
    // The split must not strand a row of `cures_into`: a thing that
    // cures and that neither rack takes is a thing nobody can make.
    for &(id, _) in crate::types::ALL_BLOCK_IDS {
        if cures_into(id).is_none() || block_kind(id) == BLOCK_PEAT {
            continue;
        }
        let racks = [Trade::Larder, Trade::Skins].iter().filter(|trade| trade.takes(id)).count();
        assert_eq!(racks, 1, "{id} cures, and {racks} racks take it");
    }
}

#[test]
fn a_full_tray_stops_it_rather_than_losing_the_leather() {
    // The rule that makes a rack safe to leave: come back to a full
    // tray and the skins are still skins, waiting.
    let mut contents = loaded(2);
    contents.put_in_slot(
        LEATHER_SLOT,
        Stack::new(BLOCK_LEATHER, crate::inventory::MAX_STACK),
    );
    assert_eq!(curing(&contents), None);
    assert!(!complete(&mut contents));
    assert_eq!(contents.count_in(HIDE_SLOT), 2, "a skin went nowhere");
}
