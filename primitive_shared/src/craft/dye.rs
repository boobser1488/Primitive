//! Dyes, and the cloth they colour.
//!
//! ## What a dye does
//!
//! Six pastes come out of the mortar (`mortar`), and each colours **one
//! garment of wool or cloth**: dropped on it in the pack, the paste is spent
//! and the garment is that colour -- in the pack, in the hand and on the
//! body. Leather, fur, metal and straw do not take a dye: leather is brown
//! from the tanning and takes paint rather than dye, and a bronze helm is
//! the colour of bronze.
//!
//! It is the look and nothing else. A blue tunic is exactly as warm as an
//! undyed one, because what makes a coat warm is what it is made of. What
//! the colour buys is **telling people apart across a clearing** -- the
//! one thing a server of eight people in the same grey wool could not do --
//! and a reason to walk to the heath for heather.
//!
//! ## What it costs
//!
//! **A paste for a small piece, two for a large one** ([`pastes_for`]): a cap,
//! boots or foot-wraps soak up a bowlful, a tunic, leggings, trousers or a
//! cloak twice that. A garment already dyed is dyed again over the old
//! colour -- the new one wins, as an overdyed cloth does when the second
//! dye is the stronger.
//!
//! ## Where the colour lives
//!
//! **In the garment's variant field**, which no garment spends on anything
//! (a garment is never put down, so it has no facing). Three bits: nought
//! undyed, one to six a dye. The stack does not carry it, because a dyed cap
//! and an undyed one are two different caps -- and a garment stacks to one
//! anyway, so the id is the only place two of them can differ that the
//! equipment slots, the wire and the dead body's clothes already carry.
//!
//! Rejected: **a dyed kind per garment and colour** -- nine garments by six
//! dyes is fifty-four ids and fifty-four names for one picture recoloured.
//! And **a crafting row per pairing**, which is the same fifty-four, as
//! menu rows: the book would list every garment the player has ever held
//! against every dye in the pack.

use crate::types::{
    block_kind, BlockId, BLOCK_CLOTH_CAP, BLOCK_CLOTH_TROUSERS, BLOCK_CLOTH_TUNIC, BLOCK_CLOTH_WRAPS, BLOCK_WOOL_BOOTS,
    BLOCK_WOOL_CAP, BLOCK_WOOL_CLOAK, BLOCK_WOOL_LEGGINGS, BLOCK_WOOL_TUNIC, VARIANT_MASK, VARIANT_SHIFT,
};

/// One of the six colours.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Dye {
    Ochre,
    Black,
    Blue,
    Yellow,
    Brown,
    Red,
}

impl Dye {
    /// Every dye, in the order its number in a garment's variant counts
    /// (one more than the place here). A save's identity: append only.
    pub const ALL: [Dye; 6] = [Dye::Ochre, Dye::Black, Dye::Blue, Dye::Yellow, Dye::Brown, Dye::Red];

    /// The paste that is this dye.
    pub fn paste(self) -> BlockId {
        use crate::mortar::*;
        match self {
            Dye::Ochre => BLOCK_DYE_OCHRE,
            Dye::Black => BLOCK_DYE_BLACK,
            Dye::Blue => BLOCK_DYE_BLUE,
            Dye::Yellow => BLOCK_DYE_YELLOW,
            Dye::Brown => BLOCK_DYE_BROWN,
            Dye::Red => BLOCK_DYE_RED,
        }
    }

    /// Which dye a paste is.
    pub fn of_paste(id: BlockId) -> Option<Dye> {
        Dye::ALL.into_iter().find(|d| d.paste() == block_kind(id))
    }

    /// The colour cloth comes out of it, multiplied into an undyed garment's
    /// picture (`types::garment_tint`, and the body's sheets drawn by
    /// `tools/textures/draw_dyed_garments.py` from the same numbers).
    ///
    /// **Earth and plant colours, never a pure one.** What a stone-age vat
    /// gave was a red that is half brown and a blue that is half grey; a
    /// saturated primary on a tunic would be the one thing in the world that
    /// looked like it came from somewhere else.
    pub fn colour(self) -> [f32; 3] {
        match self {
            Dye::Ochre => [0.70, 0.38, 0.24],
            Dye::Black => [0.24, 0.23, 0.24],
            Dye::Blue => [0.36, 0.47, 0.72],
            Dye::Yellow => [0.88, 0.76, 0.34],
            Dye::Brown => [0.45, 0.33, 0.22],
            Dye::Red => [0.74, 0.24, 0.21],
        }
    }

    /// The name's stem a language shows before a dyed garment's name
    /// (`primitive_client::ui::names`).
    pub fn name(self) -> &'static str {
        match self {
            Dye::Ochre => "ochre",
            Dye::Black => "black",
            Dye::Blue => "blue",
            Dye::Yellow => "yellow",
            Dye::Brown => "brown",
            Dye::Red => "red",
        }
    }
}

/// Does this garment take a dye -- is it wool or cloth?
pub fn takes_dye(id: BlockId) -> bool {
    matches!(
        block_kind(id),
        BLOCK_WOOL_CAP
            | BLOCK_WOOL_TUNIC
            | BLOCK_WOOL_LEGGINGS
            | BLOCK_WOOL_BOOTS
            | BLOCK_WOOL_CLOAK
            | BLOCK_CLOTH_CAP
            | BLOCK_CLOTH_TUNIC
            | BLOCK_CLOTH_TROUSERS
            | BLOCK_CLOTH_WRAPS
    )
}

/// The pastes a garment soaks up. See the module note.
pub fn pastes_for(garment: BlockId) -> u32 {
    match block_kind(garment) {
        BLOCK_WOOL_CAP | BLOCK_WOOL_BOOTS | BLOCK_CLOTH_CAP | BLOCK_CLOTH_WRAPS => 1,
        _ => 2,
    }
}

/// What colour a garment is dyed, if any.
pub fn dye_of(id: BlockId) -> Option<Dye> {
    if !takes_dye(id) {
        return None;
    }
    let n = usize::from((id & VARIANT_MASK) >> VARIANT_SHIFT);
    n.checked_sub(1).and_then(|i| Dye::ALL.get(i).copied())
}

/// The same garment in `dye`, whatever colour it was. Anything that does not
/// take a dye comes back as it was.
pub fn dyed(id: BlockId, dye: Dye) -> BlockId {
    if !takes_dye(id) {
        return id;
    }
    let n = Dye::ALL.iter().position(|&d| d == dye).unwrap_or(0) as BlockId + 1;
    (id & !VARIANT_MASK) | (n << VARIANT_SHIFT)
}

/// Is a garment's variant a dye there is? Seven of the field's eight values
/// are; the eighth names nothing, and an id carrying it is invented.
pub fn is_valid(id: BlockId) -> bool {
    let n = (id & VARIANT_MASK) >> VARIANT_SHIFT;
    takes_dye(id) && usize::from(n) <= Dye::ALL.len()
}

/// What dyeing `garment` with `paste` would make, and the pastes it spends --
/// or `None` if it is not a dye and a garment that takes one, or the colour
/// it already is.
pub fn apply(garment: BlockId, paste: BlockId) -> Option<(BlockId, u32)> {
    let dye = Dye::of_paste(paste)?;
    if !takes_dye(garment) || dye_of(garment) == Some(dye) {
        return None;
    }
    Some((dyed(garment, dye), pastes_for(garment)))
}

#[cfg(test)]
#[path = "dye_tests.rs"]
mod tests;
