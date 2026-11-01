//! What an open fire looks like: the rock its ring was built of, what is
//! lying in the ring, and how big the flame over it is.
//!
//! ## What the player asked for
//!
//! > «Модель костра: камни вокруг. Текстура камней по материалу, из которого
//! > крафтили. Содержимое показывает состояние: горит, тлеет, прогорело.»
//!
//! > «Варианты анимации огня: высокий, обычный и растопка (маленький), в
//! > зависимости от того, сколько топлива / какой это огонь.»
//!
//! A campfire was a slab a quarter of a block tall with one picture on top:
//! the same grey stones whatever they had been knapped from, the same flame
//! over two minutes of kindling and over a fire stacked with logs, and a
//! fire that had burnt out was drawn exactly as one laid and never lit. So a
//! player looking at a camp could not read any of the three things a fire
//! is looked at for -- is it going, how long has it got, and is anything
//! left in it.
//!
//! ## Why all of it is on the block
//!
//! The client knows a fire only as a block. It has no list of fires and no
//! fuel figures (`logic::fire` on the server keeps those, and says why
//! they are not in the id: a fuel level in the id is a block update every
//! time it ticks). So what is drawn has to be on the block, and the
//! question is only how coarsely. **Coarsely, on purpose**: four states of
//! a lit fire and two of a cold one, which change a handful of times in a
//! fire's life -- when it catches, when it is stacked high, when it runs
//! low, when it goes out -- rather than every second. The server writes
//! one only where the block disagrees with the fire (`with_flame`), as it
//! already did for the smoke of green wood.
//!
//! ## The bits
//!
//! A campfire has no front and no axis, so its whole variant field and the
//! three bits furniture keeps its wood in are free:
//!
//! * **the variant's low two bits are the state** ([`STATE_MASK`]). Lit:
//!   steady, smouldering, kindling, roaring ([`Flame`]). Cold: laid, or
//!   burnt out ([`BURNT`]). Nought is the steady fire and the laid one --
//!   what every campfire already in a save is -- and one is the smoulder
//!   the server has written on green-wood fires since before this file
//!   (`wildfire::SMOULDERING`), so no save and no packet changes meaning.
//! * **the variant's third bit and the wood's three are the rock**
//!   ([`campfire_rock`]), an index into `ground::ROCKS` -- fifteen rocks,
//!   sixteen values, and nought the common stone every old ring is.
//!
//! A fire pit is a campfire without the ring (`types::BLOCK_FIREPIT`): it
//! carries the flame and nothing else.

use crate::types::{
    block_kind, BlockId, BLOCK_CAIRN, BLOCK_CAMPFIRE, BLOCK_CAMPFIRE_LIT, BLOCK_FIREPIT_LIT, VARIANT_SHIFT,
    WOOD_HIGH_BIT, WOOD_LOW_SHIFT,
};

/// The state field: the variant's low two bits. See the module note.
pub const STATE_MASK: BlockId = 0b11 << VARIANT_SHIFT;

/// On a cold campfire, **it has burnt out**: ash and the last black ends of
/// the wood in the ring, where a laid fire has its sticks. What the server
/// leaves when a fire's fuel runs out (`types::burnt_out`); struck again it
/// is lit as any laid fire is, on what the ring still holds.
pub const BURNT: BlockId = 1 << VARIANT_SHIFT;

/// The variant's third bit: the rock's third bit. See [`campfire_rock`].
const ROCK_THIRD: BlockId = 1 << (VARIANT_SHIFT + 2);

/// Every bit a campfire's rock is in.
pub const ROCK_MASK: BlockId = (0b11 << WOOD_LOW_SHIFT) | ROCK_THIRD | WOOD_HIGH_BIT;

/// How big the flame over a lit open fire is.
///
/// Four, and each is a thing a player is told by it: how much longer the
/// fire has, and whether it is worth putting a pot on yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flame {
    /// Burning well on what it has: the flame a campfire always had.
    Steady,
    /// Green or wet wood, more smoke than fire (`hearth::burns_green`): a
    /// low, sullen flame under a thick plume.
    Smouldering,
    /// **Small**: just struck and not yet up to heat, or down to its last
    /// minute of fuel. The same small flame for both, because both say the
    /// same thing -- this fire is not cooking anything much right now.
    Kindling,
    /// **Tall**: stacked with wood -- more than a laid fire and two logs --
    /// and at its heat.
    Roaring,
}

impl Flame {
    const ALL: [Flame; 4] = [Flame::Steady, Flame::Smouldering, Flame::Kindling, Flame::Roaring];

    fn code(self) -> BlockId {
        match self {
            Flame::Steady => 0,
            Flame::Smouldering => 1,
            Flame::Kindling => 2,
            Flame::Roaring => 3,
        }
    }

    /// How hot the air over it is, as a share of the tallest: what the heat
    /// haze over a fire is scaled by (`engine::haze` on the client). A small
    /// flame shimmers a little, a stacked fire the most.
    pub fn heat(self) -> f32 {
        match self {
            Flame::Kindling => 0.35,
            Flame::Smouldering => 0.3,
            Flame::Steady => 0.65,
            Flame::Roaring => 1.0,
        }
    }
}

/// Fuel under which a fire is down to a small flame, in seconds: its last
/// stick's worth (`hearth::fuel_seconds`, twenty-five) and a little more.
pub const LOW_FUEL_SECONDS: f32 = 40.0;

/// Heat under which a fire is still catching, in degrees. A struck fire
/// climbs at thirty a second (`logic::fire::RISE_PER_SECOND`), so this is
/// its first dozen seconds -- and it is about where a pot starts to do
/// anything (`hearth::COOKING_C` is two hundred).
pub const CATCHING_C: f32 = 350.0;

