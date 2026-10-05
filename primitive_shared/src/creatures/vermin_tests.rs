use super::*;
use crate::haunt::LIVED_IN;
use crate::types::{
    BLOCK_BERRIES, BLOCK_COBBLESTONE, BLOCK_COOKED_MEAT, BLOCK_DRIED_MEAT,
    BLOCK_DRIED_SALTED_MEAT, BLOCK_HIDE, BLOCK_SALTED_MEAT,
};

#[test]
fn rats_come_at_night_to_a_dark_place_somebody_lives_in() {
    assert!(may_appear(true, 0, LIVED_IN), "nothing came to a dark house at night");
}

#[test]
fn nothing_comes_to_a_wilderness_in_daylight() {
    // The three failures, one at a time, so the test says which rule
    // broke rather than that some rule did.
    assert!(!may_appear(false, 0, LIVED_IN * 4.0), "rats in the daytime");
    assert!(
        !may_appear(true, LIGHT_KEEPS_THEM_OUT, LIVED_IN * 4.0),
        "a lamp did not keep them out"
    );
    assert!(!may_appear(true, 0, 0.0), "rats in an empty wood");
    // ...and the one that matters most: a dark wood at midnight, far
    // from anybody, is still a wood.
    assert!(!may_appear(true, 0, LIVED_IN - 0.01));
}

#[test]
fn a_rat_spoils_what_is_on_a_rack() {
    // A rack with two skins on it, which is what a player leaves out
    // overnight.
    let rack = Stack::new(BLOCK_HIDE, 2);
    let after = gnaw(rack).expect("a rack stripped in one night");
    assert_eq!(after.block, BLOCK_HIDE);
    assert_eq!(after.count, 1, "the rat took more than one skin");
    // ...and the last one goes, so a rack left out long enough is a
    // rack with nothing on it.
    assert_eq!(gnaw(after), None);
}

#[test]
fn the_winter_store_comes_apart_one_rung_at_a_time() {
    let mut stack = Stack::new(BLOCK_DRIED_SALTED_MEAT, 4);
    stack = gnaw(stack).expect("the whole store went in one night");
    assert_eq!(stack.block, BLOCK_SALTED_MEAT, "the ladder skipped a rung");
    assert_eq!(stack.count, 3, "nothing was eaten");
    stack = gnaw(stack).expect("the store went");
    assert_eq!(stack.block, BLOCK_COOKED_MEAT, "salted meat did not come back to meat");
    // ...and once it is plain food it is only eaten, not spoiled again.
    let last = gnaw(stack).expect("the meat went");
    assert_eq!(last.block, BLOCK_COOKED_MEAT);
    assert_eq!(last.count, 1);
}

#[test]
fn a_single_haunch_of_the_winter_store_comes_down_a_rung_instead_of_vanishing() {
    let one = Stack::new(BLOCK_DRIED_SALTED_MEAT, 1);
    let after = gnaw(one).expect("one piece of the store vanished in one night");
    assert_eq!(after.block, BLOCK_SALTED_MEAT, "the ladder skipped a rung");
    assert_eq!(after.count, 1);
    let after = gnaw(after).expect("the salted piece vanished");
    assert_eq!(after.block, BLOCK_COOKED_MEAT, "salted meat did not come back to meat");
    // Only once it is plain food is the last piece eaten.
    assert_eq!(gnaw(after), None);
}

#[test]
fn a_big_winter_store_loses_one_piece_and_one_rung_a_night() {
    let after = gnaw(Stack::new(BLOCK_DRIED_SALTED_MEAT, 40)).expect("the store went");
    assert_eq!(after.block, BLOCK_SALTED_MEAT);
    assert_eq!(after.count, 39, "a big store lost more or less than one piece");
}

#[test]
fn spoiling_a_store_leaves_it_worth_less_and_never_worthless() {
    use crate::food::{rot_every, LAST_ROT_STAGE};
    for block in [BLOCK_DRIED_SALTED_MEAT, BLOCK_DRIED_MEAT, BLOCK_SALTED_MEAT] {
        let after = spoiled(block).expect("a store with no rung below it");
        assert!(
            rot_every(after) < rot_every(block),
            "{} spoiled into something that keeps as well",
            crate::types::block_name(block)
        );
        assert!(
            crate::food::nutrition(after).is_some(),
            "{} spoiled into something that is not food",
            crate::types::block_name(block)
        );
        // Fresh, not stale: see `spoiled`.
        assert!(crate::food::rot_stage(after) < LAST_ROT_STAGE);
    }
}

#[test]
fn a_rat_leaves_the_stone_and_takes_the_skin() {
    assert_eq!(wants(BLOCK_COBBLESTONE), Wants::Nothing);
    assert_eq!(wants(BLOCK_HIDE), Wants::Hide);
    assert_eq!(wants(BLOCK_DRIED_MEAT), Wants::Larder);
    assert_eq!(wants(BLOCK_BERRIES), Wants::Food);
    // A pick in a chest is a pick in the morning.
    let pick = Stack::new(BLOCK_COBBLESTONE, 12);
    assert_eq!(gnaw(pick), Some(pick));
}

#[test]
fn it_goes_for_the_skin_before_the_store_and_the_store_before_the_berries() {
    let chest = [
        Some(Stack::new(BLOCK_BERRIES, 10)),
        Some(Stack::new(BLOCK_COBBLESTONE, 10)),
        Some(Stack::new(BLOCK_DRIED_MEAT, 10)),
        Some(Stack::new(BLOCK_HIDE, 1)),
    ];
    assert_eq!(target_slot(&chest), Some(3));
    assert_eq!(target_slot(&chest[..3]), Some(2));
    assert_eq!(target_slot(&chest[..2]), Some(0));
    assert_eq!(target_slot(&chest[1..2]), None, "a rat robbed a box of rubble");
    assert_eq!(target_slot(&[]), None);
}

#[test]
fn what_a_rat_leaves_is_still_the_thing_somebody_made() {
    use crate::quality::Quality;
    let fine = Stack::new(BLOCK_DRIED_MEAT, 3).with_quality(Quality::from_fraction(1.0));
    let after = gnaw(fine).expect("the store went");
    assert_eq!(after.quality(), fine.quality(), "the rat re-cooked the meat");
}
