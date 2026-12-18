use super::*;
use crate::types::{BLOCK_DIRT, BLOCK_FLOWER, BLOCK_STONE};

const SHADE: WiltAir = WiltAir { temperature_c: 18.0, sun: false, wet: false, damp: false };

fn steps_to_die(air: WiltAir) -> u64 {
    let mut plant = rooted(BLOCK_FLOWER).unwrap();
    for step in 1..10_000 {
        plant = wilted(plant, step, air);
        if plant == BLOCK_WITHERED_CROP {
            return step;
        }
    }
    panic!("a flower out of the ground in {air:?} never died");
}

#[test]
fn mowing_turf_takes_the_blades_and_keeps_the_turf() {
    let cut = mown(BLOCK_GRASS).expect("turf could not be mown");
    assert!(is_mown(cut));
    assert_eq!(block_kind(cut), BLOCK_GRASS, "mown turf stopped being turf");
    assert_eq!(mown(cut), None, "mown turf was mown again");
    assert_eq!(regrown(cut), BLOCK_GRASS);
    assert!(crate::types::is_known_block(cut), "mown turf is an id the anti-cheat refuses");
    assert_eq!(mown(BLOCK_DIRT), None);
    // ...and on a lip, which stays the lip it was.
    for quarters in 1..crate::dig::SLICES {
        let lip = crate::dig::lowered(BLOCK_GRASS, quarters);
        let cut = mown(lip).expect("a lip could not be mown");
        assert!(crate::dig::is_turf_lip(cut), "a mown lip stopped being a lip");
        assert_eq!(crate::dig::left(cut), crate::dig::left(lip), "mowing a lip changed its height");
        assert!(crate::types::is_known_block(cut), "a mown lip is an id the anti-cheat refuses");
        assert_eq!(regrown(cut), lip);
    }
}

/// «трава не имеет коллизии, сломал что то или поставил трава появилась
/// вновь» -- the savanna and the desert. Their straw blades are drawn on dry
/// turf and on the sandy soils, and only the green turf could be mown, so a
/// break on them mowed nothing and the next remesh grew the blades back.
#[test]
fn the_dry_grounds_are_mown_as_the_meadow_is_and_stay_mown_as_they_are_dug() {
    use crate::dig::{bite, next_bite, Side, SLICES};
    use crate::types::{is_known_block, BLOCK_DRY_TURF, BLOCK_LATERITE, BLOCK_SAND, BLOCK_SANDY_SOIL, BLOCK_SOLONCHAK};
    for ground in [BLOCK_DRY_TURF, BLOCK_SANDY_SOIL, BLOCK_LATERITE, BLOCK_SOLONCHAK] {
        let cut = mown(ground).unwrap_or_else(|| panic!("{ground}: could not be mown"));
        assert!(is_mown(cut) && !is_mown(ground), "{ground}: the mown bit is not read back");
        assert_eq!(block_kind(cut), ground, "{ground}: mowing changed what the ground is");
        assert_eq!(regrown(cut), ground);
        assert!(is_known_block(cut), "{ground}: mown, it is an id the anti-cheat refuses");
        // A swing from above is the mow, as on the meadow...
        assert_eq!(next_bite(ground, Side::PosY), Some(cut), "{ground}: the first swing from above did not mow");
        // ...and from a side the dig it always was, with no blades to spare.
        for from in [Side::PosX, Side::NegX, Side::NegY, Side::PosZ, Side::NegZ] {
            let bitten = next_bite(ground, from).expect("a side swing took nothing");
            assert_eq!(bite(bitten), Some((from, 1)), "{ground}: bitten from {from:?}, the face was misread");
            assert!(!is_mown(bitten), "{ground}: bitten from {from:?}, it reads as mown");
            assert!(mown(bitten).is_none(), "{ground}: bitten from {from:?}, it reads as mowable");
        }
        // Dug down from above after the mow: stubble all the way, never the
        // blades back, and the bite still the top's.
        let mut at = next_bite(cut, Side::PosY).expect("a mown ground took no quarter");
        for gone in 1..SLICES {
            assert!(is_mown(at), "{ground}: {gone} quarters down, the blades grew back");
            assert_eq!(bite(at), Some((Side::PosY, gone)), "{ground}: the mown top's bite was misread");
            assert!(is_known_block(at), "{ground}: a mown top {gone} down is refused");
            assert_eq!(bite(regrown(at)), Some((Side::PosY, gone)), "{ground}: growing back changed the dig");
            match next_bite(at, Side::PosY) {
                Some(next) => at = next,
                None => break,
            }
        }
        // A top bitten before any mow is mown too, and keeps its height.
        let lowered = regrown(next_bite(cut, Side::PosY).unwrap());
        let lower_cut = mown(lowered).expect("a ground bitten from the top could not be mown");
        assert_eq!(crate::dig::left(lower_cut), crate::dig::left(lowered));
    }
    assert_eq!(mown(BLOCK_SAND), None, "bare sand grows no blades and has nothing to mow");
}

