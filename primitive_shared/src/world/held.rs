//! **Water held in a cell beside the block in it**: a hollow log lying in a
//! pool with the pool in its core, a floor dug part way down, a turf lip or a
//! slab with the pool over its top ([`floor`]), and -- next -- a step, a wall
//! a course up or a stool standing in the shallows with the water round it in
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
//! ## A body in it
//!
//! **A body in a cell of held water is in water** ([`as_water`]): the
//! server's breath and waist (`acts::hands`), the anticheat's buoyancy, the
//! client's swimming, wading and the view under water all ask through the
//! cell's water rather than its block. It was not so while the only holders
//! were a log no player fits in and floors no one stands under; it had to be
//! once a fire and a torch held water (below), because a wall torch in a
//! flooded gallery is at a swimmer's head height, and a cell of it read dry
//! was a breath of air in the middle of the water at every torch.
//!
//! What it still does not do, said plainly: an animal in one is dry (the
//! animals ask the block), the light does not dim through it, and it does
//! not freeze.
//!
//! ## Fires and torches stand in it
//!
//! **A hearth -- a campfire, a firepit, a kiln, a bloomery -- and a torch
//! in the world, on its wall or on its pole, hold water in their own cell**
//! ([`stands_in`]): open on every face, the whole cell theirs to fill. «топи
//! и туши»: a flood flowed round a campfire's cell and the fire burned on
//! under the lake, and a pond rising up a wall either wrote itself over the
//! torch or, later, kept a dry cell round it until the wad was reached and
//! then floated the stick off. Water reaching the flame puts it out where it
//! stands (`wildfire::doused`), a hearth's fuel is wet with it (`water` on
//! the server), and the cell goes on holding the flood.
//!
//! Three ways were weighed:
//!
//! * *The water overwrites the block*, the torch's first rule: a flood
//!   eating a campfire ring with its stones and its fuel slot, and a torch
//!   with its stick -- a fire put out by being deleted.
//! * *The block keeps its cell dry and the water flows round*: what the
//!   campfire had. A fire burning at the bottom of a lake, and a dry box of
//!   air the shape of a torch's cell in every flooded gallery.
//! * **The cell holds both (chosen)**: what a ring of stones in a flood is
//!   -- stones with the water among them -- for the price of one line here
//!   and the body reading the layer, which the layer was always going to
//!   need for the step, the wall and the model this doc lists below.
//!
//! ## Floors: a block part of the way up its cell
//!
//! **A floor dug down from the top, a heap of handfuls, a turf lip and a
//! roof's slab hold water over their tops** ([`floor`]): "вода часто
//! застревает и не дотекает" -- a trench dug a quarter at a time from a pond
//! stopped at its last cell not dug right through, whose floor was plainly
//! under the pond's surface, while the mesher drew that cell full of pond.
//! Closed underneath, open above and on every side ([`open_faces`]), and the
//! part of a side under the floor's top needs no mask of its own: the flow
//! levels by where the water's surface stands -- the floor and the eighths
//! over it ([`level`]) -- so water beside a floor at a level under its top
//! never reaches it. The layer keeps the *amount* over the floor, so digging
//! the floor a quarter deeper keeps the water and lowers its surface, and
//! digging it through leaves that water in the cell ([`left_behind`]).
//!
//! What was weighed: *a height per face beside the mask* -- the side of a
//! cell open only above a height -- which this doc proposed first. Every one
//! of these blocks has one height on all four sides, so a per-face height is
//! four copies of one number, and the arithmetic it would gate (moving water
//! only over the part of a face that is open) is the levelling rule's anyway
//! once levels are compared instead of amounts.
//!
//! ## What the other partial blocks need, when they come
//!
//! Each is a line in [`open_faces`] or [`floor`] and a case in the mesher's
//! water, and no change to the layer:
//!
//! * **a step** (`types::is_step`): the tread's half like a slab, the riser's
//!   half closed to its full height, so its open faces depend on its facing
//!   and shape (`geometry::step_shape`) -- the one shape a single floor height
//!   does not describe, and why it is not a floor yet;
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

