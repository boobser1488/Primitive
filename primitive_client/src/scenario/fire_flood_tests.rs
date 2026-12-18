//! **Fires and torches under a flood, played**: «топи и туши». A pond let
//! into a camp flowed round the campfire's cell and the fire burned on at
//! the bottom of it; a standing torch's pole was a dry post in the water; a
//! torch on a wall kept a dry square of floor round it in a puddle and, when
//! the water reached it, floated off its wall as a stick.
//!
//! Against the real server with its anticheat on: water standing in a cell
//! with a fire or a torch in it (`held::stands_in`) -- a lit campfire goes
//! out to ash with its fuel wet and will not take a spark, and a body lying
//! in its flooded ring is short of breath (`held::as_water`); a torch on a
//! wall goes out on its wall, its cell full; a swimmer whose head is in a
//! flooded torch's cell breathes water, not a pocket of air; and a standing
//! torch's pole stands in the water while its flame burns over it, until
//! the water reaches the flame.

use super::*;
use primitive_shared::types as t;

fn no_corrections(s: &Scenario) {
    assert!(s.corrections.is_empty(), "the server corrected the player: {:?}", s.corrections);
}

/// A basin on the field: a floor of the field's own ground, walls of stone
/// `high` blocks tall round an inside from `(x0, z0)` to `(x1, z1)`.
fn basin(s: &mut Scenario, (x0, z0): (i32, i32), (x1, z1): (i32, i32), high: i32) {
    let g = GROUND;
    for y in g + 1..=g + high {
        s.fill((x0 - 1, y, z0 - 1), (x1 + 1, y, z0 - 1), t::BLOCK_STONE);
        s.fill((x0 - 1, y, z1 + 1), (x1 + 1, y, z1 + 1), t::BLOCK_STONE);
        s.fill((x0 - 1, y, z0), (x0 - 1, y, z1), t::BLOCK_STONE);
        s.fill((x1 + 1, y, z0), (x1 + 1, y, z1), t::BLOCK_STONE);
    }
}

/// A layer of whole cells of water at height `y` over the inside of a basin,
/// put straight into the server's world: water runs the moment it is there,
/// so `build`'s wait for the client to hold exactly what was put would wait
/// for a full cell that has already fallen.
///
/// Not over the column `but`, where something is not to be poured on.
fn pour(s: &mut Scenario, (x0, z0): (i32, i32), (x1, z1): (i32, i32), y: i32, but: Option<(i32, i32)>) {
    for x in x0..=x1 {
        for z in z0..=z1 {
            if Some((x, z)) == but {
                continue;
            }
            s.server().place_block(x, y, z, t::BLOCK_WATER);
        }
    }
}

/// How much water the client says the cell holds beside its block.
fn held(s: &Scenario, (x, y, z): (i32, i32, i32)) -> u8 {
    s.chunks.held_water(x, y, z)
}

#[test]
fn two_leaves_placed_one_above_the_other_survive_in_a_pool() {
    let mut s = Scenario::new();
    let (x, z) = FIELD;
    s.stand_at(feet_on(x - 2, z));
    basin(&mut s, (x, z), (x, z), 2);
    for y in GROUND + 1..=GROUND + 2 {
        pour(&mut s, (x, z), (x, z), y, None);
    }
    s.give(t::BLOCK_LEAVES, 2);
    s.select(t::BLOCK_LEAVES);
    for y in GROUND + 1..=GROUND + 2 {
        s.send(ClientMessage::SetBlock { global_x: x, global_y: y, global_z: z, block_id: t::BLOCK_LEAVES });
        assert!(s.until(4.0, |s| s.block((x, y, z)) == Some(t::BLOCK_LEAVES)));
    }
    s.seconds(1.0);
    for y in GROUND + 1..=GROUND + 2 {
        assert_eq!(s.server().block_at(x, y, z), Some(t::BLOCK_LEAVES));
        assert_eq!(held(&s, (x, y, z)), 8);
    }
}

#[test]
fn a_swimmer_cannot_breathe_in_leaves_flooded_at_head_height() {
    let mut s = Scenario::new();
    let (x, z) = FIELD;
    let head = (x, GROUND + 2, z);
    s.stand_at(feet_on(x - 4, z));
    basin(&mut s, (x, z), (x, z), 3);
    s.build(&[(head, t::BLOCK_LEAVES)]);
    for y in [GROUND + 1, GROUND + 3] {
        pour(&mut s, (x, z), (x, z), y, None);
    }
    assert!(s.until(8.0, |s| held(s, head) == 8));
    // A roof keeps the swimmer's face in the leaves instead of letting
    // buoyancy carry it into the air before the first breath update.
    s.build(&[((x, GROUND + 3, z), t::BLOCK_STONE)]);
    s.stand_at(feet_on(x, z));
    assert!(s.until(6.0, |s| s.player.submerged && s.heard_any(|m| matches!(m, ServerMessage::Breath { fraction } if *fraction < 1.0))));
    assert_eq!(s.block(head), Some(t::BLOCK_LEAVES));
}

