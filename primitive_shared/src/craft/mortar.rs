//! A stone mortar and its pestle: plants and stones pounded into what a hand
//! cannot make of them.
//!
//! ## The decision
//!
//! A poultice has been two leaves bruised in the fist and tied on with a
//! strand (`crafting`, "leaf poultice"), anywhere, in a breath. The mortar is
//! the other way: **one leaf makes a poultice**, because pounded to a paste
//! nothing of it is wasted -- but the mortar is a stone the weight of a child
//! and it stays where it was put. So the herbs are gathered on the walk and
//! carried home, or the walk costs twice the leaves. And it is the **only**
//! way to the dyes: a flower is not a dye until it is a paste, and a lump of
//! rusty stone is not ochre until it is a powder.
//!
//! ## What goes in, and what it is pounded into
//!
//! [`GRINDS`]: eight things, each into one of its paste a handful. Up to
//! [`HOLDS`] handfuls of one thing at a time -- a bowl of cornflowers and a
//! poppy pounded together is a muddy purple nobody asked for, so a second
//! kind is refused until the first is out.
//!
//! **A stroke is a press of the use button held at the bowl with an empty
//! hand** -- the hand *is* on the pestle -- one every [`STROKE_SECONDS`], and
//! a handful wants [`Grind::strokes`] of them: three for a petal, eight for a
//! stone. Four rusty stones are half a minute of work; a poultice is three
//! seconds.
//!
//! ## Where the state lives
//!
//! **In the id, all of it that has to last.** The empty mortar is the item
//! and the block (`BLOCK_MORTAR_BOWL`); a loaded one is a kind of its own
//! (`BLOCK_MORTAR_LOADED`) that spends the wood's three bits on which of the
//! eight things is in it and the variant's on how many handfuls (two bits)
//! and whether they are paste yet (the third). The world already saves and
//! sends that, so a mortar left loaded is loaded after a restart and every
//! player near it sees what is in it.
//!
//! **The strokes between "put in" and "paste" are not in the id** -- there
//! are no bits left -- and live in the server's memory
//! (`primitive_server::logic::mortars`), sent to whoever is near on each
//! stroke (`ServerMessage::Pounded`). A restart loses them, which is at most
//! half a minute of pounding started again; the handfuls themselves are never
//! lost.
//!
//! Two kinds rather than one with an "empty" value in the wood bits, because
//! eight things fill the three bits and a ninth value for "nothing" is not
//! there. The empty one is also the only one that is ever an item, so the
//! pack never holds a mortar with leaves in it.
//!
//! ## Rejected
//!
//! * **A screen**, the rack's arrangement: a slot in, a slot out, a bar.
//!   Pounding is a thing the arm does over and over, and the request was for
//!   the pestle to be seen doing it -- a bar in a window would be the one
//!   place the work could not be watched.
//! * **A recipe row with a "near a mortar" station.** One click and a paste
//!   in the pack, which is the hand's poultice again with a longer walk. The
//!   strokes are the cost, and the cost is what keeps the hand's recipe worth
//!   having on the road.
//! * **Grain in the mortar.** Flour is already ground in the hand with a
//!   pebble ("grind grain"), and a second way to the same flour at the same
//!   price is not a decision.

use crate::types::{
    block_kind, BlockId, BLOCK_COAL, BLOCK_CORNFLOWER, BLOCK_HEATHER, BLOCK_PLANTAIN, BLOCK_POPPY, BLOCK_POULTICE,
    BLOCK_RUSTY_STONE, BLOCK_WILLOW_BARK, BLOCK_YARROW, VARIANT_SHIFT, WOOD_HIGH_BIT, WOOD_LOW_SHIFT, WOOD_MASK,
};

/// **The mortar, empty**: a hollowed stone with its pestle leaning in it. The
/// item, and the block it is put down as.
///
/// Ids 958 to 965 are this module's: a run nobody else was filling, away
/// from the smoking's 740s and the cheese's 940s on the branches beside it.
pub const BLOCK_MORTAR_BOWL: BlockId = 958;
/// **The mortar with something in it** (see the module note for the bits).
/// Never an item: broken, it gives the empty mortar and spills what was in it
/// ([`spilled`]).
pub const BLOCK_MORTAR_LOADED: BlockId = 959;
/// **Red ochre**: rusty bog stone pounded to a powder and wetted -- the
/// oldest paint there is, earth red going brown.
pub const BLOCK_DYE_OCHRE: BlockId = 960;
/// **Soot black**: charcoal pounded fine.
pub const BLOCK_DYE_BLACK: BlockId = 961;
/// **Cornflower blue**: the petals' paste, a cold mid blue.
pub const BLOCK_DYE_BLUE: BlockId = 962;
/// **Heather yellow**: the flowering tops, a warm straw yellow -- what the
/// Highlands dyed with before anything came from abroad.
pub const BLOCK_DYE_YELLOW: BlockId = 963;
/// **Bark brown**: willow bark's tannin, a dull warm brown.
pub const BLOCK_DYE_BROWN: BlockId = 964;
/// **Poppy red**: the petals, a clear red that ochre's earth is not.
pub const BLOCK_DYE_RED: BlockId = 965;

