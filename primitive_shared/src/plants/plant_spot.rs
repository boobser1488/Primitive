//! **Where in its cell a plant stands, and which way it is turned.**
//!
//! ## What was wrong
//!
//! "Растения стоят ровно по центру блока." Every cross -- a tuft, a flower,
//! a bush, a fern -- was two quads on the diagonals of its cell, nudged a
//! fourteenth of a block at most. From standing height a meadow of them is
//! a lattice: every plant at forty-five degrees, every one in the middle of
//! its square, and the grid the world is built on printed across the grass.
//!
//! ## What it is now
//!
//! Each plant stands at a spot and a turn **hashed from the cell it is in**,
//! so the same cell always looks the same -- after a remesh, after a restart,
//! on a second player's screen -- and nothing about it is sent or saved. The
//! turn is any angle (a cross looks the same a quarter round, so a quarter
//! is the whole range); the spot wanders from the middle as far as the turn
//! leaves room for.
//!
//! ## Why here, and not in the mesher
//!
//! Three things have to agree about where a plant is: the mesher that draws
//! it, the cracks the mining overlay lays on exactly those planes, and the
//! box the crosshair stops at (`geometry::block_box_for_aim`). The last of
//! those is asked on both sides of the socket. The jitter used to live in
//! the client's mesher and the aim box was written as "the tallest and widest
//! a tuft may come out" -- nearly the whole cell -- which was honest only
//! while the jitter was too small to matter. A plant that stands a sixth of
//! a block off the middle and is aimed at by the whole cell is a player
//! clicking the empty grass beside it and pulling it up. So the spot is
//! worked out once, here, and all three read it.
//!
//! ## Never out of its cell
//!
//! The rule the old inset kept -- a blade through the side of the next block
//! is a blade drawn inside a wall -- is kept as arithmetic rather than as a
//! margin that happened to be big enough. Two planes crossing at right
//! angles, half-length `r`, turned by `φ` from the x axis, reach `r ·
//! max(|cos φ|, |sin φ|)` from their middle along *both* axes. That reach is
//! capped at [`REACH`], and what is left of the half cell is the room the
//! middle may wander in. A plant turned square to the grid is therefore a
//! little narrower than one turned on the diagonal, which is the price of
//! turning it at all.
//!
//! Weighed and rejected:
//!
//! * **Wander first, shrink to fit.** A plant pushed to the edge of its cell
//!   would come out a third the width of one in the middle, and a meadow of
//!   plants that shrink toward their cells' edges has the grid in it again,
//!   drawn as a size.
//! * **A disk round the middle.** Always fits whatever the turn, and costs a
//!   plant on the diagonal a fifth of its width for nothing.
//! * **Letting a plant lean into the next cell.** The aim box, the cracks and
//!   the rule that a cell holds one thing all end at the cell's walls; a
//!   flower drawn half in the next cell is a flower a player aims at in one
//!   cell and pulls up in another.

use crate::types::{
    block_kind, is_plant_shoot, is_plant_top, is_tall_plant, BlockId, BLOCK_HOP, BLOCK_KELP, BLOCK_KELP_TOP,
};

/// How close to a wall of its cell any corner of a plant may come.
pub const MARGIN: f32 = 0.03;

/// The furthest a plant reaches from its middle along either axis: the half
/// cell, less the margin, less the least wander every plant keeps.
///
/// **Keeping a least wander is the point.** Without it the widest plants --
/// the ones turned square to the grid -- would have no room to move at all,
/// and they would be the lattice's survivors, standing dead centre.
pub const REACH: f32 = 0.5 - MARGIN - LEAST_WANDER;

/// The wander every plant has room for, whatever its size and turn.
pub const LEAST_WANDER: f32 = 0.1;

/// The most a plant wanders from the middle along either axis.
///
/// A sixth of a block. More and a small flower beside a wall is visibly
/// *in the corner* of its cell, which reads as placed rather than grown.
pub const MOST_WANDER: f32 = 0.16;

/// How long each plane is from its middle to its end, at full size: the
/// diagonal of the old inset square (0.08 in from each wall), which is the
/// size every tuft in the world has been drawn at.
pub const FULL_HALF: f32 = (0.5 - 0.08) * std::f32::consts::SQRT_2;

/// The smallest a plant comes out, as a share of [`FULL_HALF`].
pub const SMALLEST: f32 = 0.7;

/// Plants stop short of the ceiling; a tuft of grass filling the whole cell
/// looks like a hedge.
const HEIGHT: f32 = 0.94;
/// ...and how much of its height one may gain or lose.
const HEIGHT_JITTER: f32 = 0.12;

