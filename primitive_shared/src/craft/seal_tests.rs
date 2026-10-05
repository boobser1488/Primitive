use super::*;
use crate::body::Water;
use crate::inventory::filled_jug;
use crate::types::{jug_of, jug_of_like, BLOCK_BERRIES, BLOCK_FLOUR, BLOCK_GRAIN, BLOCK_ROTTEN, BLOCK_SALTED_MEAT};

#[test]
fn a_seal_is_the_jug_kept_whole_and_breaking_it_gives_the_jug_back() {
    let grain = filled_jug(BLOCK_GRAIN, 12);
    for seal in Seal::ALL {
        let sealed = sealed_with(&grain, seal).expect("a jug of grain refused a seal");
        assert_eq!(block_kind(sealed.block), BLOCK_JUG_SEALED);
        assert_eq!(seal_of(sealed.block), Some(seal));
        assert_eq!(sealed_contents(&sealed), Some((BLOCK_GRAIN, 12)), "the grain was lost under the {seal:?}");
        assert!(crate::types::is_known_block(sealed.block), "a jug sealed with {seal:?} is an id nobody knows");
        assert_eq!(broken_open(&sealed), Some(grain), "breaking the {seal:?} did not give the jug back");
    }
    let shell = Stack::new(jug_of_like(Water::Salt, BLOCK_JUG | JUG_SHELL), 1);
    let sealed = sealed_with(&shell, Seal::Wax).unwrap();
    assert!(is_shell(sealed.block), "an eggshell sealed stopped being one");
    assert_eq!(broken_open(&sealed).map(|s| s.block), Some(shell.block), "the sea in the shell became another water");
}

#[test]
fn an_empty_jug_and_a_working_must_are_not_sealed() {
    assert_eq!(sealed_with(&Stack::new(BLOCK_JUG, 1), Seal::Clay), Err(Refusal::Empty));
    assert_eq!(sealed_with(&Stack::new(BLOCK_JUG_MUST, 1), Seal::Resin), Err(Refusal::StillWorking));
    assert_eq!(sealed_with(&Stack::new(BLOCK_GRAIN, 4), Seal::Wax), Err(Refusal::NotAVessel));
    let sealed = sealed_with(&Stack::new(jug_of(Water::Fresh), 1), Seal::Wax).unwrap();
    assert_eq!(sealed_with(&sealed, Seal::Clay), Err(Refusal::NotAVessel), "a seal went on over a seal");
}

#[test]
fn a_sealed_jug_is_no_jug_to_anything_that_drinks_pours_or_fills() {
    // The whole argument for a kind of its own: every jug path asks
    // these, and a sealed jug must answer no to all of them.
    for open in [Stack::new(jug_of(Water::Fresh), 1), filled_jug(BLOCK_GRAIN, 3), Stack::new(BLOCK_JUG_MEAD, 1)] {
        let sealed = sealed_with(&open, Seal::Resin).unwrap();
        assert!(!crate::types::is_vessel(sealed.block), "{} drinks as a vessel", sealed.block);
        assert!(crate::types::filled_vessel(sealed.block).is_none());
        assert!(crate::types::emptied_vessel(sealed.block).is_none());
        assert!(!crate::types::opens_as_vessel(sealed.block));
        assert!(jug_contents(&sealed).is_none(), "a sealed jug's goods can be poured out");
        assert!(!spills(sealed.block), "a sealed jug tips out");
    }
}

#[test]
fn sealed_food_goes_off_at_a_quarter_of_the_open_jugs_pace() {
    let open = filled_jug(BLOCK_BERRIES, 10);
    let sealed = sealed_with(&open, Seal::Wax).unwrap();
    let (mut a, mut b) = (open, sealed);
    let (mut open_rotted, mut sealed_rotted) = (None, None);
    for step in 1..=200u64 {
        if let Some(next) = aged_inside(&a, step) {
            a = next;
        }
        if let Some(next) = aged_inside(&b, step) {
            b = next;
        }
        if open_rotted.is_none() && goods_inside(&a).is_some_and(|(g, _)| g == BLOCK_ROTTEN) {
            open_rotted = Some(step);
        }
        if sealed_rotted.is_none() && goods_inside(&b).is_some_and(|(g, _)| g == BLOCK_ROTTEN) {
            sealed_rotted = Some(step);
        }
    }
    let (open_rotted, sealed_rotted) = (open_rotted.expect("open berries never rotted"), sealed_rotted.expect("sealed berries never rotted"));
    assert!(
        sealed_rotted >= open_rotted * 4 - 4,
        "sealed berries rotted at step {sealed_rotted}, open at {open_rotted}: not a quarter of the pace"
    );
    assert_eq!(seal_of(b.block), Some(Seal::Wax), "the seal came off with age");
    // The larder keeps its own ladder under a seal too.
    let salted = sealed_with(&filled_jug(BLOCK_SALTED_MEAT, 4), Seal::Clay).unwrap();
    assert!(aged_inside(&salted, 4).is_none(), "salted meat under a seal aged on a step it would not have open");
}

