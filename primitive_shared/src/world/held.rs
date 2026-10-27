//! **Water held in a cell beside the block in it**: a hollow log lying in a
//! pool with the pool in its core, and -- next -- a slab, a step, a wall a
//! course up or a stool standing in the shallows with the water round it in
//! its own cell.
//!
//! ## The cell is two things
//!
//! A block, and a level of water: how many eighths of the cell are water,
//! nought to [`fluid::SOURCE_DEPTH`], exactly the amount a cell of plain water
//! holds and conserved the same way. The block decides where the water may
//! come and go -- its walls hold it back and only its open faces let it
//! through ([`open_faces`]) -- and the water is moved by the same rules as any
//! water (`fluid::fall_transfer`, `fluid::level_transfer`), so a holder level
//! with the water beside it is at rest by the rule that makes any water rest,
//! and never churns.
//!
//! **A hollow log is open at its two ends and closed on its four sides**: a
//! pool round it fills it through its ends to the pool's own level, a pool
//! along its flank does not touch it, and nothing falls into it through its
//! roof or out of it through its floor.
//!
//! ## Where the level is kept, and why there
//!
//! **In a layer of its own beside the chunk's blocks**: a sparse list per
//! chunk of the cells that hold any, by the chunk's flat index
//! (`Chunk::index`), and the eighths in each ([`HeldCells`]). The server keeps
//! it as it keeps blocks -- what generation gives ([`generated`]) under an
//! overlay of every change since, saved beside the block edits (`held.bin`),
//! the cache rebuilt from the two -- and sends it to a client right behind the
//! chunk it belongs to and as a patch when it changes
//! (`ServerMessage::HeldWater`).
//!
//! Three ways were weighed, and the numbers decided:
//!
//! * *A twin kind per block that can hold water*: `BLOCK_HOLLOW_LOG_WET`,
//!   liquid by its row, the depth in its variant -- the drowned bough's
//!   bargain (`types::BLOCK_DROWNED_BOUGH`). It works for one block and stops
//!   there: kinds are ten bits, the game's own end at 1007 because 1008 to
//!   1023 are the mods' (`rustmod::MOD_KINDS`), the hollow log took one of
//!   the last three under them, and
//!   the blocks the water is to meet next are a dozen (every slab, step, wall
//!   course and model), each of whose variant is already spent on something
//!   else, so a twin of each would still need somewhere to keep its depth.
//! * *Bits in the id that any partial block can opt into*: a depth of nought
//!   to eight is nine values, four bits. A kind leaves six over, and every
//!   partial block spends them: furniture its wood (bits 10, 11, 15) and its
//!   facing and state (12-14); a step or a bitten block the bite's flag and
//!   faces and its variant (`dig::DUG`); a wall its courses (`build`); a rack
//!   all six. There is no four-bit field common to them, and a hollow log
//!   with its wood and its axis has two bits left of six.
//! * **A layer beside the blocks (chosen)**: one byte per cell that holds
//!   water, and nothing for any that does not -- the bargain the edit overlay
//!   already strikes for blocks (`logic::world` on the server). It costs a
//!   message, a file and a map a side, once, and every block that is taught to
//!   hold water afterwards costs only its [`open_faces`] and its drawing.
//!
//! What the layer does *not* do yet, said plainly: only the water simulation,
//! the mesher and the hand read it. A body in a cell of held water is not
//! swimming (no player fits in a hollow log's core, and an animal in one is
//! dry), the light does not dim through it, and it does not freeze.
//!
//! ## What the other partial blocks need, when they come
//!
//! Each is a line in [`open_faces`] and a case in the mesher's water, and no
//! change to the layer:
//!
//! * **a slab** (`drift::is_slab`, a floor slab of plank or stone): a bottom
//!   slab is open at its top and its four sides above its own height; the
//!   water's surface over it is drawn from the slab's top, not the cell's
//!   floor, and its level can never be under the slab's top. Needs the faces
//!   to be *part*-open -- the side of a cell open only above a height -- which
//!   is a height per face beside the mask;
//! * **a step** (`types::is_step`): the tread's half like a slab, the riser's
//!   half closed to its full height, so its open faces depend on its facing
//!   and shape (`geometry::step_shape`);
//! * **a transition** -- turf cut part way down (`dig::is_part`): a slab whose
//!   height is the bite's;
//! * **a wall a course or two up** (`build::is_staged`): a slab of the courses'
//!   height, and a wattle panel closed across its run and open along it, as a
//!   hollow log is;
//! * **a model** -- a stool, a table, a post, a barrel: open on every face,
//!   the water drawn round the model as the mesher already draws it beside one
//!   (`mesh::part_in_water`), but now from the cell's own level rather than
//!   from its neighbours'.
//!
//! The mesher's `part_in_water` already draws those blocks holding the water
//! round them, as a picture with no rule under it; each, taught here, becomes
//! the same picture with the flow and the hand agreeing with it.

