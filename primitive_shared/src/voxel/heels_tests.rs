//! The heels against a stand-in world of stone: a floor at y = 0 and walls
//! where a test puts them. The client's collider is held to them by its own
//! tests and by the scenarios (`scenario::heels_tests`).

use super::*;
use crate::collider::CellColumn;
use crate::types::{BlockId, BLOCK_AIR, BLOCK_STONE};
use std::collections::HashMap;
use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, PI};

#[derive(Default)]
struct Stone {
    blocks: HashMap<(i32, i32, i32), BlockId>,
}

struct Column<'a>(&'a Stone, i32, i32);

impl CellColumn for Column<'_> {
    fn block(&self, y: i32) -> BlockId {
        self.0.blocks.get(&(self.1, y, self.2)).copied().unwrap_or(BLOCK_AIR)
    }
}

impl Cells for Stone {
    type Column<'a> = Column<'a>;
    fn column(&self, bx: i32, bz: i32) -> Option<Column<'_>> {
        Some(Column(self, bx, bz))
    }
    fn block_at(&self, x: i32, y: i32, z: i32) -> Option<BlockId> {
        Some(self.column(x, z)?.block(y))
    }
}

/// A floor of stone under -8..8 both ways at y = 0, and a wall three high
/// over every cell in `walls`.
fn stone(walls: &[(i32, i32)]) -> Stone {
    let mut world = Stone::default();
    for x in -8..8 {
        for z in -8..8 {
            world.blocks.insert((x, 0, z), BLOCK_STONE);
        }
    }
    for &(x, z) in walls {
        for y in 1..=3 {
            world.blocks.insert((x, y, z), BLOCK_STONE);
        }
    }
    world
}

const STANDING: Heels = Heels { yaw: 0.0, crouched: false };

#[test]
fn the_pegs_stand_behind_the_eye_from_the_collider_s_back_to_the_figure_s() {
    for heels in [STANDING, Heels { yaw: 1.1, crouched: true }] {
        let feet = [2.5, 1.0, -3.5];
        let [fx, fz] = heels.facing();
        let mut deepest = 0.0f32;
        for (min, max) in heels.pegs(feet) {
            let (x, z) = ((min[0] + max[0]) * 0.5 - feet[0], (min[2] + max[2]) * 0.5 - feet[2]);
            let behind = -(x * fx + z * fz);
            let across = (x * -fz + z * fx).abs();
            assert!((PLAYER_HALF_WIDTH - 1e-4..=heels.reach() + 1e-4).contains(&behind), "a peg {behind} behind the eye");
            assert!(across <= HEELS_HALF_SPAN + 1e-4, "a peg {across} aside");
            assert!(min[1] > feet[1] + PLAYER_STEP_HEIGHT, "a peg as low as a step: {}", min[1] - feet[1]);
            deepest = deepest.max(behind);
        }
        assert!((deepest - heels.reach()).abs() < 1e-4);
    }
}

#[test]
fn backing_toward_a_wall_stops_where_the_heels_meet_it() {
    // The wall's face at x = 0; the eye a block and a half off it, facing +X.
    let world = stone(&[(-1, 0), (-1, 1), (-1, -1)]);
    let feet = [1.5, 1.0, 0.5];
    let allowed = STANDING.travel(&world, feet, -2.0, 0);
    let stopped = feet[0] + allowed;
    assert!((stopped - (HEELS_REACH + PEG_HALF)).abs() < 1e-3, "the eye stopped {stopped} off the wall");
    // Forwards, and across, the heels have nothing to say.
    assert_eq!(STANDING.travel(&world, [0.4, 1.0, 0.5], 1.0, 0), 1.0);
    assert_eq!(STANDING.travel(&world, [0.4, 1.0, 0.5], -1.0, 2), -1.0);
}

#[test]
fn a_step_back_is_judged_against_the_look_and_a_strafe_is_never_one() {
    let look = [1.0, 0.0];
    assert!(backing(look, [-1.0, 0.0]));
    assert!(backing(look, [-1.0, 0.9]), "S with A is still a step back");
    assert!(!backing(look, [0.0, 1.0]), "a strafe");
    assert!(!backing([(FRAC_PI_2 + 0.02).cos(), (FRAC_PI_2 + 0.02).sin()], [-1.0, 0.0]), "a strafe a hair behind square across");
    assert!(!backing(look, [1.0, 0.0]));
    assert!(!backing([0.0, 0.0], [-1.0, 0.0]), "no look, no back");
}