#[test]
fn a_drowned_meadow_is_bare_earth_and_a_drowned_lip_keeps_its_roots_mown() {
    use crate::types::BLOCK_DRY_TURF;
    // Whole turf, mown or not, green or dry: bare earth, which grows no
    // blades and has to green over again.
    for turf in [BLOCK_GRASS, mown(BLOCK_GRASS).unwrap(), BLOCK_DRY_TURF] {
        assert_eq!(drowned(turf), Some(BLOCK_DIRT), "{turf:#x} came out of the water as turf");
    }
    // A lip: the same lip, its height kept, the grass gone off it.
    for quarters in 1..crate::dig::SLICES {
        let lip = crate::dig::lowered(BLOCK_GRASS, quarters);
        let after = drowned(lip).expect("a drowned lip came out as nothing");
        assert!(crate::dig::is_turf_lip(after), "a drowned lip stopped being a lip, and water washes earth lips out");
        assert!(is_mown(after), "a drowned lip still grows its blades");
        assert_eq!(crate::dig::left(after), crate::dig::left(lip), "drowning a lip changed its height");
        assert!(crate::types::is_known_block(after));
        assert_eq!(drowned(after), None, "a lip already drowned is changed again by every eighth of water over it");
    }
    // Nothing else is touched.
    for other in [BLOCK_DIRT, BLOCK_STONE, crate::types::BLOCK_SAND] {
        assert_eq!(drowned(other), None);
    }
}

#[test]
fn a_blade_gathers_what_it_mows_and_a_hand_does_not() {
    assert_eq!(mowing_yield(None), None, "a bare hand gathered cut grass");
    assert_eq!(mowing_yield(Some(BLOCK_STONE)), None, "a stone gathered cut grass");
    assert_eq!(mowing_yield(Some(crate::types::BLOCK_FLINT_KNIFE)), Some((BLOCK_FIBER, 1)));
    assert!(mow_seconds(None).unwrap() < crate::types::break_seconds_with(BLOCK_GRASS, None).unwrap());
}

#[test]
fn a_plant_dug_up_is_rooted_and_goes_back_into_the_ground_plain() {
    let dug = rooted(BLOCK_FLOWER).unwrap();
    assert!(is_rooted(dug));
    assert!(!is_rooted(BLOCK_FLOWER), "a flower in the world counts as dug up");
    assert_eq!(planted(dug), BLOCK_FLOWER);
    assert!(plantable(dug));
    assert!(!plantable(BLOCK_FLOWER), "a cut flower can be planted");
    assert!(plantable(BLOCK_STONE), "a stone stopped being placeable for want of a root");
    assert!(crate::types::is_known_block(dug), "a dug-up flower is an id the anti-cheat refuses");
    for stage in FIRST_STAGE..=LAST_STAGE {
        let id = block_kind(dug) | (BlockId::from(stage) << VARIANT_SHIFT);
        assert!(crate::types::is_known_block(id), "a flower at stage {stage} is refused");
    }
    assert_eq!(rooted(crate::types::BLOCK_WHEAT), None, "grain was dug up as a plant");
    assert_eq!(rooted(crate::types::BLOCK_FIREWEED), None, "half a tall plant was dug up");
}

