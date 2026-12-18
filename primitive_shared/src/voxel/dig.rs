//! Taking a block apart in slices: what is left of a rock or a soil that
//! has been worked at but not yet worked through.
//!
//! ## What this is for
//!
//! A block used to vanish whole. The pick filled a bar, the bar filled,
//! and a cubic metre of granite blinked out of the world in one frame --
//! which reads as a thing being *deleted* rather than a thing being
//! *quarried*. The player asked for the other reading: "сделай вместо
//! добычи блока породы и земли сразу их постепенное удаление по
//! горизонтали и вертикали".
//!
//! So a rock now comes away a slice at a time, out of the face the digger
//! is standing at. A wall recedes sideways toward them; a floor sinks;
//! a ceiling climbs. The block is still one cell and one id -- what
//! changes is how much of the cell it fills and which side of the cell
//! the rest of it is pushed against.
//!
//! **The dig is not faster or slower than it was.** [`SLICES`] slices, each
//! of `break_seconds_with / SLICES`, add up to exactly the time the same
//! block took before, and the drop comes off the *last* slice
//! (`swing_seconds`). Progression -- which is measured in how long a copper
//! pick saves you over a flint one -- is untouched by design: this is a
//! change to what a dig looks like, not to what it costs.
//!
//! ## Where the state lives
//!
//! In the id, because everything that has to agree about the shape of
//! that cell -- the mesher, the collider, the fluid simulation, the
//! server's anti-cheat, the save on disk -- already reads the id and
//! nothing else. A side table of "cells part-dug" would be a second
//! source of truth that a chunk eviction, a save or a rejoin could lose,
//! and a lost entry is a block that silently becomes whole again under a
//! player's pick.
//!
//! Six bits, and **the clash with what those bits already mean is the
//! whole of the argument**:
//!
//! * The **variant field** ([`types::VARIANT_MASK`], three bits) is not
//!   free on these blocks. A stone or a cobble wears its moss in the
//!   third bit (`ground::MOSSY`) and a cobble its soot in the low two
//!   (`wildfire::soot`). Read as a bite, the boulders the generator lays
//!   mossy would come out of worldgen already half quarried.
//! * Loose material -- sand, gravel, ash, snow -- carries *legacy* bits
//!   there: worlds saved while a drift came in eighths have a depth
//!   written into the same field (see `types::may_carry_variant`). A save
//!   from 1.3 would load as a quarry.
//!
//! Both are answered by a **flag bit** that no id in any save has ever had
//! set on a rock or a soil: [`DUG`], the sixteenth, which means "the
//! fields below me are a bite and not what they usually are". Nothing
//! reads a bite without it, so every id ever written stays exactly what it
//! was. What it costs is that the first slice *takes the moss and the
//! soot with it* -- and that is the right answer rather than a concession:
//! moss and soot are on the surface of the block, and the surface is the
//! part the digger has just taken off.
//!
//! Under the flag: the variant field holds **which face the bite is
//! eating from** (six of its eight values, [`Side`]), and the two bits the
//! kinds never used -- `WOOD_LOW_SHIFT`, a wood only on furniture and
//! furniture is not quarried -- hold **how many slices have gone**, minus
//! one. Three intermediate shapes and then the cell is air.
//!
//! Weighed and rejected:
//!
//! * **A block kind per dug state.** Fifteen rocks, four rubble forms,
//!   fourteen soils and four ores, times six sides times three depths, is
//!   thousands of kinds in a ten-bit field that holds 1024.
//! * **The variant alone, no flag.** Eight codes is six sides and *one*
//!   intermediate shape -- a block that is whole, then half, then gone --
//!   and it reads as a stone breaking in two rather than as a face being
//!   worked. It also walks straight into both clashes above.
//! * **A per-chunk map of part-dug cells.** See above: a second truth,
//!   and the one that gets lost.
//!
//! ## What is dug in slices and what is not
//!
//! Rock, the cobble, gravel and sand it breaks into, the soils, and ore.
//! [`digs_in_slices`] is the list, and the exclusions in it each have a
//! reason:
//!
//! * **Nothing drawn as anything but its cube.** A pebble is a flat quad
//!   two centimetres thick (`mesh`'s model list); a quarter of one is not
//!   a shape, it is a rounding error.
//! * **Plants, furniture and timber**, which the player's words put
//!   outside this from the start. A stool does not recede.
//!
//! **What falls is in, and its bite does not survive the fall.** Sand,
//! gravel and eight of the ten soils come down when the cell under them
//! opens, and leaving them out would have left "земля" out of the one
//! feature the player asked for it by name -- soils are the material a
//! spade is *for*. What a falling block carries is [`whole`] of itself
//! (`logic::falling`): a shovelful of half-cut earth that loses its footing
//! collapses into a shovelful of earth, rather than landing three cells
//! down still bitten out of a face that is now somewhere else.
//!
//! ## What the rest of the game sees
//!
//! One box, and every consumer already asks for it:
//! `geometry::block_box` and `for_each_block_box` return the bite's box,
//! so the player stands on a half-dug floor and walks into a half-dug
//! wall; the server's ground probe and the animals' footing read
//! `types::collision_height`, which is the bite's height when the bite
//! came out of the top; the mesher draws the same box.
//!
//! The two that are *decisions* rather than consequences, and both are
//! tested:
//!
//! * **A bitten block still holds sand up.** `can_be_displaced_by_falling`
//!   is unchanged, so a drift over a cell with any rock left in it stays
//!   where it is. What brings sand down is a cell becoming air, and a cell
//!   with three quarters of a granite block in it is not air.
//! * **Water washes the rest of a bitten block away.** A bite is a hole in
//!   the block, and a hole is what a lake needs. Water that reaches one
//!   takes the remainder with it and gives nothing back -- so cutting into
//!   a cistern from the wet side costs you the stone, and going round to
//!   the dry side is the decision. See `logic::water`'s wash.

