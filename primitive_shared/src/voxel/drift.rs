//! **Snow that lies round things and fills the ground's hollows**: what a
//! cell holds of the snow that is not its own id.
//!
//! ## What this is for
//!
//! Three things the owner saw in the first winter photographs, and asked to
//! have gone:
//!
//! * **Pits.** A cell holds one id, so a cell with a stool, a torch, a rack,
//!   a tuft or a pebble in it held no snow, and in a field four eighths deep
//!   every one of them stood in a square hole with a snowy floor
//!   ("никаких ям"). Snow lies level round a thing and under it, and deep
//!   snow buries a low thing whole.
//! * **Steps.** A layer stands on the floor of its cell, so on a lowered top
//!   -- a lip on a slope, a floor dug down, a slab -- it could not stand
//!   without floating, and those cells kept a thin cover while the whole
//!   tops round them deepened: an eight-eighths hillside was a white
//!   staircase.
//! * **Roofs**, which are the third: see `logic::snowfall` on the server and
//!   [`snow_floor`].
//!
//! ## How a cell holds snow it has no bits for
//!
//! **It is read off the snow round it, and stored nowhere** ([`drift_in`],
//! [`fill_from`]). A thing standing in the snow holds as many eighths as the
//! snow beside it, averaged over the cells round it that could hold snow at
//! its floor; a lowered top under a layer has its hollow full of snow up to
//! the layer's floor. Both are a function of ids already saved, already sent
//! and already collided with, so the save, the wire, the thaw and the fire
//! need nothing new: the snow round a stool melts and the snow in the
//! stool's cell goes with it, in the same remesh. The collider asks it
//! through `geometry::for_each_block_box`, which both sides and every body
//! already go through, so a player walks over a buried stool on both sides
//! of the wire and no anticheat sees a disagreement.
//!
//! Weighed and rejected:
//!
//! * **Bits in the thing's id.** A model's six bits over its kind are its
//!   facing, its wood, its variant, its half or its stage, and a depth is
//!   three more -- there are none to spare on a stool and fewer on a rack,
//!   and a tuft or a pebble would need them too.
//! * **A parallel map of depths, a byte a cell or a sparse list a chunk.**
//!   A second store beside the blocks, saved, streamed with every chunk,
//!   sent with every change and read by the collider on both sides -- a new
//!   message, a new save section and a new place for the two sides to
//!   disagree, for a number the cells round it already say. And it would
//!   be a *second truth*: the drift round a stool melts, and the stored
//!   depth in the stool's cell has to be told.
//! * **The ground cell under the thing**, a snowy turf: the turf's bits are
//!   spent (`dig`'s lip, `garden::MOWN`), and it would be one depth for the
//!   ground under a stool and the hollow of a lip both, which are different
//!   cells.
//! * **The snow moved into the lip's own cell.** A cell holds one id, and
//!   the lip is in it.
//!
//! **What reading it off its neighbours costs** is that it cannot be dug on
//! its own: the snow in a stool's cell is the snow round the stool. Digging
//! the cells round it digs it out -- which is what a person with a shovel
//! does -- and breaking the thing itself takes the thing out of the snow and
//! leaves the snow level where it stood ([`left_behind`]): one swing gets the
//! stool, and the field is not left with a stool-shaped hole.

use crate::dig::{fallen_snow, snow_eighths, SNOW_LAYERS};
use crate::types::{block_kind, BlockId, BLOCK_AIR};

/// **Where fallen snow lies on `ground`**, as a height in the ground's own
/// cell: a whole top at one, a lowered top -- a lip, a floor dug down, an
/// eaten stack -- at its real height (`types::coating_rests_at`), and **a
/// slab at its half**. `None` where snow does not lie as a level sheet: a
/// step (two levels; see [`on_a_step`]), a fence, water, air.
///
/// The slab is here and not in `coating_rests_at` because that answer is
/// also what a lip is *packed* by when a block is put on it
/// (`types::packs_a_lip`) and what a plant roots in, and a slab is neither;
/// a roof of slabs takes snow, which is the only question this one is for.
#[inline]
pub fn snow_floor(ground: BlockId) -> Option<f32> {
    if let Some(top) = crate::types::coating_rests_at(ground) {
        return Some(top);
    }
    is_slab(ground).then(|| crate::types::block_height(ground))
}

