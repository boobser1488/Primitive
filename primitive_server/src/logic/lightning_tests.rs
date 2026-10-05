use super::*;
use primitive_shared::types::{BLOCK_AIR, BLOCK_GRASS, BLOCK_LEAVES, BLOCK_LOG, BLOCK_STONE};
use std::collections::HashMap;
use std::sync::Mutex;

/// A world that is a floor at y=10 and whatever is put on it.
#[derive(Default)]
struct Field {
    put: Mutex<HashMap<Cell, BlockId>>,
}

impl BlockWorld for Field {
    fn block(&self, gx: i32, gy: i32, gz: i32) -> Option<BlockId> {
        if let Some(&block) = self.put.lock().unwrap().get(&(gx, gy, gz)) {
            return Some(block);
        }
        Some(if gy <= 10 { BLOCK_GRASS } else { BLOCK_AIR })
    }
    fn set(&self, gx: i32, gy: i32, gz: i32, block: BlockId) {
        self.put.lock().unwrap().insert((gx, gy, gz), block);
    }
}

impl Field {
    /// A tree: a trunk with a crown over it, the shape the generator
    /// grows (`worldgen::MAX_CANOPY_RADIUS`). The crown matters to
    /// the draw -- a tree is two dozen columns, not one, which is
    /// most of why a handful of samples finds one at all.
    fn tree(&self, gx: i32, gz: i32, height: i32) {
        for y in 11..=(10 + height) {
            self.set(gx, y, gz, BLOCK_LOG);
        }
        for dx in -2i32..=2 {
            for dz in -2i32..=2 {
                if dx.abs() == 2 && dz.abs() == 2 {
                    continue;
                }
                self.set(gx + dx, 10 + height, gz + dz, BLOCK_LEAVES);
                self.set(gx + dx, 11 + height, gz + dz, BLOCK_LEAVES);
            }
        }
    }

    /// Is this column part of a tree?
    fn wooded(&self, at: Cell) -> bool {
        matches!(self.block(at.0, at.1, at.2), Some(BLOCK_LOG) | Some(BLOCK_LEAVES))
    }
}

#[test]
fn nothing_is_struck_out_of_a_clear_sky() {
    let mut storm = Storm::seeded(1);
    for _ in 0..10_000 {
        assert!(!storm.step(Weather::Clear, 1.0));
        assert!(!storm.step(Weather::Rain, 1.0));
    }
    // ...and the clock it was holding is the one the storm gets.
    assert!(storm.remaining() > 0.0);
}

#[test]
fn a_storm_throws_a_bolt_about_once_a_minute() {
    let mut storm = Storm::seeded(7);
    let mut bolts = 0;
    for _ in 0..(20 * 60) {
        if storm.step(Weather::Storm, 1.0) {
            bolts += 1;
        }
    }
    // Twenty minutes of storm. Near enough one a minute, and the
    // test states the two ends rather than the number: fireworks at
    // one end, a storm nobody notices at the other.
    assert!(bolts >= 8, "twenty minutes of storm and {bolts} bolts");
    assert!(bolts <= 35, "twenty minutes of storm and {bolts} bolts");
}

#[test]
fn the_bolt_goes_to_the_wood_rather_than_to_the_meadow_beside_it() {
    // Half the field is trees. If the draw were a dart at the map
    // the wood would take half the bolts; because it is the tallest
    // thing under the cloud, it takes nearly all of them.
    let world = Field::default();
    for x in (-40..0).step_by(8) {
        for z in (-40..40).step_by(8) {
            world.tree(x, z, 5);
        }
    }
    let mut storm = Storm::seeded(4242);
    let mut wood = 0;
    let mut bolts = 0;
    for _ in 0..200 {
        let Some(at) = storm.draw(&world, (0.5, 11.0, 0.5), false) else {
            continue;
        };
        bolts += 1;
        if world.wooded(at) {
            wood += 1;
        }
    }
    assert!(bolts > 150, "only {bolts} of two hundred bolts landed anywhere");
    assert!(
        wood * 10 > bolts * 8,
        "the wood took {wood} of {bolts} bolts, which is what a dart at the map would do"
    );
}

#[test]
fn an_empty_handed_player_in_a_field_is_not_a_target_and_one_with_an_axe_is() {
    let world = Field::default();
    let at_feet = |metal| {
        let mut storm = Storm::seeded(11);
        (0..60)
            .filter(|_| storm.draw(&world, (0.5, 11.0, 0.5), metal) == Some((0, 10, 0)))
            .count()
    };
    assert_eq!(at_feet(false), 0, "a bolt came down on an empty-handed player in a flat field");
    assert!(at_feet(true) > 50, "the metal made no difference: {} of sixty", at_feet(true));
    // ...and at the edge of a wood the trees take most of them even
    // with the axe in hand. That is the decision the mechanic asks
    // for: get under something taller, or put the axe down -- and
    // the open field with the axe is the one place both answers are
    // missing.
    for x in (-40..40).step_by(8) {
        for z in (10..40).step_by(8) {
            world.tree(x, z, 5);
        }
    }
    let mut storm = Storm::seeded(11);
    let elsewhere = (0..60)
        .filter_map(|_| storm.draw(&world, (0.5, 11.0, 0.5), true))
        .filter(|&at| at != (0, 10, 0))
        .count();
    assert!(elsewhere > 30, "the axe outdrew a whole wood: {elsewhere} of sixty went elsewhere");
}

#[test]
fn a_bolt_finds_nothing_where_the_world_is_not_loaded() {
    struct Nowhere;
    impl BlockWorld for Nowhere {
        fn block(&self, _: i32, _: i32, _: i32) -> Option<BlockId> {
            None
        }
        fn set(&self, _: i32, _: i32, _: i32, _: BlockId) {}
    }
    let mut storm = Storm::seeded(3);
    assert_eq!(storm.draw(&Nowhere, (0.0, 64.0, 0.0), true), None);
}

#[test]
fn a_bolt_lands_where_the_sky_can_see_and_never_inside_the_hill() {
    // Every candidate is the top of its column, so nothing under a
    // roof is ever drawn -- which is the whole of why a player in a
    // cave is safe without the caller testing anything.
    let world = Field::default();
    world.set(5, 11, 5, BLOCK_STONE);
    world.set(5, 12, 5, BLOCK_STONE);
    let mut storm = Storm::seeded(88);
    for _ in 0..50 {
        if let Some(at) = storm.draw(&world, (0.5, 11.0, 0.5), false) {
            assert!(
                world.block(at.0, at.1 + 1, at.2) == Some(BLOCK_AIR),
                "a bolt landed under something at {at:?}"
            );
        }
    }
}