/// Does this block keep water in its own cell, beside itself? A hollow log
/// in its core, and a block standing on the floor of its cell part of the way
/// up ([`floor`]) over its top.
#[inline]
pub fn holds(id: BlockId) -> bool {
    crate::hollow::is_hollow_log(id) || floor(id) > 0 || stands_in(id) || crate::types::is_leafy(id)
}

/// **A fire or a torch standing in its cell with the water round it**: every
/// hearth (`types::is_hearth`, lit or cold), a torch on a wall and both cells
/// of a standing torch, lit or out. No floor, every face open: a ring of
/// stones, a pit, a stick against a wall and a pole are all mostly air, and
/// the water stands in the cell to the cell's own level, as it would without
/// them. See the module doc for why here.
///
/// **A kiln and a bloomery too**, though their walls are clay: water rises
/// into a furnace by its stoke hole and its tap hole at its foot, which is
/// where its fire is, and a furnace whose fire burned on with the lake over
/// its mouth was the campfire's bug in a bigger box. The mesher does not
/// draw their water, which is behind the clay (`mesh::stands_in_its_cell`).
///
/// Not a pit kiln or a log pile: they burn under their own cover of earth
/// and logs, on their own clock, and the rain is what reaches them
/// (`logic::pits`).
#[inline]
pub fn stands_in(id: BlockId) -> bool {
    crate::types::is_hearth(id) || crate::types::is_wall_torch(id) || crate::wildfire::is_standing_torch(id)
}

/// **The cell as a body in it meets it**: the water a holder holds standing
/// in for the holder, as plain water at its [`level`] -- and the block as it
/// is anywhere else, holding none.
///
/// What every question about a body and water asks through, on both sides
/// (the breath, the waist, the anticheat's buoyancy, the client's swimming
/// and its view under water), so `fluid::covers_with_above` and
/// `fluid::surface_height_with_above` answer for a cell of held water exactly
/// as for a cell of the same water with nothing in it -- the column above it
/// included, which is how the top twelfth of a flooded torch's cell under
/// more water is not a breath of air.
///
/// Rejected: *a held-aware copy of each of those questions*. There are
/// a dozen callers between the two crates, and each copy would be a second
/// idea of where the top of the water is -- the bug `fluid::covers` was
/// written to end.
///
/// Only ever asked of water: the collider still reads the block, so a body
/// stands on a flooded campfire's ring and in the water over it at once.
#[inline]
pub fn as_water(block: BlockId, held: u8) -> BlockId {
    if holds(block) {
        let water = water_in(block, held);
        if water > 0 {
            return fluid::with_depth(level(block, water));
        }
    }
    block
}

/// **How many eighths of its cell, from the floor up, a block that holds
/// water over itself fills** -- the water's floor in that cell; nought for
/// everything else, plain water and a hollow log among them.
///
/// * **A block lowered from the top** (`dig::bite` from `PosY`): a floor a
///   digger has taken down a quarter at a time, a handful heaped on the floor
///   (`dig::heaped`, the same id), and the generator's turf lips on every
///   slope (`dig::lowered`, `worldgen::lips`). Two eighths a quarter left.
/// * **A slab of a roof** (`drift::is_slab`): the height its layers say,
///   which is a half; slabs only ever lie on the floor of their cell.
///
/// **Not a layer of snow**, which is lowered from the top by the same bits
/// and is not a floor water stands on: water in snow is the thaw's business
/// (`mesh::stands_in_its_cell` leaves it dry for the same reason). **Not a
/// step** (`types::is_step`), whose riser is closed to the cell's full height
/// across half its plan: a floor of one height under the whole cell would let
/// water stand inside the riser, and a face open only above a height that
/// differs across the face is a shape this layer has no word for. **Not a
/// wall a course or two up** (`build::stage_box`), nor a model: each is a
/// line here when it is wanted, and the module doc says what each needs.
///
/// Why the floor rather than a face open above a height: every side of these
/// blocks is closed below its top and open above it at the same height, so
/// one number per block says it, and the flow can level by *where the water's
/// surface is* -- the floor plus the eighths over it ([`level`]) -- which is
/// what makes water beside a half-dug cell at a level under its top pass it
/// by, and water above its top run in, with no rule of its own for either.
#[inline]
pub fn floor(id: BlockId) -> u8 {
    if let Some((crate::dig::Side::PosY, gone)) = crate::dig::bite(id) {
        if crate::dig::snow_eighths(id).is_some() {
            return 0;
        }
        return (crate::dig::SLICES - gone.min(crate::dig::SLICES)) * (fluid::SOURCE_DEPTH / crate::dig::SLICES);
    }
    if crate::drift::is_slab(id) {
        let layers = crate::types::block_layers(id);
        if layers > 0 && layers < fluid::SOURCE_DEPTH {
            return layers;
        }
    }
    0
}