/// Where one plant stands, in its cell's own units (0..1 on each axis).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spot {
    /// The middle of the plant, x and z.
    pub middle: [f32; 2],
    /// Which way the first plane runs, in radians from the x axis.
    pub turn: f32,
    /// How long each plane is from the middle to its end.
    pub half: f32,
    /// How tall it is drawn, from its cell's floor.
    pub height: f32,
}

impl Spot {
    /// How far the plant reaches from its middle along x and along z --
    /// the same both ways, for two planes at right angles.
    pub fn reach(&self) -> f32 {
        let (sin, cos) = self.turn.sin_cos();
        self.half * cos.abs().max(sin.abs())
    }

    /// The two planes as four corners each, in the cell's units, in the
    /// winding the mesher draws: foot, foot, top, top.
    pub fn planes(&self) -> [[[f32; 3]; 4]; 2] {
        let (sin, cos) = self.turn.sin_cos();
        let [mx, mz] = self.middle;
        let h = self.height;
        [(cos, sin), (-sin, cos)].map(|(dx, dz)| {
            let a = (mx - dx * self.half, mz - dz * self.half);
            let b = (mx + dx * self.half, mz + dz * self.half);
            [[a.0, 0.0, a.1], [b.0, 0.0, b.1], [b.0, h, b.1], [a.0, h, a.1]]
        })
    }

    /// The box round both planes, in the cell's units: `(min, max)`.
    pub fn bounds(&self) -> ([f32; 3], [f32; 3]) {
        let reach = self.reach();
        (
            [self.middle[0] - reach, 0.0, self.middle[1] - reach],
            [self.middle[0] + reach, self.height, self.middle[1] + reach],
        )
    }
}

/// The hash a spot is read from. Its own rather than the mesher's, because
/// the mesher is the client's and the aim box is asked on the server.
#[inline]
fn hash(x: i32, y: i32, z: i32) -> u32 {
    let mut h = (x as u32).wrapping_mul(0x9E37_79B1)
        ^ (y as u32).wrapping_mul(0x85EB_CA6B)
        ^ (z as u32).wrapping_mul(0xC2B2_AE35);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2545_F491);
    h ^ (h >> 13)
}

/// Where the plant in `cell` stands, for a plant of kind `block`.
///
/// **A tall plant's two halves and a stem of kelp are one plant**, and take
/// their spot from their column rather than their cell, so the upper half
/// stands on its own stalk and a stem is one ribbon from the sea floor up
/// ("ламинарии не связаны текстурой по вертикали" was a stem hashed a cell
/// at a time).
pub fn spot(cell: [i32; 3], block: BlockId) -> Spot {
    // **A bine of hop is kelp hung the other way up** (`types::BLOCK_HOP`):
    // its cells are one rope from the bough down, so they take their spot
    // from the column and fill their cells, and the strands run through the
    // cell floors unbroken.
    let kelp = matches!(block_kind(block), BLOCK_KELP | BLOCK_KELP_TOP | BLOCK_HOP);
    let tall = is_tall_plant(block);
    let noise = if kelp || tall { hash(cell[0], 0, cell[2]) } else { hash(cell[0], cell[1], cell[2]) };
    // A second word for what the first runs out of: eight bits a question,
    // and a spot asks six.
    let more = hash(noise as i32, 0x5EED, 0x0B1E);
    let unit = |word: u32, shift: u32| ((word >> shift) & 0xFF) as f32 / 255.0;
    let signed = |word: u32, shift: u32| unit(word, shift) * 2.0 - 1.0;

    // A quarter turn is the whole range: a cross turned a quarter round is
    // the same cross.
    let turn = std::f32::consts::FRAC_PI_4 + (unit(noise, 0) - 0.5) * std::f32::consts::FRAC_PI_2;
    let (sin, cos) = turn.sin_cos();
    let square = cos.abs().max(sin.abs());
    let size = SMALLEST + (1.0 - SMALLEST) * unit(more, 0);
    // Capped so what is left of the half cell is room to wander in.
    let half = (FULL_HALF * size).min(REACH / square);
    let reach = half * square;
    let room = (0.5 - MARGIN - reach).min(MOST_WANDER);
    let middle = [0.5 + signed(noise, 8) * room, 0.5 + signed(noise, 16) * room];

    // The lower half of a tall plant runs to its ceiling, where its upper
    // half starts -- stopped short, the stalk had a band of daylight through
    // it at the seam. A shoot is the lower half's picture at a little over
    // half height: something coming up, not a plant with its top cut off.
    // Clamped to the cell: a tuft taller than its cell grew *through* the
    // block above it, and the box you aim at cannot follow it there without
    // becoming clickable from inside that block.
    let height = if kelp || (tall && !is_plant_top(block) && !is_plant_shoot(block)) {
        1.0
    } else if is_plant_shoot(block) {
        0.55
    } else {
        (HEIGHT * (1.0 + signed(noise, 24) * HEIGHT_JITTER)).min(1.0)
    };
    Spot { middle, turn, half, height }
}

