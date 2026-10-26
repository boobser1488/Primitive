//! The sweep over a stand-in world of four blocks: air, a cube, a slab half
//! a cell tall, and a "lean" -- a post whose one box stands half a cell out
//! of its own cell to the east and is never stepped onto. A game's own blocks
//! are held to the sweep by the game's own tests, over its own terrain.

use super::*;
use std::collections::HashMap;

const CUBE: BlockId = 1;
const SLAB: BlockId = 2;
const LEAN: BlockId = 3;

struct Stand;

impl BoxSource for Stand {
    const OVERHANG: f32 = 0.5;
    fn cell_boxes(
        &self,
        block: BlockId,
        [x, y, z]: [i32; 3],
        ring: bool,
        region: &Region,
        _near: impl Fn(i32, i32, i32) -> BlockId,
        visit: &mut impl FnMut(Corner, Corner, bool),
    ) {
        let (fx, fy, fz) = (x as f32, y as f32, z as f32);
        match block {
            LEAN => {
                let (lo, hi) = ([fx + 0.5, fy, fz], [fx + 1.5, fy + 1.0, fz + 1.0]);
                if region.reaches_in(lo, hi) {
                    visit(lo, hi, true);
                }
            }
            _ if ring => {}
            CUBE => visit([fx, fy, fz], [fx + 1.0, fy + 1.0, fz + 1.0], false),
            SLAB => visit([fx, fy, fz], [fx + 1.0, fy + 0.5, fz + 1.0], false),
            _ => {}
        }
    }
}

/// A world of cells in a map, every column from -4 to 4 arrived unless
/// listed as missing.
#[derive(Default)]
struct World {
    blocks: HashMap<(i32, i32, i32), BlockId>,
    missing: Vec<(i32, i32)>,
}

struct Col<'a>(&'a World, i32, i32);

impl CellColumn for Col<'_> {
    fn block(&self, y: i32) -> BlockId {
        self.0.blocks.get(&(self.1, y, self.2)).copied().unwrap_or(AIR)
    }
}

impl Cells for World {
    type Column<'a> = Col<'a>;
    fn column(&self, bx: i32, bz: i32) -> Option<Col<'_>> {
        ((-4..=4).contains(&bx) && (-4..=4).contains(&bz) && !self.missing.contains(&(bx, bz))).then_some(Col(self, bx, bz))
    }
    fn block_at(&self, x: i32, y: i32, z: i32) -> Option<BlockId> {
        self.column(x, z).map(|c| c.block(y))
    }
}

fn floor_with(extra: &[((i32, i32, i32), BlockId)]) -> World {
    let mut world = World::default();
    for x in -4..=4 {
        for z in -4..=4 {
            world.blocks.insert((x, 0, z), CUBE);
        }
    }
    world.blocks.extend(extra.iter().copied());
    world
}

/// A body 0.6 wide and 1.8 tall with its feet at `(x, y, z)`.
fn body(x: f32, y: f32, z: f32) -> (Corner, Corner) {
    ([x - 0.3, y, z - 0.3], [x + 0.3, y + 1.8, z + 0.3])
}

#[test]
fn a_body_falling_onto_a_floor_stops_on_it_and_not_a_skin_into_it() {
    let world = floor_with(&[]);
    let (min, max) = body(0.5, 1.5, 0.5);
    let hit = sweep_axis(&world, &Stand, min, max, -1.0, 1, []);
    assert!(hit.blocked);
    assert!((min[1] + hit.allowed - 1.0).abs() <= CONTACT_SKIN * 2.0, "stopped at {}", min[1] + hit.allowed);
    assert!(min[1] + hit.allowed >= 1.0, "stopped inside the floor");
}

#[test]
fn a_body_standing_on_a_slab_in_its_own_cell_can_still_jump_off_it() {
    // The campfire: the box held under the feet is in the feet's own cell,
    // and an upward sweep must not take it for a ceiling.
    let world = floor_with(&[((0, 1, 0), SLAB)]);
    let (min, max) = body(0.5, 1.5, 0.5);
    let hit = sweep_axis(&world, &Stand, min, max, 0.3, 1, []);
    assert!(!hit.blocked, "the slab underfoot stopped a jump: {hit:?}");
    assert_eq!(hit.allowed, 0.3);
}

