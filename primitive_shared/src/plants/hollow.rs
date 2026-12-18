//! **A hollow log**: one lying log whose heart has rotted out -- a tube a
//! cell long, four walls of bark and sapwood round an empty core that is
//! open at both ends.
//!
//! ## One block, not a tunnel
//!
//! The first hollow logs in this game were a find the generator laid out of
//! many ordinary logs: three by three with a hole a cell square, five by five
//! with a room inside. The owner's answer was one line -- "полое бревно -- это
//! 1 блок без сердцевины" -- and it is the right one. A rotten trunk on a
//! forest floor is a log you step over and look through, not a structure you
//! walk into; a tunnel of logs is a building somebody made out of trunks.
//! So the hollow is *inside one cell*, and a fallen trunk that has rotted is
//! a row of these cells.
//!
//! ## The wall, and why it is three sixteenths
//!
//! [`WALL`] on all four sides. Three is the thinnest wall that still reads as
//! wood rather than as a pipe: the end shows a ring three texels deep -- the
//! bark's own texel and two of sapwood off the log's end picture -- round a
//! hole ten across, and ten of sixteen is a hole a player sees from the far
//! side of a clearing. Two would leave a sliver of bark round a void, a
//! drainpipe; four leaves a hole half the log, which is a log with a knot in
//! it rather than one rotted through.
//!
//! **And three is what keeps a player out of it**, which is a rule and not an
//! accident: the core is ten sixteenths square -- 0.625 -- and a body is
//! [`crate::geometry::PLAYER_HEIGHT`] tall in every posture (a crawling body
//! keeps its collider, `downed::CRAWL_EYE` says why). A hare (0.45 by 0.5), a
//! frog, a squirrel, a snake, a dropped stone all fit; nothing as tall as a
//! person does. `a_player_does_not_fit_in_the_core_and_a_hare_does` holds both.
//!
//! ## Where it is drawn and collided
//!
//! As four boxes ([`walls`]), through the same path every block of several
//! boxes goes: `geometry::for_each_block_box` for the collider and the
//! server's bodies, `mesh::hollow_log_block` for the picture. The row in
//! `blocks` stays a cube -- the aim and the outline are the whole cell, the
//! top is a whole floor (snow lies on a log), and its opacity is a leaf's, so
//! light goes along the core and the grass beside it is not cut off.
//!
//! ## What is in its id
//!
//! The kind ([`crate::types::BLOCK_HOLLOW_LOG`]), its wood in the three bits
//! a piece of furniture keeps its wood in (`types::carries_wood`, bits ten,
//! eleven and fifteen), and which way it lies in the variant field's low two
//! bits, **the lying log's own axis bits** -- one for x, two for z, as
//! `types::oriented` writes a log's. The row says `faces` rather than
//! `orientable` (its note says why), so the same two bits read as a facing
//! too, and every facing is a way to lie: east and west along x, north and
//! south along z ([`axis`]).
//!
//! **Nothing about water is in the id.** The water a hollow log holds is the
//! cell's, kept beside the block (`held`), because every partial block the
//! water is to meet next -- a slab, a step, a wall a course up, a stool --
//! has already spent the six bits a kind leaves over, and a mechanism that
//! needed bits of its own would stop at the first of them. `held` weighs it.
//!
//! **Four woods**, of the six the bits can say: the woods a hollow log is
//! found in -- the oak of the broadleaf woods, the bog and the dead wood, the
//! birch of the birch wood, the fir of the taiga and the willow of the swamp
//! ([`is_valid`]). The pine and the saxaul never lie rotting where the
//! generator lays deadfall, and nothing makes a hollow log out of a sound one,
//! so an id of either is one nobody could have come by honestly.
//! Rejected: **a kind for each wood**, six rows, six names in every language
//! and six pictures for a thing nobody crafts.

use crate::geometry::{PLAYER_HALF_WIDTH, PLAYER_HEIGHT};
use crate::types::{
    block_kind, furniture_wood, in_wood, Axis, BlockId, BLOCK_BIRCH_LOG, BLOCK_FIR_LOG, BLOCK_HOLLOW_LOG, BLOCK_LOG,
    BLOCK_WILLOW_LOG, ORIENTATION_MASK, ORIENTATION_SHIFT, WOOD_MASK,
};

/// How thick each of the four walls is, in sixteenths. See the module note.
pub const WALL: f32 = 3.0;

/// The woods a hollow log can be, as the log each one rots out of.
pub const WOODS: [BlockId; 4] = [BLOCK_LOG, BLOCK_BIRCH_LOG, BLOCK_FIR_LOG, BLOCK_WILLOW_LOG];

/// Is this a hollow log?
#[inline]
pub fn is_hollow_log(id: BlockId) -> bool {
    block_kind(id) == BLOCK_HOLLOW_LOG
}

