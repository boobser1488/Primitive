use super::corpse_cell;
use primitive_shared::types::{
    BlockId, BLOCK_AIR, BLOCK_STONE, BLOCK_TALL_GRASS, BLOCK_WATER, CHUNK_SIZE_Y,
};

/// A world that is solid stone below `ground` and air above it.
fn ground_at(ground: i32) -> impl Fn(i32, i32, i32) -> Option<BlockId> {
    move |_x, y, _z| {
        if !(0..CHUNK_SIZE_Y as i32).contains(&y) {
            return None;
        }
        Some(if y < ground { BLOCK_STONE } else { BLOCK_AIR })
    }
}

#[test]
fn dying_on_your_feet_leaves_the_body_where_you_stood() {
    let at = corpse_cell((4.3, 10.0, 7.8), ground_at(10));
    assert_eq!(at, Some((4, 10, 7)));
}

#[test]
fn a_negative_coordinate_floors_rather_than_truncates() {
    // -7.8 is in cell -8, not -7. Truncation would put the body a
    // block away from the body, on the wrong side of a chunk
    // boundary as often as not.
    let at = corpse_cell((-0.2, 10.0, -7.8), ground_at(10));
    assert_eq!(at, Some((-1, 10, -8)));
}

#[test]
fn dying_inside_a_block_puts_the_body_above_it() {
    // Crushed or suffocated: the cell the body is in is solid, so
    // the body goes up rather than nowhere.
    let world = |_x: i32, y: i32, _z: i32| {
        Some(match y {
            y if y < 12 => BLOCK_STONE,
            _ => BLOCK_AIR,
        })
    };
    assert_eq!(corpse_cell((0.5, 10.0, 0.5), world), Some((0, 12, 0)));
}

#[test]
fn drowning_leaves_it_in_the_water_rather_than_on_the_shore() {
    // Water is something you build into, so it is somewhere a body
    // can go -- and a body that dodged sideways out of the lake would
    // be a body the player cannot find.
    let world = |_x: i32, y: i32, _z: i32| {
        Some(match y {
            y if y < 5 => BLOCK_STONE,
            y if y < 20 => BLOCK_WATER,
            _ => BLOCK_AIR,
        })
    };
    assert_eq!(corpse_cell((0.5, 9.0, 0.5), world), Some((0, 9, 0)));
}

#[test]
fn a_body_prefers_a_floor_under_it_to_the_cell_you_died_in() {
    // Falling: the server's last position for a body in mid-air is
    // in mid-air. A body left there hangs over whatever killed them.
    let at = corpse_cell((0.5, 12.0, 0.5), ground_at(11));
    assert_eq!(at, Some((0, 11, 0)), "the body was left hanging");
}

#[test]
fn a_body_falling_onto_a_lip_lies_on_the_lip_rather_than_hanging_over_it() {
    // A lip is a floor (`types::standing_drop`): asked for a whole top, a
    // slope -- which is lips -- had none, and a body that fell onto one was
    // left in the air it died in, over the ground it should lie on.
    let lip = primitive_shared::dig::lowered(primitive_shared::types::BLOCK_GRASS, 3);
    let world = move |_x: i32, y: i32, _z: i32| {
        Some(match y {
            y if y < 10 => BLOCK_STONE,
            10 => lip,
            _ => BLOCK_AIR,
        })
    };
    assert_eq!(corpse_cell((0.5, 12.0, 0.5), world), Some((0, 11, 0)), "the body was left hanging over the lip");
}

#[test]
fn something_growing_in_the_cell_is_no_obstacle() {
    // A tuft of grass is walked through, built through, and is not a
    // reason to put a body somewhere else.
    let world = |_x: i32, y: i32, _z: i32| {
        Some(match y {
            y if y < 10 => BLOCK_STONE,
            10 => BLOCK_TALL_GRASS,
            _ => BLOCK_AIR,
        })
    };
    assert_eq!(corpse_cell((0.5, 10.0, 0.5), world), Some((0, 10, 0)));
}

#[test]
fn a_cell_nobody_has_loaded_is_a_refusal_rather_than_an_empty_one() {
    // `None` means "not loaded". Treating it as air writes a block
    // into a chunk that will be regenerated over the top of it,
    // which loses everything in the body.
    assert_eq!(corpse_cell((0.5, 10.0, 0.5), |_, _, _| None), None);
}

