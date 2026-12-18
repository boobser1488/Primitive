//! **Torches and water, played**: "а что с факелами под водой? проработай".
//! Nothing checked: a torch carried along the bed of a lake burnt there as in
//! the air, and a pond rising up a wall wrote itself over the torch on it,
//! stick and all.
//!
//! Against the real server with its anticheat on: a player wading
//! waist-deep keeps a torch held up alight; under water a twist of grass
//! drowns to the stick and a tarred wad goes out whole, comes up unlit and
//! takes a flame again at a campfire for what it had left
//! (`types::doused_torch`); and a torch on a wall beside a basin stands in the
//! water alight while it is a hand deep, and goes out on its wall when the
//! basin is filled up to the wad, its cell full (`wildfire::doused`,
//! `held::stands_in`).

use super::*;
use primitive_shared::types as t;

fn no_corrections(s: &Scenario) {
    assert!(s.corrections.is_empty(), "the server corrected the player: {:?}", s.corrections);
}

/// A pool east of `x0`, eleven long and five wide either side of `z`, in a
/// basin of stone (`swim_tests::pool`'s reason): four deep, its surface a
/// block under the field. **Its first three cells are a ledge** a block
/// under the surface -- water to a wader's waist, their head and the torch
/// held up in the air -- and the rest is deep enough to dive in.
fn pool_with_a_ledge(s: &mut Scenario, x0: i32, z: i32) {
    let g = GROUND;
    let length = 11;
    for y in g - 5..=g {
        s.fill((x0 - 1, y, z - 3), (x0 + length, y, z + 3), t::BLOCK_STONE);
    }
    for y in g - 4..g {
        s.fill((x0, y, z - 2), (x0 + length - 1, y, z + 2), t::BLOCK_WATER);
    }
    s.fill((x0, g - 4, z - 2), (x0 + 2, g - 2, z + 2), t::BLOCK_STONE);
    s.fill((x0, g, z - 2), (x0 + length - 1, g, z + 2), t::BLOCK_AIR);
}

/// One frame of a stroke down at the bed of the pool, the way
/// `swim_tests::swim_along` follows a line under the water.
fn stroke_down(s: &mut Scenario, z: i32) {
    let eye = s.player.eye_position();
    s.look_at(DVec3::new(eye.x + 0.6, (GROUND - 4) as f64 + 0.3, z as f64 + 0.5));
    s.frame();
}

/// Strokes on down for up to `seconds`, until `done`.
fn under_until(s: &mut Scenario, z: i32, seconds: f32, done: impl Fn(&Scenario) -> bool) -> bool {
    for _ in 0..(seconds / FRAME) as u32 {
        stroke_down(s, z);
        if done(s) {
            return true;
        }
    }
    false
}

/// The stack in the pack holding `block` exactly, wear and all.
fn stack_of(s: &Scenario, block: t::BlockId) -> Option<primitive_shared::inventory::Stack> {
    s.inventory.slots().iter().flatten().find(|stack| stack.block == block).copied()
}

