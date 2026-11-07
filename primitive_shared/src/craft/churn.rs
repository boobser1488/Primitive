//! A plunge churn: milk poured into a staved tub, a dasher worked up and
//! down in it until the fat gathers into butter, and the thin milk left
//! round the butter dipped out in bowls.
//!
//! ## The decision
//!
//! Milk was two things before this: a bowl drunk at the pen, a roasted
//! root's worth (`food::nutrition`), or a week of milkings in a barrel that
//! a lamb's rennet turns into one cheese (`dairy`). Both spend a lamb or a
//! day's walk to the pen for very little to eat. **Butter is the milk's
//! fat taken out of it and kept**: the richest thing a flock gives, a lump
//! that feeds like a haunch and keeps for days -- twice as long in a cellar
//! (`food::rot_every`) -- where the milk it came from turns in one. What it
//! costs is the churn, which stays where it was put, and the half a minute
//! of the arm at it. And the same milk is then *not* a cheese: a jug of
//! milkings is either the winter's cheese, which wants rennet and a week, or
//! butter tonight and buttermilk to drink -- which is the decision.
//!
//! ## Whole milk, not cream (and why that is not a concession)
//!
//! Cream is skimmed off milk that has stood in a shallow pan for a day or
//! two, and most butter since the Middle Ages was churned from it. **Whole
//! milk, left to sour a little, was churned too** -- in Ireland, in the
//! north of Scandinavia, on the steppe in a skin -- and that is what this
//! churn takes: the milk straight from the jug. It gives less butter for
//! the milk and takes longer to come, and both are in the numbers
//! ([`STROKES_A_MEASURE`], one butter for [`MEASURES_A_BUTTER`] milkings).
//!
//! Rejected: **a setting pan and a skimming gesture.** A pan to stand the
//! milk in, a day to wait, a click to skim, and then the churn: three steps
//! that each have exactly one right answer, which is the chore this file
//! is meant not to be. Whole-milk churning is the real practice that leaves
//! the decision (cheese or butter) and drops the bookkeeping.
//!
//! Rejected too: **the warmth of the milk.** Butter comes best at about
//! fifteen degrees -- a cold dairy takes an hour and a hot one gives a
//! grease that will not gather. It would be a real reason to churn in the
//! morning, and a reason no player could see from the churn; the strokes
//! are the same in every weather for now.
//!
//! ## What a use at the churn does
//!
//! [`gesture`], pure, from the block, the hand and the crouch:
//!
//! * **milk in**: a bowl of milk is one measure, a jug pours as many of its
//!   milkings as there is room for -- up to [`HOLDS`];
//! * **the dasher**: the use button held with an empty hand works it, one
//!   stroke every [`STROKE_SECONDS`], and [`STROKES_A_MEASURE`] strokes a
//!   measure bring the butter;
//! * **the butter out**: an empty hand at a churn where it has come lifts
//!   every lump out at once, and leaves the buttermilk;
//! * **the buttermilk out**: an empty bowl dips a bowlful; crouched, an
//!   empty hand tips it all out. Milk not yet churned is dipped back the
//!   same way -- a player who poured the wrong jug is not stuck with it.
//!
//! ## Where the state lives
//!
//! The mortar's way (`mortar`): **the id holds everything that has to
//! last** -- an empty churn is `BLOCK_CHURN` (the item, and the block it is
//! put down as), a churn with something in it is `BLOCK_CHURN_FULL`, whose
//! variant's low two bits are the measures less one and whose wood bits say
//! what the measures are ([`Stage`]: milk, butter come, buttermilk). The
//! strokes between are the server's, in memory (`logic::mortars`, the
//! same table the pestles are counted in), and sent on each stroke
//! (`ServerMessage::Pounded`). A restart forgets at most half a minute of
//! churning; the milk is in the block.

use crate::notice::Notice;
use crate::types::{
    block_kind, BlockId, BLOCK_BOWL, BLOCK_BOWL_MILK, BLOCK_JUG_MILK, KIND_MASK, VARIANT_SHIFT, WOOD_LOW_SHIFT,
};

/// **The churn, empty**: a staved tub as high as a knee, its dasher
/// standing in it. The item, and the block it is put down as.
///
/// Ids 990 to 996 are the three contraptions' (`churn`, `spit`,
/// `grindstone`): a run nobody was filling, at the top of the game's own
/// kinds under the mods' 1008, away from the ranges handed to the branches
/// beside this one (870-899 combat, 900-959 the seals, the cheese and the
/// mortar).
pub const BLOCK_CHURN: BlockId = 990;
/// **A churn with something in it** (see the module note for the bits).
/// Never an item: broken, it gives the empty churn back and the milk runs
/// into the ground.
pub const BLOCK_CHURN_FULL: BlockId = 991;
/// **Butter**: the milk's fat gathered by the dasher, washed and pressed
/// into a pat. The richest thing a flock gives (`food::nutrition`), and it
/// keeps a few days in the warm and twice that in a cellar.
pub const BLOCK_BUTTER: BlockId = 992;
/// **A bowl of buttermilk**: what is left round the butter, thin and sour.
/// Drunk as milk is, for less, and it goes off as milk does.
pub const BLOCK_BOWL_BUTTERMILK: BlockId = 993;