#[test]
fn a_peg_already_in_a_wall_never_stops_a_slide_along_it() {
    // Turned with the back to the wall and not yet pushed out of it: the
    // pegs are in the stone. Sliding along the wall, and backing a hair at a
    // slant, are let go -- the push is what deals with the stone.
    let world = stone(&[(-1, -2), (-1, -1), (-1, 0), (-1, 1), (-1, 2)]);
    let heels = Heels { yaw: 0.2, crouched: false };
    let feet = [0.31, 1.0, 0.5];
    assert!(heels.pegs(feet).iter().any(|(min, _)| min[0] < 0.0), "the test wants a peg in the wall");
    assert_eq!(heels.travel(&world, feet, -0.05, 2), -0.05);
    assert_eq!(heels.travel(&world, feet, 0.05, 2), 0.05);
}

#[test]
fn the_way_out_of_a_wall_behind_is_forward_by_as_much_as_the_heels_are_in_it() {
    let world = stone(&[(-1, -1), (-1, 0), (-1, 1)]);
    let feet = [0.31, 1.0, 0.5];
    let out = STANDING.way_out(&world, feet).expect("the heels are in the wall");
    assert!((feet[0] + out[0] - (HEELS_REACH + PEG_HALF)).abs() < 1e-3 && out[1] == 0.0, "pushed by {out:?}");
    // Out of it, there is nothing to do.
    assert_eq!(STANDING.way_out(&world, [feet[0] + out[0], 1.0, 0.5]), None);
    // Turned at a slant to the wall: still out by the wall's side, straight
    // off it, and not along the wall the way the body faces.
    let slant = Heels { yaw: 1.0, crouched: false };
    let out = slant.way_out(&world, feet).expect("the heels are in the wall");
    assert!(out[0] > 0.0 && out[1] == 0.0, "pushed by {out:?}");
    // A corner, the back square into it: out of both walls.
    let corner = stone(&[(-1, -1), (-1, 0), (-1, 1), (0, -1), (1, -1)]);
    let heels = Heels { yaw: FRAC_PI_4, crouched: false };
    let out = heels.way_out(&corner, [0.31, 1.0, 0.31]).expect("the heels are in the corner");
    let at = [0.31 + out[0], 1.0, 0.31 + out[1]];
    assert_eq!(heels.way_out(&corner, at), None, "still in the corner at {at:?}");
    // The back square to a wall's side, the wall along the facing: no way out
    // that is not a step aside, so none.
    let along = Heels { yaw: FRAC_PI_2, crouched: false };
    assert_eq!(along.way_out(&world, [0.1, 1.0, 0.5]), None);
}

#[test]
fn a_body_inside_something_deeper_than_its_heels_reach_is_no_back_against_a_wall() {
    // A shaft a block across, the body facing its wall: the heels are in the
    // wall behind, and forward is the wall in front. The way out says how far
    // forward; whether there is room is the collider's question. Buried a
    // block deep, there is no way out at all.
    let solid: Vec<(i32, i32)> = (-3..=3).flat_map(|x| (-3..=3).map(move |z| (x, z))).filter(|&c| c != (0, 0)).collect();
    let world = stone(&solid);
    for yaw in [0.0, FRAC_PI_2, PI, -FRAC_PI_2] {
        let heels = Heels { yaw, crouched: true };
        let out = heels.way_out(&world, [0.5, 1.0, 0.5]);
        assert!(out.is_none_or(|out| out[0].hypot(out[1]) <= WAY_OUT_MOST), "{out:?}");
    }
    let buried = stone(&(-3..=3).flat_map(|x| (-3..=3).map(move |z| (x, z))).collect::<Vec<_>>());
    assert_eq!(STANDING.way_out(&buried, [0.5, 1.0, 0.5]), None);
}

#[test]
fn a_slab_or_a_step_behind_is_under_the_heels() {
    let mut world = stone(&[]);
    world.blocks.insert((-1, 1, 0), crate::dig::lowered(BLOCK_STONE, 2));
    assert_eq!(STANDING.travel(&world, [0.31, 1.0, 0.5], -0.5, 0), -0.5);
    assert_eq!(STANDING.way_out(&world, [0.31, 1.0, 0.5]), None);
}