#[test]
fn a_torch_taken_under_water_goes_out_and_a_tarred_one_comes_up_unlit_and_lights_again_at_a_fire() {
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    let g = GROUND;
    s.stand_at(feet_on(x0 - 3, z));
    pool_with_a_ledge(&mut s, x0, z);
    s.give(t::BLOCK_TORCH_LIT, 1);
    s.give(t::BLOCK_TORCH_LIT | t::TARRED, 1);
    s.select(t::BLOCK_TORCH_LIT);
    // `select` takes the first lit torch on the bar, which is the grass one;
    // the tarred one is the next square.
    let tarred_slot = (0..crate::logic::inventory::HOTBAR_SLOTS)
        .find(|&slot| s.inventory.block_in(slot) == Some(t::BLOCK_TORCH_LIT | t::TARRED))
        .expect("the tarred torch is not on the hotbar");
    let grass_slot = s.input.hotbar_slot;
    assert_ne!(grass_slot, tarred_slot);

    // **Waist-deep on the ledge, the tarred torch held up**: it burns on.
    // The decision is the head and not the waist (`tick.rs`, the torch).
    s.input.hotbar_slot = tarred_slot;
    s.send(ClientMessage::SelectSlot { slot: tarred_slot as u8 });
    s.stand_at((x0 as f64 + 1.5, (g - 1) as f64, z as f64 + 0.5));
    s.face(0.0);
    s.seconds(3.0);
    assert!(s.player.in_water && !s.player.submerged, "the wader is not wading: at {:?}", s.feet());
    assert_eq!(
        s.inventory.block_in(tarred_slot),
        Some(t::BLOCK_TORCH_LIT | t::TARRED),
        "a torch held up by somebody waist-deep went out"
    );
    s.shot("torch_water_wading");

    // **The grass torch, and down.** Off the ledge into the deep water and
    // a stroke to the bed: under, the twist of grass is the bare stick.
    s.input.hotbar_slot = grass_slot;
    s.send(ClientMessage::SelectSlot { slot: grass_slot as u8 });
    s.frames(3);
    s.hold(Action::Forward);
    let dived = under_until(&mut s, z, 4.0, |s| s.player.submerged && s.player.position.x > (x0 + 3) as f64);
    assert!(dived, "the swimmer never got under the water: at {:?}", s.feet());
    let drowned = under_until(&mut s, z, 3.0, |s| s.inventory.count(t::BLOCK_TORCH_SPENT) == 1);
    s.shot("torch_water_grass_out");
    assert!(
        drowned,
        "a grass torch under water is {:?}",
        s.inventory.block_in(grass_slot).map(t::block_name)
    );
    assert_eq!(s.inventory.block_in(grass_slot), Some(t::BLOCK_TORCH_SPENT), "the stick is not where the torch was");

    // **...and the tarred one, still under**: put out whole, not drowned.
    s.input.hotbar_slot = tarred_slot;
    s.send(ClientMessage::SelectSlot { slot: tarred_slot as u8 });
    let put_out = under_until(&mut s, z, 3.0, |s| s.inventory.block_in(tarred_slot) == Some(t::BLOCK_TORCH | t::TARRED));
    s.release_all();
    assert!(
        put_out,
        "a tarred torch under water is {:?} (submerged: {})",
        s.inventory.block_in(tarred_slot).map(t::block_name),
        s.player.submerged
    );
    let doused = stack_of(&s, t::BLOCK_TORCH | t::TARRED).expect("checked above");
    // Three seconds on the ledge are three hundred hundredths of its wad
    // (`types::TORCH_LIFE`'s units), and the water kept them.
    assert!(doused.wear() >= 200, "the tarred torch came up with a fresh wad: {} burnt", doused.wear());

    // **Out, and to a fire**: it takes the flame again, for what it had left.
    let fire = (x0 - 4, g + 1, z + 2);
    s.build(&[(fire, t::BLOCK_CAMPFIRE_LIT)]);
    s.stand_at(feet_on(x0 - 4, z));
    s.look_at(DVec3::new(fire.0 as f64 + 0.5, fire.1 as f64 + 0.15, fire.2 as f64 + 0.5));
    s.use_aimed();
    let relit = s.until(3.0, |s| s.inventory.block_in(tarred_slot) == Some(t::BLOCK_TORCH_LIT | t::TARRED));
    assert!(
        relit,
        "the doused tarred torch would not light at a campfire: it is {:?}",
        s.inventory.block_in(tarred_slot).map(t::block_name)
    );
    let lit = stack_of(&s, t::BLOCK_TORCH_LIT | t::TARRED).expect("checked above");
    assert!(lit.wear() >= doused.wear(), "lit again it burns a fresh wad: {} against {}", lit.wear(), doused.wear());
    s.shot("torch_water_relit");
    no_corrections(&s);
}