#[test]
fn a_lit_campfire_flooded_goes_out_with_its_fuel_wet_will_not_relight_and_a_body_down_in_its_ring_is_short_of_breath() {
    use primitive_shared::inventory::{Inventory, Stack};
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    let g = GROUND;
    s.stand_at(feet_on(x0 - 5, z));
    let (lo, hi) = ((x0 - 2, z - 2), (x0 + 2, z + 2));
    basin(&mut s, lo, hi, 2);
    let fire = (x0, g + 1, z);
    s.build(&[(fire, t::BLOCK_CAMPFIRE_LIT)]);
    let mut store = Inventory::chest();
    store.put_in_slot(primitive_shared::hearth::FUEL_SLOT, Stack::new(t::BLOCK_LOG, 3));
    s.server().fill_container(fire, store);
    // On the basin's west wall, to watch.
    s.stand_at((x0 as f64 - 2.5, (g + 3) as f64, z as f64 + 0.5));
    s.look_at(DVec3::new(fire.0 as f64 + 0.5, fire.1 as f64 + 0.2, fire.2 as f64 + 0.5));
    s.seconds(1.0);
    assert_eq!(s.block(fire).map(t::block_kind), Some(t::BLOCK_CAMPFIRE_LIT), "the campfire was not alight before the water came");
    s.shot("fire_flood_campfire_lit");

    // **The flood**: a layer of water over the whole basin, fire and all. It
    // falls into the ring as into any cell, and puts the fire out at the line
    // of its embers (`wildfire::EMBERS_EIGHTHS`).
    pour(&mut s, lo, hi, g + 2, None);
    let out = s.until(10.0, |s| s.block(fire) == t::burnt_out(t::BLOCK_CAMPFIRE_LIT));
    assert!(out, "a campfire under a flood is {:?}", s.block(fire).map(t::block_name));
    assert!(
        s.until(5.0, |s| held(s, fire) >= primitive_shared::wildfire::EMBERS_EIGHTHS),
        "the ring is dry in the flood: the client holds {} eighths there",
        held(&s, fire)
    );
    s.seconds(1.0);
    s.shot("fire_flood_campfire_out");
    let fuel = s.server().container_at(fire.0, fire.1, fire.2).block_in(primitive_shared::hearth::FUEL_SLOT);
    assert!(
        fuel.is_some_and(primitive_shared::wet::is_wet),
        "the logs in a drowned fire are {:?}, not wet",
        fuel.map(t::block_name)
    );

    // **Standing on the ring, the body is in its water** (`Solids::as_water`)
    // and its head is out of it.
    s.stand_at((fire.0 as f64 + 0.5, fire.1 as f64 + 0.25, fire.2 as f64 + 0.5));
    s.seconds(2.0);
    assert!(s.player.in_water, "standing in a flooded campfire's ring is standing in nothing: at {:?}", s.feet());
    assert!(!s.player.submerged, "the head of somebody standing on the ring went under");
    assert!(
        !s.heard_any(|m| matches!(m, ServerMessage::Breath { fraction } if *fraction < 1.0)),
        "standing in the ring took the breath"
    );
    no_corrections(&s);

    // **A spark at it is refused**: wet logs in a ring under water.
    s.give(t::BLOCK_FLINT, 1);
    s.select(t::BLOCK_FLINT);
    // From the ring itself, looking down into it: from the bank the
    // crosshair stops at the water beside it, as it does on any cell of
    // water.
    s.look_at(DVec3::new(fire.0 as f64 + 0.6, fire.1 as f64 + 0.1, fire.2 as f64 + 0.4));
    s.frames(2);
    assert_eq!(s.aimed().map(|(at, _)| at), Some(fire), "the flint is not aimed at the fire");
    s.use_aimed();
    let refused = s.until(3.0, |s| {
        s.heard_any(|m| matches!(m, ServerMessage::Notice { what: primitive_shared::notice::Notice::FuelWet }))
    });
    assert!(refused, "nobody said the drowned fire's fuel was wet");
    assert_ne!(s.block(fire).map(t::block_kind), Some(t::BLOCK_CAMPFIRE_LIT), "a drowned campfire took a spark");

    // **...and a body down in it breathes the water**: the crawling eye is
    // in the ring's own cell (`downed::CRAWL_EYE`), which held water and read
    // dry before the body asked the layer.
    s.server().hurt_player(30.0, "starved");
    assert!(s.until(3.0, |s| s.downed().is_some()), "the blow never put the body down");
    assert!(
        s.until(6.0, |s| s.heard_any(|m| matches!(m, ServerMessage::Breath { fraction } if *fraction < 1.0))),
        "a face down in a flooded campfire was never short of air: feet at {:?}",
        s.feet()
    );
}

