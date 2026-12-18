//! **The butcher's table and the cleaver**: where a carcass is taken apart
//! when it was carried home rather than cut where it fell, and what that is
//! worth.
//!
//! "Добавить стол мясника как новую рабочую станцию", with a cleaver that is
//! driven into it and left there, blood that stays on it and a butcher who
//! comes away dirtier -- and a table that gives more than the grass does.
//!
//! ## The decision it makes
//!
//! A hare, a bird or a fox is carried home whole (`carcass::carried_whole`)
//! and could always be cut where it fell or in the pack. What the table adds
//! is **a reason to carry it**: on a table the meat comes off with nothing
//! left on the joints and nothing dropped in the dirt (one piece more, see
//! [`MEAT_AT_TABLE`]), and with a cleaver at hand the bones are split rather
//! than left whole ([`BONE_UNDER_CLEAVER`]). A day's walk with a hare over
//! the shoulder against dinner now, in the grass, for less.
//!
//! What it costs is **the table itself**: every animal cut on it leaves its
//! blood in the grain ([`blood`]), and a top soaked through is filth -- it
//! takes from the comfort of the room it stands in (`comfort::filth_worth`)
//! where a clean one adds to it (`comfort::furniture_worth`), and meat cut on
//! it comes off a step nearer spoiling ([`fouls`]). Water washes it
//! ([`washed`]), and so does rain on a table left out ([`rinsed`]). So a
//! butcher decides where the table goes -- in the house, where it is a
//! comfort to keep clean and a stink to leave, or out under the sky, where
//! the rain does the scrubbing and nobody lives beside it.
//!
//! ## Only what can be lifted onto it
//!
//! **The table takes what a person can carry**: the three small animals that
//! come off the ground whole. A deer or a boar is still cut where it fell;
//! nothing in this world carries sixty kilos home, and a table that a deer
//! lying *beside* it counted as being *on* would be a table that reaches.
//! Rejected for exactly that reason: a carcass on the ground next to the table
//! counting as on it. How a big animal gets home is still a mechanic to be
//! found (`carcass::carried_whole` says the same), and when it is found the
//! table is already there for it.
//!
//! ## A poor knife wastes meat
//!
//! "При разделке плохим ножом должно выпадать меньше ресурсов." Two things
//! make a knife a poor one, and both were already on the stack:
//!
//! * **its edge** (`tools::blunt_step`): a dull knife leaves a piece of every
//!   cut of flesh behind, a blunt one tears the skin. That was here before
//!   the table and is unchanged (`animals::butcher`);
//! * **how well it was made** (`quality::Band::Poor`): a blade made badly is
//!   a blade that wanders, and it leaves a fifth of every cut of more than one
//!   piece on the bone ([`poor_blade_leaves`]). A plain or an unmarked knife
//!   is the knife every number in the butchering lists was written for, and a
//!   fine one does not make meat that is not on the animal -- what it buys is
//!   the edge it holds.
//!
//! Rejected: **the metal as the measure** -- a flint knife yielding less than
//! an iron one. A knapped flint edge is sharper than any metal edge this world
//! makes; what flint lacks is life (`types::tool_durability`), and the knife
//! that runs out mid-carcass is already the flint's whole cost.
//!
//! ## The cleaver stands in the table
//!
//! A butcher's cleaver lives in the block, driven in by its edge where the
//! hand finds it, and that is what the gesture is: the modifier and the use
//! gesture at the table with the cleaver in hand ([`CLEAVER_IN`]), and the
//! same again to take it out. **And it works from there**: a cleaver standing
//! in the table splits the bones of a carcass cut on it with a knife in the
//! hand, as a butcher puts the knife down for the joint and picks it up again
//! for the next cut -- so the knife skins, the cleaver splits, and nobody
//! swaps a slot to do it. The cleaver takes the wear of the cuts it makes.
//!
//! Rejected: **the cleaver only from the hand.** Then the best cut of a hare
//! is four swaps of the hotbar, knife for the skin, cleaver for the bone,
//! knife for the meat -- a chore that changes nothing but the order of keys,
//! and the stuck cleaver a decoration.
//!
//! **Not a knife** (`types::is_knife`): a cleaver on a skin tears it, as an
//! axe does (`animals::butcher`), because a heavy wedge of an edge driven
//! through a hide is not skinning.
//!
//! ## Where it is kept
//!
//! In the table's own id, where every client can draw it and every save keeps
//! it for nothing: the blood in the two low wood bits (the table is the oak's
//! end grain and carries no wood, so they are spare -- the log's greenness and
//! the hive's side are the same bits on other kinds), and the cleaver in the
//! spare bit of the variant field over the facing. **The cleaver itself** --
//! its wear, its edge, how well it was made -- is in the cell's store, the
//! store a thing set down by hand keeps its stack in, so a cleaver taken back
//! is the cleaver that was driven in and not a new one.

use crate::types::{block_kind, BlockId, BLOCK_BONE, BLOCK_BRONZE_CLEAVER, BLOCK_BUTCHER_TABLE, VARIANT_SHIFT, WOOD_LOW_SHIFT};

/// **A cleaver stands in the table's top**: the spare bit of the variant field
/// over the facing, the one a rack spends on its skin (`types::RACK_LOADED`).
/// What the mesher draws it from; the stack itself is in the cell's store.
pub const CLEAVER_IN: BlockId = 0b100 << VARIANT_SHIFT;

/// Where the blood soaked into a table is kept: the two low wood bits.
pub const BLOOD_MASK: BlockId = 0b11 << WOOD_LOW_SHIFT;