/// Fuel over which a fire roars, in seconds: a laid fire (four minutes) and
/// two logs on it (three minutes each) is past it, a laid fire alone or
/// with one log is not.
pub const STACKED_FUEL_SECONDS: f32 = 600.0;

/// ...and the heat it has to be at as well: a fire stacked high a moment
/// ago is not roaring yet.
pub const ROARING_C: f32 = 600.0;

/// The flame a fire burning `fuel_seconds` more of fuel at `degrees` shows,
/// `smouldering` when what is in it is green or wet.
///
/// Green wood first: it is what the plume says, and a smoky fire with a tall
/// clean flame over it would be two answers to one question.
pub fn flame_for(fuel_seconds: f32, degrees: f32, smouldering: bool) -> Flame {
    if smouldering {
        Flame::Smouldering
    } else if fuel_seconds < LOW_FUEL_SECONDS || degrees < CATCHING_C {
        Flame::Kindling
    } else if fuel_seconds >= STACKED_FUEL_SECONDS && degrees >= ROARING_C {
        Flame::Roaring
    } else {
        Flame::Steady
    }
}

/// Is this an open fire whose flame the state field says -- a lit campfire
/// or fire pit?
#[inline]
pub fn shows_flame(block: BlockId) -> bool {
    matches!(block_kind(block), BLOCK_CAMPFIRE_LIT | BLOCK_FIREPIT_LIT)
}

/// The flame over a lit open fire, or `None` for anything else.
#[inline]
pub fn flame_of(block: BlockId) -> Option<Flame> {
    shows_flame(block).then(|| Flame::ALL[((block & STATE_MASK) >> VARIANT_SHIFT) as usize])
}

/// `block` showing `flame`, its rock kept; anything that is not a lit open
/// fire handed back as it is.
#[inline]
pub fn with_flame(block: BlockId, flame: Flame) -> BlockId {
    if !shows_flame(block) {
        return block;
    }
    (block & !STATE_MASK) | (flame.code() << VARIANT_SHIFT)
}

/// Is this a ring of stones -- a campfire, lit or not? A fire pit has none.
#[inline]
pub fn has_ring(block: BlockId) -> bool {
    matches!(block_kind(block), BLOCK_CAMPFIRE | BLOCK_CAMPFIRE_LIT)
}

/// **Does this block carry a rock in [`ROCK_MASK`]?** A campfire's ring, and
/// a cairn (`types::BLOCK_CAIRN`), which is piled of the pebbles of one rock
/// and wears it ("сделай из разных пород"): the same four bits, read and
/// written by [`campfire_rock`] and [`in_rock`], so the two heaps of stones
/// cannot come to disagree about which number is which rock. A cairn has no
/// fire, so its state field stays nought.
#[inline]
pub fn carries_rock(block: BlockId) -> bool {
    has_ring(block) || block_kind(block) == BLOCK_CAIRN
}

/// Has this cold campfire burnt out (`BURNT`)?
#[inline]
pub fn is_burnt(block: BlockId) -> bool {
    block_kind(block) == BLOCK_CAMPFIRE && block & STATE_MASK == BURNT
}

/// The rock a campfire's ring is built of -- or a cairn's stones
/// ([`carries_rock`]) -- as an index into `ground::ROCKS`: nought, the
/// common stone, for every ring and cairn from before they had a rock and
/// for anything that carries none.
#[inline]
pub fn campfire_rock(block: BlockId) -> usize {
    if !carries_rock(block) {
        return 0;
    }
    let low = (block >> WOOD_LOW_SHIFT) & 0b11;
    let third = BlockId::from(block & ROCK_THIRD != 0);
    let fourth = BlockId::from(block & WOOD_HIGH_BIT != 0);
    usize::from(low | (third << 2) | (fourth << 3))
}

/// The same campfire with its ring of `rock` (an index into
/// `ground::ROCKS`), or the same cairn of it. Anything that carries no rock
/// ([`carries_rock`]), or a rock past the table, comes back as it was.
#[inline]
pub fn in_rock(block: BlockId, rock: usize) -> BlockId {
    if !carries_rock(block) || rock >= crate::ground::ROCKS.len() {
        return block;
    }
    let rock = rock as BlockId;
    let third = if rock & 0b100 != 0 { ROCK_THIRD } else { 0 };
    let fourth = if rock & 0b1000 != 0 { WOOD_HIGH_BIT } else { 0 };
    (block & !ROCK_MASK) | ((rock & 0b11) << WOOD_LOW_SHIFT) | third | fourth
}

/// Is `block` a campfire whose every bit means something: a rock in the
/// table, and on a cold one no state but laid or burnt? What
/// `types::is_known_block` asks of a campfire, since the server writes these
/// into the world and a client is free to invent one.
pub fn is_valid(block: BlockId) -> bool {
    if !has_ring(block) {
        return false;
    }
    let rock = campfire_rock(block);
    let state = block & STATE_MASK;
    rock < crate::ground::ROCKS.len() && (block_kind(block) == BLOCK_CAMPFIRE_LIT || state == 0 || state == BURNT)
}

/// **What a campfire is made of when it comes back into a hand**: the
/// fire's state taken off and its rock kept. A burnt-out ring picked up is
/// a ring; a lit one is not picked up at all (`blocks`).
#[inline]
pub fn as_carried(block: BlockId) -> BlockId {
    if !has_ring(block) {
        return block;
    }
    in_rock(BLOCK_CAMPFIRE, campfire_rock(block))
}

#[cfg(test)]
#[path = "campfire_tests.rs"]
mod tests;
