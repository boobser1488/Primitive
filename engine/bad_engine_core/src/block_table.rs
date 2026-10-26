//! What the engine knows about a block: one small row per id, filled by the
//! game from its own rules and read in the loops that touch every cell.
//!
//! The engine names exactly one block ([`crate::AIR`]). Every other fact --
//! that rock stops light, that a torch makes it, that water is drawn
//! blended and a leaf with holes -- is the game's, and reaches the engine
//! here, as a [`BlockFacts`] for each of the 65,536 ids a [`BlockId`] can
//! hold.
//!
//! ## Why a table, and not a trait the game implements
//!
//! The light flood asks "is this opaque, how much does it dim, does it
//! hold light" of every neighbour of every cell it pops -- six times a
//! cell, sixty thousand cells a chunk. Three ways for the engine to ask
//! the game were weighed:
//!
//! * *A type parameter, `B: Blocks`*, threaded through every function that
//!   reads a block. It is as fast as the game's own code -- it *is* the
//!   game's own code, monomorphised -- but it is a parameter through some
//!   thirty thousand lines of light, mesh and collision, every one of them
//!   generic, and generic code is compiled in the crate that names the
//!   type: the engine's hot loops would be built at the *game's* debug
//!   opt level rather than their own, the opposite of why the light was
//!   given level 2 in the first place.
//! * *`&dyn Blocks`*: one virtual call per question, per face, per cell.
//!   No inlining across it, and the questions are a byte each.
//! * **A table the game fills once (chosen).** The answer to every one of
//!   these questions depends on the id alone, so it can be asked once per
//!   id instead of once per cell: one load, from a table whose rows for the
//!   few hundred ids a world actually holds stay in cache. The mesher's
//!   cover table and the light's holder table were already this, privately
//!   and one column each; this is the same argument made once for every
//!   column the engine reads.
//!
//! ## Why the rows are atomics
//!
//! A row can change after the table is filled, once: a native mod adds a
//! block at startup, into an id the game had answered for as unknown. A
//! table built behind a `OnceLock` and never touched again would keep the
//! unknown answer for the life of the process -- and in a test binary,
//! where one scenario loads a mod after seventy others have lit worlds,
//! the table is always filled first. So a row is an `AtomicU32`, and
//! [`BlockTable::amend`] rewrites it in place. A relaxed load is the plain
//! load it replaces on every machine the engine runs on; what the atomics
//! cost is nothing in the loops and a store per amended row. Rejected: a
//! lock (a lock per question), and building a second table and swapping a
//! pointer (every reader would load the pointer, and one held across the
//! swap would read the old rows anyway).
//!
//! ## What is in a row, and what is not yet
//!
//! The columns the engine's own code reads today -- the light's -- and the
//! five flags the plan names for the passes that move next (collision,
//! the mesher's pass split), so that the one test the game keeps over
//! every id holds all of them to the game's predicates from the start.
//! Not here yet: a shape, a cover mask and turns, which only the mesher
//! reads and which move with it; a column added before its reader is a
//! column nothing checks.

use std::sync::atomic::{AtomicU32, Ordering};

use crate::chunk::BlockId;

/// The brightest a cell can be, in either channel: four bits, because the
/// light map keeps both channels in one byte and a vertex carries them in
/// a nibble each.
pub const MAX_LIGHT: u8 = 15;

const OPACITY: u32 = 0x0F;
const EMISSION_SHIFT: u32 = 4;
const OPAQUE: u32 = 1 << 8;
const CUTOUT: u32 = 1 << 9;
const TRANSLUCENT: u32 = 1 << 10;
const LIQUID: u32 = 1 << 11;
const COLLIDABLE: u32 = 1 << 12;
const HOLDS_SHIFT: u32 = 13;
const HOLDS: u32 = 0b111 << HOLDS_SHIFT;

/// One block's facts, packed into a word: what [`BlockTable`] holds a row
/// of for every id. Built with the `with_*` methods from nothing
/// (`BlockFacts::default()` is air: lets all light through, makes none,
/// draws nothing, stops nothing).
#[derive(Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct BlockFacts(u32);

impl BlockFacts {
    /// Light lost crossing one cell of it, on top of the one level every
    /// step costs. [`MAX_LIGHT`] stops it dead.
    #[inline]
    pub const fn opacity(self) -> u8 {
        (self.0 & OPACITY) as u8
    }

