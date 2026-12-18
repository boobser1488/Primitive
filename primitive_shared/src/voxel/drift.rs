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
/// step or a slab (a roof: [`snow_floor`]), not a tree's wood (a branch, a
/// trunk, a cactus), not a lean-to (a hut, not a thing in a field), not a
/// door (a doorway is the edge of a room), and nothing burning: a fire melts
/// what falls into it.
///
/// **A crown is such a thing where it stands on the ground** -- a bush, a
/// hedge -- and holds less than the field round it ([`UNDER_A_CROWN`]); a
/// crown up a tree holds none, which [`snow_top`] asks of the cell under it.
#[inline]
pub fn holds_drift(id: BlockId) -> bool {
    use crate::types::*;
    if id == BLOCK_AIR || is_liquid(id) || is_snow(id) || is_opaque(id) || is_burning(id) {
        return false;
    }
    if is_leafy(id) {
        return true;
    }
    if crate::dig::is_part(id)
        || is_step(id)
        || is_slab(id)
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

/// **Where the snow's surface is in the column beside a thing**, as a height
/// over the floor of the thing's cell, and whether there is snow there at
/// all: a layer's top in this cell; the cover on the floor under it; a
/// layer, or the cover, one cell down, where the ground beside is lower;
/// bare ground at its real top. `None` for a column that says nothing about
/// the snow at this level -- a wall, another thing, a drop of more than a
/// cell, a rise.
///
/// **A height and not the eighths in this cell**, which is what it was, and
/// what left a meadow on a slope standing in pits. The generator lays a
/// gentle slope as lips -- turf lowered a quarter, a half, three quarters --
/// and most of a hill meadow's plants stand on one. Counted in eighths over
/// the floor of the plant's own cell, a field beside it four eighths deep a
/// cell down was "bare floor, nought", the plant's drift was nought, and
/// the lip's hollow under it stayed turf a quarter or more below the snow
/// round it: the dark rectangles in the owner's winter, the grass standing
/// in them.
#[inline]
fn surface_beside(here: BlockId, under: BlockId, below: BlockId) -> Option<(f32, bool)> {
    let layers = f32::from(SNOW_LAYERS);
    // **A whole block of snow is snow a block deep**, and said so. It is not
    // a layer (`fallen_snow` answers `None` for it, as for any cube), so a
    // plant in a field the snowfall had filled to eight eighths -- a layer
    // that whole is written back as the block -- found every column round it
    // saying nothing, took nought for its drift and stood in a pit the depth
    // of the field: the owner's "ямы вокруг растений в снегу 8/8".
    if here == crate::types::BLOCK_SNOW {
        return Some((1.0, true));
    }
    match fallen_snow(here) {
        Some(0) => snow_floor(under).map(|rest| (rest - 1.0, true)),
        Some(eighths) => Some((f32::from(eighths) / layers, true)),
        None if here == BLOCK_AIR => match fallen_snow(under) {
            Some(0) => snow_floor(below).map(|rest| (rest - 2.0, true)),
            Some(eighths) => Some((f32::from(eighths) / layers - 1.0, true)),
            None => snow_floor(under).map(|rest| (rest - 1.0, false)),
        },
        None => None,
    }
}

/// **How many eighths of snow lie in this thing's cell** ([`holds_drift`]):
/// the snow round it, averaged, so a stool in a field four eighths deep
/// stands in four eighths, level with the field; a fence between a field
/// and a cleared path stands in half of each. Nought for anything that is
/// not such a thing, for a thing with nothing under it to hold the snow
/// up -- a lantern on a wall -- and for one whose snow lies lower than its
/// cell's floor: on a lip, in the lip's hollow ([`fill_from`]).
///
/// **The eight cells round it, and the rings past those when all eight are
/// things too** ([`FARTHEST_RING`]). A tuft in a meadow of tufts, a rack's
/// four cells, a row of crops: asked of its four sides only, the middle of a
/// dense patch had no snow beside it at all, and stood in the pit this is
/// for.
///
/// `near` is asked by offset from the thing's cell.
pub fn drift_in(id: BlockId, near: impl Fn(i32, i32, i32) -> BlockId) -> u8 {
    match snow_top(id, &near) {
        // Rounded to the nearest eighth, and never past a whole block.
        Some(top) if top > 0.0 => ((top * f32::from(SNOW_LAYERS)).round() as u8).min(SNOW_LAYERS),
        _ => 0,
    }
}

/// **The height of the snow's surface round this thing**, over the floor of
/// its cell -- below nought when the thing stands on a lip and the snow
/// round it is lower than the cell -- or `None` where no snow lies round it
/// at all, or the thing holds none ([`holds_drift`]). The mean of the
/// columns of the nearest ring that says anything ([`surface_beside`]),
/// bare ground counted at its own height: a fence between a field and a
/// cleared path stands in half the field's snow.
pub fn snow_top(id: BlockId, near: impl Fn(i32, i32, i32) -> BlockId) -> Option<f32> {
    let ground = snow_ground(id, &near)?;
    let round = snow_round(&near)?;
    if round.snowy == 0 {
        return None;
    }
    let top = round.height / round.said as f32;
    if !crate::types::is_leafy(id) {
        return Some(top);
    }
    // Under a crown the snow is [`UNDER_A_CROWN`] as deep over what it lies
    // on as round it: measured from the ground's real top, a lip's included,
    // so a bush on a lip stands in a dip and not in a step of its own.
    Some(ground + (top - ground) * UNDER_A_CROWN)
}

/// **How far out a thing looks for the snow round it**, in rings of cells:
/// the nearest ring that says anything is the one it takes.
///
/// It was two, and a meadow is not a yard. A hill meadow of the generator's
/// is a plant in seven cells of ten -- tufts, a tall grass of two cells,
/// timothy, plantain, yarrow, a wild wheat -- and in a patch of them five
/// across, every cell of the two rings round the middle ones is another
/// plant, which says nothing about the snow. Four rings is a patch nine
/// across, which the generator's meadows do not hold without an open cell
/// in it; a lone plant still asks only its first ring, and a cell in the
/// middle of a dense patch asks at most fifty-six more, only when the
/// nearer rings were all plants. (The mesher's neighbourhood is padded by
/// one cell, so at a chunk's edge it sees the part of the far rings inside
/// the chunk; in a field of one depth the mean is the same.)
///
/// Rejected: **the snowfall laying snow into a plant's cell and the plant
/// gone**, the grass flattened under it -- the cell holds one id, so a
/// meadow would lose its grass to the first dusting, and a tuft taller
/// than the snow is what sticks out of a real one. And **a depth kept for
/// the plant somewhere**: see the module note on why nothing is stored.
pub const FARTHEST_RING: i32 = 4;

/// What the nearest ring of cells round a thing that says anything about
/// the snow says ([`surface_beside`]): how many of its columns said, the
/// sum of their snow's heights, and how many of them hold fallen snow at
/// all (the cover counts). `None` when nothing out to [`FARTHEST_RING`]
/// says anything.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Round {
    pub said: u32,
    pub height: f32,
    pub snowy: u32,
}

