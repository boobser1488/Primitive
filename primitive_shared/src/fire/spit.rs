//! A spit over a fire: two forked sticks either side of the ring, a green
//! pole across them, and a piece of meat on the pole that has to be turned.
//!
//! ## The decision
//!
//! Meat was cooked one way before this: dropped in the fire's screen and
//! taken out cooked (`crafting`, "cooked meat"), as good as the cook was
//! rested and fed (`quality`). That stays, and it is the quick way -- the
//! haunch in the embers while the player does something else. **The spit is
//! the slow way and the better one**: the meat is turned over the heat
//! until every side of it is done and none of it is burnt, and a roast
//! turned well comes off finer than anything the embers give
//! ([`roasted`]). What it costs is standing at the fire turning it. Walk away
//! and the side facing the fire chars while the top stays raw -- which is
//! what an unturned spit does, and the whole of the decision: stay and
//! turn, or throw it in the fire and go.
//!
//! **The fire matters too.** A spit roast is done over embers, not over a
//! blaze: a roaring fire stacked high chars a side in a fraction of the
//! time ([`heat_of`]), and a smouldering one is the slow, forgiving heat a
//! cook wants. So the fire that was built up for the kiln is the wrong fire
//! for supper.
//!
//! ## Four sides, a quarter turn a stroke
//!
//! The piece has four sides, and one of them faces the fire ([`facing`]).
//! **A stroke is a quarter turn** -- the use button held with an empty
//! hand turns the spit one side on every [`TURN_SECONDS`] -- and that side
//! takes the heat ([`share`]): all of it on the side down, a third on the
//! two beside it, a twelfth on the side up (what rises off the fire and
//! the coals' glow). Each side keeps the heat it has had, in seconds of a
//! steady fire, and a side is browned at half of [`Piece::done`], done at
//! it, and charred at [`Piece::charred`].
//!
//! Rejected: **a continuous angle.** A spit is turned a notch at a time --
//! a crank with a peg, a stick through the pole -- and four sides is what
//! the eye reads on a roast; a continuous angle would have needed a heat
//! for every degree of a piece nobody can see more than two sides of.
//!
//! ## Where the state lives
//!
//! **The piece and the side facing down are in the id** -- the wood's three
//! bits say which of [`PIECES`] is on the spit and the variant's low two
//! which side faces the fire -- so a turn is a block change everybody near
//! sees, and a spit with meat on it is a spit with meat on it after a
//! restart. **The heat each side has had is the server's**
//! (`logic::spits`), in memory, and told to everybody near
//! (`ServerMessage::Roasting`) as it changes. A restart forgets it, and the
//! meat on the spit is raw again: what is lost is a roast's few minutes,
//! never the meat (the mortar's arrangement, `mortar`).
//!
//! ## Rejected
//!
//! * **A whole small carcass on the spit** -- a hare spitted whole is the
//!   oldest roast there is. A carcass carries its cuts and its age in its
//!   bits (`carcass`), which the spit's would have to carry beside its
//!   own; it is skinned and jointed first, as a hare mostly was.
//! * **A spit that cooks without a fire under it**: it is two sticks and a
//!   pole, and a fire that goes out leaves the meat where it was.

use crate::types::{
    block_kind, BlockId, BLOCK_BEAR_MEAT, BLOCK_CAMPFIRE_LIT, BLOCK_COOKED_FISH, BLOCK_COOKED_MEAT, BLOCK_FIREPIT_LIT,
    BLOCK_FOWL_MEAT, BLOCK_HARE_MEAT, BLOCK_RAW_FISH, BLOCK_RAW_MEAT, BLOCK_RIBS, BLOCK_ROASTED_RIBS,
    BLOCK_WOLF_MEAT, KIND_MASK, VARIANT_SHIFT, WOOD_HIGH_BIT, WOOD_LOW_SHIFT, WOOD_MASK,
};

/// **The spit, bare**: two forked sticks and a pole. The item, and the block
/// it is put down as -- in the cell over a campfire or a fire pit, and
/// nowhere else ([`stands_over`]).
pub const BLOCK_SPIT: BlockId = 994;
/// **A spit with a piece on it** (see the module note for the bits). Never
/// an item: broken, it gives the bare spit and the piece as it is.
pub const BLOCK_SPIT_LOADED: BlockId = 995;

/// The arm's rhythm on the spit: a quarter turn this often while the button
/// is held -- the pestle's (`mortar::STROKE_SECONDS`), on the same clock and
/// against the same floor.
pub const TURN_SECONDS: f32 = crate::mortar::STROKE_SECONDS;