use crate::types::{block_kind, Axis, BlockId, Chunk, BLOCK_AIR, BLOCK_WATER, CHUNK_SIZE_X, CHUNK_SIZE_Y, CHUNK_SIZE_Z};
use crate::fluid;

/// The cells of one chunk that hold water beside their block: the chunk's
/// flat index (`Chunk::index`) and the eighths there, one to eight, sorted by
/// index. A cell that holds none is not in it.
pub type HeldCells = Vec<(u32, u8)>;

/// Every face, in the mesher's order: 0 +y, 1 -y, 2 +x, 3 -x, 4 +z, 5 -z.
pub const ALL_FACES: u8 = 0b11_1111;

/// The face a step of `(dx, dy, dz)` leaves a cell through, in the mesher's
/// order; `None` for anything that is not one step along one axis.
#[inline]
pub fn face_toward((dx, dy, dz): (i32, i32, i32)) -> Option<usize> {
    match (dx, dy, dz) {
        (0, 1, 0) => Some(0),
        (0, -1, 0) => Some(1),
        (1, 0, 0) => Some(2),
        (-1, 0, 0) => Some(3),
        (0, 0, 1) => Some(4),
        (0, 0, -1) => Some(5),
        _ => None,
    }
}

/// Does this block keep water in its own cell, beside itself?
#[inline]
pub fn holds(id: BlockId) -> bool {
    crate::hollow::is_hollow_log(id)
}

/// The faces of a cell water may cross, as bits in the mesher's order. Every
/// face of anything that is not a holder -- plain water, air, a tuft -- and
/// for a holder, its openings: a hollow log's two ends.
#[inline]
pub fn open_faces(id: BlockId) -> u8 {
    if crate::hollow::is_hollow_log(id) {
        return match crate::hollow::axis(id) {
            Axis::Z => 0b11_0000,
            _ => 0b00_1100,
        };
    }
    ALL_FACES
}

/// May water go from a cell of `from` to the next cell along `step`, which
/// holds `to`? Both faces it crosses have to be open: the one it leaves by and
/// the one it comes in at.
#[inline]
pub fn passes(from: BlockId, to: BlockId, step: (i32, i32, i32)) -> bool {
    let Some(out) = face_toward(step) else {
        return false;
    };
    // The face it comes in at is the opposite one: 0 and 1, 2 and 3, 4 and 5.
    let into = out ^ 1;
    open_faces(from) & (1 << out) != 0 && open_faces(to) & (1 << into) != 0
}

/// How much water is in a cell, in eighths: its own depth if it is water, the
/// level it holds if it is a holder (`held`, the layer's answer for the cell),
/// and nought for anything else.
#[inline]
pub fn water_in(block: BlockId, held: u8) -> u8 {
    if holds(block) {
        held.min(fluid::SOURCE_DEPTH)
    } else {
        fluid::depth(block)
    }
}

/// What a cell holds with `depth` eighths of water in it, written back by the
/// flow: plain water of that depth -- or air -- for a cell of water, and the
/// same block for a holder, whose level is the layer's to keep.
#[inline]
pub fn refilled(was: BlockId, depth: u8) -> BlockId {
    if holds(was) {
        was
    } else {
        fluid::with_depth(depth)
    }
}