#[test]
fn there_is_no_cell_at_all_inside_solid_rock() {
    // The caller's fallback: the things are spilled as drops rather
    // than left in a block that could not be placed.
    assert_eq!(corpse_cell((0.5, 30.0, 0.5), |_, _, _| Some(BLOCK_STONE)), None);
}

#[test]
fn the_roof_and_the_floor_of_the_world_are_both_respected() {
    // Off the top: the cells above do not exist, so the search has
    // to come back down rather than run past the array.
    let ceiling = CHUNK_SIZE_Y as i32 - 1;
    let world = move |_x: i32, y: i32, _z: i32| {
        if !(0..CHUNK_SIZE_Y as i32).contains(&y) {
            return None;
        }
        Some(if y == 0 { BLOCK_STONE } else { BLOCK_AIR })
    };
    assert_eq!(corpse_cell((0.5, ceiling as f32, 0.5), world), Some((0, ceiling, 0)));
    // ...and a body on the floor of the world has a floor under it.
    assert_eq!(corpse_cell((0.5, 1.0, 0.5), world), Some((0, 1, 0)));
}

#[test]
fn a_position_that_is_not_a_number_is_refused() {
    // Positions come off a socket, and `f32::NAN as i32` is zero --
    // which would quietly bury somebody's pack at the origin.
    assert_eq!(corpse_cell((f32::NAN, 10.0, 0.0), ground_at(10)), None);
    assert_eq!(corpse_cell((0.0, f32::INFINITY, 0.0), ground_at(10)), None);
}

// ---- and what happens when two of them arrive at once ----

use super::stash_corpse;
use crate::logic::containers::Chests;
use primitive_shared::inventory::Inventory;
use primitive_shared::types::{BLOCK_CORPSE, BLOCK_DIRT, BLOCK_STICK};
use std::cell::RefCell;
use std::collections::HashMap;

/// A world of stone with a floor at `ground`, that remembers what is
/// written into it -- which is the whole point: the second caller
/// has to be able to see the first caller's block.
struct FakeWorld {
    cells: RefCell<HashMap<(i32, i32, i32), BlockId>>,
    ground: i32,
}

impl FakeWorld {
    fn new(ground: i32) -> Self {
        Self {
            cells: RefCell::new(HashMap::new()),
            ground,
        }
    }

    fn look(&self, x: i32, y: i32, z: i32) -> Option<BlockId> {
        if !(0..CHUNK_SIZE_Y as i32).contains(&y) {
            return None;
        }
        if let Some(&block) = self.cells.borrow().get(&(x, y, z)) {
            return Some(block);
        }
        Some(if y < self.ground { BLOCK_STONE } else { BLOCK_AIR })
    }

    fn place(&self, x: i32, y: i32, z: i32, block: BlockId) -> bool {
        self.cells.borrow_mut().insert((x, y, z), block);
        true
    }

    /// One player's death, start to finish, exactly as
    /// `leave_corpse` runs it.
    fn die_with(&self, chests: &mut Chests, at: (f32, f32, f32), carried: &Inventory) {
        let stashed = stash_corpse(
            chests,
            carried,
            at,
            |x, y, z| self.look(x, y, z),
            |x, y, z| self.place(x, y, z, BLOCK_CORPSE),
        );
        assert!(stashed.is_some(), "there was nowhere to put a body at all");
        let (_, leftovers) = stashed.unwrap();
        assert!(
            leftovers.is_empty(),
            "a body with room in it turned somebody's things away"
        );
    }
}

fn carrying(block: BlockId, count: u32) -> Inventory {
    let mut inventory = Inventory::new();
    assert_eq!(inventory.add(block, count), 0);
    inventory
}