/// **A body with its head in a flooded wall torch's cell breathes the water.**
/// The torch at the foot of a wall in a basin two deep, the player down
/// beside it with the crawling eye in its cell (`downed::CRAWL_EYE`) -- where
/// the torch's cell, kept dry for its stick, was the one breath of air in
/// the flood. Down rather than swimming because a swimmer floats to the top
/// of their water, and the cell under a roof where they would stop is the
/// one cell of a flood levelling leaves an eighth short (`water::level_one`,
/// "to within an eighth") -- an air gap that is the water's and not the
/// torch's, in any cell under any roof.
#[test]
fn a_body_down_with_its_head_in_a_flooded_wall_torchs_cell_breathes_water_and_the_torch_is_out_on_its_wall() {
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    let g = GROUND;
    s.stand_at(feet_on(x0 - 4, z));
    let (lo, hi) = ((x0, z - 1), (x0 + 2, z + 1));
    basin(&mut s, lo, hi, 3);
    s.fill((x0 + 3, g + 1, z - 1), (x0 + 3, g + 3, z + 1), t::BLOCK_PLANKS);
    // The torch on the planks at the floor, looking west into the basin.
    let at = (x0 + 2, g + 1, z);
    s.build(&[(at, t::faced(t::BLOCK_WALL_TORCH, t::Facing::West))]);

    // Down beside it, the face in its cell, and then the water.
    s.stand_at((at.0 as f64 + 0.5, (g + 1) as f64, at.2 as f64 + 0.5));
    s.face(std::f32::consts::PI);
    s.server().hurt_player(30.0, "starved");
    assert!(s.until(3.0, |s| s.downed().is_some()), "the blow never put the body down");
    s.seconds(1.0);
    assert!(
        !s.heard_any(|m| matches!(m, ServerMessage::Breath { fraction } if *fraction < 1.0)),
        "a body down in a dry basin was short of air"
    );
    pour(&mut s, lo, hi, g + 3, None);
    s.seconds(1.0);
    pour(&mut s, lo, hi, g + 3, None);
    let out = s.until(10.0, |s| s.block(at).map(t::block_kind) == Some(t::BLOCK_WALL_TORCH_OUT));
    assert!(out, "a torch under the flood is {:?}, not out on its wall", s.block(at).map(t::block_name));
    assert!(
        s.until(10.0, |s| held(s, at) == primitive_shared::fluid::SOURCE_DEPTH),
        "the torch's cell under the flood is a pocket in it: {} eighths",
        held(&s, at)
    );
    let eye = s.feet() + DVec3::new(0.0, f64::from(primitive_shared::downed::CRAWL_EYE), 0.0);
    assert_eq!(
        (eye.x.floor() as i32, eye.y.floor() as i32, eye.z.floor() as i32),
        at,
        "the scenario did not leave the body's face in the torch's cell: feet at {:?}",
        s.feet()
    );
    assert!(
        s.until(6.0, |s| s.heard_any(|m| matches!(m, ServerMessage::Breath { fraction } if *fraction < 1.0))),
        "a face in a flooded torch's cell was handed its breath back"
    );
    no_corrections(&s);
}

#[test]
fn a_standing_torchs_pole_stands_in_the_water_alight_until_the_water_reaches_its_flame() {
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    let g = GROUND;
    s.stand_at(feet_on(x0 - 5, z));
    let (lo, hi) = ((x0 - 2, z - 2), (x0 + 2, z + 2));
    basin(&mut s, lo, hi, 3);
    let pole = (x0, g + 1, z);
    let top = (x0, g + 2, z);
    s.build(&[(pole, t::BLOCK_STANDING_TORCH), (top, t::BLOCK_STANDING_TORCH_LIT)]);
    s.stand_at((x0 as f64 - 2.5, (g + 4) as f64, z as f64 + 0.5));
    s.look_at(DVec3::new(pole.0 as f64 + 0.5, pole.1 as f64 + 1.0, pole.2 as f64 + 0.5));

    // **A cell deep**, poured round the torch and not on it (a cell falling
    // onto the flame is water over it): the water stands round the pole, in
    // its cell, and the flame a cell over it burns on.
    let column = Some((pole.0, pole.2));
    pour(&mut s, lo, hi, g + 3, column);
    assert!(
        s.until(10.0, |s| held(s, pole) > primitive_shared::fluid::SOURCE_DEPTH / 2),
        "the pole is a dry post in the pond: {} eighths round it",
        held(&s, pole)
    );
    s.seconds(2.0);
    assert_eq!(s.block(pole), Some(t::BLOCK_STANDING_TORCH), "the pole was written over");
    assert_eq!(s.block(top), Some(t::BLOCK_STANDING_TORCH_LIT), "water at the foot of the pole put out the flame over it");
    s.shot("fire_flood_standing_torch_wading");

    // **Two deep**: over the flame, and out it goes, on its pole.
    pour(&mut s, lo, hi, g + 3, column);
    let out = s.until(10.0, |s| s.block(top) == Some(t::BLOCK_STANDING_TORCH_OUT));
    assert!(out, "a standing torch under the water is {:?}", s.block(top).map(t::block_name));
    assert!(
        s.until(5.0, |s| held(s, top) >= primitive_shared::wildfire::FLAME_EIGHTHS),
        "the flame's cell is dry in the water: {} eighths",
        held(&s, top)
    );
    s.seconds(1.0);
    s.shot("fire_flood_standing_torch_out");
    no_corrections(&s);
}