/// **The blood at which a table is soaked through**: the most it holds, and
/// the level at which it stops being a table and starts being filth.
///
/// Three animals' worth ([`after_a_carcass`]): an evening's catch of rabbits
/// is a table to wash in the morning, one hare is not.
pub const SOAKED: u8 = 3;

/// One piece of meat more off every cut of flesh made on a table.
///
/// **One, and not a share of the cut**, because what the table saves is not a
/// fraction of the flesh but the pieces a knife in the grass loses: the joint
/// nobody could see to part, the strip that went in the dirt. On a hare that
/// is the difference between a meal and two; on anything bigger -- which no
/// table in this world ever sees -- it would be a rounding.
pub const MEAT_AT_TABLE: u32 = 1;

/// One bone more off the bone cut of a carcass split under a cleaver on a
/// table: a bone split is two, with the marrow open.
///
/// **Only at the table**: a cleaver needs something to come down on, and on
/// the ground what it comes down on is the ground.
pub const BONE_UNDER_CLEAVER: u32 = 1;

/// **Grime a cut puts on the butcher**, out of `comfort`'s 0..1: a hare's four
/// cuts are about a twelfth of the way to caked, three hares the line past
/// which a body is uncomfortable for being dirty (`comfort::target`, a fifth).
///
/// Every cut, wherever it is made -- on the table, in the grass, in the pack
/// -- because blood on the hands is what taking an animal apart is, and a
/// table that dirtied the hands where the grass did not would be a reason
/// never to use one. What the table changes is the yield; the river is where
/// the hands are washed, and it was always going to be.
pub const GRIME_PER_CUT: f32 = 0.02;

/// Is this a butcher's table?
#[inline]
pub fn is_table(id: BlockId) -> bool {
    block_kind(id) == BLOCK_BUTCHER_TABLE
}

/// Is this a cleaver -- the thing that is driven into a table?
#[inline]
pub fn is_cleaver(id: BlockId) -> bool {
    block_kind(id) == BLOCK_BRONZE_CLEAVER
}

/// How much blood is soaked into this table, 0 clean ..= [`SOAKED`]. Nought
/// for anything that is not a table.
#[inline]
pub fn blood(id: BlockId) -> u8 {
    if !is_table(id) {
        return 0;
    }
    ((id & BLOOD_MASK) >> WOOD_LOW_SHIFT) as u8
}

/// The same table with `level` of blood in it, capped at [`SOAKED`]. Anything
/// that is not a table comes back as it was.
#[inline]
pub fn with_blood(id: BlockId, level: u8) -> BlockId {
    if !is_table(id) {
        return id;
    }
    (id & !BLOOD_MASK) | (BlockId::from(level.min(SOAKED)) << WOOD_LOW_SHIFT)
}

/// Is this table soaked through: filth to a room and foul to fresh meat?
#[inline]
pub fn is_soaked(id: BlockId) -> bool {
    blood(id) >= SOAKED
}

/// Does a cleaver stand in this table?
#[inline]
pub fn has_cleaver(id: BlockId) -> bool {
    is_table(id) && id & CLEAVER_IN != 0
}

/// The same table with or without a cleaver standing in it.
#[inline]
pub fn with_cleaver(id: BlockId, standing: bool) -> BlockId {
    if !is_table(id) {
        return id;
    }
    if standing {
        id | CLEAVER_IN
    } else {
        id & !CLEAVER_IN
    }
}

/// **The table after a carcass has been finished on it**: one level of blood
/// more, up to [`SOAKED`].
///
/// **A level an animal, counted on the last cut** -- the one that leaves the
/// cell empty. Rejected: a level a cut, which soaked the table through with
/// one hare (four cuts) and made washing it the chore after every animal; and
/// a level a cut of flesh, which made a bird half as bloody as a hare for
/// having no bone cut, when a bird bleeds as a hare does.
#[inline]
pub fn after_a_carcass(table: BlockId) -> BlockId {
    with_blood(table, blood(table).saturating_add(1))
}

/// The table washed with water: clean, whatever was in it. A jug of water
/// is what it takes -- a scrubbing, not a splash.
#[inline]
pub fn washed(table: BlockId) -> BlockId {
    with_blood(table, 0)
}

/// The table after a spell of rain on it: one level of blood less. Rain is a
/// slow scrubbing, and a table left out is washed by the weather in a few
/// showers rather than in one (`primitive_server`'s weathering pass).
#[inline]
pub fn rinsed(table: BlockId) -> BlockId {
    with_blood(table, blood(table).saturating_sub(1))
}

/// **Meat cut on a soaked table comes off a step nearer spoiling**: old blood
/// in the grain is the rot already started, and it is on every piece laid on
/// it. One step of the carcass's rot clock (`carcass::cut_at_age`), on top of
/// however old the carcass was.
#[inline]
pub fn fouls(table: BlockId) -> bool {
    is_soaked(table)
}

/// **What a badly made blade leaves on the bone**: a fifth of a cut of more
/// than one piece, and at least one; nothing off a single piece, which a
/// wandering blade still gets off whole.
///
/// `poor` is `quality::Band::Poor` on the stack in hand; an unmarked blade is
/// not poor (`quality::Quality::PLAIN` reads as the middle), so every knife in
/// every chest from before quality existed cuts as it always did.
#[inline]
pub fn poor_blade_leaves(count: u32, poor: bool) -> u32 {
    if poor && count > 1 {
        (count / 5).max(1)
    } else {
        0
    }
}

/// **Is this cut the cleaver's?** The bone: split under the cleaver's weight
/// rather than left whole, and the cut that wears it when it stands in the
/// table with a knife in the hand.
#[inline]
pub fn cleaver_cuts(what: BlockId) -> bool {
    block_kind(what) == BLOCK_BONE
}

#[cfg(test)]
#[path = "butchery_tests.rs"]
mod tests;