/// One thing a spit roasts.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Piece {
    /// What goes on.
    pub raw: BlockId,
    /// What it comes off as, done.
    pub roast: BlockId,
    /// Seconds of a steady fire a side wants to be done.
    pub done: f32,
}

impl Piece {
    /// Seconds a side can take before it chars: twice what it wants.
    pub fn charred(self) -> f32 {
        self.done * CHAR_AT
    }
}

/// A side is charred at this many times what it wants to be done: the
/// window between done and burnt, which is the cook's to hit.
pub const CHAR_AT: f32 = 2.0;

/// **Everything a spit takes**, in the order of the value its id carries, so
/// a row's place is its identity in every save and a new row can only be
/// added at the end. Eight at the most: the wood's three bits.
///
/// What a side wants is what the piece is like over a fire: a fish a
/// quarter of a minute, a fowl or a hare's joint twenty seconds, a haunch
/// half a minute and a rack of ribs or a bear's haunch forty -- so a whole
/// big roast is two or three minutes of turning, and a fish is one.
pub const PIECES: [Piece; 7] = [
    Piece { raw: BLOCK_RAW_MEAT, roast: BLOCK_COOKED_MEAT, done: 30.0 },
    Piece { raw: BLOCK_HARE_MEAT, roast: BLOCK_COOKED_MEAT, done: 20.0 },
    Piece { raw: BLOCK_FOWL_MEAT, roast: BLOCK_COOKED_MEAT, done: 20.0 },
    Piece { raw: BLOCK_BEAR_MEAT, roast: BLOCK_COOKED_MEAT, done: 40.0 },
    Piece { raw: BLOCK_WOLF_MEAT, roast: BLOCK_COOKED_MEAT, done: 30.0 },
    Piece { raw: BLOCK_RAW_FISH, roast: BLOCK_COOKED_FISH, done: 15.0 },
    // The rack of ribs is the spit's own roast: the bone carries the heat
    // through, and the fat runs off the turning rack instead of burning in
    // the pan of embers it lies in.
    Piece { raw: BLOCK_RIBS, roast: BLOCK_ROASTED_RIBS, done: 40.0 },
];

/// The heat on the side facing the fire, and on the others, as shares of
/// it: all of it down, a third on either side, a twelfth on top.
///
/// The top's twelfth is what keeps a piece left alone from staying raw for
/// ever on that side -- and twelve times slower than the bottom is why it
/// is still raw when the bottom is coal.
pub fn share(sides_from_down: usize) -> f32 {
    match sides_from_down % 4 {
        0 => 1.0,
        2 => 1.0 / 12.0,
        _ => 1.0 / 3.0,
    }
}

/// How hot a fire is to a spit over it, as a multiple of a steady fire's
/// heat; nought for anything that is not a fire burning.
///
/// **Embers are the forgiving heat and a blaze the burning one**: a
/// smouldering fire at two thirds, a fire just struck or about out at
/// half, a steady fire at one and a roaring one at two and a half -- a
/// side chars in under half the time over a fire stacked for the kiln.
pub fn heat_of(fire: BlockId) -> f32 {
    use crate::campfire::Flame;
    if !matches!(block_kind(fire), BLOCK_CAMPFIRE_LIT | BLOCK_FIREPIT_LIT) {
        return 0.0;
    }
    match crate::campfire::flame_of(fire) {
        Some(Flame::Smouldering) => 0.65,
        Some(Flame::Kindling) => 0.5,
        Some(Flame::Roaring) => 2.5,
        Some(Flame::Steady) | None => 1.0,
    }
}

/// Is this a fire a spit stands over: a campfire or a fire pit, lit or not?
/// A spit is set up over the fire before it is lit as often as after.
pub fn stands_over(under: BlockId) -> bool {
    crate::types::is_campfire(under) || matches!(block_kind(under), crate::types::BLOCK_FIREPIT | BLOCK_FIREPIT_LIT)
}

/// Is this a spit, bare or loaded?
#[inline]
pub fn is_spit(id: BlockId) -> bool {
    matches!(block_kind(id), BLOCK_SPIT | BLOCK_SPIT_LOADED)
}

/// Which row of [`PIECES`] takes this, if any does. The kind only: a steak
/// gone a stage stale is still a steak to roast (its age is lost with the
/// cooking, as it is in the fire's screen).
pub fn piece_of(raw: BlockId) -> Option<usize> {
    PIECES.iter().position(|p| p.raw == block_kind(raw))
}

