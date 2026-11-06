use super::*;
use crate::types::{barrel_of, BLOCK_BARREL_GRAIN, BLOCK_JUG_WATER};

fn done(barrel_now: BlockId, held: Option<BlockId>) -> Done {
    match at_barrel(barrel_now, held, true) {
        Some(Ok(done)) => done,
        other => panic!("{held:?} at {barrel_now} came to {other:?}"),
    }
}

fn refused(barrel_now: BlockId, held: Option<BlockId>) -> Notice {
    match at_barrel(barrel_now, held, true) {
        Some(Err(why)) => why,
        other => panic!("{held:?} at {barrel_now} was not refused: {other:?}"),
    }
}

#[test]
fn a_jug_takes_four_milkings_and_refuses_a_fifth() {
    let mut jug = BLOCK_JUG;
    for n in 1..=JUG_MILKINGS {
        jug = jug_after_milking(jug).expect("a jug with room was refused");
        assert_eq!(milk_in_jug(jug), n);
    }
    assert_eq!(jug_after_milking(jug), Err(Notice::JugFullOfMilk));
}

#[test]
fn a_bowl_and_a_jug_of_milk_pour_into_an_empty_barrel_and_the_level_counts_bowls() {
    let first = done(BLOCK_BARREL, Some(BLOCK_BOWL_MILK));
    assert_eq!(first, Done { barrel: barrel(BLOCK_BARREL_MILK, 1), hand: Hand::Becomes(BLOCK_BOWL) });
    let second = done(first.barrel, Some(jug_of_milk(JUG_MILKINGS)));
    assert_eq!(level(second.barrel), Some(1 + JUG_MILKINGS));
    assert_eq!(second.hand, Hand::Becomes(BLOCK_JUG), "the jug was not emptied");
}

#[test]
fn a_jug_poured_into_a_nearly_full_barrel_keeps_what_did_not_fit() {
    let nearly = barrel(BLOCK_BARREL_MILK, BARREL_BOWLS - 1);
    let poured = done(nearly, Some(jug_of_milk(3)));
    assert_eq!(level(poured.barrel), Some(BARREL_BOWLS));
    assert_eq!(poured.hand, Hand::Becomes(jug_of_milk(2)));
    assert_eq!(refused(poured.barrel, Some(BLOCK_BOWL_MILK)), Notice::BarrelFull);
}

#[test]
fn rennet_sets_milk_and_is_refused_without_milk() {
    let milk = barrel(BLOCK_BARREL_MILK, 6);
    let renneted = done(milk, Some(BLOCK_RENNET));
    assert_eq!(renneted, Done { barrel: barrel(BLOCK_BARREL_RENNET, 6), hand: Hand::Spent });
    assert_eq!(refused(BLOCK_BARREL, Some(BLOCK_RENNET)), Notice::RennetWantsMilk);
    // Setting: nothing in or out.
    for held in [Some(BLOCK_BOWL_MILK), Some(BLOCK_SALT), Some(BLOCK_RENNET), None] {
        assert_eq!(refused(renneted.barrel, held), Notice::MilkSetting);
    }
    assert_eq!(crate::types::ripens_into(renneted.barrel), Some(barrel(BLOCK_BARREL_CURD, 6)));
}

#[test]
fn a_single_bowl_set_with_rennet_is_whey_and_no_cheese() {
    assert_eq!(set(barrel(BLOCK_BARREL_RENNET, 1)), barrel(BLOCK_BARREL_WHEY, 1));
}

#[test]
fn curd_comes_out_two_bowls_to_a_cheese_with_salt_and_leaves_whey() {
    let mut now = barrel(BLOCK_BARREL_CURD, 7);
    assert_eq!(refused(now, None), Notice::CurdWantsSalt);
    let mut cheeses = 0;
    while block_kind(now) == BLOCK_BARREL_CURD {
        let took = done(now, Some(BLOCK_SALT));
        assert_eq!(took.hand, Hand::SpentFor(BLOCK_CURD));
        now = took.barrel;
        cheeses += 1;
    }
    assert_eq!(cheeses, 7 / BOWLS_A_CHEESE as usize, "seven bowls made {cheeses} cheeses");
    assert_eq!(block_kind(now), BLOCK_BARREL_WHEY);
    // Whey refuses milk, and a bare hand tips it out clean.
    assert_eq!(refused(now, Some(BLOCK_BOWL_MILK)), Notice::BarrelHoldsWhey);
    assert_eq!(done(now, None), Done { barrel: BLOCK_BARREL, hand: Hand::Kept });
}

#[test]
fn milk_is_refused_by_water_and_grain_and_water_by_milk() {
    let water = barrel_of(crate::body::Water::Fresh, 3);
    assert_eq!(refused(water, Some(BLOCK_BOWL_MILK)), Notice::BarrelHoldsWater);
    let grain = BLOCK_BARREL_GRAIN | (2 << VARIANT_SHIFT);
    assert_eq!(refused(grain, Some(jug_of_milk(2))), Notice::BarrelHoldsGrain);
    let milk = barrel(BLOCK_BARREL_MILK, 3);
    assert_eq!(refused(milk, Some(BLOCK_JUG_WATER)), Notice::BarrelHoldsMilk);
    assert_eq!(refused(milk, None), Notice::BarrelHoldsMilk);
    // A jug of grain is a `BLOCK_JUG` with goods in it: it does not dip milk.
    assert_eq!(at_barrel(milk, Some(BLOCK_JUG), false), Some(Err(Notice::BarrelHoldsMilk)));
}

#[test]
fn water_and_grain_gestures_are_not_the_dairys() {
    assert_eq!(at_barrel(BLOCK_BARREL, Some(BLOCK_JUG_WATER), true), None);
    assert_eq!(at_barrel(BLOCK_BARREL, None, true), None);
    assert_eq!(at_barrel(barrel_of(crate::body::Water::Fresh, 3), Some(BLOCK_JUG), true), None);
    assert_eq!(at_barrel(BLOCK_BARREL, Some(BLOCK_SALT), true), None);
}

#[test]
fn milk_dipped_back_out_fills_a_jug_or_a_bowl() {
    let milk = barrel(BLOCK_BARREL_MILK, 5);
    assert_eq!(done(milk, Some(BLOCK_JUG)), Done { barrel: barrel(BLOCK_BARREL_MILK, 1), hand: Hand::Becomes(jug_of_milk(4)) });
    assert_eq!(done(barrel(BLOCK_BARREL_MILK, 1), Some(BLOCK_BOWL)), Done { barrel: BLOCK_BARREL, hand: Hand::Becomes(BLOCK_BOWL_MILK) });
}

#[test]
fn every_dairy_id_is_a_known_block_at_every_level() {
    for kind in [BLOCK_BARREL_MILK, BLOCK_BARREL_RENNET, BLOCK_BARREL_CURD, BLOCK_BARREL_WHEY] {
        for bowls in 1..=BARREL_BOWLS {
            let id = barrel(kind, bowls);
            assert!(crate::types::is_known_block(id), "{} at {bowls} is not a known block", crate::types::block_name(id));
            assert!(crate::types::is_barrel(id));
        }
    }
    for n in 1..=JUG_MILKINGS {
        assert!(crate::types::is_known_block(jug_of_milk(n)), "a jug of {n} milkings is not a known block");
    }
}
