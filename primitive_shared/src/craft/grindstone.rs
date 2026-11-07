//! A grindstone: a round of sandstone on an axle in a wooden frame, a crank
//! on one end, and a trough of water under it that the stone runs through.
//!
//! ## The decision
//!
//! An edge was brought back two ways before this: a whetstone in the pack,
//! spent a little on every hone ("hone", `tools::hone`), and the honing
//! stone's mini-game, where a careful hand takes the edge back for less
//! metal (`tools::hone_by`). **The grindstone is the third, and it is the
//! sure one**: no stone spent and no skill asked -- the crank is turned
//! and the edge comes back a step every [`TURNS_A_STEP`] turns, at the
//! whetstone's full price in metal (the wear carried on to the next step
//! of the edge, `tools::hone`). It is how a blunt axe was brought back in
//! a yard, and the honing stone is still the better deal for a hand that
//! can play it.
//!
//! **And a dry stone spoils steel.** A wheel turning dry heats the edge
//! with every turn, and a steeled edge heated past a straw colour is drawn
//! soft -- the temper goes and the steel is iron again. So the trough is
//! the decision: a jug carried from the river fills it ([`TROUGH_FULL`]), a
//! few turns empty it a measure ([`TURNS_A_MEASURE`]), and a steeled axe
//! ground on after the water is gone loses its hardening at the
//! [`DRY_TURNS_TO_SPOIL`]th dry turn. Copper, bronze, iron and ground
//! stone take no harm from a dry stone here: their hardness is the work
//! hammered into them or the stone itself, and what a dry wheel does to
//! work-hardened bronze is slower than a player turns it.
//!
//! Rejected: **wear given back.** A grindstone takes metal off; it never
//! puts it back, and a tool that lived longer the more it was ground is the
//! hone that restores wear `tools` already turned down.
//!
//! Rejected: **a wet stone that also grinds faster.** It does, a little, for
//! real -- the water carries the swarf off -- but the reason for the water
//! is the temper, and a second reason would make the dry stone a mistake
//! rather than a risk taken with copper in the hand.
//!
//! ## Where the state lives
//!
//! **The water is in the id**, the variant's three bits ([`water`]): how
//! full the trough is is the one thing about the stone that lasts and that
//! everybody near sees. **The turns are the server's**, counted in the
//! mortar's table by cell (`logic::mortars`), and the dry turns in a run
//! with them -- a restart costs at most a step of sharpening. The edge
//! itself is the tool's (`tools::blunt_step`).

use crate::inventory::Stack;
use crate::types::{block_kind, BlockId, BLOCK_JUG, BLOCK_JUG_WATER, VARIANT_MASK, VARIANT_SHIFT};

/// **The grindstone**: the item, and the block it is put down as. Its id
/// carries how much water is in its trough.
pub const BLOCK_GRINDSTONE: BlockId = 996;

/// How full a trough is when a jug has been emptied into it: the
/// variant's seven, a jug's two litres.
pub const TROUGH_FULL: u8 = 7;

/// Turns of the crank a measure of the trough lasts: the stone carries the
/// water up on its rim and throws it off at the speed it turns. A full
/// trough is twenty-one turns, about a blunt axe ground twice over.
pub const TURNS_A_MEASURE: u32 = 3;

/// Turns of the crank that bring the edge back one step (`tools::BLUNTEST`
/// is three): nine turns, seven seconds, for the bluntest axe there is.
pub const TURNS_A_STEP: u32 = 3;

/// Dry turns in a run, with a steeled edge on the stone, after which the
/// temper is gone: three -- two seconds of a wheel spun dry against steel.
pub const DRY_TURNS_TO_SPOIL: u32 = 3;

/// The arm's rhythm on the crank: one turn this often while the button is
/// held -- the pestle's (`mortar::STROKE_SECONDS`), counted against the same
/// floor.
pub const TURN_SECONDS: f32 = crate::mortar::STROKE_SECONDS;

/// Is this a grindstone?
#[inline]
pub fn is_grindstone(id: BlockId) -> bool {
    block_kind(id) == BLOCK_GRINDSTONE
}

/// How much water is in the trough, 0 to [`TROUGH_FULL`].
pub fn water(id: BlockId) -> u8 {
    ((id & VARIANT_MASK) >> VARIANT_SHIFT) as u8
}

/// The grindstone with `water` measures in its trough.
pub fn with_water(water: u8) -> BlockId {
    BLOCK_GRINDSTONE | (BlockId::from(water.min(TROUGH_FULL)) << VARIANT_SHIFT)
}