/// How many milkings one churn holds.
///
/// **Four**, the two bits there are, and a jug's worth (`dairy::JUG_MILKINGS`):
/// a ewe's week at the pen is one churning.
pub const HOLDS: u8 = 4;

/// How many milkings make one pat of butter.
///
/// **Two.** A ewe's milk is about seven parts in a hundred fat; a litre of
/// it, churned whole, gives a pat the size of a palm and a litre of
/// buttermilk. One milking alone still gives a pat ([`butter_from`] rounds
/// up), smaller than it should be -- the concession that keeps a single bowl
/// worth pouring.
pub const MEASURES_A_BUTTER: u8 = 2;

/// Strokes of the dasher a milking wants before the butter comes.
///
/// **Ten**: a full churn is forty strokes, half a minute at the arm's
/// rhythm. Whole milk churns slower than cream (see the module note), and a
/// real churning is most of an hour; half a minute is the cost a player
/// feels without it being a chore.
pub const STROKES_A_MEASURE: u32 = 10;

/// The arm's rhythm on the dasher: down and up once this often while the
/// button is held. **The pestle's** (`mortar::STROKE_SECONDS`), because
/// the hands send both on the one clock (`Hand::pound`) and the server
/// counts both against the one floor (`mortar::STROKE_FLOOR_SECONDS`).
pub const STROKE_SECONDS: f32 = crate::mortar::STROKE_SECONDS;

/// What the measures in a full churn are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    /// Milk, being churned.
    Milk,
    /// The butter has come: lumps of it floating in the buttermilk.
    Come,
    /// The butter has been lifted out; buttermilk is left.
    Buttermilk,
}

impl Stage {
    fn bits(self) -> BlockId {
        match self {
            Stage::Milk => 0,
            Stage::Come => 1,
            Stage::Buttermilk => 2,
        }
    }
}

const STAGE_MASK: BlockId = 0b11 << WOOD_LOW_SHIFT;
const COUNT_MASK: BlockId = 0b11 << VARIANT_SHIFT;

/// What is in a churn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Contents {
    pub stage: Stage,
    /// Milkings' measure, 1 to [`HOLDS`].
    pub measures: u8,
}

impl Contents {
    /// The strokes it takes to bring the butter.
    pub fn strokes_needed(self) -> u32 {
        STROKES_A_MEASURE * u32::from(self.measures)
    }
}

/// Is this a churn, empty or not?
#[inline]
pub fn is_churn(id: BlockId) -> bool {
    matches!(block_kind(id), BLOCK_CHURN | BLOCK_CHURN_FULL)
}

/// The full churn holding `contents`; the empty one for no measures.
pub fn full(contents: Contents) -> BlockId {
    if contents.measures == 0 {
        return BLOCK_CHURN;
    }
    let count = BlockId::from(contents.measures.clamp(1, HOLDS) - 1) << VARIANT_SHIFT;
    BLOCK_CHURN_FULL | (contents.stage.bits() << WOOD_LOW_SHIFT) | count
}

/// What is in this churn; `None` for an empty one or anything else.
pub fn contents(id: BlockId) -> Option<Contents> {
    if block_kind(id) != BLOCK_CHURN_FULL {
        return None;
    }
    let stage = match (id & STAGE_MASK) >> WOOD_LOW_SHIFT {
        0 => Stage::Milk,
        1 => Stage::Come,
        _ => Stage::Buttermilk,
    };
    Some(Contents { stage, measures: ((id & COUNT_MASK) >> VARIANT_SHIFT) as u8 + 1 })
}

/// Is this an id the game could have written? The empty churn carries no
/// bits; a full one only the stage (three of its four values) and the
/// count.
pub fn is_valid(id: BlockId) -> bool {
    match block_kind(id) {
        BLOCK_CHURN => id == BLOCK_CHURN,
        BLOCK_CHURN_FULL => {
            let rest = id & !KIND_MASK & !STAGE_MASK & !COUNT_MASK;
            rest == 0 && (id & STAGE_MASK) >> WOOD_LOW_SHIFT != 3
        }
        _ => false,
    }
}

/// Pats of butter `measures` milkings give: one for every
/// [`MEASURES_A_BUTTER`], rounded up.
pub fn butter_from(measures: u8) -> u32 {
    u32::from(measures).div_ceil(u32::from(MEASURES_A_BUTTER))
}

