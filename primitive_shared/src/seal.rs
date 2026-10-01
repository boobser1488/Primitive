//! A jug stopped with wax, resin or clay: what a seal keeps, what breaks
//! it, and what it costs.
//!
//! ## The decision
//!
//! A jug was a measure of something with a hole in the top. What went in
//! was as exposed as what stayed in the pack: water that sat in the sun
//! went with the sun, a fall that knocked the wind out of a player knocked
//! the jug over too, a swim wet the flour in it, and the berries in it went
//! off on the berry's clock. A seal is what changes that, and it is paid
//! for in the three things a camp already wants for something else:
//!
//! * **wax**, which is the torch's wad and the hive it cost;
//! * **resin**, which is the standing torch and its re-wadding;
//! * **clay**, which is every pot, brick and daub there is.
//!
//! So the question a seal asks is the winter's and the road's: what is
//! worth a lump of wax that would otherwise be light? A jug of salted meat
//! for the far end of a walk, the water for a desert crossing, the flour
//! that has to cross a river -- and the seal is spent the moment the jug is
//! opened, so it is a plan for one journey or one season, not a property
//! the jug has for ever.
//!
//! ## The three seals are not one seal three ways
//!
//! If they were, clay would win (it is everywhere and costs a walk to a
//! riverbank) and the wax and the resin would never be spent on it -- the
//! "one correct answer" this game refuses. Each fails where the material
//! does:
//!
//! * **Clay softens in water** ([`Seal::holds_in_water`]). A plug of clay is
//!   mud the moment a river or a downpour reaches it: a clay-sealed jug
//!   carried by a swimmer, or left set down in the rain, is an open jug
//!   from then on. At home, under a roof, in a cache, it is as good as
//!   anything.
//! * **Wax softens in heat** ([`WAX_SOFTENS_C`]). A wax seal in a pack under
//!   the desert's noon, or in a chest by the hearth, runs, and the jug is
//!   open. In the north, and in the ground, it is the cleanest seal there is.
//! * **Resin holds through both.** It is the best and the dearest: it is
//!   the torch the night wanted.
//!
//! Rejected: **one seal, any of the three materials.** Simpler, and a
//! choice with a dominant answer -- see above. Rejected: **a seal that
//! wears out on a timer.** A number nobody can see counting down on a jug
//! would be a chore; a seal that fails *because of where it was* is a thing
//! a player can see coming and answer by choosing the material.
//!
//! ## What a seal does
//!
//! On the server, through the passes that already walk every pack, chest
//! and drop (`primitive_server`'s `logic::rot` and `logic::climate`):
//!
//! * **Food inside goes off at a quarter of its pace** ([`SEALED_SLOWS`]).
//!   Not "never": a jug of salted meat is still salted meat, and a larder
//!   that stopped time would leave the salt, the rack and the cellar nothing
//!   to buy. A quarter, on top of what those already buy, is a winter's
//!   jug -- and a sealed jug in a cellar is an eighth.
//! * **What is inside does not get wet.** A swim soaks what is in an open
//!   jug that can get wet -- flour, grain -- as it soaks the pack
//!   (`wet::gets_wet`). Sealed, it arrives dry.
//! * **Water and mead do not evaporate and do not spill.** An open jug in
//!   the heat ([`EVAPORATES_ABOVE_C`]) is dry after a day of it
//!   ([`EVAPORATES_IN_STEPS`]); thrown out of the pack, or carried through
//!   a fall that hurts, it tips out where it lands. Sealed, none of the
//!   three.
//!
//! ## Where the seal lives
//!
//! **A sealed jug is its own kind** ([`BLOCK_JUG_SEALED`],
//! [`BLOCK_JUG_WATER_SEALED`], [`BLOCK_JUG_MEAD_SEALED`]), with the jug it
//! was kept whole inside it: the variant field still says which water and
//! whether it is an eggshell, the wear word still holds the goods and the
//! maker's grade, and the seal is the two spare bits a wood uses on
//! furniture (`types::WOOD_LOW_SHIFT`).
//!
//! The other reading was **the jug's own kind with the seal bits on it**,
//! and it was the first one written down: no new kinds, and every jug path
//! keeps working. That is exactly the problem. Every path that drinks,
//! pours, fills, empties, sets down or cooks with a jug asks
//! `block_kind(id) == BLOCK_JUG_WATER`, and every one of them would have
//! opened a sealed jug without breaking the seal -- the guard would have
//! had to be added in forty places and remembered in the forty-first. A
//! kind of its own is refused by all of them for free: a sealed jug of
//! water is not a jug of water to anything but this module, and the one
//! way back to being one is [`opened`], which is the seal breaking.
//!
//! Must is not sealed. It is still working, and a jug of working must
//! stopped tight is a jug that bursts its seal -- so the gesture refuses it
//! ([`Refusal::StillWorking`]), and the player who wants mead for the winter
//! waits a day and seals the mead.
//!
//! Rejected: **a seal on the bowl** (the stew, the milk). A bowl is an open
//! dish served from, not a vessel with a neck; and both are the meal of the
//! day, which is the whole of what they are for. Rejected: **a seal on the
//! barrel.** A barrel is a block standing where it is filled, and its level
//! spends its variant; a lid on a cask is carpentry, not a seal, and a
//! barrel of grain already keeps for ever.