    /// Light it makes on its own.
    #[inline]
    pub const fn emission(self) -> u8 {
        ((self.0 >> EMISSION_SHIFT) & 0x0F) as u8
    }

    /// Fills its cell and stops all light and sight: the faces against it
    /// are hidden and light never enters it.
    #[inline]
    pub const fn is_opaque(self) -> bool {
        self.0 & OPAQUE != 0
    }

    /// Drawn with an alpha cutout: every texel solid or absent.
    #[inline]
    pub const fn is_cutout(self) -> bool {
        self.0 & CUTOUT != 0
    }

    /// Drawn blended, after everything behind it.
    #[inline]
    pub const fn is_translucent(self) -> bool {
        self.0 & TRANSLUCENT != 0
    }

    /// Something a body swims in rather than stands on.
    #[inline]
    pub const fn is_liquid(self) -> bool {
        self.0 & LIQUID != 0
    }

    /// A body is stopped by it as by a whole cube.
    #[inline]
    pub const fn is_collidable(self) -> bool {
        self.0 & COLLIDABLE != 0
    }

    /// **The cell is lit and passes no light on**, and is shut on one side.
    /// `Some(side)` is the side the block covers whole, as the index of the
    /// step out of the cell through it in the order +x, -x, +y, -y, +z, -z
    /// (the light's `NEIGHBOURS`). See the light engine for what holding
    /// light means and why it exists.
    #[inline]
    pub const fn holds_light(self) -> Option<u8> {
        match self.holder_code() {
            0 => None,
            code => Some(code - 1),
        }
    }

    /// [`Self::holds_light`] as the flood reads it: nought for none, the
    /// sealed side plus one for a holder -- one byte to test against zero
    /// in the loop rather than an `Option` to unwrap.
    #[inline]
    pub const fn holder_code(self) -> u8 {
        ((self.0 & HOLDS) >> HOLDS_SHIFT) as u8
    }

    /// The packed word, for a fingerprint of a whole table or a test's
    /// message; not a format anything stores.
    #[inline]
    pub const fn bits(self) -> u32 {
        self.0
    }

    /// # Panics
    /// Past [`MAX_LIGHT`]: four bits hold it, and a fifth would land in the
    /// emission silently.
    pub const fn with_opacity(self, opacity: u8) -> Self {
        assert!(opacity <= MAX_LIGHT, "an opacity is at most MAX_LIGHT");
        Self((self.0 & !OPACITY) | opacity as u32)
    }

    /// # Panics
    /// Past [`MAX_LIGHT`], for the opacity's reason.
    pub const fn with_emission(self, emission: u8) -> Self {
        assert!(emission <= MAX_LIGHT, "an emission is at most MAX_LIGHT");
        Self((self.0 & !(0x0F << EMISSION_SHIFT)) | ((emission as u32) << EMISSION_SHIFT))
    }

    pub const fn with_opaque(self, yes: bool) -> Self {
        self.flag(OPAQUE, yes)
    }

    pub const fn with_cutout(self, yes: bool) -> Self {
        self.flag(CUTOUT, yes)
    }

    pub const fn with_translucent(self, yes: bool) -> Self {
        self.flag(TRANSLUCENT, yes)
    }

    pub const fn with_liquid(self, yes: bool) -> Self {
        self.flag(LIQUID, yes)
    }

    pub const fn with_collidable(self, yes: bool) -> Self {
        self.flag(COLLIDABLE, yes)
    }

    /// # Panics
    /// On a side past 5: there are six.
    pub const fn with_holds_light(self, sealed: Option<u8>) -> Self {
        let code = match sealed {
            None => 0,
            Some(side) => {
                assert!(side < 6, "a cell has six sides");
                side as u32 + 1
            }
        };
        Self((self.0 & !HOLDS) | (code << HOLDS_SHIFT))
    }

    const fn flag(self, bit: u32, yes: bool) -> Self {
        if yes {
            Self(self.0 | bit)
        } else {
            Self(self.0 & !bit)
        }
    }
}

impl std::fmt::Debug for BlockFacts {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BlockFacts")
            .field("opacity", &self.opacity())
            .field("emission", &self.emission())
            .field("opaque", &self.is_opaque())
            .field("cutout", &self.is_cutout())
            .field("translucent", &self.is_translucent())
            .field("liquid", &self.is_liquid())
            .field("collidable", &self.is_collidable())
            .field("holds_light", &self.holds_light())
            .finish()
    }
}