/// Half the width of a strand of hop bine, in blocks: four texels, so the
/// eight columns its picture is drawn in (`tools/textures/draw_hop.py`) are a
/// sixteenth of a block each, as every other picture in the world is.
pub const BINE_HALF: f32 = 0.25;

/// How far each strand of a bine's middle may stand from the bine's, in
/// blocks, so the two do not cross at one line down the middle like a cross
/// of grass.
const BINE_PART: f32 = 0.05;

/// **The two strands of a cell of hop bine**, as four corners each in the
/// cell's units, foot, foot, top, top -- the full height of the cell, since a
/// bine runs on through its floor.
///
/// "текстура лианы выглядит слишком мелко, а коллизия больше самой лианы".
/// A bine was three strands a quarter of a block across, wearing their
/// sixteen-wide picture four times down a cell -- a texel a sixty-fourth of
/// a block -- and it was aimed at by the box of a whole cross of grass, half
/// as wide again as anything drawn. Here the strands are what both the
/// drawing (`plant_model::vine`) and the aim (`geometry::block_box_for_aim`)
/// read, so the box is the strands and nothing round them; and a strand is
/// half a block across, wearing the eight columns of its picture once, a
/// texel a sixteenth. Three ways to get there were weighed:
///
/// * **A strand a whole block wide wearing the whole picture** -- a cross of
///   grass hung upside down. At the density, and a curtain: two of them a
///   cell is a hedge hanging off a bough, wider than the leaf it hangs from
///   is deep.
/// * **Three narrow strands wearing the middle of the old picture**: the
///   leaves, which reached across the whole sixteen columns, cut off at both
///   sides of every strand.
/// * **Two strands half a block across, the picture redrawn to their width
///   (chosen)**: the old picture's own leaves and cones, rearranged into the
///   eight middle columns. Two rather than three, because three half-block
///   strands in a cell are a block and a half of leaves, a bush.
///
/// The strands cross near the middle of the bine's spot -- from the column,
/// so every cell of one bine has the same two and they run through the
/// floors unbroken -- one along the spot's turn and the other square to it,
/// each a little off the middle its own way. Never out of the cell: the
/// spot wanders at most `MOST_WANDER`, a strand reaches `BINE_HALF` and is
/// moved `BINE_PART`, and the three are less than the half cell less
/// `MARGIN`.
pub fn bine_strands(cell: [i32; 3]) -> [[[f32; 3]; 4]; 2] {
    let spot = spot(cell, BLOCK_HOP);
    let word = hash(cell[0], 0x0B1E, cell[2]);
    let unit = |shift: u32| ((word >> shift) & 0xFF) as f32 / 255.0 * 2.0 - 1.0;
    let (sin, cos) = spot.turn.sin_cos();
    [(cos, sin, 0u32), (-sin, cos, 16u32)].map(|(dx, dz, bits)| {
        let mx = spot.middle[0] + unit(bits) * BINE_PART;
        let mz = spot.middle[1] + unit(bits + 8) * BINE_PART;
        let a = (mx - dx * BINE_HALF, mz - dz * BINE_HALF);
        let b = (mx + dx * BINE_HALF, mz + dz * BINE_HALF);
        [[a.0, 0.0, a.1], [b.0, 0.0, b.1], [b.0, 1.0, b.1], [a.0, 1.0, a.1]]
    })
}