use crate::types::{
    block_kind, BlockId, VARIANT_MASK, VARIANT_SHIFT, WOOD_HIGH_BIT, WOOD_LOW_SHIFT,
    BLOCK_CLAY, BLOCK_COAL_ORE, BLOCK_GRASS, BLOCK_SNOW, BLOCK_COPPER_ORE, BLOCK_DIRT, BLOCK_DRY_TURF, BLOCK_IRON_ORE, BLOCK_MUD,
    BLOCK_PEAT, BLOCK_SANDY_SOIL, BLOCK_TIN_ORE,
};

/// How many swings a block comes away in.
///
/// Four, and the number is a shape rather than a difficulty: quarters of a
/// cell are what the eye reads as a face being worked, and each of them
/// lands on a sixteenth-of-a-block grid, which is the grid every model in
/// this game is written to. Three would leave a third of a cell, which is
/// 5.333 sixteenths and lands on nothing. Eight would be a swing a fifth
/// of a second long on soft ground -- a block that dissolves rather than a
/// block that is quarried, and eight remesh dispatches for one dig.
pub const SLICES: u8 = 4;

/// "The fields below me are a bite." The sixteenth bit.
///
/// The same bit `types::WOOD_HIGH_BIT` is on a stool -- and it can be,
/// because a stool is not quarried: which of the two an id means is
/// decided by its kind, exactly as a drying rack and a chest already share
/// the bits below it. See the module doc for why a flag is needed at all.
pub const DUG: BlockId = WOOD_HIGH_BIT;

/// How many slices have gone, minus one: the two bits under the variant
/// field that no kind has ever used.
const GONE_SHIFT: u32 = WOOD_LOW_SHIFT;
/// The field itself.
const GONE_MASK: BlockId = 0b11 << GONE_SHIFT;

/// Which face of the cell the bite is eating in from -- the face the
/// digger is aimed at, named by the way you would step out of the block to
/// reach it.
///
/// The remaining rock is pushed against the *opposite* face, which is what
/// makes a wall recede from the digger and a floor sink under them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    PosX,
    NegX,
    PosY,
    NegY,
    PosZ,
    NegZ,
}

impl Side {
    /// The face a ray came out of, given the step from the block struck to
    /// the empty cell in front of it -- which is exactly what a raycast
    /// hands back (`physics::raycast_block_for` returns both cells, and
    /// the face is the difference).
    ///
    /// `None` for anything that is not one axial step: a caller with a
    /// diagonal has not hit a face.
    #[inline]
    pub fn from_normal(step: (i32, i32, i32)) -> Option<Side> {
        Some(match step {
            (1, 0, 0) => Side::PosX,
            (-1, 0, 0) => Side::NegX,
            (0, 1, 0) => Side::PosY,
            (0, -1, 0) => Side::NegY,
            (0, 0, 1) => Side::PosZ,
            (0, 0, -1) => Side::NegZ,
            _ => return None,
        })
    }

    /// Its place in the variant field.
    #[inline]
    pub fn code(self) -> BlockId {
        self as BlockId
    }

    /// Back from the field. `None` for the two values of eight that name
    /// no face -- a client is free to put anything in the bits, and an id
    /// that names no face is one `is_known_block` has to be able to refuse.
    #[inline]
    pub fn from_code(code: BlockId) -> Option<Side> {
        Some(match code {
            0 => Side::PosX,
            1 => Side::NegX,
            2 => Side::PosY,
            3 => Side::NegY,
            4 => Side::PosZ,
            5 => Side::NegZ,
            _ => return None,
        })
    }
}