use crate::inventory::{jug_contents, Stack};
use crate::types::{
    block_kind, BlockId, BLOCK_BEESWAX, BLOCK_CLAY, BLOCK_JUG, BLOCK_JUG_MEAD, BLOCK_JUG_MUST,
    BLOCK_JUG_WATER, BLOCK_RESIN, JUG_SHELL, VARIANT_MASK, WOOD_HIGH_BIT, WOOD_LOW_SHIFT,
};

// **Ids 900..=902, out of the twenty (900..=919) held for this work**, for
// the reason the wild newcomers took 840..=869: two other branches add
// blocks at the same time (920..=939, 940..=959), and each was given a room
// of its own so nobody reaches for the same gap. Three and not more: the
// cache in the ground is not a block at all (see `cache`), and a sealed
// jug of must is refused rather than drawn.

/// **A jug of goods, stopped** -- grain, flour, berries, the larder. The
/// wear word is the open jug's (`inventory::jug_contents`), unchanged.
pub const BLOCK_JUG_SEALED: BlockId = 900;
/// **A jug of water, stopped.** The variant is the open jug's: which water,
/// and whether it is an eggshell (`types::jug_of`, `types::JUG_SHELL`).
pub const BLOCK_JUG_WATER_SEALED: BlockId = 901;
/// **A jug of mead, stopped.**
pub const BLOCK_JUG_MEAD_SEALED: BlockId = 902;

/// Where the seal is written: the two bits a wood takes on furniture
/// (`types::WOOD_LOW_SHIFT`), which no jug has a use for.
pub const SEAL_SHIFT: u32 = WOOD_LOW_SHIFT;
/// The seal's two bits.
pub const SEAL_MASK: BlockId = 0b11 << SEAL_SHIFT;

/// **A sealed stack ages on one of the world's steps in four** -- see the
/// module note for why a quarter and not never.
///
/// A divisor of the step number, the cellar's way (`logic::rot::Keeping`
/// on the server), not "skip three steps in four": the larder ages on every
/// fourth, twenty-fourth or seventy-second step, and skipping would slow
/// the fresh food and leave the salted exactly where it was.
pub const SEALED_SLOWS: u64 = 4;

/// At or above this, in the degrees `body` measures in, **a wax seal
/// runs**: the desert's noon, the cell beside a hearth.
///
/// Thirty-five, well under the sixty-odd at which beeswax actually melts --
/// and that is deliberate rather than careless. What fails first is not
/// the wax but its grip on the rim: warm wax goes soft, slumps and lets go
/// of fired clay long before it is a liquid, and a seal is only its grip.
/// Thirty-five is a temperature a player meets in this world (the desert's
/// afternoon, the warmth of a fire in a small room) and can avoid by
/// choosing where the jug sits, which is the decision.
pub const WAX_SOFTENS_C: f32 = 35.0;

/// At or above this an **open** jug of water or mead loses it to the air.
/// Thirty: a hot country's day, not a summer's in the meadow.
pub const EVAPORATES_ABOVE_C: f32 = 30.0;