#[test]
fn a_soaking_wets_the_flour_in_an_open_jug_and_not_in_a_sealed_one() {
    let open = filled_jug(BLOCK_FLOUR, 16);
    let wet = wetted_inside(&open).expect("a swim did not reach the flour in an open jug");
    assert!(crate::wet::is_wet(goods_inside(&wet).unwrap().0));
    assert_eq!(dried_inside(&wet), Some(open), "the fire did not dry the flour in the jug");
    let sealed = sealed_with(&open, Seal::Resin).unwrap();
    assert!(wetted_inside(&sealed).is_none(), "the river got into a sealed jug");
    let grain = filled_jug(BLOCK_GRAIN, 16);
    assert!(wetted_inside(&grain).is_some(), "an open jug of grain kept dry through a swim");
    assert!(wetted_inside(&sealed_with(&grain, Seal::Wax).unwrap()).is_none());
}

#[test]
fn an_open_jug_of_water_dries_out_in_a_day_of_heat_and_a_sealed_one_never() {
    let mut jug = Stack::new(jug_of(Water::Fresh), 1);
    assert!(evaporated(&jug, 20.0).is_none(), "water went to the air on a mild day");
    for _ in 0..EVAPORATES_IN_STEPS - 1 {
        jug = evaporated(&jug, 38.0).unwrap();
        assert_eq!(block_kind(jug.block), BLOCK_JUG_WATER, "the jug was dry before the day was out");
        assert!(jug_contents(&jug).is_none(), "the heat's count reads as goods");
    }
    jug = evaporated(&jug, 38.0).unwrap();
    assert_eq!(jug.block, BLOCK_JUG, "a day in the heat left water in an open jug");
    let sealed = sealed_with(&Stack::new(jug_of(Water::Fresh), 1), Seal::Resin).unwrap();
    assert!(evaporated(&sealed, 45.0).is_none());
}

#[test]
fn clay_gives_in_water_wax_in_heat_and_resin_in_neither() {
    let water = Stack::new(jug_of(Water::Fresh), 1);
    let by = |seal| sealed_with(&water, seal).unwrap();
    assert_eq!(given_way(&by(Seal::Clay), 15.0, true), Some(water), "a clay plug survived the river");
    assert!(given_way(&by(Seal::Clay), 40.0, false).is_none(), "a clay plug ran in the sun");
    assert_eq!(given_way(&by(Seal::Wax), WAX_SOFTENS_C, false), Some(water), "wax held in the heat");
    assert!(given_way(&by(Seal::Wax), 20.0, true).is_none(), "a wax seal washed off");
    assert!(given_way(&by(Seal::Resin), 50.0, true).is_none(), "resin gave way");
}

#[test]
fn a_swim_wets_the_open_jugs_flour_softens_clay_and_leaves_wax_and_resin_dry() {
    use crate::inventory::Inventory;
    use crate::wet::{weather_inventory, PackWeather};
    let flour = filled_jug(BLOCK_FLOUR, 16);
    let mut pack = Inventory::new();
    pack.put_in_slot(0, flour);
    pack.put_in_slot(1, sealed_with(&flour, Seal::Wax).unwrap());
    pack.put_in_slot(2, sealed_with(&flour, Seal::Resin).unwrap());
    pack.put_in_slot(3, sealed_with(&flour, Seal::Clay).unwrap());
    assert!(clay_sealed_in(&pack));
    assert!(weather_inventory(&mut pack, PackWeather::Soak));
    let inside = |slot: usize| goods_inside(&pack.slots()[slot].unwrap()).unwrap().0;
    assert!(crate::wet::is_wet(inside(0)), "the swim did not reach the flour in an open jug");
    assert!(!crate::wet::is_wet(inside(1)) && !crate::wet::is_wet(inside(2)), "the swim got under wax or resin");
    assert!(is_sealed(pack.block_in(1).unwrap()) && is_sealed(pack.block_in(2).unwrap()));
    assert!(!is_sealed(pack.block_in(3).unwrap()), "a clay seal came out of the river whole");
    assert!(crate::wet::is_wet(inside(3)), "the flour under the clay stayed dry once the clay was mud");
    assert!(!clay_sealed_in(&pack));
}

#[test]
fn the_seals_ids_stay_in_the_room_held_for_them() {
    // 900..=919 is this work's; 920..=959 belong to two other branches
    // that land beside it. A sealed kind outside the room is a collision
    // waiting for the merge.
    for id in [BLOCK_JUG_SEALED, BLOCK_JUG_WATER_SEALED, BLOCK_JUG_MEAD_SEALED] {
        assert!((900..=919).contains(&id), "{id} is outside the seal's room");
        assert!(crate::blocks::is_defined(id), "{id} has no row");
        assert!(crate::types::is_item(id), "a sealed jug is not an item a hand lays down");
        assert!(crate::types::can_be_set_down(id), "a sealed jug cannot be set down");
        assert_eq!(crate::types::stack_limit(id), 1, "sealed jugs stack");
    }
}

#[test]
fn what_tips_out_leaves_the_same_jug_empty() {

    let shell = Stack::worn(jug_of_like(Water::Fresh, BLOCK_JUG | JUG_SHELL), 1, 0x7F00_0000);
    let empty = tipped_out(&shell);
    assert_eq!(empty.block, BLOCK_JUG | JUG_SHELL);
    assert_eq!(empty.damage, 0x7F00_0000, "the maker's grade ran out with the water");
    assert!(spills(BLOCK_JUG_MEAD) && spills(jug_of(Water::Salt)) && !spills(BLOCK_JUG));
}