/// How many handfuls one mortar holds.
///
/// **Four**, the two bits there are -- and about what a bowl a hand wide
/// takes before the pestle throws as much out as it crushes.
pub const HOLDS: u32 = 4;

/// The rhythm of the arm: one stroke this often while the button is held.
///
/// Four fifths of a second is a stroke a person can keep up for a minute --
/// round the bowl and down -- and long enough for the pestle's arc to read
/// as an arc (`primitive_client::logic::mortar`).
pub const STROKE_SECONDS: f32 = 0.8;

/// The server's floor under the rhythm: a stroke sooner than this after the
/// last one at the same bowl does not count.
///
/// **Under the client's own rhythm by a margin**, because the strokes arrive
/// over a network that bunches them: two sent 0.8 s apart can land 0.6 s
/// apart, and refusing those would make a laggy player pound for longer. Not
/// zero, because a client that sent a stroke every frame would otherwise
/// grind four stones in a breath.
pub const STROKE_FLOOR_SECONDS: f32 = 0.55;
// The floor well under the rhythm, or a network's jitter refuses honest
// strokes. Checked where the two numbers are, so the build says it.
const _: () = assert!(STROKE_FLOOR_SECONDS < STROKE_SECONDS * 0.8);

/// One thing a mortar pounds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Grind {
    /// What goes in.
    pub raw: BlockId,
    /// What one handful comes out as.
    pub paste: BlockId,
    /// Strokes a handful wants.
    pub strokes: u32,
}

/// **Everything a mortar takes**, in the order of the value the loaded id
/// carries -- so a row's place is its identity in every save, and a new row
/// can only replace one.
///
/// What each costs in strokes is what it is like under a pestle: a petal is
/// three, a leaf four, charcoal four (it crumbles at a touch, and then has to
/// be got fine), bark six (fibre), and a stone eight.
pub const GRINDS: [Grind; 8] = [
    // The wet meadow's wound herb and the steppe's, each a poultice a leaf.
    Grind { raw: BLOCK_PLANTAIN, paste: BLOCK_POULTICE, strokes: 4 },
    Grind { raw: BLOCK_YARROW, paste: BLOCK_POULTICE, strokes: 4 },
    // Bog iron's rusty face, pounded: ochre.
    Grind { raw: BLOCK_RUSTY_STONE, paste: BLOCK_DYE_OCHRE, strokes: 8 },
    Grind { raw: BLOCK_COAL, paste: BLOCK_DYE_BLACK, strokes: 4 },
    Grind { raw: BLOCK_CORNFLOWER, paste: BLOCK_DYE_BLUE, strokes: 3 },
    Grind { raw: BLOCK_HEATHER, paste: BLOCK_DYE_YELLOW, strokes: 4 },
    // The willow's bark is also the fever's bark (`injury`): a strip pounded
    // for brown is a strip not chewed for a fever, which is the point.
    Grind { raw: BLOCK_WILLOW_BARK, paste: BLOCK_DYE_BROWN, strokes: 6 },
    Grind { raw: BLOCK_POPPY, paste: BLOCK_DYE_RED, strokes: 3 },
];

/// Where the "it is paste now" flag sits in a loaded mortar's variant.
const GROUND_BIT: BlockId = 0b100 << VARIANT_SHIFT;
/// ...and the handfuls, less one, under it.
const COUNT_MASK: BlockId = 0b011 << VARIANT_SHIFT;

/// Is this a mortar, empty or loaded?
#[inline]
pub fn is_mortar(id: BlockId) -> bool {
    matches!(block_kind(id), BLOCK_MORTAR_BOWL | BLOCK_MORTAR_LOADED)
}

/// Which row of [`GRINDS`] takes this, if any does.
#[inline]
pub fn grind_of(raw: BlockId) -> Option<usize> {
    // The kind and nothing else: a wet poppy is still a poppy, and nothing
    // that goes in carries a variant worth keeping.
    GRINDS.iter().position(|g| g.raw == block_kind(raw))
}

/// What is in a mortar: which row, how many handfuls, and whether they are
/// paste yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Contents {
    pub grind: usize,
    pub count: u32,
    pub ground: bool,
}

impl Contents {
    /// The strokes it takes to pound all of it.
    pub fn strokes_needed(self) -> u32 {
        GRINDS[self.grind].strokes * self.count
    }

    /// What it is as items: the raw handfuls, or the paste once it is paste.
    pub fn as_items(self) -> (BlockId, u32) {
        let grind = GRINDS[self.grind];
        (if self.ground { grind.paste } else { grind.raw }, self.count)
    }
}