/// **How many of the rot clock's steps in that heat empty an open jug**:
/// four, a day. Long enough that water carried for today is water drunk
/// today; short enough that the second day of a desert crossing is the
/// sealed jug's.
///
/// Counted in the jug's own wear word, in the byte a jug of goods spends on
/// its count (`inventory::jug_contents`) -- a full jug has no count, and the
/// low half stays air, so nothing that reads a jug's goods can mistake the
/// steps for grain. A load from disk clears it (`Inventory::sanitize`),
/// which loses at most a day of evaporation in the player's favour, and a
/// new field on `Stack` for one byte was the cost `inventory` already
/// refused for a jug's contents.
pub const EVAPORATES_IN_STEPS: u32 = 4;

const STEPS_SHIFT: u32 = 16;
const STEPS_MASK: u32 = 0xFF << STEPS_SHIFT;

/// What a jug is stopped with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Seal {
    Wax,
    Resin,
    Clay,
}

impl Seal {
    pub const ALL: [Seal; 3] = [Seal::Wax, Seal::Resin, Seal::Clay];

    /// Its two bits. Zero is no seal, which no sealed kind may carry.
    fn code(self) -> BlockId {
        match self {
            Seal::Wax => 1,
            Seal::Resin => 2,
            Seal::Clay => 3,
        }
    }

    fn of_code(code: BlockId) -> Option<Seal> {
        match code {
            1 => Some(Seal::Wax),
            2 => Some(Seal::Resin),
            3 => Some(Seal::Clay),
            _ => None,
        }
    }

    /// The seal this lump makes, or `None` for anything that is not a
    /// sealant. One lump a jug.
    pub fn of_sealant(block: BlockId) -> Option<Seal> {
        // By kind, and dry or wet alike: neither wax, resin nor clay gets
        // wet (`wet::gets_wet`), and raw clay is wet already.
        match block_kind(block) {
            BLOCK_BEESWAX => Some(Seal::Wax),
            BLOCK_RESIN => Some(Seal::Resin),
            BLOCK_CLAY => Some(Seal::Clay),
            _ => None,
        }
    }

    /// The lump that makes it.
    pub fn sealant(self) -> BlockId {
        match self {
            Seal::Wax => BLOCK_BEESWAX,
            Seal::Resin => BLOCK_RESIN,
            Seal::Clay => BLOCK_CLAY,
        }
    }

    /// Does it hold when the river or the rain reaches it? Clay does not.
    pub fn holds_in_water(self) -> bool {
        self != Seal::Clay
    }

    /// Does it hold at `temperature_c`? Wax does not, from
    /// [`WAX_SOFTENS_C`].
    pub fn holds_at(self, temperature_c: f32) -> bool {
        self != Seal::Wax || !(temperature_c.is_finite() && temperature_c >= WAX_SOFTENS_C)
    }

    /// The word the tooltip puts after a sealed jug's name. Translated by
    /// the client (`ui::names`), as every condition is.
    pub fn label(self) -> &'static str {
        match self {
            Seal::Wax => "sealed with wax",
            Seal::Resin => "sealed with resin",
            Seal::Clay => "sealed with clay",
        }
    }

    /// The name the icon is filed under, `jug_sealed_<this>`.
    pub fn name(self) -> &'static str {
        match self {
            Seal::Wax => "wax",
            Seal::Resin => "resin",
            Seal::Clay => "clay",
        }
    }
}

/// Is this a sealed jug, of any kind?
#[inline]
pub fn is_sealed(id: BlockId) -> bool {
    is_sealed_kind(block_kind(id))
}

/// Is this kind one of the three sealed ones?
#[inline]
pub fn is_sealed_kind(kind: BlockId) -> bool {
    matches!(kind, BLOCK_JUG_SEALED | BLOCK_JUG_WATER_SEALED | BLOCK_JUG_MEAD_SEALED)
}

/// What this jug is stopped with, or `None` for anything not sealed.
#[inline]
pub fn seal_of(id: BlockId) -> Option<Seal> {
    if !is_sealed(id) {
        return None;
    }
    Seal::of_code((id & SEAL_MASK) >> SEAL_SHIFT)
}