/// Does this block come away a slice at a time?
///
/// Rock, its cobble, its gravel, the soils and the ores. See the module
/// doc for the three exclusions and why each is out.
#[inline]
pub fn digs_in_slices(id: BlockId) -> bool {
    let kind = block_kind(id);
    if crate::ground::is_soil(kind) {
        return true;
    }
    // **A lode in a named rock comes away whole** (`lode::Host`): its rock is
    // in the field a bite would write its face into, and the first slice
    // would turn a pink granite lode into a grey one under the pick. Only a
    // whole one -- a bitten id has the flag, and its field is a face.
    if id & DUG == 0 && crate::lode::is_ore(kind) && crate::lode::host(id) != crate::lode::Host::Stone {
        return false;
    }
    if matches!(
        kind,
        // Clay, for the bank a potter cuts into. (The turf is not here: its
        // first swing peels the grass off, see `next_bite`.)
        BLOCK_CLAY
            | BLOCK_DIRT
            | BLOCK_SANDY_SOIL
            | BLOCK_MUD
            | BLOCK_PEAT
            | BLOCK_DRY_TURF
            | BLOCK_COAL_ORE
            | BLOCK_COPPER_ORE
            | BLOCK_TIN_ORE
            | BLOCK_IRON_ORE
    ) {
        return true;
    }
    // A rock, or the cobble, gravel and sand it breaks into. Not the
    // pebble, which is drawn as a flat quad lying on the ground and has no
    // cube to take a quarter out of.
    match crate::ground::rock_of(kind) {
        Some((_, None)) => true,
        Some((_, Some(form))) => !matches!(form, crate::ground::Form::Pebble),
        None => false,
    }
}

/// Is there a bite out of this block?
///
/// The flag first and by itself, because this is asked from
/// `types::is_opaque` and from the mesher's cover table -- a question put
/// to every id there is, and answered for all but a handful of them by one
/// bit test.
#[inline]
pub fn is_dug(id: BlockId) -> bool {
    id & DUG != 0 && bite(id).is_some()
}

/// The bite: which face it came in from, and how many of [`SLICES`] have
/// gone (1, 2 or 3 -- the fourth is the cell becoming air).
///
/// `None` for a whole block, and for an id that has the flag set on
/// something that is not quarried or names no face. That second answer is
/// what `is_known_block` refuses: the bits are on the wire and a modified
/// client is free to invent them.
#[inline]
pub fn bite(id: BlockId) -> Option<(Side, u8)> {
    if id & DUG == 0 {
        return None;
    }
    // **A mown lip is still a lip** (`garden::MOWN`): the mown bit is the
    // variant's third, which the one side a lip is bitten from never uses,
    // and it is taken off before the side is read. Without this every lip
    // a player mowed would have read as a face nobody names, and
    // `is_known_block` would have called the meadow on every slope invented.
    let code = (id & VARIANT_MASK) >> VARIANT_SHIFT;
    //
    // ...and a mown dry ground the same, but only its one mowable code: the
    // dry grounds are bitten from every side, and codes 4 and 5 are sides
    // there, not a mown top (`garden::carries_blades`). Code 6 is no side on
    // any kind, so reading it as a mown top is never a misreading.
    //
    // ...and the snow's odd eighth ([`snow_eighths`]), which is the same
    // third bit on the one side a layer of snow is ever lowered from.
    let code = if matches!(block_kind(id), BLOCK_GRASS | BLOCK_SNOW) {
        code & !(crate::garden::MOWN >> VARIANT_SHIFT)
    } else if code == (Side::PosY.code() | crate::garden::MOWN >> VARIANT_SHIFT) && crate::garden::carries_blades(id) {
        Side::PosY.code()
    } else {
        code
    };
    let side = Side::from_code(code)?;
    // **The turf's one bite is its lip** ([`is_turf_lip`]): lowered from the
    // top and from nowhere else. A spade never cuts one (`next_bite` lifts
    // the sod first), so a turf bitten from a side is an id nobody writes,
    // and answering `None` for it is what makes `is_known_block` refuse it.
    // ...and so is the snow's (`is_snow_layer`): what a snowfall lays, never
    // what a pick leaves.
    if !digs_in_slices(id) && !(matches!(block_kind(id), BLOCK_GRASS | BLOCK_SNOW) && side == Side::PosY) {
        return None;
    }
    Some((side, (((id & GONE_MASK) >> GONE_SHIFT) as u8) + 1))
}

/// **Can this kind carry a bite at all** -- the flag read as a bite rather
/// than as whatever else the sixteenth bit means on it. What is quarried,
/// and the turf, whose lip the generator lays on a slope ([`is_turf_lip`]).
#[inline]
pub fn may_be_bitten(kind: BlockId) -> bool {
    digs_in_slices(kind) || matches!(block_kind(kind), BLOCK_GRASS | BLOCK_SNOW)
}