/// See [`Round`]. `near` is asked by offset from the thing's cell.
pub fn snow_round(near: impl Fn(i32, i32, i32) -> BlockId) -> Option<Round> {
    for ring in 1..=FARTHEST_RING {
        let mut round = Round { said: 0, height: 0.0, snowy: 0 };
        for dx in -ring..=ring {
            for dz in -ring..=ring {
                if dx.abs().max(dz.abs()) != ring {
                    continue;
                }
                if let Some((height, snowy)) = surface_beside(near(dx, 0, dz), near(dx, -1, dz), near(dx, -2, dz)) {
                    round.said += 1;
                    round.height += height;
                    round.snowy += u32::from(snowy);
                }
            }
        }
        if round.said > 0 {
            return Some(round);
        }
    }
    None
}

/// **Is the ground under this thing white**, when what lies round it is a
/// cover and not a depth: the ring [`snow_round`] takes is mostly snow --
/// three cells of eight, as the mesher's own count of the cells round a
/// thing asks (`mesh`'s `snowed_under`), out of the cells that said
/// anything. That count asks only the first ring, and a tuft in a dense
/// patch has nothing but plants there: the turf under the whole patch
/// stayed dark under the first snow of a winter.
pub fn lies_under_cover(id: BlockId, near: impl Fn(i32, i32, i32) -> BlockId) -> bool {
    if snow_ground(id, &near).is_none() {
        return false;
    }
    snow_round(&near).is_some_and(|round| round.snowy * 8 >= round.said * 3)
}