#[test]
fn a_torch_on_a_wall_beside_a_basin_stands_in_a_puddle_alight_and_goes_out_on_its_wall_when_the_water_reaches_it() {
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    let g = GROUND;
    // A basin on the field, four long and three wide, walled three high; its
    // east wall at `x0 + 2` is planks where the torch goes on, at the
    // basin's floor. The player in it first, so the chunks are theirs.
    s.stand_at(feet_on(x0 - 1, z));
    for y in g + 1..=g + 3 {
        s.fill((x0 - 3, y, z - 2), (x0 + 2, y, z - 2), t::BLOCK_STONE);
        s.fill((x0 - 3, y, z + 2), (x0 + 2, y, z + 2), t::BLOCK_STONE);
        s.fill((x0 - 3, y, z - 1), (x0 - 3, y, z + 1), t::BLOCK_STONE);
        s.fill((x0 + 2, y, z - 1), (x0 + 2, y, z + 1), t::BLOCK_PLANKS);
    }
    s.give(t::BLOCK_TORCH_LIT | t::TARRED, 1);
    s.select(t::BLOCK_TORCH_LIT);
    let wall = (x0 + 2, g + 1, z);
    s.look_at_face(wall, (-1, 0, 0));
    s.use_aimed();
    let at = (wall.0 - 1, wall.1, wall.2);
    assert!(
        s.until(3.0, |s| s.block(at).is_some_and(|b| t::block_kind(b) == t::BLOCK_WALL_TORCH)),
        "the torch did not go on the wall: {:?}",
        s.block(at).map(t::block_name)
    );
    // Out of the basin, onto its south wall, to watch.
    s.stand_at((x0 as f64 - 1.5, (g + 4) as f64, (z - 2) as f64 + 0.5));
    s.look_at(DVec3::new(at.0 as f64 + 0.5, at.1 as f64 + 0.5, at.2 as f64 + 0.5));

    // **A puddle**: four cells' worth at the far end, spread over the floor a
    // hand deep. The torch keeps its wall and its flame, and the puddle is in
    // its cell too -- no dry square of floor under it.
    // Straight into the server's world: water runs the moment it is there,
    // so `build`'s wait for the client to hold exactly what was put would
    // wait for a full cell that is already a film.
    // Four cells' worth over twelve: two or three eighths a cell, which is
    // water that runs into the torch's cell -- a single eighth beside an
    // empty cell is a difference levelling cannot split, and stays put.
    for (x, zz) in [(x0 - 2, z - 1), (x0 - 2, z), (x0 - 2, z + 1), (x0 - 1, z)] {
        s.server().place_block(x, g + 1, zz, t::BLOCK_WATER);
    }
    let spread = s.until(10.0, |s| s.block((at.0 - 1, at.1, at.2)).is_some_and(t::is_liquid));
    assert!(spread, "the puddle never reached the torch's side");
    assert!(
        s.until(10.0, |s| s.chunks.held_water(at.0, at.1, at.2) > 0),
        "the puddle stopped at the torch's cell: a dry square of floor under it"
    );
    s.seconds(2.0);
    assert_eq!(
        s.block(at).map(t::block_kind),
        Some(t::BLOCK_WALL_TORCH),
        "a puddle a hand deep took the torch off its wall or put it out: {:?}",
        s.block(at).map(t::block_name)
    );
    s.shot("torch_water_wall_puddle");

    // **Filled up to it**: a layer of water poured over the basin. It falls,
    // rises past the wad, and the torch goes out on its wall: a stick wedged
    // against the stone, which the water does not lift (`wildfire::doused`).
    for x in x0 - 2..=x0 + 1 {
        for zz in z - 1..=z + 1 {
            s.server().place_block(x, g + 3, zz, t::BLOCK_WATER);
        }
    }
    let out = s.until(10.0, |s| s.block(at).map(t::block_kind) == Some(t::BLOCK_WALL_TORCH_OUT));
    assert!(out, "the basin filled to the wad and the torch is {:?}, not out on its wall", s.block(at).map(t::block_name));
    assert!(
        s.until(5.0, |s| s.chunks.held_water(at.0, at.1, at.2) >= primitive_shared::wildfire::FLAME_EIGHTHS),
        "the torch's cell is a pocket in the flood: {} eighths",
        s.chunks.held_water(at.0, at.1, at.2)
    );
    s.seconds(1.0);
    assert!(
        !s.entities
            .values()
            .any(|e| matches!(e.kind, primitive_shared::protocol::EntityKind::Item { block, .. } if t::block_kind(block) == t::BLOCK_TORCH_SPENT)),
        "the torch went out on its wall and left a stick in the water as well"
    );
    s.shot("torch_water_wall_flooded");
    no_corrections(&s);
}