/// **A layer of fallen snow**: snow lowered from the top, one to eight
/// eighths of its cell deep ([`snow_eighths`]). What a long snowfall
/// builds out of the cover it laid first (`server logic::snowfall`), and
/// what a thaw takes back down the same steps.
///
/// **A bite and not a depth in the id**, which is what snow had once and
/// lost: only liquids carry a depth now (`types::has_depth`), and a lowered
/// top is a shape the collider, the mesher, the light and the save already
/// know -- the lip of every generated slope is one. So a drift needs nothing
/// new anywhere but here and in the snowfall.
///
/// It is not dug in quarters, as soil is: one swing clears the layer, and
/// it gives nothing back (`types::block_drop`), as the cover does not. A
/// shovelful of snow is not a thing to carry, and a drift that dropped a
/// whole block of snow for a quarter of one would be a quarry.
#[inline]
pub fn is_snow_layer(id: BlockId) -> bool {
    block_kind(id) == BLOCK_SNOW && is_dug(id)
}

/// **How many eighths of a block of fallen snow lie in a layer**: 1 to 8.
pub const SNOW_LAYERS: u8 = 8;

/// The variant's third bit on a layer of snow: **the odd eighth**.
///
/// The same bit the turf's mow is (`garden::MOWN`), and free on snow for the
/// same reason it is free on a lip: a layer is only ever lowered from the
/// top, the top's code is 2, and the third bit of 2 is nought. `bite` strips
/// it before it reads the side, on the snow as on the turf.
const SNOW_ODD: BlockId = 0b100 << VARIANT_SHIFT;

/// **The depth of a layer of fallen snow, in eighths of its cell**, or
/// `None` for anything that is not one -- a whole block of snow a peak or a
/// player has, the cover on a field, everything else.
///
/// ## Why eighths, and where they live
///
/// "Сделай 8 слоёв снега." The layers were quarters ([`lowered`]), because a
/// layer was a lowered top and a lowered top is quarters -- the dig's
/// [`SLICES`]. Four steps from a dusting to a metre is a winter that comes in
/// jumps a knee high; eight is a field that deepens in hand-widths, the step
/// a player walks up without noticing and a print can be seen pressing into.
///
/// **Five bits, and the old quarters read the same.** Under [`DUG`] a layer
/// has the two bits of how many quarters have gone and the variant field,
/// whose side is always the top (2) -- so of the variant only its third bit
/// is free, and that is the odd eighth ([`SNOW_ODD`]). Without it the field
/// says what it always said: gone 0, 1, 2 are six, four and two eighths, the
/// three quarters a 1.5 world wrote, so a winter saved before this loads as
/// the same winter. Gone 3 -- all four quarters gone, an id nobody wrote,
/// because the fourth slice is the cell becoming air -- is **eight eighths**:
/// a whole block of *fallen* snow. With the odd bit, gone 0..3 are seven,
/// five, three and one.
///
/// ## Why a whole drift is not a block of snow
///
/// A thaw has to know what it may take. A whole block of snow is what the
/// generator lays on a peak and what a player builds an igloo of, and a
/// thaw that melted those would melt a mountain's cap in a spring and a
/// shelter in an afternoon. A drift a block deep is the same cube, drawn and
/// collided the same, with the flag that says weather laid it -- so the
/// thaw takes it back, and nothing the world or a player made is touched.
///
/// Rejected: **a depth in the variant, as liquids carry one**
/// (`types::has_depth`). Snow had that once and lost it, and with it every
/// rule a lowered top already has: the collider, the mesher's cropped
/// sides, the light through the bite, the coating's rest height, the aim.
/// **A kind per depth** spends eight of the 1024 kinds on one material and
/// teaches every `matches!` on snow seven more names.
#[inline]
pub fn snow_eighths(id: BlockId) -> Option<u8> {
    if !is_snow_layer(id) {
        return None;
    }
    let gone = ((id & GONE_MASK) >> GONE_SHIFT) as u8;
    Some(if id & SNOW_ODD != 0 { 7 - 2 * gone } else if gone == 3 { 8 } else { 6 - 2 * gone })
}

/// **A layer of fallen snow `eighths` deep** (1 to 8; more is eight, and
/// nought is one: an empty layer is air, which is the caller's to write).
/// The inverse of [`snow_eighths`].
#[inline]
pub fn snow_layer(eighths: u8) -> BlockId {
    let eighths = eighths.clamp(1, SNOW_LAYERS);
    let (gone, odd) = if eighths == SNOW_LAYERS {
        (3, 0)
    } else if eighths % 2 == 1 {
        ((7 - eighths) / 2, SNOW_ODD)
    } else {
        ((6 - eighths) / 2, 0)
    };
    BLOCK_SNOW | DUG | (BlockId::from(gone) << GONE_SHIFT) | (Side::PosY.code() << VARIANT_SHIFT) | odd
}