#[test]
fn the_second_of_two_deaths_in_one_cell_goes_somewhere_else() {
    // The property the lock buys, stated as behaviour: the second
    // caller looks at a world that already has the first caller's
    // body in it, so it picks a different cell. It can only do that
    // because it cannot run until the first one has finished -- the
    // signature of `stash_corpse` takes `&mut Chests`, so there is
    // no way to reach it without holding the one lock that
    // serialises the whole gesture.
    let world = FakeWorld::new(10);
    let mut chests = Chests::new();

    world.die_with(&mut chests, (0.5, 10.0, 0.5), &carrying(BLOCK_DIRT, 40));
    world.die_with(&mut chests, (0.5, 10.0, 0.5), &carrying(BLOCK_STICK, 7));

    assert_eq!(chests.len(), 2, "the two bodies shared one cell");
    assert_eq!(chests.contents((0, 10, 0)).count(BLOCK_DIRT), 40);
}

#[test]
fn two_bodies_forced_into_one_cell_keep_both_sets_of_things() {
    // **The race, staged.** Two players dying in the same cell on
    // the same tick -- a cave-in, a shaft, a fight -- both read the
    // cell as free before either had written to it, and the second
    // one's `*inventory = contents` replaced the first one's
    // outright. Everything the first player owned stopped existing,
    // silently and with nothing in the log.
    //
    // The second caller here is handed the world *as it was before
    // the first one wrote*, which is precisely that interleaving.
    // The lock now makes it unreachable in production; what this
    // covers is the last line of defence, which is that the fill is
    // `add` and `add` has no way to delete anything.
    let world = FakeWorld::new(10);
    let mut chests = Chests::new();
    let before_anyone_died = |_x: i32, y: i32, _z: i32| {
        if !(0..CHUNK_SIZE_Y as i32).contains(&y) {
            return None;
        }
        Some(if y < 10 { BLOCK_STONE } else { BLOCK_AIR })
    };

    world.die_with(&mut chests, (0.5, 10.0, 0.5), &carrying(BLOCK_DIRT, 40));
    let (at, leftovers) = stash_corpse(
        &mut chests,
        &carrying(BLOCK_STICK, 7),
        (0.5, 10.0, 0.5),
        before_anyone_died,
        |x, y, z| world.place(x, y, z, BLOCK_CORPSE),
    )
    .expect("nowhere to put the second body");

    assert_eq!(at, (0, 10, 0), "the fixture did not stage the collision");
    assert!(leftovers.is_empty());
    assert_eq!(
        chests.contents(at).count(BLOCK_DIRT),
        40,
        "the first player's things were overwritten"
    );
    assert_eq!(
        chests.contents(at).count(BLOCK_STICK),
        7,
        "the second player's things went missing"
    );
}

#[test]
fn a_body_landing_on_a_full_one_merges_rather_than_replaces() {
    // The other half, and the reason the fill is `add` and not an
    // assignment. An entry against a cell can outlive the block it
    // belonged to; the old code called any such entry orphaned and
    // wrote straight over it. `add` has no way to delete anything --
    // whatever does not fit comes back for the caller to drop.
    let world = FakeWorld::new(10);
    let mut chests = Chests::new();
    chests.edit((0, 10, 0), |inventory| {
        inventory.add(BLOCK_DIRT, 12);
    });

    let stashed = stash_corpse(
        &mut chests,
        &carrying(BLOCK_STICK, 5),
        (0.5, 10.0, 0.5),
        |x, y, z| world.look(x, y, z),
        |x, y, z| world.place(x, y, z, BLOCK_CORPSE),
    );
    let (at, leftovers) = stashed.expect("nowhere to put the body");
    assert_eq!(at, (0, 10, 0));
    assert!(leftovers.is_empty());
    assert_eq!(chests.contents(at).count(BLOCK_DIRT), 12, "the old contents were wiped");
    assert_eq!(chests.contents(at).count(BLOCK_STICK), 5, "the new contents were lost");
}

#[test]
fn a_cell_that_cannot_be_written_is_no_cell_at_all() {
    // `place` refusing is the world saying "not there". Filling the
    // chest map anyway would file somebody's things against a cell
    // holding no body, where nothing will ever find them again.
    let world = FakeWorld::new(10);
    let mut chests = Chests::new();
    let stashed = stash_corpse(
        &mut chests,
        &carrying(BLOCK_DIRT, 3),
        (0.5, 10.0, 0.5),
        |x, y, z| world.look(x, y, z),
        |_, _, _| false,
    );
    assert!(stashed.is_none());
    assert!(chests.is_empty(), "things were filed against a cell with no body in it");
}