/// The most water a holder's cell holds, in eighths: the cell over its
/// [`floor`]. Eight for a hollow log, whose core is the whole cell.
#[inline]
pub fn capacity(id: BlockId) -> u8 {
    fluid::SOURCE_DEPTH - floor(id)
}

/// **Where the surface of a cell's water stands**, in eighths of the cell
/// from its floor: the block's [`floor`] and the `amount` of water over it.
/// For plain water and air this is the depth; for a half-dug floor holding
/// two eighths it is six. What the flow levels sideways by, and what the
/// mesher draws -- an amount says how much water there is, a level says
/// where it is, and two cells side by side are at rest when their *levels*
/// are.
#[inline]
pub fn level(block: BlockId, amount: u8) -> u8 {
    (floor(block) + amount).min(fluid::SOURCE_DEPTH)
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
    // A block on the floor of its cell is closed underneath -- it *is* the
    // floor -- and open everywhere else: the sides above its top are open
    // because its [`level`] answers for the part below.
    if floor(id) > 0 {
        return ALL_FACES & !(1 << 1);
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
        held.min(capacity(block))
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

/// **What `into` keeps of a cell that was `was` holding `was_held`**: the
/// water there, as much of it as fits over `into`'s [`floor`].
///
/// A handful put on a heap standing in a trench keeps the trench's water
/// over the thicker heap -- the cell was a holder and still is -- where
/// [`kept_from`] alone, which knows only plain water, wrote it dry. What no
/// longer fits is pushed out by the handful and is not kept: a cell holds one
/// level, and the eighths a heap displaces would have to be put somewhere the
/// placing does not look.
#[inline]
pub fn kept_in(was: BlockId, was_held: u8, into: BlockId) -> u8 {
    let kept = if holds(was) { was_held } else { kept_from(was) };
    kept.min(capacity(into))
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
/// plain water across one of its open faces inside the chunk is full -- to
/// its [`capacity`]: a lip on a lake's bed or at its brim is the lake's,
/// level with it.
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
                    held.push((Chunk::index(x, y, z) as u32, capacity(block(x, y, z))));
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
    if crate::types::is_leafy(here) {
        // Look through the crown: the middle of several submerged leaves
        // is no air pocket. Water below alone must not wet an overhang.
        return [(0, 1, 0), (1, 0, 0), (-1, 0, 0), (0, 0, 1), (0, 0, -1)].into_iter().any(|(dx, dy, dz)| {
            let (mut x, mut y, mut z) = (x as i32, y as i32, z as i32);
            loop {
                x += dx;
                y += dy;
                z += dz;
                if !(0..CHUNK_SIZE_X as i32).contains(&x) || !(0..CHUNK_SIZE_Y as i32).contains(&y) || !(0..CHUNK_SIZE_Z as i32).contains(&z) {
                    return false;
                }
                let next = block(x as usize, y as usize, z as usize);
                if !crate::types::is_leafy(next) { return is_plain_water(next); }
            }
        });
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
