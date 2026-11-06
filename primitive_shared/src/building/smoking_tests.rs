use super::*;
use crate::types::*;

fn fire(smouldering: bool, resinous: bool, under: bool) -> Fire {
    Fire { smouldering, resinous, under }
}

#[test]
fn an_open_rack_over_a_smouldering_fire_is_not_in_the_smoke() {
    // The wind takes it sideways: what an open rack over green wood buys is
    // the drying a fire always bought, not a smoked haunch.
    let smoke = Smoke::round(&[fire(true, false, true)], false, 0.0);
    assert_eq!(smoke.cold, 0.0, "an open rack smoked: {smoke:?}");
    assert!(!smoke.hot, "a smouldering fire cooked the meat over it");
}

#[test]
fn a_roof_over_a_smouldering_fire_keeps_the_smoke_in() {
    let smoke = Smoke::round(&[fire(true, false, true)], true, 0.0);
    assert!(smoke.cold >= SMOKE_ENOUGH, "the smoke under a roof did not smoke: {smoke:?}");
    assert!(smoke.cold_pace() < 1.0, "a lean-to smoked as fast as a shut shed");
}

#[test]
fn a_shed_full_of_smoke_smokes_at_the_full_pace() {
    let shed = Smoke::round(&[fire(true, false, false)], true, 1.0);
    let roof = Smoke::round(&[fire(true, false, false)], true, 0.0);
    assert_eq!(shed.cold_pace(), 1.0, "a shut shed full of smoke did not smoke at the full pace");
    assert!(shed.cold_pace() > roof.cold_pace(), "walls bought nothing over a roof");
}

#[test]
fn a_clean_fire_under_the_frame_cooks_and_one_beside_it_does_not() {
    assert!(Smoke::round(&[fire(false, false, true)], true, 0.0).hot);
    assert!(!Smoke::round(&[fire(false, false, false)], true, 0.0).hot, "a fire across the camp cooked the rack");
    // ...and green wood under it smokes rather than cooks.
    assert!(!Smoke::round(&[fire(false, false, true), fire(true, false, false)], true, 0.0).hot);
}

#[test]
fn resin_in_the_fire_makes_the_smoke_bitter_and_none_does_not() {
    assert!(Smoke::round(&[fire(true, true, true)], true, 0.0).bitter);
    assert!(!Smoke::round(&[fire(true, false, true)], true, 0.0).bitter);
    // No smoke reaching the meat, nothing to taste of.
    assert!(!Smoke::round(&[fire(true, true, true)], false, 0.0).bitter, "an open rack tasted of a smoke it never had");
}

#[test]
fn the_needle_trees_and_the_resin_smoke_bitter_and_the_broadleaves_do_not() {
    for bitter in [BLOCK_FIR_LOG, BLOCK_PINE_LOG, BLOCK_FIR_PLANKS, BLOCK_PINE_PLANKS, BLOCK_RESIN] {
        assert!(smokes_bitter(bitter), "{bitter} smoked clean");
        assert!(smokes_bitter(crate::wood::green(bitter)), "a green {bitter} smoked clean");
    }
    for clean in [BLOCK_LOG, BLOCK_BIRCH_LOG, BLOCK_WILLOW_LOG, BLOCK_SAXAUL_LOG, BLOCK_PLANKS, BLOCK_STICK] {
        assert!(!smokes_bitter(clean), "{clean} smoked bitter");
    }
}

#[test]
fn what_comes_off_is_where_most_of_its_time_was_spent() {
    let dried = Earned::default();
    assert_eq!(finished(BLOCK_RAW_MEAT, dried), Some(BLOCK_DRIED_MEAT));
    let smoked = Earned { smoked: 0.9, ..Earned::default() };
    assert_eq!(finished(BLOCK_RAW_MEAT, smoked), Some(BLOCK_SMOKED_MEAT));
    assert_eq!(finished(BLOCK_HARE_MEAT, smoked), Some(BLOCK_SMOKED_MEAT), "a hare smoked into something else");
    assert_eq!(finished(BLOCK_RAW_FISH, smoked), Some(BLOCK_SMOKED_FISH));
    assert_eq!(finished(BLOCK_SALTED_MEAT, smoked), Some(BLOCK_SMOKED_SALTED_MEAT));
    assert_eq!(finished(BLOCK_SALTED_FISH, smoked), Some(BLOCK_SMOKED_SALTED_FISH));
    // A haunch smoked for a third of its time and dried for the rest dried.
    let a_little = Earned { smoked: 0.3, ..Earned::default() };
    assert_eq!(finished(BLOCK_RAW_MEAT, a_little), Some(BLOCK_DRIED_MEAT));
    // Over the coals: cooked.
    let cooked = Earned { hot: 0.9, ..Earned::default() };
    assert_eq!(finished(BLOCK_RAW_MEAT, cooked), Some(BLOCK_COOKED_MEAT));
    assert_eq!(finished(BLOCK_RAW_FISH, cooked), Some(BLOCK_COOKED_FISH));
    // Kelp and grass dry whatever the smoke did.
    assert_eq!(finished(BLOCK_KELP_FROND, smoked), Some(BLOCK_DRIED_KELP));
    assert_eq!(finished(BLOCK_FIBER, cooked), Some(BLOCK_HAY));
}

#[test]
fn a_haunch_smoked_mostly_in_resin_comes_off_bitter() {
    let bitter = finished(BLOCK_RAW_MEAT, Earned { smoked: 1.0, hot: 0.0, bitter: 0.8 }).unwrap();
    assert_eq!(block_kind(bitter), BLOCK_SMOKED_MEAT);
    assert!(is_bitter(bitter));
    let clean = finished(BLOCK_RAW_MEAT, Earned { smoked: 1.0, hot: 0.0, bitter: 0.2 }).unwrap();
    assert!(!is_bitter(clean), "one pine log at the start soured the whole haunch");
}