/// Is this an id the game could have written? The water's three bits and
/// nothing else.
pub fn is_valid(id: BlockId) -> bool {
    is_grindstone(id) && id & !crate::types::KIND_MASK & !VARIANT_MASK == 0
}

/// What a use at the stone does. See [`gesture`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gesture {
    /// The jug is emptied into the trough: the stone becomes this and the
    /// jug in the hand the empty jug.
    Fill(BlockId),
    /// The edge in the hand is held to the stone and the crank turned once.
    Turn,
    /// Nothing, and the player is told why.
    Refused(crate::notice::Notice),
    /// Nothing, and nothing to say.
    Nothing,
}

/// **A use at the grindstone**, from the block and the hand:
///
/// * **a jug of fresh water** fills the trough (the sea's salt would rust
///   every edge put to it, and the jug's variant says which water it is --
///   `types::vessel_water` -- so the sea is refused with the rest);
/// * **a tool that takes an edge** is ground: a turn of the crank;
/// * anything else is refused and said; an empty hand does nothing.
pub fn gesture(block: BlockId, held: Option<BlockId>) -> Gesture {
    use crate::notice::Notice;
    if !is_grindstone(block) {
        return Gesture::Nothing;
    }
    let Some(held) = held else {
        return Gesture::Nothing;
    };
    if block_kind(held) == BLOCK_JUG_WATER && crate::types::vessel_water(held) != crate::body::Water::Salt {
        return if water(block) >= TROUGH_FULL {
            Gesture::Refused(Notice::GrindstoneTroughFull)
        } else {
            Gesture::Fill(with_water(TROUGH_FULL))
        };
    }
    if crate::tools::takes_an_edge(held) {
        return Gesture::Turn;
    }
    Gesture::Refused(Notice::GrindstoneWantsEdge)
}

/// What a jug becomes when it is emptied into a trough.
pub const EMPTIED_JUG: BlockId = BLOCK_JUG;

/// Is a held use at this stone the turning -- an edged tool in the hand?
pub fn turns_by_holding(block: BlockId, held: Option<BlockId>) -> bool {
    is_grindstone(block) && held.is_some_and(crate::tools::takes_an_edge)
}

/// **One turn of the crank**, settled: the tool after it, the trough after
/// it, and what to say. `turns` counts this turn in the run at this stone,
/// and `dry` the dry turns in the run, this one included if it was dry.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Turned {
    pub tool: Stack,
    pub water: u8,
    pub said: Option<crate::notice::Notice>,
}

/// See [`Turned`].
///
/// * Every [`TURNS_A_STEP`]th turn the edge comes a step back; the step to
///   sharp is the whetstone's hone (`tools::hone`), wear and all, so the
///   metal a grindstone takes is the metal a whetstone takes.
/// * Every [`TURNS_A_MEASURE`]th turn on a wet stone the trough is a
///   measure lower.
/// * On a dry stone a steeled edge is drawn soft at the
///   [`DRY_TURNS_TO_SPOIL`]th dry turn -- said -- and the first dry turn of a
///   run says the stone is dry.
pub fn turn(tool: Stack, water_now: u8, turns: u32, dry: u32) -> Turned {
    use crate::notice::Notice;
    let mut said = None;
    let mut tool = tool;
    let mut water_after = water_now;
    if water_now > 0 {
        if turns.is_multiple_of(TURNS_A_MEASURE) {
            water_after = water_now - 1;
        }
    } else {
        if dry == 1 {
            said = Some(Notice::GrindstoneDry);
        }
        if dry >= DRY_TURNS_TO_SPOIL && crate::tools::is_hardened(tool.block) {
            tool = Stack { block: tool.block & !crate::tools::HARDENED, ..tool };
            said = Some(Notice::GrindstoneTemperLost);
        }
    }
    let step = crate::tools::blunt_step(tool.block);
    if step > 0 && turns.is_multiple_of(TURNS_A_STEP) {
        tool = if step == 1 {
            crate::tools::hone(tool)
        } else {
            Stack { block: crate::tools::with_edge(tool.block, step - 1), ..tool }
        };
        if crate::tools::blunt_step(tool.block) == 0 && said.is_none() {
            said = Some(Notice::GrindstoneSharp);
        }
    }
    Turned { tool, water: water_after, said }
}

#[cfg(test)]
#[path = "grindstone_tests.rs"]
mod tests;