/// Is this sealed jug an eggshell? Drawn as the egg with its plug in.
#[inline]
pub fn is_shell(id: BlockId) -> bool {
    is_sealed(id) && id & JUG_SHELL != 0
}

/// The open jug's kind this sealed kind was, and back.
fn open_kind(sealed: BlockId) -> Option<BlockId> {
    match sealed {
        BLOCK_JUG_SEALED => Some(BLOCK_JUG),
        BLOCK_JUG_WATER_SEALED => Some(BLOCK_JUG_WATER),
        BLOCK_JUG_MEAD_SEALED => Some(BLOCK_JUG_MEAD),
        _ => None,
    }
}

/// The jug this was before it was sealed: the seal broken, nothing else
/// changed. `None` for anything not sealed.
#[inline]
pub fn opened(id: BlockId) -> Option<BlockId> {
    let open = open_kind(block_kind(id))?;
    Some(open | (id & VARIANT_MASK))
}

/// Is this id a sealed jug as one can be: a seal in the bits, nothing in
/// the sixteenth, and a jug inside that is a jug. Asked by
/// `types::is_known_block`, because a sealed jug crosses the wire.
pub fn is_valid(id: BlockId) -> bool {
    id & WOOD_HIGH_BIT == 0
        && seal_of(id).is_some()
        && opened(id).is_some_and(crate::types::is_known_block)
}

/// Why a seal was not put on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// Not a jug, or a jug already sealed.
    NotAVessel,
    /// An empty jug: there is nothing to keep.
    Empty,
    /// A must, still working: a seal on it would burst.
    StillWorking,
}

/// The jug in `stack` stopped with `seal`, or why not.
///
/// **What is sealed is what is in the jug, so an empty one is refused**: a
/// stopped empty jug is a lump of wax spent on nothing, and a player who
/// did it by accident would have to break the seal to fill it. A jug of
/// goods keeps its wear word (the goods, and the maker's grade); a jug of
/// water or mead keeps its variant (which water, and whether it is a
/// shell) and its grade, and loses the hours of sun it had stood in -- a
/// seal starts the evaporation over, because there is none.
pub fn sealed_with(stack: &Stack, seal: Seal) -> Result<Stack, Refusal> {
    let kind = block_kind(stack.block);
    let variant = stack.block & VARIANT_MASK;
    let bits = seal.code() << SEAL_SHIFT;
    let quality = stack.damage & !crate::quality::WEAR_MASK;
    match kind {
        BLOCK_JUG => {
            if jug_contents(stack).is_none() {
                return Err(Refusal::Empty);
            }
            Ok(Stack::worn(BLOCK_JUG_SEALED | variant | bits, stack.count, stack.damage))
        }
        BLOCK_JUG_WATER => Ok(Stack::worn(BLOCK_JUG_WATER_SEALED | variant | bits, stack.count, quality)),
        BLOCK_JUG_MEAD => Ok(Stack::worn(BLOCK_JUG_MEAD_SEALED | variant | bits, stack.count, quality)),
        BLOCK_JUG_MUST => Err(Refusal::StillWorking),
        _ => Err(Refusal::NotAVessel),
    }
}

/// The jug in `stack` with its seal broken: the open jug it was, wear word
/// and all. `None` for anything not sealed. **The seal is spent** -- it is
/// a plug pushed in or prised off, and what comes off is crumbs.
pub fn broken_open(stack: &Stack) -> Option<Stack> {
    let open = opened(stack.block)?;
    Some(Stack::worn(open, stack.count, stack.damage))
}

/// What a sealed jug of goods holds, read as the open jug would read it.
pub fn sealed_contents(stack: &Stack) -> Option<(BlockId, u32)> {
    if block_kind(stack.block) != BLOCK_JUG_SEALED {
        return None;
    }
    jug_contents(&broken_open(stack)?)
}

/// What a jug of goods holds, open or sealed: the one question the rot, the
/// wet and the tooltip ask of either.
pub fn goods_inside(stack: &Stack) -> Option<(BlockId, u32)> {
    jug_contents(stack).or_else(|| sealed_contents(stack))
}