/// The churn once its last stroke has gone home: the butter has come.
pub fn come(block: BlockId) -> BlockId {
    match contents(block) {
        Some(c) if c.stage == Stage::Milk => full(Contents { stage: Stage::Come, ..c }),
        _ => block,
    }
}

/// What happens to the thing in the hand. The dairy's own
/// (`dairy::Hand`), because the server already knows how to do each.
pub use crate::dairy::Hand;

/// What a use at a churn does. See [`gesture`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gesture {
    /// The churn becomes this and the hand does as it says.
    Pour { churn: BlockId, hand: Hand },
    /// The empty hand is on the dasher: one stroke.
    Stroke,
    /// The butter comes out into the pack -- `pats` of it -- and the churn
    /// becomes this (the buttermilk).
    Lift { churn: BlockId, pats: u32 },
    /// Nothing happens, and the player is told why.
    Refused(Notice),
    /// Nothing happens, and there is nothing to say.
    Nothing,
}

/// **A use at the churn**, from the block, what is in the hand (`None` for
/// a bare one) and whether the player is crouched. See the module note for
/// the table; every refusal here is said, because a click that does nothing
/// at a tub of milk reads as a churn that does not work.
pub fn gesture(block: BlockId, held: Option<BlockId>, crouching: bool) -> Gesture {
    if !is_churn(block) {
        return Gesture::Nothing;
    }
    let inside = contents(block);
    let measures = inside.map_or(0, |c| c.measures);
    let stage = inside.map(|c| c.stage);
    let held_kind = held.map(block_kind);
    match (stage, held_kind) {
        // ---- milk in ----
        (None | Some(Stage::Milk), Some(BLOCK_BOWL_MILK)) => {
            if measures >= HOLDS {
                Gesture::Refused(Notice::ChurnFull)
            } else {
                Gesture::Pour {
                    churn: full(Contents { stage: Stage::Milk, measures: measures + 1 }),
                    hand: Hand::Becomes(BLOCK_BOWL),
                }
            }
        }
        (None | Some(Stage::Milk), Some(BLOCK_JUG_MILK)) => {
            let room = HOLDS - measures;
            if room == 0 {
                return Gesture::Refused(Notice::ChurnFull);
            }
            let have = crate::dairy::milk_in_jug(held.unwrap_or(BLOCK_JUG_MILK));
            let poured = have.min(room);
            Gesture::Pour {
                churn: full(Contents { stage: Stage::Milk, measures: measures + poured }),
                hand: Hand::Becomes(crate::dairy::jug_of_milk(have - poured)),
            }
        }
        (Some(Stage::Come | Stage::Buttermilk), Some(BLOCK_BOWL_MILK | BLOCK_JUG_MILK)) => {
            Gesture::Refused(Notice::ChurnEmptyItFirst)
        }
        // ---- the dasher, and the butter out ----
        (Some(Stage::Milk), None) if !crouching => Gesture::Stroke,
        (Some(Stage::Come), None) => {
            Gesture::Lift { churn: full(Contents { stage: Stage::Buttermilk, measures }), pats: butter_from(measures) }
        }
        // ---- a bowl dips, and a crouch tips ----
        (Some(Stage::Milk), Some(BLOCK_BOWL)) => Gesture::Pour {
            churn: full(Contents { stage: Stage::Milk, measures: measures - 1 }),
            hand: Hand::Becomes(BLOCK_BOWL_MILK),
        },
        (Some(Stage::Buttermilk), Some(BLOCK_BOWL)) => Gesture::Pour {
            churn: full(Contents { stage: Stage::Buttermilk, measures: measures - 1 }),
            hand: Hand::Becomes(BLOCK_BOWL_BUTTERMILK),
        },
        (Some(Stage::Come), Some(BLOCK_BOWL)) => Gesture::Refused(Notice::ChurnLiftButterFirst),
        (Some(Stage::Milk | Stage::Buttermilk), None) if crouching => {
            Gesture::Pour { churn: BLOCK_CHURN, hand: Hand::Kept }
        }
        (Some(Stage::Buttermilk), None) => Gesture::Refused(Notice::ChurnDipOrTip),
        (None, None) => Gesture::Nothing,
        _ => Gesture::Refused(Notice::ChurnWillNotTake),
    }
}

/// Is a held use at this churn the dasher -- an empty hand, standing, at a
/// churn of milk? What the hands ask before they keep sending strokes
/// (`frame::hands`), and what the glass asks before it offers WORK.
pub fn works_by_holding(block: BlockId, held: Option<BlockId>, crouching: bool) -> bool {
    held.is_none() && !crouching && contents(block).is_some_and(|c| c.stage == Stage::Milk)
}

#[cfg(test)]
#[path = "churn_tests.rs"]
mod tests;