const FACING_MASK: BlockId = 0b11 << VARIANT_SHIFT;

/// **The piece went on not fresh**: the variant's third bit, the one the
/// side down leaves free.
///
/// A piece taken off still raw comes off as old as it went on
/// ([`off_the_spit`]). It used to come off as its bare kind -- fresh -- so a
/// steak a day from rotting, put on and taken straight off with a crouch,
/// was a new steak: the spit was a way round the whole of the larder. The
/// exact age is the server's, beside the heat (`logic::spits`), because
/// eight stages do not fit in one bit; this bit is what is left of it
/// after a restart, when the table is empty and the only honest answer is
/// "it was old" -- the oldest it could have been, so that no restart makes
/// meat younger.
///
/// Rejected: refusing a stale piece at the spit. A steak gone a stage is
/// still a steak to roast, and the cooking is what was always meant to
/// forgive its age (as the fire's screen does).
pub const STALE: BlockId = 0b100 << VARIANT_SHIFT;

/// The spit with the piece of row `piece` on it, side `facing` down.
pub fn loaded(piece: usize, facing: u8) -> BlockId {
    debug_assert!(piece < PIECES.len());
    let piece = piece as BlockId;
    let wood = ((piece & 0b11) << WOOD_LOW_SHIFT) | if piece & 0b100 != 0 { WOOD_HIGH_BIT } else { 0 };
    BLOCK_SPIT_LOADED | wood | (BlockId::from(facing % 4) << VARIANT_SHIFT)
}

/// Which row of [`PIECES`] is on this spit; `None` for a bare one or
/// anything else.
pub fn piece(id: BlockId) -> Option<usize> {
    if block_kind(id) != BLOCK_SPIT_LOADED {
        return None;
    }
    let low = (id >> WOOD_LOW_SHIFT) & 0b11;
    let high = BlockId::from(id & WOOD_HIGH_BIT != 0);
    Some(usize::from(low | (high << 2))).filter(|&p| p < PIECES.len())
}

/// Which side of the piece faces the fire, 0 to 3.
pub fn facing(id: BlockId) -> u8 {
    ((id & FACING_MASK) >> VARIANT_SHIFT) as u8
}

/// The spit a quarter turn on.
pub fn turned(id: BlockId) -> BlockId {
    match piece(id) {
        Some(p) => loaded(p, (facing(id) + 1) % 4) | (id & STALE),
        None => id,
    }
}

/// Is this an id the game could have written?
pub fn is_valid(id: BlockId) -> bool {
    match block_kind(id) {
        BLOCK_SPIT => id == BLOCK_SPIT,
        BLOCK_SPIT_LOADED => {
            let rest = id & !KIND_MASK & !WOOD_MASK & !FACING_MASK & !STALE;
            rest == 0 && piece(id).is_some()
        }
        _ => false,
    }
}

/// The heat each side of a piece has had, in seconds of a steady fire.
/// Index 0 is the side that was down when the piece went on.
pub type Sides = [f32; 4];

/// `seconds` over a fire of `heat` (`heat_of`) with side `down` facing it.
pub fn roast(sides: &mut Sides, down: u8, heat: f32, seconds: f32) {
    for (k, side) in sides.iter_mut().enumerate() {
        let from_down = (k + 4 - usize::from(down % 4)) % 4;
        *side += heat * seconds * share(from_down);
    }
}

/// How a side looks and eats, from the heat it has had.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Doneness {
    Raw,
    Browned,
    Done,
    Charred,
}

/// What a side with `heat` seconds is, for a piece of row `piece`.
pub fn doneness(piece: usize, heat: f32) -> Doneness {
    let p = PIECES[piece];
    if heat >= p.charred() {
        Doneness::Charred
    } else if heat >= p.done {
        Doneness::Done
    } else if heat >= p.done * 0.5 {
        Doneness::Browned
    } else {
        Doneness::Raw
    }
}