/// **How deep the snow lying in this cell is, in eighths**: a layer's
/// depth, nought for the cover (a dusting, no depth at all), `None` for
/// anything that is not snow a snowfall laid.
#[inline]
pub fn fallen_snow(id: BlockId) -> Option<u8> {
    if block_kind(id) == crate::types::BLOCK_SNOW_COVER {
        return Some(0);
    }
    snow_eighths(id)
}

/// **The fallen snow one step thinner**: a layer an eighth shallower, the
/// last eighth back to the cover, the cover to air. `None` for anything a
/// thaw may not take ([`fallen_snow`]). What the thaw, the fire and the sun
/// all write, so the three cannot disagree about the steps.
#[inline]
pub fn thinner_snow(id: BlockId) -> Option<BlockId> {
    Some(match fallen_snow(id)? {
        0 => crate::types::BLOCK_AIR,
        1 => crate::types::BLOCK_SNOW_COVER,
        eighths => snow_layer(eighths - 1),
    })
}

/// **`block` lowered from the top to `quarters` of its height** (1 to 3 of
/// [`SLICES`]; 4 or more is the whole block): the same id a floor dug down
/// that far is, so the collider, the mesher, the water and the save need
/// nothing new to know about it.
///
/// What the generator lays at the top of a slope (`worldgen`'s `lay_lips`),
/// so walking up a gentle hill is a ramp of quarter steps and not a stair of
/// whole blocks that has to be jumped.
#[inline]
pub fn lowered(block: BlockId, quarters: u8) -> BlockId {
    if quarters >= SLICES || quarters == 0 {
        return block_kind(block);
    }
    let gone = SLICES - quarters;
    block_kind(block) | DUG | (BlockId::from(gone - 1) << GONE_SHIFT) | (Side::PosY.code() << VARIANT_SHIFT)
}

/// **A turf lip: grass on a block lowered from the top.** The meadow on a
/// generated slope ([`lowered`]), and the one bitten block that is still
/// ground rather than a hole in it.
///
/// Why the turf and not bare earth -- "учти голую землю". A lip laid as dirt
/// would draw every slope of every meadow as a brown stripe with the grass
/// stopping a block short of each rise, which is what a hillside a digger
/// has been at looks like and not what a hillside looks like. So the grass
/// keeps its kind, and the kind decides everything a lip is asked:
///
/// * **Drawn** as turf: the grass top, and the turf's side cropped to the
///   lip's height, which keeps its fringe and shows the soil under it
///   (`mesh`); never the chipped face a pick leaves.
/// * **Grown on**: a plant roots in a lip as in the turf (`can_grow_on`),
///   so the meadow's tufts do not stop at the edge of every rise.
/// * **Dug**: the first swing lifts the sod and leaves the earth under it,
///   the same height, which then comes away a quarter at a time
///   ([`next_bite`]).
/// * **Held against water**: the roots bind it, and water runs over it
///   rather than washing it out, which a cut bite does not survive
///   (`logic::water`).
///
/// Weighed and rejected: *a dirt lip with the grass drawn on it by the
/// mesher.* Then the id says dirt and the picture says grass, and every
/// rule that reads the id -- the spread of grass, the plants, the grazing,
/// the sound of a footstep -- would disagree with what the player sees.
/// *A new kind of block for a grassy lip* costs a kind for what is a
/// shape, which is the argument the module doc already had about bites.
#[inline]
pub fn is_turf_lip(id: BlockId) -> bool {
    block_kind(id) == BLOCK_GRASS && is_dug(id)
}

/// The block this bite is out of: the same cell with nothing taken off it
/// yet.
///
/// Its moss and its soot are not in it, and cannot be -- the bite is
/// written over that field. See the module doc.
#[inline]
pub fn whole(id: BlockId) -> BlockId {
    if is_dug(id) {
        id & !(DUG | GONE_MASK | VARIANT_MASK)
    } else {
        id
    }
}