#[test]
fn a_bitter_haunch_feeds_less_than_the_sun_dried_strip() {
    // The line `BITTER_WORTH` is chosen by: resin smoke is a loss, not a
    // cheaper way to a good meal.
    let clean = crate::food::nutrition(BLOCK_SMOKED_MEAT).unwrap();
    let bitter = crate::food::nutrition(bittered(BLOCK_SMOKED_MEAT)).unwrap();
    let dried = crate::food::nutrition(BLOCK_DRIED_MEAT).unwrap();
    let cooked = crate::food::nutrition(BLOCK_COOKED_MEAT).unwrap();
    assert!(clean > dried && clean < cooked, "smoked is not between the strip and the roast: {clean}");
    assert!(bitter < dried, "a bitter haunch fed as well as dried meat: {bitter} against {dried}");
}

#[test]
fn the_bitterness_survives_the_meat_going_off() {
    // `with_rot_stage` rebuilds the id from its kind, and used to drop every
    // bit above it: a bitter haunch came out of its first night clean.
    let bitter = bittered(BLOCK_SMOKED_MEAT);
    let older = crate::food::with_rot_stage(bitter, 3);
    assert!(is_bitter(older), "the bitterness was lost to the clock");
    assert_eq!(crate::food::rot_stage(older), 3);
    // ...and nothing else picks the bit up.
    assert!(!is_bitter(crate::food::with_rot_stage(BLOCK_SMOKED_MEAT, 3)));
    assert_eq!(bittered(BLOCK_DRIED_MEAT), BLOCK_DRIED_MEAT, "a dried strip was marked bitter");
}

#[test]
fn salted_then_smoked_keeps_longest_of_the_whole_larder() {
    let lasts = |block: BlockId| crate::food::rot_every(block) / u32::from(crate::food::rot_per_step(block));
    assert!(lasts(BLOCK_SMOKED_MEAT) > lasts(BLOCK_DRIED_MEAT), "smoke kept no better than the wind");
    assert!(lasts(BLOCK_SMOKED_FISH) > lasts(BLOCK_DRIED_FISH));
    assert!(lasts(BLOCK_SMOKED_MEAT) > lasts(BLOCK_COOKED_MEAT) * 20, "smoked meat does not keep for weeks");
    for longest in [BLOCK_SMOKED_SALTED_MEAT, BLOCK_SMOKED_SALTED_FISH] {
        for other in [
            BLOCK_DRIED_SALTED_MEAT,
            BLOCK_DRIED_SALTED_FISH,
            BLOCK_SMOKED_MEAT,
            BLOCK_PEMMICAN,
        ] {
            assert!(lasts(longest) > lasts(other), "{longest} does not outlast {other}");
        }
    }
}

#[test]
fn a_gnawed_smoked_haunch_is_one_rung_down() {
    use crate::vermin::{spoiled, wants, Wants};
    for smoked in [BLOCK_SMOKED_MEAT, BLOCK_SMOKED_FISH, BLOCK_SMOKED_SALTED_MEAT, BLOCK_SMOKED_SALTED_FISH] {
        assert_eq!(wants(smoked), Wants::Larder, "a rat does not count {smoked} as the larder");
        assert_eq!(wants(bittered(smoked)), Wants::Larder);
    }
    assert_eq!(spoiled(BLOCK_SMOKED_SALTED_MEAT), Some(BLOCK_SALTED_MEAT));
    assert_eq!(spoiled(BLOCK_SMOKED_MEAT), Some(BLOCK_COOKED_MEAT));
    assert_eq!(spoiled(BLOCK_SMOKED_FISH), Some(BLOCK_RAW_FISH));
}

#[test]
fn the_smoked_pieces_hang_in_their_own_colour_on_the_ridge() {
    use crate::rack::{hanging_index, HANGING};
    let meat = hanging_index(BLOCK_SMOKED_MEAT);
    let fish = hanging_index(BLOCK_SMOKED_FISH);
    assert!(meat != 0 && fish != 0, "a smoked piece hangs as a bare ridge");
    assert_ne!(meat, hanging_index(BLOCK_DRIED_MEAT), "smoked meat looks dried on the rack");
    assert_eq!(hanging_index(BLOCK_SMOKED_SALTED_MEAT), meat);
    assert_eq!(hanging_index(bittered(BLOCK_SMOKED_FISH)), fish);
    assert_eq!(HANGING[meat as usize], Some(BLOCK_SMOKED_MEAT));
}

#[test]
fn a_tray_full_of_something_else_takes_no_smoked_piece() {
    use crate::inventory::{Inventory, Stack};
    use crate::rack::{complete_as, has_room_for, HIDE_SLOT, LEATHER_SLOT};
    let mut contents = Inventory::new();
    contents.put_in_slot(HIDE_SLOT, Stack::new(BLOCK_RAW_MEAT, 2));
    contents.put_in_slot(LEATHER_SLOT, Stack::new(BLOCK_DRIED_MEAT, 3));
    assert!(!has_room_for(&contents, BLOCK_SMOKED_MEAT));
    assert!(!complete_as(&mut contents, BLOCK_SMOKED_MEAT), "a smoked haunch went onto a pile of dried ones");
    assert_eq!(contents.count_in(HIDE_SLOT), 2, "the haunch left the frame with nowhere to go");
    contents.take_slot(LEATHER_SLOT);
    assert!(complete_as(&mut contents, BLOCK_SMOKED_MEAT));
    assert_eq!(contents.count_in(LEATHER_SLOT), 1);
    assert_eq!(contents.count_in(HIDE_SLOT), 1);
}