/// A slab of a roof: tile, thatch or boughs, half a cell tall.
#[inline]
pub fn is_slab(id: BlockId) -> bool {
    use crate::types::{BLOCK_BRANCH_SLAB, BLOCK_THATCH_SLAB, BLOCK_TILE_SLAB};
    matches!(block_kind(id), BLOCK_TILE_SLAB | BLOCK_THATCH_SLAB | BLOCK_BRANCH_SLAB)
}

/// **Snow lies on this step on its tread, up to its riser**: a staircase or
/// a roof of steps. See [`on_the_tread`].
#[inline]
pub fn on_a_step(ground: BlockId) -> bool {
    crate::types::is_step(ground)
}

/// The most snow a step's tread holds, in eighths: up to the riser's top.
pub const ON_A_STEP: u8 = SNOW_LAYERS / 2;

/// **How deep the snow on this step's tread is**, in eighths, when the cell
/// over the step holds fallen snow: the layer there (`dig::snow_eighths`)
/// is the tread's depth, up to [`ON_A_STEP`]; `None` for anything else.
///
/// "Снег на крыше": a thatched roof is a staircase of steps, and a sheet on
/// each tread and riser top read as a yellow roof with a hairline of white
/// on every row -- under a fall a block deep, which real thatch would carry
/// white. So the tread fills the way a hollow does (`fill_from`): from the
/// tread up, to the riser's top and no further, and the roof under a deep
/// fall is a white slope with the thatch showing only on the eaves.
///
/// **The layer's id sits in the cell over the step and its snow in the
/// step's own cell.** The step's cell holds the step, and a layer stands on
/// the floor of its own cell -- a block over the tread, where it would have
/// been a white pyramid a block a row. So the layer over a step is not a
/// layer to the collider or the mesher (`geometry::for_each_block_box`,
/// `mesh::step_cover`): it is a depth, read here. Weighed and rejected:
///
/// * **Layers on a step as on ground**, a whole block over each row. Real
///   snow on a pitch that steep slides, and the roof would be a pyramid.
/// * **A cover only** -- what this was for a day: the hairline of white.
/// * **The depth in the step's id.** A step's bits are its kind, its facing
///   and its shape, read off its neighbours; there is no room for three more.
#[inline]
pub fn on_the_tread(step: BlockId, above: BlockId) -> Option<u8> {
    if !on_a_step(step) {
        return None;
    }
    snow_eighths(above).map(|eighths| eighths.min(ON_A_STEP))
}

/// **Does snow lie round this thing and in its cell** rather than stopping
/// at it: a thing that stands on the floor of its cell and does not fill it
/// -- furniture, a rack, a post, a fence, a torch, a crop, a tuft, a pebble,
/// a stick, the ash of a fire.
///
/// Not a wall or anything else that fills its cell (a pane of glass, a
/// block of ice: snow does not lie *inside* those), not water or snow, not a
/// part block (a lowered top holds its own hollow: [`fill_from`]), not a
/// step or a slab (a roof: [`snow_floor`]), not a tree (a leaf, a branch, a
/// trunk, a cactus), not a lean-to (a hut, not a thing in a field), not a
/// door (a doorway is the edge of a room), and nothing burning: a fire melts
/// what falls into it.
#[inline]
pub fn holds_drift(id: BlockId) -> bool {
    use crate::types::*;
    if id == BLOCK_AIR || is_liquid(id) || is_snow(id) || is_opaque(id) || is_burning(id) {
        return false;
    }
    if crate::dig::is_part(id)
        || is_step(id)
        || is_slab(id)
        || is_leafy(id)
        || is_branch(id)
        || is_door(id)
        || stands_in_water(id)
        || crate::lean_to::is_lean_to(id)
        || matches!(block_kind(id), BLOCK_CACTUS | BLOCK_PALM_TRUNK)
    {
        return false;
    }
    // ...and a torch, whose row is its cell for the hand to find; its pole
    // is a pole to the snow.
    if is_standing_model(id) || is_cross(id) || is_flat(id) || is_torch(id) || crate::wildfire::is_standing_torch(id) {
        return true;
    }
    // Anything else whose box does not fill the cell: a post, a fence, a
    // frame of poles, a torch. A box the whole cell is a pane or a block of
    // ice -- a cube to the snow.
    !crate::geometry::block_box(id, 0, 0, 0)
        .is_some_and(|(min, max)| min == [0.0, 0.0, 0.0] && max == [1.0, 1.0, 1.0])
}