/// What this cell holds after one more swing at `side`, or `None` when
/// that swing is the one that takes the last of it -- which is the caller's
/// signal to break the block the way it has always been broken, drop and
/// all.
///
/// **The bite keeps the face it started at.** A digger who walks round and
/// works the other side of a half-quarried block goes on taking the same
/// slices off the same face. The alternative is a cell with two bites in
/// it, which is two boxes for the collider, two for the mesher, and a
/// shape neither the id nor the eye can describe; and the player's own
/// picture -- a face receding -- is the one-face one.
#[inline]
pub fn next_bite(block: BlockId, side: Side) -> Option<BlockId> {
    // **A spade into turf takes the grass off first.** The turf is the top of
    // almost all the ground there is, and it came away whole -- so the one
    // block everybody digs first showed nothing of the slices ("где моя
    // система удаления блоков"), and then a quarter out of it would have
    // left grass growing on the cut. What a digger does to a meadow is lift
    // the sod: the first swing leaves the earth under it, whole, and the
    // earth then comes away a quarter at a time like any other soil. Nothing
    // drops for the sod -- the blade of grass is not a thing to carry.
    //
    // **...and before the sod, the grass on it** (`garden::MOWN`). The first
    // swing at a meadow is a mow now: the blades come off, the turf stays,
    // and a knife gathers what it cut. It used to be the sod, which is what
    // "почему-то трава не ломается" was -- a player swinging at the grass
    // took up the ground under it, and a player who only wanted the grass
    // gone had no way to take the grass alone. See `garden`'s module note.
    //
    // **...but only from above.** Swung at from the side -- the wall of a
    // pit two deep, where the turf is the block at the eye -- the mow and
    // the sod both happened on the top, out of sight, while the face the
    // digger was looking at stayed whole: "ломается трава на ней" instead of
    // the earth. From the side the sod goes with the first quarter of the
    // earth under it, off the face that was struck.
    if block_kind(block) == BLOCK_GRASS && side != Side::PosY && bite(block).is_none() {
        return Some(BLOCK_DIRT | DUG | (side.code() << VARIANT_SHIFT));
    }
    //
    // **The dry grounds mow the same way, and from above only**
    // (`garden::carries_blades`): their straw blades are the green turf's
    // blades in another colour, and a swing at them went a quarter into the
    // earth under them. From a side the swing is the dig it always was --
    // the face struck is the earth, and a face bitten from a side grows no
    // blades for a mow to have spared.
    let mows = block_kind(block) == BLOCK_GRASS || side == Side::PosY || bite(block).is_some();
    if let Some(cut) = crate::garden::mown(block).filter(|_| mows) {
        return Some(cut);
    }
    if block_kind(block) == BLOCK_GRASS {
        // ...and off a lip the same: the earth left under the sod is the
        // lip's own height, not a whole block grown back out of it.
        return Some(match bite(block) {
            Some((_, gone)) => lowered(BLOCK_DIRT, SLICES - gone),
            None => BLOCK_DIRT,
        });
    }
    if !digs_in_slices(block) {
        return None;
    }
    let (side, gone) = match bite(block) {
        // Already being worked: the face is the one it has, not the one
        // this swing came from.
        Some((had, gone)) => (had, gone + 1),
        None => (side, 1),
    };
    if gone >= SLICES {
        return None;
    }
    // **Stubble stays stubble as the top comes down** (`garden::MOWN`): a
    // mown dry ground dug a quarter deeper from above is a lower floor of
    // the same cut ground, and dropping the bit with the old quarter grew
    // the straw blades back on it at the next remesh -- the bug the mow was
    // for, one swing later.
    let stubble = if side == Side::PosY && crate::garden::is_mown(block) { crate::garden::MOWN } else { 0 };
    Some(
        block_kind(block)
            | DUG
            | (BlockId::from(gone - 1) << GONE_SHIFT)
            | (side.code() << VARIANT_SHIFT)
            | stubble,
    )
}

/// [`next_bite`], **with the cell over the block in sight**: `over` is what
/// stands on it. The one the server writes and the client outlines, cracks
/// and counts a hold by ([`mows`]).
///
/// **A turf with something standing on it has no grass to mow.** The blades
/// are the mesher's picture, laid only where the turf has air over it
/// (`engine::meadow`), and what lies on the turf takes the grass under it as
/// surely as a stone does (`garden::presses_the_turf`) -- which the turf's
/// bit says only once something has been lifted off it, because the
/// generator does not mow under what it lays (`presses_the_turf` says why).
/// So a swing at the turf under a pebble or a lump of flint mowed grass that
/// was not drawn: the outline and the cracks were a tuft's, standing two
/// thirds of a block over a stone a few texels high -- "под определённым
/// углом нашёл в камне вторую коллизию, гораздо выше камня", the owner's
/// "коллизия травы в камнях" -- and the swing turned the turf to stubble
/// round the stone and lifted nothing. Now the first swing there lifts the
/// sod, as it does on a turf already mown.
///
/// Rejected: *drawing the blades round a pebble, so there is grass to mow.*
/// A meadow growing through what lies on it is what `engine::meadow` was
/// mended of ("трава растёт внутри других растений"), and the blades would
/// stand through the stone. And *the old answer, outlined as the turf's
/// cube*: the outline would then say the earth was coming out while the
/// swing cut grass nobody could see.
#[inline]
pub fn next_bite_under(block: BlockId, side: Side, over: BlockId) -> Option<BlockId> {
    let next = next_bite(block, side);
    match crate::garden::mown(block) {
        Some(cut) if next == Some(cut) && crate::garden::presses_the_turf(over) => next_bite(cut, side),
        _ => next,
    }
}