/// **What comes off the spit**: the item, and how well it was made.
///
/// * **A side still raw** -- under half of what it wants -- and the piece
///   comes off as it went on: raw, to be put back or thrown in the fire.
/// * **A side charred**, and it comes off cooked but at the bottom of the
///   scale (`quality`), a roast with a black crust on it: it feeds less and
///   keeps worse than one the embers did.
/// * **Every side done**, and it comes off at the top of the scale, finer
///   the more evenly it was turned -- the spit's whole promise, and what
///   the fire's screen cannot give.
/// * **Browned but not all done** -- pink at the bone -- cooked, middling.
pub fn roasted(piece: usize, sides: &Sides) -> (BlockId, crate::quality::Quality) {
    use crate::quality::Quality;
    let p = PIECES[piece];
    let worst = sides.iter().map(|&h| doneness(piece, h)).min().unwrap_or(Doneness::Raw);
    let best = sides.iter().map(|&h| doneness(piece, h)).max().unwrap_or(Doneness::Raw);
    if worst == Doneness::Raw {
        return (p.raw, Quality::PLAIN);
    }
    if best == Doneness::Charred {
        return (p.roast, Quality::from_byte(CHARRED_QUALITY));
    }
    if worst == Doneness::Browned {
        return (p.roast, Quality::from_byte(PINK_QUALITY));
    }
    // Every side in the window between done and charred: the finer the
    // more evenly, which is how much of the window the sides spread over.
    let low = sides.iter().copied().fold(f32::MAX, f32::min);
    let high = sides.iter().copied().fold(f32::MIN, f32::max);
    let spread = ((high - low) / (p.charred() - p.done)).clamp(0.0, 1.0);
    let byte = f32::from(EVEN_QUALITY) - spread * f32::from(EVEN_QUALITY - DONE_QUALITY);
    (p.roast, Quality::from_byte(byte.round() as u8))
}

/// **What comes off the spit `block`, as old as it went on**: [`roasted`],
/// and a piece that comes off raw keeps its age -- `stage` if the server
/// knew it (`logic::spits`), and otherwise the oldest it could have been if
/// the spit says it went on [`STALE`]. A roast is as young as the cooking,
/// as it is out of the fire's screen.
pub fn off_the_spit(block: BlockId, sides: &Sides, stage: Option<u8>) -> Option<(BlockId, crate::quality::Quality)> {
    let piece = piece(block)?;
    let (item, quality) = roasted(piece, sides);
    if item != PIECES[piece].raw {
        return Some((item, quality));
    }
    let stage = stage.unwrap_or(if block & STALE != 0 { crate::food::LAST_ROT_STAGE } else { 0 });
    Some((crate::food::with_rot_stage(item, stage), quality))
}

/// The quality byte of a roast every side of which came off at the same
/// heat; one that only just made it with a side at each edge of the window
/// comes off at [`DONE_QUALITY`].
pub const EVEN_QUALITY: u8 = 250;
/// ...the floor of a roast done all round.
pub const DONE_QUALITY: u8 = 190;
/// A roast pink at the bone: middling.
pub const PINK_QUALITY: u8 = 110;
/// A roast with a side burnt black: the bottom of the scale.
pub const CHARRED_QUALITY: u8 = 15;

/// What a use at a spit does. See [`gesture`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gesture {
    /// One of what is in the hand goes on, and the spit becomes this.
    Put(BlockId),
    /// The empty hand turns the spit a quarter.
    Turn,
    /// The piece comes off (as [`roasted`] says) and the spit is bare.
    Take,
    /// Nothing, and the player is told why.
    Refused(crate::notice::Notice),
    /// Nothing, and nothing to say.
    Nothing,
}

/// **A use at a spit**, from the block, the hand and the crouch:
///
/// * a piece of meat or a fish in hand at a bare spit goes on;
/// * an empty hand turns a loaded spit, or crouched takes the piece off;
/// * anything else is refused and said.
pub fn gesture(block: BlockId, held: Option<BlockId>, crouching: bool) -> Gesture {
    use crate::notice::Notice;
    if !is_spit(block) {
        return Gesture::Nothing;
    }
    let on = piece(block);
    match (on, held) {
        (None, Some(held)) => match piece_of(held) {
            Some(p) => {
                let stale = if crate::food::rot_stage(held) > 0 { STALE } else { 0 };
                Gesture::Put(loaded(p, 0) | stale)
            }
            None => Gesture::Refused(Notice::SpitWillNotTake),
        },
        (None, None) => Gesture::Nothing,
        (Some(_), None) if crouching => Gesture::Take,
        (Some(_), None) => Gesture::Turn,
        (Some(_), Some(held)) if piece_of(held).is_some() => Gesture::Refused(Notice::SpitHoldsMeat),
        (Some(_), Some(_)) => Gesture::Refused(Notice::SpitTurnOrTake),
    }
}

/// Is a held use at this spit the turning -- an empty hand, standing, at a
/// spit with a piece on it?
pub fn turns_by_holding(block: BlockId, held: Option<BlockId>, crouching: bool) -> bool {
    held.is_none() && !crouching && piece(block).is_some()
}

#[cfg(test)]
#[path = "spit_tests.rs"]
mod tests;