/// How deep the snow in the cell beside a thing is, as the thing's cell
/// counts it: a layer's eighths, nought for the cover or for bare floor at
/// the same level, `None` for a cell that says nothing about the snow at
/// this level -- a wall, another thing, a drop to lower ground.
#[inline]
fn beside(block: BlockId, under: BlockId) -> Option<u8> {
    if let Some(eighths) = fallen_snow(block) {
        return Some(eighths);
    }
    (block == BLOCK_AIR && snow_floor(under).is_some()).then_some(0)
}

/// **How many eighths of snow lie in this thing's cell** ([`holds_drift`]):
/// the snow round it, averaged, so a stool in a field four eighths deep
/// stands in four eighths, level with the field; a fence between a field
/// and a cleared path stands in half of each. Nought for anything that is
/// not such a thing, and for a thing with nothing under it to hold the snow
/// up -- a lantern on a wall.
///
/// **The eight cells round it, and the ring past those when all eight are
/// things too.** A tuft in a meadow of tufts, a rack's four cells, a row of
/// crops: asked of its four sides only, the middle of a dense patch had no
/// snow beside it at all, and stood in the pit this is for.
///
/// `near` is asked by offset from the thing's cell.
pub fn drift_in(id: BlockId, near: impl Fn(i32, i32, i32) -> BlockId) -> u8 {
    if !holds_drift(id) || snow_floor(near(0, -1, 0)).is_none() {
        return 0;
    }
    let (mut sum, mut count) = (0u32, 0u32);
    for ring in 1..=2i32 {
        for dx in -ring..=ring {
            for dz in -ring..=ring {
                if dx.abs().max(dz.abs()) != ring {
                    continue;
                }
                if let Some(eighths) = beside(near(dx, 0, dz), near(dx, -1, dz)) {
                    sum += u32::from(eighths);
                    count += 1;
                }
            }
        }
        if count > 0 {
            break;
        }
    }
    if count == 0 {
        return 0;
    }
    // Rounded to the nearest eighth, and never past a whole block.
    (((sum * 2 + count) / (count * 2)) as u8).min(SNOW_LAYERS)
}

/// **The height the snow in this lowered top's hollow starts at**, or
/// `None` when there is none: a lip, a floor dug down or a slab
/// ([`snow_floor`] short of one) with a layer of fallen snow standing on its
/// cell, or a thing standing in snow there ([`drift_in`]). The hollow is
/// then snow from the real top to the cell's top, and the layer over it lies
/// on snow and not on air.
///
/// What lets a layer deepen on a slope at all: without it a layer over a lip
/// floated a quarter of a block over the turf with the sky under it, which
/// is why lips kept a cover and a deep winter hillside was a staircase. A
/// layer of `n` eighths over a hollow `g` eighths deep is `g + n` eighths of
/// snow over the ground, and its top is `n` eighths over its cell's floor --
/// the same frame every layer is in, so a slope of lips under one depth of
/// snow steps exactly as the ground under it does (`logic::snowfall` lays
/// the hollow's depth less).
///
/// `near` is asked by offset from the lowered cell.
pub fn fill_from(ground: BlockId, near: impl Fn(i32, i32, i32) -> BlockId) -> Option<f32> {
    let rest = snow_floor(ground)?;
    if rest >= 1.0 {
        return None;
    }
    let above = near(0, 1, 0);
    let deep = snow_eighths(above).is_some()
        || (holds_drift(above) && drift_in(above, |dx, dy, dz| near(dx, dy + 1, dz)) > 0);
    deep.then_some(rest)
}

/// **What breaking a thing out of the snow leaves in its cell**: the snow it
/// stood in, as a layer of that depth -- nothing where there was none.
///
/// The thing comes out whole and the snow stays level where it stood. Air
/// was a hole the shape of the thing in a field of snow, kept until the next
/// snowfall happened to visit the column: a winter yard cleared of its
/// stools was a yard of square pits, the very thing [`drift_in`] is for.
/// Rejected: **the first swing digs the snow, the second the thing.** The
/// snow in the cell is the snow round it ([`drift_in`]); there is nothing to
/// dig that would not come straight back.
pub fn left_behind(id: BlockId, near: impl Fn(i32, i32, i32) -> BlockId) -> BlockId {
    match drift_in(id, near) {
        0 => BLOCK_AIR,
        eighths => crate::dig::snow_layer(eighths),
    }
}

#[cfg(test)]
#[path = "drift_tests.rs"]
mod tests;