/// The same jug with its goods replaced by `goods` -- the same count, the
/// same grade, the same seal or none.
fn with_goods(stack: &Stack, goods: BlockId) -> Stack {
    let word = (stack.damage & !0xFFFF) | u32::from(goods);
    Stack::worn(stack.block, stack.count, word)
}

/// One step of the world's clock, number `step`, over the food inside a
/// jug: an open jug's at the food's own pace, a sealed jug's at a quarter
/// of it ([`SEALED_SLOWS`]). `None` when nothing changed, including for
/// everything that is not a jug of food.
///
/// The step handed in is the one the weather already made of the world's
/// -- the cellar's slowed step, or none in the frost -- so a sealed jug in
/// a cellar is slowed twice, which is the point of putting one there.
pub fn aged_inside(stack: &Stack, step: u64) -> Option<Stack> {
    let (goods, _) = goods_inside(stack)?;
    if !crate::food::is_perishable(goods) {
        return None;
    }
    let own = if is_sealed(stack.block) {
        if !step.is_multiple_of(SEALED_SLOWS) {
            return None;
        }
        step / SEALED_SLOWS
    } else {
        step
    };
    let next = crate::food::aged_on(goods, own);
    (next != goods).then(|| with_goods(stack, next))
}

/// Does anything inside this jug go off? Asked before a climate sample is
/// paid for, beside the slots' own `food::is_perishable`.
pub fn perishable_inside(stack: &Stack) -> bool {
    goods_inside(stack).is_some_and(|(goods, _)| crate::food::is_perishable(goods))
}

/// What a soaking does to what is in an **open** jug: anything inside that
/// gets wet is wet (`wet::gets_wet`). A sealed jug, and anything that does
/// not get wet, comes back `None`.
pub fn wetted_inside(stack: &Stack) -> Option<Stack> {
    let (goods, _) = jug_contents(stack)?;
    let wet = crate::wet::wetted(goods);
    (wet != goods).then(|| with_goods(stack, wet))
}

/// ...and what drying does to it: an open jug of wet flour by the fire is
/// dried with the pack. A sealed one keeps what it had -- wet sealed in is
/// wet until it is opened.
pub fn dried_inside(stack: &Stack) -> Option<Stack> {
    let (goods, _) = jug_contents(stack)?;
    let dry = crate::wet::dried(goods);
    (dry != goods).then(|| with_goods(stack, dry))
}

/// What the river or the rain does to this jug's seal: a clay one is mud
/// and the jug is open; wax and resin hold. `None` for those, and for
/// anything not sealed.
pub fn washed_open(stack: &Stack) -> Option<Stack> {
    (seal_of(stack.block) == Some(Seal::Clay)).then(|| broken_open(stack)).flatten()
}

/// Is there a jug stopped with clay in here? Asked before a swim soaks the
/// pack, so the player can be told the river took the seals.
pub fn clay_sealed_in(inventory: &crate::inventory::Inventory) -> bool {
    inventory.slots().iter().flatten().any(|stack| seal_of(stack.block) == Some(Seal::Clay))
}

/// Does the weather where this stack sits matter to it as a jug: a seal
/// the heat or the wet can open, or water and mead the heat can take?
/// Asked before a climate sample is paid for.
pub fn weathers(stack: &Stack) -> bool {
    is_sealed(stack.block) || matches!(block_kind(stack.block), BLOCK_JUG_WATER | BLOCK_JUG_MEAD)
}

/// Is this an **open** jug of something that runs -- water, mead, must --
/// which a fall or a throw tips out? A sealed jug is not.
#[inline]
pub fn spills(id: BlockId) -> bool {
    matches!(block_kind(id), BLOCK_JUG_WATER | BLOCK_JUG_MEAD | BLOCK_JUG_MUST)
}

/// The jug that is left when what ran out of it has run out: an empty jug
/// of the same clay or shell, with its grade and nothing else.
pub fn tipped_out(stack: &Stack) -> Stack {
    let shell = stack.block & JUG_SHELL;
    Stack::worn(BLOCK_JUG | shell, stack.count, stack.damage & !crate::quality::WEAR_MASK)
}