/// The box round a cell of hop bine's two strands, in the cell's units.
pub fn bine_bounds(cell: [i32; 3]) -> ([f32; 3], [f32; 3]) {
    bine_strands(cell).iter().flatten().fold(([f32::MAX; 3], [f32::MIN; 3]), |(lo, hi), p| {
        ([lo[0].min(p[0]), lo[1].min(p[1]), lo[2].min(p[2])], [hi[0].max(p[0]), hi[1].max(p[1]), hi[2].max(p[2])])
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{BLOCK_BERRY_BUSH, BLOCK_FLOWER, BLOCK_TALL_GRASS, PLANT_TOP};

    #[test]
    fn a_bine_is_aimed_at_round_its_strands_and_they_stay_in_their_cell() {
        // "коллизия больше самой лианы": the box the crosshair stops at is
        // the two strands' and nothing round them, every strand is in its
        // cell, and the box is never a sliver -- the strands are square to
        // each other, so a bine is something to aim at from every side.
        for x in -24..24 {
            for z in -24..24 {
                let cell = [x, 50, z];
                let (lo, hi) = bine_bounds(cell);
                let (alo, ahi) = crate::geometry::block_box_for_aim(BLOCK_HOP, x, 50, z, false).unwrap();
                for axis in 0..3 {
                    let at = [x as f32, 50.0, z as f32][axis];
                    assert!(
                        (alo[axis] - at - lo[axis]).abs() < 1e-5 && (ahi[axis] - at - hi[axis]).abs() < 1e-5,
                        "the bine at {cell:?} is aimed at {alo:?}..{ahi:?}, drawn {lo:?}..{hi:?}"
                    );
                }
                for p in bine_strands(cell).iter().flatten() {
                    assert!(
                        (MARGIN - 1e-5..=1.0 - MARGIN + 1e-5).contains(&p[0]) && (MARGIN - 1e-5..=1.0 - MARGIN + 1e-5).contains(&p[2]),
                        "a strand of the bine at {cell:?} leaves its cell at {p:?}"
                    );
                }
                assert!(hi[0] - lo[0] > 0.3 && hi[2] - lo[2] > 0.3, "the bine at {cell:?} is a sliver: {lo:?}..{hi:?}");
                for strand in bine_strands(cell) {
                    let across = (strand[1][0] - strand[0][0]).hypot(strand[1][2] - strand[0][2]);
                    assert!((across - 2.0 * BINE_HALF).abs() < 1e-5, "a strand at {cell:?} is {across} across");
                }
                // One bine, one rope: the cell under has the same strands.
                assert_eq!(bine_strands(cell), bine_strands([x, 49, z]));
            }
        }
    }

    fn cells() -> impl Iterator<Item = [i32; 3]> {
        (-24..24).flat_map(|x| (30..34).flat_map(move |y| (-24..24).map(move |z| [x, y, z])))
    }

    #[test]
    fn every_corner_of_every_plant_stays_inside_its_own_cell() {
        for cell in cells() {
            for block in [BLOCK_TALL_GRASS, BLOCK_FLOWER, BLOCK_BERRY_BUSH, BLOCK_KELP] {
                for plane in spot(cell, block).planes() {
                    for [x, y, z] in plane {
                        assert!(
                            (MARGIN - 1e-5..=1.0 - MARGIN + 1e-5).contains(&x)
                                && (MARGIN - 1e-5..=1.0 - MARGIN + 1e-5).contains(&z)
                                && (0.0..=1.0).contains(&y),
                            "a corner of the plant in {cell:?} at ({x}, {y}, {z}) is out of its cell"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn the_same_cell_always_grows_its_plant_in_the_same_place() {
        for cell in cells() {
            assert_eq!(spot(cell, BLOCK_FLOWER), spot(cell, BLOCK_FLOWER), "{cell:?} moved between two askings");
        }
    }

    #[test]
    fn a_meadow_of_plants_is_not_a_lattice() {
        // Across a patch of cells, the middles and the turns spread out: no
        // longer every plant in the middle of its square at forty-five degrees.
        let spots: Vec<Spot> = (0..16).flat_map(|x| (0..16).map(move |z| spot([x, 40, z], BLOCK_TALL_GRASS))).collect();
        let off_middle = spots.iter().filter(|s| (s.middle[0] - 0.5).abs() > 0.05 || (s.middle[1] - 0.5).abs() > 0.05).count();
        assert!(off_middle > spots.len() / 2, "only {off_middle} of {} plants stood off the middle", spots.len());
        let turned = spots
            .iter()
            .filter(|s| (s.turn - std::f32::consts::FRAC_PI_4).abs() > 0.2)
            .count();
        assert!(turned > spots.len() / 2, "only {turned} of {} plants were turned off the diagonal", spots.len());
        let most = spots.iter().map(|s| (s.middle[0] - 0.5).abs().max((s.middle[1] - 0.5).abs())).fold(0.0, f32::max);
        assert!(most > 0.1, "the furthest any plant wandered was {most}");
    }

    #[test]
    fn a_tall_plants_two_halves_stand_on_one_stalk() {
        for x in -10..10 {
            for z in -10..10 {
                let low = spot([x, 40, z], crate::types::BLOCK_FIREWEED);
                let high = spot([x, 41, z], crate::types::BLOCK_FIREWEED | PLANT_TOP);
                assert_eq!((low.middle, low.turn, low.half), (high.middle, high.turn, high.half), "the halves at ({x}, {z}) part");
            }
        }
    }

    #[test]
    fn the_box_round_a_plant_holds_every_corner_of_it() {
        for cell in cells() {
            let s = spot(cell, BLOCK_FLOWER);
            let (min, max) = s.bounds();
            for plane in s.planes() {
                for corner in plane {
                    for axis in 0..3 {
                        assert!(
                            corner[axis] >= min[axis] - 1e-5 && corner[axis] <= max[axis] + 1e-5,
                            "a corner of {cell:?} at {corner:?} is outside its box {min:?}..{max:?}"
                        );
                    }
                }
            }
        }
    }
}