#[test]
fn a_wall_reports_its_top_so_a_slab_can_be_stepped_onto_and_a_cube_cannot() {
    let world = floor_with(&[((1, 1, 0), SLAB), ((1, 1, 2), CUBE)]);
    let (min, max) = body(0.5, 1.0, 0.5);
    let slab = sweep_axis(&world, &Stand, min, max, 0.5, 0, []);
    assert!(slab.blocked);
    assert_eq!(slab.top, 1.5);
    let (min, max) = body(0.5, 1.0, 2.5);
    let cube = sweep_axis(&world, &Stand, min, max, 0.5, 0, []);
    assert!(cube.blocked);
    assert_eq!(cube.top, 2.0);
}

#[test]
fn a_box_standing_out_of_the_cell_beside_is_walked_into_and_never_climbed() {
    // The lean stands in cell x = -1 and reaches to x = 0.5: a body wholly in
    // cell 0 has to meet it, and as something no step climbs.
    let world = floor_with(&[((-1, 1, 0), LEAN)]);
    let (min, max) = body(0.9, 1.0, 0.5);
    let hit = sweep_axis(&world, &Stand, min, max, -0.5, 0, []);
    assert!(hit.blocked, "walked through a box from the next cell");
    assert!((min[0] + hit.allowed - 0.5).abs() <= CONTACT_SKIN * 2.0);
    assert_eq!(hit.top, f32::INFINITY);
}

#[test]
fn a_move_shorter_than_the_skin_is_still_stopped_by_a_wall_it_touches() {
    // The creep that fed a catapult: a body pressed into a wall asks for
    // exactly such a move on the blocked axis every frame. A fifth of a
    // millimetre into the face, past the skin the walk spends on
    // "touching", so the wall's column is genuinely in range.
    let world = floor_with(&[((1, 1, 0), CUBE)]);
    let (min, max) = body(1.0002 - 0.3, 1.0, 0.5);
    let hit = sweep_axis(&world, &Stand, min, max, CONTACT_SKIN / 4.0, 0, []);
    assert!(hit.blocked, "a move shorter than the skin went into the wall");
    assert_eq!(hit.allowed, 0.0, "allowed {} further in", hit.allowed);
}

#[test]
fn a_column_that_has_not_arrived_is_nothing_to_collide_with() {
    let mut world = floor_with(&[((1, 1, 0), CUBE)]);
    world.missing.push((1, 0));
    let (min, max) = body(0.5, 1.0, 0.5);
    assert!(!sweep_axis(&world, &Stand, min, max, 0.5, 0, []).blocked);
}

#[test]
fn another_body_in_the_way_stops_a_sweep_and_one_beside_it_does_not() {
    let world = floor_with(&[]);
    let (min, max) = body(0.5, 1.0, 0.5);
    let ahead = body(1.5, 1.0, 0.5);
    let beside = body(1.5, 1.0, 2.5);
    assert!(sweep_axis(&world, &Stand, min, max, 0.6, 0, [ahead]).blocked);
    assert!(!sweep_axis(&world, &Stand, min, max, 0.6, 0, [beside]).blocked);
}

#[test]
fn touching_is_not_overlapping() {
    let world = floor_with(&[]);
    let (min, max) = body(0.5, 1.0, 0.5);
    assert!(!overlaps_any(&world, &Stand, min, max), "a body on the floor read as inside it");
    let (min, max) = body(0.5, 0.99, 0.5);
    assert!(overlaps_any(&world, &Stand, min, max), "a body a hundredth into the floor read as clear of it");
    let mut inside = Vec::new();
    for_each_overlap(&world, &Stand, min, max, [body(0.5, 1.0, 0.7)], |lo, hi, _| inside.push((lo, hi)));
    assert_eq!(inside.len(), 2, "the floor under the feet and the other body: {inside:?}");
}