/// **Is a swing at `side` of `block` a mow** -- the grass off a turf, the
/// turf left -- with `over` standing on it ([`next_bite_under`])? What the
/// client outlines and cracks as a tuft rather than as the block, and what
/// one hold of the button stops after (`logic::mining`): it asked whether the
/// block *could* be mown, from any side and under anything, and a swing at
/// the side of a meadow's edge -- which digs the earth's face -- was outlined
/// as grass over the top.
#[inline]
pub fn mows(block: BlockId, side: Side, over: BlockId) -> bool {
    crate::garden::mown(block).is_some_and(|cut| next_bite_under(block, side, over) == Some(cut))
}

/// How much of the cell is left, as a fraction: 1.0 for a whole block.
///
/// In eighths for a layer of snow ([`snow_eighths`]), in quarters for
/// everything else -- and this is the one number the collider, the mesher,
/// the light, the aim and the coating ask, so a drift an eighth deep is an
/// eighth tall everywhere at once.
#[inline]
pub fn left(id: BlockId) -> f32 {
    if let Some(eighths) = snow_eighths(id) {
        return f32::from(eighths) / f32::from(SNOW_LAYERS);
    }
    match bite(id) {
        Some((_, gone)) => f32::from(SLICES - gone) / f32::from(SLICES),
        None => 1.0,
    }
}

/// The box the rock still stands in, in cell units (0..1 on each axis), or
/// `None` for a block with no bite out of it.
///
/// One box and never two, which is the whole reason the bite keeps one
/// face: the collider, the mesher and the aim outline each take this and
/// nothing else, so none of them can disagree about where the rock is.
#[inline]
pub fn bite_box(id: BlockId) -> Option<([f32; 3], [f32; 3])> {
    let (side, _) = bite(id)?;
    let left = left(id);
    let (mut min, mut max) = ([0.0f32; 3], [1.0f32; 3]);
    // The rock is pushed against the face *opposite* the one being worked:
    // dug from +X it stands in the low x of the cell, so the wall recedes
    // away from the digger rather than toward them.
    match side {
        Side::PosX => max[0] = left,
        Side::NegX => min[0] = 1.0 - left,
        Side::PosY => max[1] = left,
        Side::NegY => min[1] = 1.0 - left,
        Side::PosZ => max[2] = left,
        Side::NegZ => min[2] = 1.0 - left,
    }
    Some((min, max))
}

/// **The box of a cell holding part of a block**: a bite taken out of it,
/// a wall built part of the way up (`build::stage_box`), or a sheet of ice
/// hung from the top of its cell (`ice::sheet_box`).
///
/// One question for both, because every consumer asks the same thing of
/// them -- where is the material, so the collider can stop at it, the
/// mesher can draw it and the aim can outline it -- and a wall three courses
/// up is a rock with a quarter bitten off the top as far as any of those is
/// concerned. Two questions asked in five places would be the one place
/// that forgot the second.
#[inline]
pub fn part_box(id: BlockId) -> Option<([f32; 3], [f32; 3])> {
    bite_box(id).or_else(|| crate::build::stage_box(id)).or_else(|| crate::ice::sheet_box(id))
}

/// Does this cell hold part of a block? See [`part_box`].
#[inline]
pub fn is_part(id: BlockId) -> bool {
    is_dug(id) || crate::build::stage_box(id).is_some() || crate::ice::is_sheet(id)
}

/// **A quarter of `block` lying on the floor of its cell**: a handful set
/// down (`build`). It is the same id a floor dug down three quarters is,
/// and on purpose -- a heap of earth one handful high and the last quarter
/// of a dug-out floor are the same thing, and one id for them is one shape
/// for the collider, the mesher, the water and the save.
#[inline]
pub fn heaped(block: BlockId) -> BlockId {
    block_kind(block) | DUG | (BlockId::from(SLICES - 2) << GONE_SHIFT) | (Side::PosY.code() << VARIANT_SHIFT)
}

/// One slice put back on a bite, from the face it was eaten from: the whole
/// block when only one slice was gone, `None` for a block with no bite.
#[inline]
pub fn one_back(id: BlockId) -> Option<BlockId> {
    // A drift is an eighth thicker, not a quarter: its own steps.
    if let Some(eighths) = snow_eighths(id) {
        return Some(snow_layer(eighths + 1));
    }
    let (side, gone) = bite(id)?;
    if gone <= 1 {
        return Some(block_kind(id));
    }
    Some(block_kind(id) | DUG | (BlockId::from(gone - 2) << GONE_SHIFT) | (side.code() << VARIANT_SHIFT))
}