/// **Is this plant under the snow round it**: its top -- the height it is
/// drawn to over the ground it roots in (`plant_spot::spot`) -- no higher
/// than the snow's surface ([`snow_top`]). The mesher leaves such a plant
/// out: it is under the snow, and a tuft drawn there showed its tips through
/// the drift's top as dark specks in a white field. A taller one is drawn
/// whole and the drift hides what is under it, so it sticks out of the snow
/// by what is above.
///
/// `cell` is the plant's own, for its spot; `near` by offset from it.
pub fn buried(id: BlockId, cell: [i32; 3], near: impl Fn(i32, i32, i32) -> BlockId) -> bool {
    if !crate::types::is_cross(id) {
        return false;
    }
    let Some(top) = snow_top(id, &near) else {
        return false;
    };
    let Some(rest) = snow_floor(near(0, -1, 0)) else {
        return false;
    };
    // The plant stands on its ground's real top, a cell's floor less
    // whatever of the cell under it the ground does not fill.
    let foot = rest - 1.0;
    foot + crate::plant_spot::spot(cell, id).height <= top
}

/// **The snow in this lowered top's hollow**, from where to where in its
/// cell, or `None` when there is none: a lip, a floor dug down or a slab
/// ([`snow_floor`] short of one) with a layer of fallen snow standing on its
/// cell -- the whole hollow, to the cell's top -- or a thing standing over
/// it in snow ([`snow_top`]), when the hollow is snow up to the snow round
/// the thing, which may be less than the whole of it. The layer over a
/// filled hollow lies on snow and not on air.
///
/// What lets a layer deepen on a slope at all: without it a layer over a lip
/// floated a quarter of a block over the turf with the sky under it, which
/// is why lips kept a cover and a deep winter hillside was a staircase. A
/// layer of `n` eighths over a hollow `g` eighths deep is `g + n` eighths of
/// snow over the ground, and its top is `n` eighths over its cell's floor --
/// the same frame every layer is in, so a slope of lips under one depth of
/// snow steps exactly as the ground under it does (`logic::snowfall` lays
/// the hollow's depth less). And a plant on a lip -- most of a hill
/// meadow's -- stands in the snow of the hollow up to the field's surface,
/// where it stood on bare turf at the bottom of a pit.
///
/// `near` is asked by offset from the lowered cell.
pub fn fill_from(ground: BlockId, near: impl Fn(i32, i32, i32) -> BlockId) -> Option<(f32, f32)> {
    let rest = snow_floor(ground)?;
    if rest >= 1.0 {
        return None;
    }
    let above = near(0, 1, 0);
    if snow_eighths(above).is_some() {
        return Some((rest, 1.0));
    }
    // The snow round the thing over the hollow, in this cell's frame: the
    // thing's floor is this cell's top.
    let top = (1.0 + snow_top(above, |dx, dy, dz| near(dx, dy + 1, dz))?).min(1.0);
    // Less than a sixty-fourth is nothing anybody sees, and a sliver that
    // thin is a face fighting the turf's top for every pixel.
    (top > rest + 1.0 / 64.0).then_some((rest, top))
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

/// **How much of the snow round a bush lies under it**: half. A crown on
/// the ground -- a bush, a hedge, a fallen crown -- takes part of the fall
/// on its twigs and lets the rest through, so the snow in its cell is
/// shallower than the open field's, and the hollow under a bush is a dip in
/// a white meadow with a white floor, not a pit to the turf.
///
/// It held none, and that was the owner's "сбоку снег, а сверху нет": a
/// crown was "not a thing in a field" ([`holds_drift`]), the field's layers
/// round it showed their white sides, and the bottom of every bush was the
/// brown turf of autumn. Weighed and rejected:
///
/// * **The whole of the field's depth**, as a stool holds. A bush is not a
///   stool: the snow lies on it, not past it, and a bush up to its waist in
///   level snow reads as one standing in a white floor.
/// * **None, and the field's walls cut away round it.** The walls are the
///   field's own sides, and a meadow with no snow under its bushes is the
///   picture that was wrong.
/// * **The snowfall laying layers into a bush's cell.** A cell holds one
///   id, and the bush is in it.
pub const UNDER_A_CROWN: f32 = 0.5;

/// **How much of a snowfall reaches the ground under a tree's crown**, as a
/// share of the open field's: [`THROUGH_A_BARE_CROWN`] under a broadleaf,
/// [`THROUGH_NEEDLES`] under anything that keeps its leaves. The snowfall
/// lays the ground under a crown to this share of the field's depth, and
/// [`SLUMP`] is how the two meet at the crown's edge (`logic::snowfall` on
/// the server, `Floor`'s neighbour).
///
/// It was nought: the snowfall's walk down a column stopped at the first
/// leaf, and the ground under a small tree's crown stayed the brown turf of
/// autumn at the bottom of a square pit, walled in white by the field round
/// it -- under an oak with no leaves on it, which a winter wood is white
/// under. Weighed and rejected:
///
/// * **The whole field's depth under every crown.** A fir is not a bare oak:
///   a conifer holds most of a fall on its boughs until it slides off or
///   sublimes, and the snow under one is a thin cover and patches near the
///   trunk while the clearing beside it is knee deep. A wood of firs as
///   white underneath as the field would be the one picture a northern
///   forest is not.
/// * **A share for each leaf cell over the column**, so a thick crown lets
///   less through than a thin one and the edge tapers by itself. A fir of
///   the generator's is five to seven needles thick in every column under
///   it, and a share a cell that leaves a quarter under an oak's three left
///   nothing at all under a fir; and the edge it tapered was the crown's
///   *thickness*, which on a cone is everywhere.
/// * **Laid by the client from the crown over it**, stored nowhere, as the
///   snow in a stool's cell is ([`drift_in`]). The cell under a crown is an
///   empty cell, not a thing's: a layer fits in it, and laid there it is
///   walked on, printed, thawed and saved like the field's with nothing new
///   to learn. Only a cell with something in it needs its snow read off its
///   neighbours.
///
/// **A broadleaf in a snowfall is bare**: the year bares it fourteen degrees
/// above the snow line (`engine::year`'s `FROST_MARGIN`), so by the time the
/// snow lies the crown is twigs, and twigs stop a fifth of it.
#[inline]
pub fn lets_through(leaf: BlockId) -> f32 {
    if crate::types::deciduous(leaf) {
        THROUGH_A_BARE_CROWN
    } else {
        THROUGH_NEEDLES
    }
}

/// The share of a snowfall a bare broadleaf crown lets through to the ground
/// under it ([`lets_through`]): most of it, a little less than the field.
pub const THROUGH_A_BARE_CROWN: f32 = 0.8;

/// ...and a crown that keeps its leaves -- a fir, a pine, a palm -- a
/// quarter: the cover under it is thin and patchy, deepest at its edge.
pub const THROUGH_NEEDLES: f32 = 0.25;

/// **How many eighths shallower the snow under a crown may lie than the
/// snow beside it**: three. Snow does not stand in a wall at a crown's
/// edge: what falls past the outermost boughs and what blows in under them
/// slumps the drift's edge into a slope, and the ground under the crown
/// reaches its own thinner depth ([`lets_through`]) a cell or two in.
///
/// It is the owner's "никаких ям" for trees: the share alone laid a fir in
/// a field eight eighths deep at two, a step of six eighths -- three
/// quarters of a block -- at its drip line, the white-walled pit again with
/// a white floor. Three eighths a cell is a slope a walker goes up and down
/// without a jump (a step is four, `PLAYER_STEP_HEIGHT`), and under a small
/// fir it means the deepest of the field reaches in to the trunk's
/// neighbours at less than half: the well under a conifer, sloped. Rejected:
/// **a real tree well**, steep-sided and deepest at the trunk, which is what
/// deep snow round a big spruce is -- and in a game of blocks it is the
/// square pit, at every fir in a winter wood.
pub const SLUMP: u8 = 3;

/// **Is the cell under a crown the ground**, for the snow under the crown
/// ([`snow_top`]) and on it ([`cap_on`]): a floor the snow lies on that is
/// neither another crown nor a tree's wood. A crown on its trunk or its
/// boughs is a tree's, up in the air whatever its cells say, and the snow
/// under a tree is the snow of the ground under it, a cell or more down.
#[inline]
fn ground_under_a_crown(under: BlockId) -> bool {
    use crate::types::{is_branch, is_leafy};
    // The leaf first: a crown up a tree is asked this of every cell of it,
    // and nearly every one has another leaf under it.
    !is_leafy(under) && !is_branch(under) && !crate::wood::is_log(under) && snow_floor(under).is_some()
}

/// How many cells tall a bush is looked down for its foot ([`crown_foot`]):
/// the generator's are one cell to three, and a crown taller than that is a
/// tree's, standing on its trunk however low it hangs.
const BUSH_TALLEST: i32 = 3;

/// **Where the crown in this cell stands on the ground**: the offset of its
/// lowest cell (nought, or below for a cell of a bush with more of the bush
/// under it), walking down its own leaves no more than [`BUSH_TALLEST`]
/// cells to a cell whose underside is the ground ([`ground_under_a_crown`]).
/// `None` for a crown up a tree.
///
/// **A cell of the bush and not only its foot**, for the generator's
/// thickets: a bush three cells tall sunk in a hollow had its foot walled in
/// by earth and the meadow's snow round its *second* cell, and that cell --
/// a crown over a crown -- held none, so the bush stood in the old pit one
/// cell up.
fn crown_foot(near: &impl Fn(i32, i32, i32) -> BlockId) -> Option<i32> {
    let mut foot = 0;
    while crate::types::is_leafy(near(0, foot - 1, 0)) {
        foot -= 1;
        if -foot >= BUSH_TALLEST {
            return None;
        }
    }
    ground_under_a_crown(near(0, foot - 1, 0)).then_some(foot)
}

/// **What the snow in `id`'s cell lies on**, as a height over the cell's
/// floor, or `None` where it holds none: a thing that holds a drift
/// ([`holds_drift`]) on a floor the snow lies on, at that floor's real top;
/// a crown on the ground ([`crown_foot`]) at the ground's top, or -- a cell
/// of a bush over more of the bush -- on the leaves under it, the cell's
/// floor.
fn snow_ground(id: BlockId, near: &impl Fn(i32, i32, i32) -> BlockId) -> Option<f32> {
    if !holds_drift(id) {
        return None;
    }
    let under = near(0, -1, 0);
    if crate::types::is_leafy(id) && crown_foot(near)? < 0 {
        return Some(0.0);
    }
    snow_floor(under).map(|rest| rest - 1.0)
}

/// The thickest cap of snow a bush carries, in eighths ([`cap_on`]): a
/// quarter of a block, whatever the field round it holds.
pub const ON_A_CROWN: u8 = 2;

/// **How many eighths of snow lie on this crown's top**, or `None`: the cap
/// of snow a bush carries when the meadow round its foot is under snow --
/// the field's depth, an eighth at least and [`ON_A_CROWN`] at most -- on
/// its top cell, under open air. None on a bush in a green meadow, on a
/// cell of a bush that has another over it, and on a tree's crown: its foot
/// is a trunk and not the ground ([`ground_under_a_crown`]), and a conifer's
/// top is white by its own picture (`engine::year`'s `Turn::Snow`).
///
/// **Read off the snow round its foot and stored nowhere**, for the reasons
/// in the module note: the snowfall never lays a layer on a crown (its
/// walk stops at leaves, `logic::snowfall`), and the cap comes and goes with
/// the field round the bush, in the same remesh. Drawn and not collided: a
/// quarter of a block on top of a bush nobody stands on is not worth a
/// second rule for the collider to keep in step with the picture.
///
/// "Сверху на кусте шапка": a white top on a bare crown standing in a white
/// field, which is what a bush in winter is -- the sides of the field round
/// it were never meant to be the only white on it.
///
/// `near` is asked by offset from the crown's top cell.
pub fn cap_on(id: BlockId, near: impl Fn(i32, i32, i32) -> BlockId) -> Option<u8> {
    if !crate::types::is_leafy(id) || near(0, 1, 0) != BLOCK_AIR {
        return None;
    }
    let foot = crown_foot(&near)?;
    // The meadow's snow round the bush, at its foot or -- a bush in a hollow,
    // walled in by earth at its foot -- at the first of its cells the snow
    // reaches.
    let round = (foot..=0)
        .filter_map(|level| snow_round(|dx, dy, dz| near(dx, level + dy, dz)))
        .find(|round| round.snowy > 0)?;
    let depth = round.height / round.said as f32 * f32::from(SNOW_LAYERS);
    Some((depth.round().max(1.0) as u8).min(ON_A_CROWN))
}

#[cfg(test)]
#[path = "drift_tests.rs"]
mod tests;