/// **What a holder keeps of the cell it is put in**: all the water there, if
/// it was plain water -- a log laid in a pool is a log full of the pool -- and
/// nothing otherwise.
#[inline]
pub fn kept_from(was: BlockId) -> u8 {
    if is_plain_water(was) {
        fluid::depth(was)
    } else {
        0
    }
}

/// **What a holder leaves when it is taken away**: the water it held, as
/// plain water of that depth, or air. Breaking a log out of a pool leaves the
/// pool.
#[inline]
pub fn left_behind(held: u8) -> BlockId {
    if held == 0 {
        BLOCK_AIR
    } else {
        fluid::with_depth(held)
    }
}

/// Is this plain water -- not kelp, not a drowned bough, not anything that
/// is water by its row and something else as well?
#[inline]
pub fn is_plain_water(id: BlockId) -> bool {
    block_kind(id) == BLOCK_WATER
}

/// **What a generated chunk holds**: every holder the generator laid with
/// plain water across one of its open faces inside the chunk is full.
///
/// The generator's water is always whole cells, so a holder laid in it --
/// a hollow log on the bed of a swamp's pool -- is a cell of that water with
/// the log in it. Read off the blocks the generator wrote rather than written
/// by it, so the generator, every mod that replaces it and every chunk
/// regenerated after it was evicted give the same answer from the same
/// blocks; and **inside the chunk only**, so the answer is the chunk's own.
/// A hollow log is open at both ends and at most one of them is past the
/// chunk's edge, so a log in a pool always has the other.
pub fn generated(chunk: &Chunk) -> HeldCells {
    generated_from(|x, y, z| chunk.get(x, y, z))
}

/// [`generated`], from any reading of a chunk's cells by local position.
pub fn generated_from(block: impl Fn(usize, usize, usize) -> BlockId) -> HeldCells {
    let mut held = HeldCells::new();
    for y in 0..CHUNK_SIZE_Y {
        for z in 0..CHUNK_SIZE_Z {
            for x in 0..CHUNK_SIZE_X {
                if generated_at(x, y, z, &block) {
                    held.push((Chunk::index(x, y, z) as u32, fluid::SOURCE_DEPTH));
                }
            }
        }
    }
    held
}

/// Is the cell at `(x, y, z)` of a chunk a holder the generator laid full:
/// a holder with plain water across one of its open faces, inside the chunk?
/// See [`generated`].
pub fn generated_at(x: usize, y: usize, z: usize, block: impl Fn(usize, usize, usize) -> BlockId) -> bool {
    let here = block(x, y, z);
    if !holds(here) {
        return false;
    }
    [(0, 1, 0), (0, -1, 0), (1, 0, 0), (-1, 0, 0), (0, 0, 1), (0, 0, -1)].into_iter().any(|(dx, dy, dz)| {
        let (nx, ny, nz) = (x as i32 + dx, y as i32 + dy, z as i32 + dz);
        let inside = (0..CHUNK_SIZE_X as i32).contains(&nx)
            && (0..CHUNK_SIZE_Y as i32).contains(&ny)
            && (0..CHUNK_SIZE_Z as i32).contains(&nz);
        if !inside {
            return false;
        }
        let next = block(nx as usize, ny as usize, nz as usize);
        is_plain_water(next) && passes(here, next, (dx, dy, dz))
    })
}

/// The level at `index` in a chunk's held cells, nought where it holds none.
#[inline]
pub fn level_at(cells: &[(u32, u8)], index: u32) -> u8 {
    cells.binary_search_by_key(&index, |&(i, _)| i).map_or(0, |at| cells[at].1)
}

/// Writes a level into a chunk's held cells, keeping them sorted; nought takes
/// the cell out.
pub fn set_level(cells: &mut HeldCells, index: u32, depth: u8) {
    match cells.binary_search_by_key(&index, |&(i, _)| i) {
        Ok(at) if depth == 0 => {
            cells.remove(at);
        }
        Ok(at) => cells[at].1 = depth,
        Err(at) if depth > 0 => cells.insert(at, (index, depth)),
        Err(_) => {}
    }
}

#[cfg(test)]
#[path = "held_tests.rs"]
mod tests;