/// How many ids there are: every value of a [`BlockId`].
pub const IDS: usize = 1 << 16;

/// A row of [`BlockFacts`] for every id. See the module note for why a
/// table and why atomics.
pub struct BlockTable {
    /// A fixed length, not a slice: indexed by a `u16`, an array of 65,536
    /// rows can never be indexed out of bounds, and the optimiser sees that
    /// and drops the check a slice would put in front of every lookup.
    rows: Box<[AtomicU32; IDS]>,
}

impl BlockTable {
    /// Every row asked of `facts` once, in id order.
    pub fn filled(mut facts: impl FnMut(BlockId) -> BlockFacts) -> Self {
        let rows: Box<[AtomicU32]> = (0..IDS).map(|id| AtomicU32::new(facts(id as BlockId).0)).collect();
        let rows = rows.try_into().unwrap_or_else(|_| unreachable!("IDS rows were made"));
        Self { rows }
    }

    /// The facts of `id`.
    #[inline]
    pub fn get(&self, id: BlockId) -> BlockFacts {
        BlockFacts(self.rows[usize::from(id)].load(Ordering::Relaxed))
    }

    /// Rewrites one row: for an id whose answer changed after the table was
    /// filled -- a block a mod added at startup. A reader racing the write
    /// sees the old row or the new one, never half of each.
    pub fn amend(&self, id: BlockId, facts: BlockFacts) {
        self.rows[usize::from(id)].store(facts.0, Ordering::Relaxed);
    }

    #[inline]
    pub fn is_opaque(&self, id: BlockId) -> bool {
        self.get(id).is_opaque()
    }

    #[inline]
    pub fn opacity(&self, id: BlockId) -> u8 {
        self.get(id).opacity()
    }

    #[inline]
    pub fn emission(&self, id: BlockId) -> u8 {
        self.get(id).emission()
    }
}

impl std::fmt::Debug for BlockTable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BlockTable").field("rows", &self.rows.len()).finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_column_of_a_row_reads_back_what_was_written_and_nothing_else() {
        for opacity in 0..=MAX_LIGHT {
            for emission in 0..=MAX_LIGHT {
                for side in [None, Some(0), Some(3), Some(5)] {
                    for flags in 0..32u32 {
                        let facts = BlockFacts::default()
                            .with_opacity(opacity)
                            .with_emission(emission)
                            .with_opaque(flags & 1 != 0)
                            .with_cutout(flags & 2 != 0)
                            .with_translucent(flags & 4 != 0)
                            .with_liquid(flags & 8 != 0)
                            .with_collidable(flags & 16 != 0)
                            .with_holds_light(side);
                        assert_eq!(facts.opacity(), opacity);
                        assert_eq!(facts.emission(), emission);
                        assert_eq!(facts.is_opaque(), flags & 1 != 0);
                        assert_eq!(facts.is_cutout(), flags & 2 != 0);
                        assert_eq!(facts.is_translucent(), flags & 4 != 0);
                        assert_eq!(facts.is_liquid(), flags & 8 != 0);
                        assert_eq!(facts.is_collidable(), flags & 16 != 0);
                        assert_eq!(facts.holds_light(), side);
                    }
                }
            }
        }
    }

    #[test]
    fn a_table_answers_for_every_id_and_an_amended_row_is_the_only_one_that_changes() {
        let lit = |id: BlockId| BlockFacts::default().with_emission((id % 16) as u8);
        let table = BlockTable::filled(lit);
        assert_eq!(table.get(BlockId::MAX).emission(), 15);
        table.amend(1008, BlockFacts::default().with_opaque(true).with_opacity(MAX_LIGHT));
        for id in 0..=BlockId::MAX {
            let want = if id == 1008 { BlockFacts::default().with_opaque(true).with_opacity(MAX_LIGHT) } else { lit(id) };
            assert_eq!(table.get(id), want, "id {id}");
        }
    }

    #[test]
    #[should_panic(expected = "at most MAX_LIGHT")]
    fn an_opacity_past_four_bits_is_refused_rather_than_spilled_into_the_emission() {
        let _ = BlockFacts::default().with_opacity(16);
    }
}