/// One step of the rot clock over an **open** jug of water or mead in air
/// at `temperature_c`: one more step of the heat counted in its wear word,
/// and after [`EVAPORATES_IN_STEPS`] of them an empty jug. Below the heat
/// the count stands where it was -- a jug carried from the desert into the
/// hills does not refill, and does not go on drying. `None` when nothing
/// changed, and for everything else.
pub fn evaporated(stack: &Stack, temperature_c: f32) -> Option<Stack> {
    if !matches!(block_kind(stack.block), BLOCK_JUG_WATER | BLOCK_JUG_MEAD) {
        return None;
    }
    if !(temperature_c.is_finite() && temperature_c >= EVAPORATES_ABOVE_C) {
        return None;
    }
    let steps = ((stack.damage & STEPS_MASK) >> STEPS_SHIFT) + 1;
    if steps >= EVAPORATES_IN_STEPS {
        return Some(tipped_out(stack));
    }
    let word = (stack.damage & !STEPS_MASK) | (steps << STEPS_SHIFT);
    Some(Stack::worn(stack.block, stack.count, word))
}

/// How many steps of heat an open jug of water has stood in, for the tests
/// and for nobody else.
pub fn hot_steps(stack: &Stack) -> u32 {
    (stack.damage & STEPS_MASK) >> STEPS_SHIFT
}

/// Does this seal give where the jug is now? `in_water`: the river or the
/// rain has reached it. Answers the open jug when it does, `None` when it
/// holds (and for anything not sealed).
pub fn given_way(stack: &Stack, temperature_c: f32, in_water: bool) -> Option<Stack> {
    let seal = seal_of(stack.block)?;
    let gives = (in_water && !seal.holds_in_water()) || !seal.holds_at(temperature_c);
    if gives {
        broken_open(stack)
    } else {
        None
    }
}