/// The loaded mortar holding `contents`.
pub fn loaded(contents: Contents) -> BlockId {
    debug_assert!(contents.grind < GRINDS.len() && (1..=HOLDS).contains(&contents.count));
    let grind = contents.grind as BlockId;
    let wood = ((grind & 0b11) << WOOD_LOW_SHIFT) | if grind & 0b100 != 0 { WOOD_HIGH_BIT } else { 0 };
    let count = ((contents.count.clamp(1, HOLDS) - 1) as BlockId) << VARIANT_SHIFT;
    BLOCK_MORTAR_LOADED | wood | count | if contents.ground { GROUND_BIT } else { 0 }
}

/// What is in this mortar; `None` for an empty one or anything else.
pub fn contents(id: BlockId) -> Option<Contents> {
    if block_kind(id) != BLOCK_MORTAR_LOADED {
        return None;
    }
    let low = (id >> WOOD_LOW_SHIFT) & 0b11;
    let high = BlockId::from(id & WOOD_HIGH_BIT != 0);
    Some(Contents {
        grind: usize::from(low | (high << 2)),
        count: u32::from((id & COUNT_MASK) >> VARIANT_SHIFT) + 1,
        ground: id & GROUND_BIT != 0,
    })
}

/// Is this an id the game could have written? Every value of a loaded
/// mortar's six bits is one -- eight rows, four counts, raw or paste -- and an
/// empty mortar has none of them.
pub fn is_valid(id: BlockId) -> bool {
    match block_kind(id) {
        BLOCK_MORTAR_BOWL => id == BLOCK_MORTAR_BOWL,
        BLOCK_MORTAR_LOADED => {
            // Nothing above the kind but the wood's three and the variant's.
            let used = WOOD_MASK | COUNT_MASK | GROUND_BIT;
            id & !crate::types::KIND_MASK & !used == 0
        }
        _ => false,
    }
}

/// What a use at a mortar does, decided from the block, the hand and whether
/// the player is crouching. Pure, so every refusal has a test; the server
/// does the pack and the world (`acts::mortar`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gesture {
    /// One of what is in the hand goes in, and the cell becomes this.
    Put(BlockId),
    /// The hand is on the pestle: one stroke at what is in the bowl.
    Stroke,
    /// What is in it comes out into the pack -- `count` of `block` -- and the
    /// cell is the empty mortar again.
    Take { block: BlockId, count: u32 },
    /// Nothing happens, and the player is told why.
    Refused(crate::notice::Notice),
    /// Nothing happens and there is nothing to say: an empty hand at an
    /// empty bowl.
    Nothing,
}

/// The gesture. See [`Gesture`].
///
/// * **Something that grinds, in hand**: in it goes, if the bowl is empty or
///   holds the same raw thing with room left. Paste in the bowl is taken out
///   first ([`Notice::MortarTakePasteFirst`](crate::notice::Notice)), and a
///   second kind is refused ([`Notice::MortarHoldsOther`]).
/// * **An empty hand**: at paste, the paste comes out; at raw handfuls, a
///   stroke -- or, crouching, the handfuls come back out as they are, which is
///   the way to change one's mind without breaking the mortar.
/// * **Anything else in hand**: refused, and said, because a click that does
///   nothing at a bowl of leaves reads as a bowl that does not work.
///
/// [`Notice::MortarHoldsOther`]: crate::notice::Notice::MortarHoldsOther
pub fn gesture(block: BlockId, held: Option<BlockId>, crouching: bool) -> Gesture {
    use crate::notice::Notice;
    if !is_mortar(block) {
        return Gesture::Nothing;
    }
    let inside = contents(block);
    match held {
        Some(held) => {
            let Some(grind) = grind_of(held) else {
                return Gesture::Refused(Notice::MortarWillNotGrind);
            };
            match inside {
                None => Gesture::Put(loaded(Contents { grind, count: 1, ground: false })),
                Some(c) if c.ground => Gesture::Refused(Notice::MortarTakePasteFirst),
                Some(c) if c.grind != grind => Gesture::Refused(Notice::MortarHoldsOther),
                Some(c) if c.count >= HOLDS => Gesture::Refused(Notice::MortarFull),
                Some(c) => Gesture::Put(loaded(Contents { count: c.count + 1, ..c })),
            }
        }
        None => match inside {
            None => Gesture::Nothing,
            Some(c) if c.ground || crouching => {
                let (block, count) = c.as_items();
                Gesture::Take { block, count }
            }
            Some(_) => Gesture::Stroke,
        },
    }
}

/// The mortar once what is in it is paste.
pub fn ground_up(block: BlockId) -> BlockId {
    match contents(block) {
        Some(c) => loaded(Contents { ground: true, ..c }),
        None => block,
    }
}

/// What a broken mortar spills beside the empty mortar its row drops: the
/// handfuls, raw or pounded, as they were.
pub fn spilled(block: BlockId) -> Option<(BlockId, u32)> {
    contents(block).map(Contents::as_items)
}

#[cfg(test)]
#[path = "mortar_tests.rs"]
mod tests;