#[test]
fn a_plant_out_of_the_ground_wilts_faster_in_the_sun_and_slower_in_the_cold_and_the_wet() {
    let shade = steps_to_die(SHADE);
    let sun = steps_to_die(WiltAir { sun: true, ..SHADE });
    let hot_sun = steps_to_die(WiltAir { sun: true, temperature_c: 30.0, ..SHADE });
    let cool = steps_to_die(WiltAir { temperature_c: 8.0, ..SHADE });
    let cold = steps_to_die(WiltAir { temperature_c: -5.0, ..SHADE });
    let wet = steps_to_die(WiltAir { wet: true, ..SHADE });
    assert!(hot_sun < sun && sun < shade, "hot sun {hot_sun}, sun {sun}, shade {shade}");
    assert!(shade < cool && cool < cold, "shade {shade}, cool {cool}, cold {cold}");
    assert!(shade < wet, "the rain did not keep a clod: shade {shade}, wet {wet}");
    // A day and three quarters in the shade: seven steps of four a day.
    assert_eq!(shade, u64::from(LAST_STAGE));
}

#[test]
fn a_pot_fed_once_grows_faster_and_one_fed_three_times_grows_slower_than_plain_earth() {
    let plain = BLOCK_PLANTER;
    let once = fed(plain, 1).unwrap();
    let twice = fed(once, 1).unwrap();
    let thrice = fed(twice, 1).unwrap();
    assert!(growth_factor(fertility(once)) < growth_factor(fertility(plain)));
    assert!(growth_factor(fertility(twice)) < growth_factor(fertility(once)));
    assert!(growth_factor(fertility(thrice)) > growth_factor(fertility(plain)), "an overfed pot was not slower");
    assert!(harvest(fertility(twice), 2) > 2, "a fed pot gave no more");
    assert!(harvest(fertility(thrice), 2) < 2, "an overfed pot gave no less");
    assert_eq!(harvest(fertility(thrice), 1), 1, "an overfed pot gave nothing");
    // A harvest spends a dose, so an overfed pot comes back by cropping.
    assert_eq!(fertility(after_harvest(thrice)), 2);
    assert_eq!(fed(pot_at(MOST_FERTILITY), 1), None, "a full pot took more");
    assert_eq!(fed(BLOCK_DIRT, 1), None, "dirt was fed as a pot");
    for level in 0..=MOST_FERTILITY {
        assert!(crate::types::is_known_block(pot_at(level)), "a pot at {level} is refused");
    }
}

#[test]
fn a_carried_pot_keeps_its_plant_and_its_earth() {
    let pot = potted(BLOCK_FLOWER, 2);
    assert_eq!(potted_contents(&pot), Some((BLOCK_FLOWER, 2)));
    let nonsense = crate::inventory::Stack::worn(BLOCK_POTTED_PLANT, 1, potted_word(BLOCK_STONE, 1));
    assert_eq!(potted_contents(&nonsense), None, "a pot of stone was read as a potted plant");
}

/// **What anything leaves on turf is bare**: a pebble, a boulder, a flower,
/// a tuft, a fern, a twig, a bush -- «если что-то ломаю, например цветок,
/// траву, камень, на этом месте сразу возникает трава». Only ash and a cover
/// of snow, which lie on the grass rather than on its roots, leave it as it
/// was.
#[test]
fn anything_taken_off_the_turf_leaves_it_mown_but_a_coating_does_not() {
    use crate::types::{
        BLOCK_ASH, BLOCK_BERRY_BUSH, BLOCK_FERN, BLOCK_FLINT, BLOCK_MUSHROOM, BLOCK_PEBBLE, BLOCK_SNOW_COVER,
        BLOCK_STICK, BLOCK_TWIG,
    };
    for pressing in [
        BLOCK_PEBBLE, BLOCK_FLINT, BLOCK_STONE, BLOCK_DIRT, BLOCK_FLOWER, BLOCK_TALL_GRASS, BLOCK_FERN,
        BLOCK_TWIG, BLOCK_STICK, BLOCK_BERRY_BUSH, BLOCK_MUSHROOM,
    ] {
        assert!(presses_the_turf(pressing), "{pressing:#x} came away and left a lawn under it");
    }
    for light in [BLOCK_AIR, BLOCK_ASH, BLOCK_SNOW_COVER] {
        assert!(!presses_the_turf(light), "{light:#x} leaves stubble where it lay");
    }
}