/// A hollow log of the wood `log` rots out of, lying along `axis`. `None`
/// for a log that is not one of [`WOODS`], and for a standing one.
pub fn hollow_log(log: BlockId, axis: Axis) -> Option<BlockId> {
    if axis == Axis::Y || !WOODS.contains(&block_kind(log)) {
        return None;
    }
    let wood = crate::wood::WOODS.iter().position(|w| w.log == block_kind(log))?;
    Some(lying(in_wood(BLOCK_HOLLOW_LOG, wood), axis))
}

/// The log this hollow one is the bark and the grain of: what the mesher
/// takes its pictures from, and the wood a test asks for.
#[inline]
pub fn log_of(id: BlockId) -> BlockId {
    // A wood past the table is an id nobody wrote honestly (`is_valid`), and
    // is asked about by the tests that walk every id there is.
    crate::wood::WOODS.get(furniture_wood(id)).map_or(BLOCK_LOG, |wood| wood.log)
}

/// Which way it lies: x for east and west (one and three), z for north and
/// south (nought and two). One carried in a hand reads as z.
#[inline]
pub fn axis(id: BlockId) -> Axis {
    if (id & ORIENTATION_MASK) >> ORIENTATION_SHIFT & 1 == 1 {
        Axis::X
    } else {
        Axis::Z
    }
}

/// The same log turned to lie along `axis`, in the bits a log's axis is
/// in; a standing axis leaves it as it was.
#[inline]
pub fn lying(id: BlockId, axis: Axis) -> BlockId {
    if axis == Axis::Y {
        id
    } else {
        (id & !ORIENTATION_MASK) | ((axis as BlockId) << ORIENTATION_SHIFT)
    }
}

/// What a hollow log is in a hand: unturned, its wood kept. What breaking one
/// gives, and what a placement is checked against.
#[inline]
pub fn carried(id: BlockId) -> BlockId {
    BLOCK_HOLLOW_LOG | (id & WOOD_MASK)
}

/// Is this a hollow-log id that means something: one of [`WOODS`], lying any
/// of the four ways, and nothing else in it.
#[inline]
pub fn is_valid(id: BlockId) -> bool {
    is_hollow_log(id) && WOODS.contains(&log_of(id)) && id & !(crate::types::KIND_MASK | WOOD_MASK | ORIENTATION_MASK) == 0
}

/// **Laid the way a lying log is, never stood up.** A click on a wall lays
/// it along the wall's normal, pointing at the placer, as a log is
/// (`types::placed`); a click on a floor or a ceiling -- where a log would
/// stand -- lays it along the way the placer is looking, which is the only
/// other axis anyone means when they put a log down on the ground.
pub fn placed(held: BlockId, yaw: f32, clicked: (i32, i32, i32)) -> BlockId {
    let axis = match Axis::of_normal(clicked.0, clicked.1, clicked.2) {
        Some(Axis::X) => Axis::X,
        Some(Axis::Z) => Axis::Z,
        // Yaw nought looks along +x (`Facing::toward_viewer`).
        _ => {
            if yaw.cos().abs() >= yaw.sin().abs() {
                Axis::X
            } else {
                Axis::Z
            }
        }
    };
    lying(carried(held), axis)
}

/// The four walls, in cell units, for a log lying along `axis`: the floor
/// and the roof the whole width, the two sides between them. No two
/// overlap, and together they are the cell less the core ([`core`]).
pub fn walls(axis: Axis) -> [([f32; 3], [f32; 3]); 4] {
    let lo = WALL / 16.0;
    let hi = 1.0 - lo;
    // Written lying along x: the core runs the length of x, the walls are
    // across y and z.
    let along_x = [
        ([0.0, 0.0, 0.0], [1.0, lo, 1.0]),
        ([0.0, hi, 0.0], [1.0, 1.0, 1.0]),
        ([0.0, lo, 0.0], [1.0, hi, lo]),
        ([0.0, lo, hi], [1.0, hi, 1.0]),
    ];
    match axis {
        Axis::Z => along_x.map(|(a, b)| ([a[2], a[1], a[0]], [b[2], b[1], b[0]])),
        _ => along_x,
    }
}

/// The empty core, in cell units: open at both ends along `axis`.
pub fn core(axis: Axis) -> ([f32; 3], [f32; 3]) {
    let lo = WALL / 16.0;
    let hi = 1.0 - lo;
    match axis {
        Axis::Z => ([lo, lo, 0.0], [hi, hi, 1.0]),
        _ => ([0.0, lo, lo], [1.0, hi, hi]),
    }
}

/// Could a box `width` across and `height` tall stand in the core? What a
/// body asks: the core's height and its width are the same, so the
/// question is only whether the box's own two sizes are under it.
pub fn fits_in_core(width: f32, height: f32) -> bool {
    let side = 1.0 - 2.0 * WALL / 16.0;
    width < side && height < side
}

/// Does a player fit in the core? No -- see the module note. A function so
/// a test can say it in the player's own sizes.
pub fn player_fits() -> bool {
    fits_in_core(2.0 * PLAYER_HALF_WIDTH, PLAYER_HEIGHT)
}

#[cfg(test)]
#[path = "hollow_tests.rs"]
mod tests;