/// The tooltip's word for a sealed jug, in English, for the client to
/// translate.
pub fn label(id: BlockId) -> Option<&'static str> {
    seal_of(id).map(Seal::label)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::body::Water;
    use crate::inventory::filled_jug;
    use crate::types::{jug_of, jug_of_like, BLOCK_BERRIES, BLOCK_FLOUR, BLOCK_GRAIN, BLOCK_ROTTEN, BLOCK_SALTED_MEAT};

    #[test]
    fn a_seal_is_the_jug_kept_whole_and_breaking_it_gives_the_jug_back() {
        let grain = filled_jug(BLOCK_GRAIN, 12);
        for seal in Seal::ALL {
            let sealed = sealed_with(&grain, seal).expect("a jug of grain refused a seal");
            assert_eq!(block_kind(sealed.block), BLOCK_JUG_SEALED);
            assert_eq!(seal_of(sealed.block), Some(seal));
            assert_eq!(sealed_contents(&sealed), Some((BLOCK_GRAIN, 12)), "the grain was lost under the {seal:?}");
            assert!(crate::types::is_known_block(sealed.block), "a jug sealed with {seal:?} is an id nobody knows");
            assert_eq!(broken_open(&sealed), Some(grain), "breaking the {seal:?} did not give the jug back");
        }
        let shell = Stack::new(jug_of_like(Water::Salt, BLOCK_JUG | JUG_SHELL), 1);
        let sealed = sealed_with(&shell, Seal::Wax).unwrap();
        assert!(is_shell(sealed.block), "an eggshell sealed stopped being one");
        assert_eq!(broken_open(&sealed).map(|s| s.block), Some(shell.block), "the sea in the shell became another water");
    }

    #[test]
    fn an_empty_jug_and_a_working_must_are_not_sealed() {
        assert_eq!(sealed_with(&Stack::new(BLOCK_JUG, 1), Seal::Clay), Err(Refusal::Empty));
        assert_eq!(sealed_with(&Stack::new(BLOCK_JUG_MUST, 1), Seal::Resin), Err(Refusal::StillWorking));
        assert_eq!(sealed_with(&Stack::new(BLOCK_GRAIN, 4), Seal::Wax), Err(Refusal::NotAVessel));
        let sealed = sealed_with(&Stack::new(jug_of(Water::Fresh), 1), Seal::Wax).unwrap();
        assert_eq!(sealed_with(&sealed, Seal::Clay), Err(Refusal::NotAVessel), "a seal went on over a seal");
    }

    #[test]
    fn a_sealed_jug_is_no_jug_to_anything_that_drinks_pours_or_fills() {
        // The whole argument for a kind of its own: every jug path asks
        // these, and a sealed jug must answer no to all of them.
        for open in [Stack::new(jug_of(Water::Fresh), 1), filled_jug(BLOCK_GRAIN, 3), Stack::new(BLOCK_JUG_MEAD, 1)] {
            let sealed = sealed_with(&open, Seal::Resin).unwrap();
            assert!(!crate::types::is_vessel(sealed.block), "{} drinks as a vessel", sealed.block);
            assert!(crate::types::filled_vessel(sealed.block).is_none());
            assert!(crate::types::emptied_vessel(sealed.block).is_none());
            assert!(!crate::types::opens_as_vessel(sealed.block));
            assert!(jug_contents(&sealed).is_none(), "a sealed jug's goods can be poured out");
            assert!(!spills(sealed.block), "a sealed jug tips out");
        }
    }

    #[test]
    fn sealed_food_goes_off_at_a_quarter_of_the_open_jugs_pace() {
        let open = filled_jug(BLOCK_BERRIES, 10);
        let sealed = sealed_with(&open, Seal::Wax).unwrap();
        let (mut a, mut b) = (open, sealed);
        let (mut open_rotted, mut sealed_rotted) = (None, None);
        for step in 1..=200u64 {
            if let Some(next) = aged_inside(&a, step) {
                a = next;
            }
            if let Some(next) = aged_inside(&b, step) {
                b = next;
            }
            if open_rotted.is_none() && goods_inside(&a).is_some_and(|(g, _)| g == BLOCK_ROTTEN) {
                open_rotted = Some(step);
            }
            if sealed_rotted.is_none() && goods_inside(&b).is_some_and(|(g, _)| g == BLOCK_ROTTEN) {
                sealed_rotted = Some(step);
            }
        }
        let (open_rotted, sealed_rotted) = (open_rotted.expect("open berries never rotted"), sealed_rotted.expect("sealed berries never rotted"));
        assert!(
            sealed_rotted >= open_rotted * 4 - 4,
            "sealed berries rotted at step {sealed_rotted}, open at {open_rotted}: not a quarter of the pace"
        );
        assert_eq!(seal_of(b.block), Some(Seal::Wax), "the seal came off with age");
        // The larder keeps its own ladder under a seal too.
        let salted = sealed_with(&filled_jug(BLOCK_SALTED_MEAT, 4), Seal::Clay).unwrap();
        assert!(aged_inside(&salted, 4).is_none(), "salted meat under a seal aged on a step it would not have open");
    }

    #[test]
    fn a_soaking_wets_the_flour_in_an_open_jug_and_not_in_a_sealed_one() {
        let open = filled_jug(BLOCK_FLOUR, 16);
        let wet = wetted_inside(&open).expect("a swim did not reach the flour in an open jug");
        assert!(crate::wet::is_wet(goods_inside(&wet).unwrap().0));
        assert_eq!(dried_inside(&wet), Some(open), "the fire did not dry the flour in the jug");
        let sealed = sealed_with(&open, Seal::Resin).unwrap();
        assert!(wetted_inside(&sealed).is_none(), "the river got into a sealed jug");
        let grain = filled_jug(BLOCK_GRAIN, 16);
        assert!(wetted_inside(&grain).is_some(), "an open jug of grain kept dry through a swim");
        assert!(wetted_inside(&sealed_with(&grain, Seal::Wax).unwrap()).is_none());
    }

    #[test]
    fn an_open_jug_of_water_dries_out_in_a_day_of_heat_and_a_sealed_one_never() {
        let mut jug = Stack::new(jug_of(Water::Fresh), 1);
        assert!(evaporated(&jug, 20.0).is_none(), "water went to the air on a mild day");
        for _ in 0..EVAPORATES_IN_STEPS - 1 {
            jug = evaporated(&jug, 38.0).unwrap();
            assert_eq!(block_kind(jug.block), BLOCK_JUG_WATER, "the jug was dry before the day was out");
            assert!(jug_contents(&jug).is_none(), "the heat's count reads as goods");
        }
        jug = evaporated(&jug, 38.0).unwrap();
        assert_eq!(jug.block, BLOCK_JUG, "a day in the heat left water in an open jug");
        let sealed = sealed_with(&Stack::new(jug_of(Water::Fresh), 1), Seal::Resin).unwrap();
        assert!(evaporated(&sealed, 45.0).is_none());
    }

    #[test]
    fn clay_gives_in_water_wax_in_heat_and_resin_in_neither() {
        let water = Stack::new(jug_of(Water::Fresh), 1);
        let by = |seal| sealed_with(&water, seal).unwrap();
        assert_eq!(given_way(&by(Seal::Clay), 15.0, true), Some(water), "a clay plug survived the river");
        assert!(given_way(&by(Seal::Clay), 40.0, false).is_none(), "a clay plug ran in the sun");
        assert_eq!(given_way(&by(Seal::Wax), WAX_SOFTENS_C, false), Some(water), "wax held in the heat");
        assert!(given_way(&by(Seal::Wax), 20.0, true).is_none(), "a wax seal washed off");
        assert!(given_way(&by(Seal::Resin), 50.0, true).is_none(), "resin gave way");
    }

    #[test]
    fn a_swim_wets_the_open_jugs_flour_softens_clay_and_leaves_wax_and_resin_dry() {
        use crate::inventory::Inventory;
        use crate::wet::{weather_inventory, PackWeather};
        let flour = filled_jug(BLOCK_FLOUR, 16);
        let mut pack = Inventory::new();
        pack.put_in_slot(0, flour);
        pack.put_in_slot(1, sealed_with(&flour, Seal::Wax).unwrap());
        pack.put_in_slot(2, sealed_with(&flour, Seal::Resin).unwrap());
        pack.put_in_slot(3, sealed_with(&flour, Seal::Clay).unwrap());
        assert!(clay_sealed_in(&pack));
        assert!(weather_inventory(&mut pack, PackWeather::Soak));
        let inside = |slot: usize| goods_inside(&pack.slots()[slot].unwrap()).unwrap().0;
        assert!(crate::wet::is_wet(inside(0)), "the swim did not reach the flour in an open jug");
        assert!(!crate::wet::is_wet(inside(1)) && !crate::wet::is_wet(inside(2)), "the swim got under wax or resin");
        assert!(is_sealed(pack.block_in(1).unwrap()) && is_sealed(pack.block_in(2).unwrap()));
        assert!(!is_sealed(pack.block_in(3).unwrap()), "a clay seal came out of the river whole");
        assert!(crate::wet::is_wet(inside(3)), "the flour under the clay stayed dry once the clay was mud");
        assert!(!clay_sealed_in(&pack));
    }

    #[test]
    fn the_seals_ids_stay_in_the_room_held_for_them() {
        // 900..=919 is this work's; 920..=959 belong to two other branches
        // that land beside it. A sealed kind outside the room is a collision
        // waiting for the merge.
        for id in [BLOCK_JUG_SEALED, BLOCK_JUG_WATER_SEALED, BLOCK_JUG_MEAD_SEALED] {
            assert!((900..=919).contains(&id), "{id} is outside the seal's room");
            assert!(crate::blocks::is_defined(id), "{id} has no row");
            assert!(crate::types::is_item(id), "a sealed jug is not an item a hand lays down");
            assert!(crate::types::can_be_set_down(id), "a sealed jug cannot be set down");
            assert_eq!(crate::types::stack_limit(id), 1, "sealed jugs stack");
        }
    }

    #[test]
    fn what_tips_out_leaves_the_same_jug_empty() {

        let shell = Stack::worn(jug_of_like(Water::Fresh, BLOCK_JUG | JUG_SHELL), 1, 0x7F00_0000);
        let empty = tipped_out(&shell);
        assert_eq!(empty.block, BLOCK_JUG | JUG_SHELL);
        assert_eq!(empty.damage, 0x7F00_0000, "the maker's grade ran out with the water");
        assert!(spills(BLOCK_JUG_MEAD) && spills(jug_of(Water::Salt)) && !spills(BLOCK_JUG));
    }
}
