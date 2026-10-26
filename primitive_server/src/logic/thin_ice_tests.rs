use super::*;
use crate::logic::falling::tests::TestWorld;
use primitive_shared::types::{BLOCK_ICE, BLOCK_STONE, BLOCK_WATER};

/// A pond of `t`-eighth sheets over water, `half` cells each way, on a stone
/// floor at y = 0, the surface at y = 1.
fn a_pond_of(t: u8, half: i32) -> TestWorld {
    let world = TestWorld::default();
    for x in -half - 2..=half + 2 {
        for z in -half - 2..=half + 2 {
            world.put(x, 0, z, BLOCK_STONE);
        }
    }
    for x in -half..=half {
        for z in -half..=half {
            world.put(x, 1, z, ice::sheet(t));
        }
    }
    world
}

/// A body standing at the middle of cell (0, 0), on top of the sheets.
const FEET: (f64, f64, f64) = (0.5, 2.0, 0.5);
const HALF: f64 = 0.3;

#[test]
fn a_walker_goes_through_a_thin_sheet_and_not_through_a_thick_one() {
    let thin = a_pond_of(2, 4);
    let changes = break_under(&thin, FEET, HALF, force_kg(ice::BODY_KG, Press::Standing));
    assert!(!changes.is_empty(), "a quarter of a block of ice carried a person");
    assert_eq!(thin.get(0, 1, 0), BLOCK_WATER, "the sheet did not become water");

    let thick = a_pond_of(6, 4);
    let changes = break_under(&thick, FEET, HALF, force_kg(ice::BODY_KG, Press::Standing));
    assert!(changes.is_empty(), "three quarters of a block of ice let a person through");
    assert_eq!(thick.get(0, 1, 0), ice::sheet(6));
}

#[test]
fn a_block_of_ice_carries_whatever_comes_down_on_it() {
    let world = a_pond_of(6, 3);
    world.put(0, 1, 0, BLOCK_ICE);
    let changes = break_under(&world, FEET, HALF, force_kg(500.0, Press::Landing(30.0)));
    assert!(changes.is_empty(), "a block of ice gave way");
    assert_eq!(world.get(0, 1, 0), BLOCK_ICE);
}

#[test]
fn the_same_sheet_carries_a_walk_and_breaks_under_a_jump_and_a_landing() {
    let pack = ice::BODY_KG + 30.0;
    // Four eighths: 144 kilograms against 100 standing, 160 pushing off.
    let world = a_pond_of(4, 3);
    assert!(break_under(&world, FEET, HALF, force_kg(pack, Press::Standing)).is_empty());
    assert!(!break_under(&world, FEET, HALF, force_kg(pack, Press::PushingOff)).is_empty());

    // Six eighths carries that jump and breaks under a drop of four blocks.
    let world = a_pond_of(6, 3);
    assert!(break_under(&world, FEET, HALF, force_kg(pack, Press::PushingOff)).is_empty());
    assert!(!break_under(&world, FEET, HALF, force_kg(pack, Press::Landing(4.0))).is_empty());
}

#[test]
fn a_heavier_load_breaks_a_sheet_a_lighter_one_does_not() {
    let world = a_pond_of(3, 3);
    assert!(break_under(&world, FEET, HALF, force_kg(ice::BODY_KG, Press::Standing)).is_empty());
    assert!(!break_under(&world, FEET, HALF, force_kg(ice::BODY_KG + 40.0, Press::Standing)).is_empty());
}

#[test]
fn a_crack_runs_into_the_thin_sheets_beside_it_and_stops_at_a_thick_one() {
    let world = a_pond_of(2, 4);
    // A thick sheet to the east, a block to the north.
    world.put(1, 1, 0, ice::sheet(7));
    world.put(0, 1, -1, BLOCK_ICE);
    let changes = break_under(&world, FEET, HALF, force_kg(ice::BODY_KG, Press::Standing));
    let water = |x, z| world.get(x, 1, z) == BLOCK_WATER;
    assert!(water(0, 0));
    assert!(water(-1, 0) && water(0, 1), "the crack did not run into the thin ice beside it");
    assert!(!water(1, 0), "the crack went through seven eighths of ice");
    assert!(!water(0, -1), "the crack went through a block");
    assert!(!water(3, 3), "the crack ran across the whole pond");
    assert_eq!(changes.len(), (-1..=1).flat_map(|x| (-1..=1).map(move |z| (x, z))).filter(|&(x, z)| water(x, z)).count());
}

#[test]
fn a_body_that_is_not_on_the_sheet_does_not_break_it() {
    let world = a_pond_of(1, 3);
    // A body a block above, in the air: the cell under its feet is air.
    assert!(break_under(&world, (0.5, 3.5, 0.5), HALF, 500.0).is_empty());
    // ...and one inside the sheet's cell has fallen through it already.
    assert!(break_under(&world, (0.5, 1.0 - 0.5, 0.5), HALF, 500.0).iter().all(|c| c.global_y != 1));
    assert_eq!(world.get(0, 1, 0), ice::sheet(1), "nothing under the body's feet moved");
}

#[test]
fn a_body_across_the_edge_of_two_sheets_is_weighed_on_each() {
    let world = a_pond_of(2, 3);
    world.put(1, 1, 0, ice::sheet(7));
    // Standing on the line between the thin one and the thick one: the thin
    // one is still thin, and goes.
    let changes = break_under(&world, (1.0, 2.0, 0.5), HALF, force_kg(ice::BODY_KG, Press::Standing));
    assert!(changes.iter().any(|c| c.global_x == 0 && c.global_z == 0));
    assert_eq!(world.get(1, 1, 0), ice::sheet(7));
}

#[test]
fn a_thing_that_weighs_nothing_breaks_nothing() {
    let world = a_pond_of(1, 2);
    assert!(break_under(&world, FEET, HALF, force_kg(0.0, Press::Landing(10.0))).is_empty());
    assert!(break_under(&world, FEET, HALF, force_kg(f32::NAN, Press::Standing)).is_empty());
    assert!(break_under(&world, FEET, HALF, force_kg(-80.0, Press::Standing)).is_empty());
}

#[test]
fn a_jump_presses_more_than_a_stand_and_a_landing_more_than_a_jump() {
    let m = 80.0;
    assert!(force_kg(m, Press::Standing) < force_kg(m, Press::PushingOff));
    assert!(force_kg(m, Press::PushingOff) < force_kg(m, Press::Landing(2.0)));
    assert!(force_kg(m, Press::Landing(2.0)) < force_kg(m, Press::Landing(4.0)));
}