/// **What a bite comes to rest as when it falls**: as much of the block as
/// was left, lying on the floor of wherever it lands.
///
/// It used to fall whole (`whole`), which was a shovelful of half-cut earth
/// collapsing into a shovelful of earth -- right while nothing could be
/// *built* a quarter at a time, and a copying machine once it could: a
/// handful of sand set down over a hole fell as a block of sand, which dug
/// out into four handfuls. What falls now is what there was.
#[inline]
pub fn settled(id: BlockId) -> BlockId {
    // A drift that falls lands as the drift it was: its depth is in eighths
    // and the arithmetic below is in quarters, which would round a seven
    // eighths drift into whatever the quarter code under it happened to be.
    if snow_eighths(id).is_some() {
        return id;
    }
    match bite(id) {
        Some((_, gone)) => block_kind(id) | DUG | (BlockId::from(gone - 1) << GONE_SHIFT) | (Side::PosY.code() << VARIANT_SHIFT),
        None => id,
    }
}

/// How long one swing at this block takes with this tool: the whole
/// block's time divided between its slices.
///
/// **This, and not a cheaper block, is what keeps progression untouched.**
/// `break_seconds_with` still answers what a whole block costs -- it is
/// what the stamina bill and the tool comparison are measured in -- and
/// four swings of a quarter of it are the same dig they always were.
#[inline]
pub fn swing_seconds(block: BlockId, tool: Option<BlockId>) -> Option<f32> {
    let whole = crate::types::break_seconds_with(block, tool)?;
    // **The mow is a tuft's time, not the turf's** (`garden::mow_seconds`):
    // what comes off is the grass, and grass is a quarter of a second by
    // hand. It is a swing more than the turf used to take -- the one dig in
    // this module that is not the same total it always was, and on purpose:
    // the grass was never taken off before, so there is no old price for it.
    if crate::garden::mown(block).is_some() {
        return crate::garden::mow_seconds(tool);
    }
    if digs_in_slices(block) {
        Some(whole / f32::from(SLICES))
    } else {
        Some(whole)
    }
}

/// The same, for a tool somebody made well or badly.
///
/// **A divisor on the time and not a second table.** Everything about how
/// long a block takes -- the hardness, the tier, the edge, the slowdown --
/// is argued in `types::break_seconds_with`, and those arguments are about
/// ratios; one divisor at the end leaves every one of them exactly as it
/// was, the way `work_slowdown` does.
///
/// The range is small on purpose (`quality::speed_scale`): see that
/// function for why durability, and not speed, is where a fine tool is
/// meant to be felt.
pub fn swing_seconds_made(
    block: BlockId,
    tool: Option<BlockId>,
    quality: crate::quality::Quality,
) -> Option<f32> {
    swing_seconds(block, tool).map(|seconds| seconds / crate::quality::speed_scale(quality))
}

impl Side {
    /// The face this names as an axis (0 = x, 1 = y, 2 = z) and the sign of
    /// its outward normal -- the shape the mesher's own face table is in
    /// (`mesh::FACE_OUTWARD`), so the one comparison that picks out the cut
    /// face is between two things written the same way.
    #[inline]
    pub fn outward(self) -> (usize, i32) {
        match self {
            Side::PosX => (0, 1),
            Side::NegX => (0, -1),
            Side::PosY => (1, 1),
            Side::NegY => (1, -1),
            Side::PosZ => (2, 1),
            Side::NegZ => (2, -1),
        }
    }
}

/// **The face the pick has opened**, as an axis and an outward sign, or
/// `None` for a block with no bite out of it.
///
/// One face and never the others. The four faces round the edge of the bite
/// were inside the rock as well, but they stand in the wall of their cell
/// against the rock beside it and are culled whenever anything is there; the
/// face the digger is looking at is the only one that is *always* new stone,
/// and the only one the chip picture goes on (`mesh`, `CHIPPED_BIT`).
#[inline]
pub fn cut_face(id: BlockId) -> Option<(usize, i32)> {
    bite(id).map(|(side, _)| side.outward())
}

/// Did a slice just come off -- is `now` the same block as `was` with one
/// more quarter gone?
///
/// **The one question the sound of a quarter coming away is asked on.** A
/// bite arrives as an ordinary block change, and without this the change
/// from granite to three quarters of granite was heard as granite being *set
/// down*, which is the knock of a stone put on a wall -- the opposite of what
/// happened. The last quarter is not one of these: the cell goes to air and
/// is heard as the break it always was.
#[inline]
pub fn took_a_slice(was: BlockId, now: BlockId) -> bool {
    match bite(now) {
        Some(_) => block_kind(was) == block_kind(now) && left(now) < left(was),
        None => false,
    }
}

#[cfg(test)]
#[path = "dig_tests.rs"]
mod tests;
