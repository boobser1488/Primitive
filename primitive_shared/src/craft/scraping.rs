//! **Scraping a hide**: a fresh skin laced into its frame, fleshed and
//! dehaired with a knife, cell by cell. The first craft on `handwork`.
//!
//! ## Where it sits in the hide's road
//!
//! A carcass is cut with a knife into meat and a skin (`butchery`, the
//! server's `corpses`); the skin goes into a hide frame (`rack::Trade::
//! Skins`) and the weather cures it into leather over twelve minutes
//! (`rack::CURE_SECONDS`, the server's `drying`). That road is unchanged and
//! still the whole road for a player who never picks up a knife at the
//! frame: a skin laced in raw cures into one leather, as it always did.
//!
//! What this adds is the step a tanner never skips, between lacing and
//! drying: **a knife at a frame with a fresh skin in it** opens the work, and
//! what comes off the frame depends on it. A skin fleshed clean cures into
//! two leather -- the unscraped one keeps only its sound middle, the edges
//! where the fat stayed on going hard and cracking -- and a skin torn
//! through in too many places is no hide at all: it is cut into cord there
//! and then ([`CORD_FROM_SCRAP`]).
//!
//! ## The decision
//!
//! "A mechanic should create a decision, not a chore." If scraping had one
//! correct way it would be a chore with a screen. What makes it a decision
//! is three things pulling against each other, and every one of them is a
//! property of the skin the player can *see*:
//!
//! * **A pass takes a layer off every cell it crosses**, and a cell
//!   scraped past clean is cut thin -- and the next pass over a thin cell
//!   tears it. The back is thick (three passes), the flanks less, the belly
//!   and the legs one, and the seed moves every cell a layer either way. So
//!   a long stroke down the hide is fast over the back and tears the belly
//!   it ends on; the careful player reads the picture and lays short strokes
//!   where the fur is uneven and long ones where it is even.
//! * **The belly has no give** (`Cell::give` of nought): clean, the next
//!   pass tears it with nothing thin in between -- and here and there the
//!   seed has thinned a flank the same way (an old scar, a patch worn by a
//!   saddle of a pack). The picture shows those cells pale, so a player who
//!   looks before they drag knows which cells forgive a second pass.
//! * **The skin stiffens** ([`WORK_MS`]): seventy-five seconds and it can
//!   no longer be worked, the fat set into it. That is what makes a long
//!   stroke worth its risk, and what makes the drag's speed matter: a knife
//!   drawn faster than [`SKIP_MS`] a cell chatters over the skin and takes
//!   nothing from the cells it skipped. Fast is not free, and slow runs out.
//!
//! ## Rejected
//!
//! * **A stroke takes a layer off a *whole row*.** Simpler to play and to
//!   draw, and it made the hide a sliding puzzle with one answer: the rows
//!   are the rows, and the only choice was their order.
//! * **Unscraped cells cost nothing, holes are the only penalty.** Then the
//!   best play is to scrape nothing and take the frame's one leather, and the
//!   game exists only for players who want to lose it. A cell left furred is
//!   worth part of a cell (`judge`), so the frame pays for work done.
//! * **Resumable work**: the half-scraped hide kept on the server and taken
//!   up again later. Real fleshing is one sitting while the skin is fresh,
//!   and a resumable hide is state that has to outlive a restart, a skin
//!   lifted off the frame, and a second player -- three places to lose it
//!   or to duplicate it. **The work done stands**: CANCEL after a stroke is
//!   a hide judged as it was left, the way a blow that knocks the knife away
//!   is (`ServerMessage::WorkInterrupted`). Cancelled before the first stroke
//!   it is the skin it was.
//! * **Quality on the leather.** The scraped skin carries the judgement
//!   (`quality`, in the stack's word, shown as a word under it) and the
//!   frame turns that into *how much* leather comes off ([`leather_from`]).
//!   Marked leather would never stack with plain leather, in the one
//!   material a tannery makes in quantity, and nothing a garment is made of
//!   reads the quality of its inputs -- the word would have said something
//!   and done nothing.
//!
//! ## What the tool does
//!
//! The knife's kind and its state are the slip ([`knife_slip`]): the chance
//! a pass catches and bites twice, which on a cell with one layer left is a
//! thin cell, and on a belly a hole. A blunt flint knife slips one pass in
//! five; a sharp iron one one in fifty. Every sitting wears the knife a
//! point, and every two holes a point more ([`knife_wear`]). The frame is
//! the bench; a skin laid on a log and scraped there is the by-hand way this
//! has not built yet.

use crate::handwork::{draw, Hand, Piece, Tally};
use crate::inventory::Stack;
use crate::quality::{Band, Quality};
use crate::types::{block_kind, BlockId, BLOCK_BEAR_HIDE, BLOCK_HIDE, BLOCK_PELT};

/// How long a skin stays workable on its frame, from the moment the work
/// opens: seventy-five seconds.
///
/// Long enough to scrape a deer's hide cell by cell with short strokes, if
/// the player does nothing else -- about a second a cell-layer -- and short
/// enough that long strokes are worth their risk. See the module note.
pub const WORK_MS: u32 = 75_000;

/// Under this between two cells of one stroke, the knife skips the second.
///
/// Forty-five milliseconds a cell: a cell is a finger wide, so this is a
/// stroke of about twenty cells a second -- a flick, not a drag. A brisk
/// stroke across the whole hide in half a second still bites every cell;
/// a swipe does not.
pub const SKIP_MS: u32 = 45;

/// The floor between two cells of one stroke: faster than any hand drags.
/// Ten milliseconds is a hundred cells a second.
pub const HAND_MS: u32 = 10;

/// The floor between lifting the knife and laying it down again: a finger
/// lifted and put back takes longer than this, and a mouse button released
/// and pressed again does too.
pub const LIFT_MS: u32 = 40;

/// Nothing before this: the screen has barely opened.
pub const FIRST_MS: u32 = 120;

/// A blow at least this heavy through the armour knocks the knife off the
/// hide and ends the sitting (`ServerMessage::WorkInterrupted`).
///
/// **The blow that dazes**, because the question is the same: was it heavy
/// enough to take a person's attention off what their hands were doing? A
/// punch is not; a wolf's bite, a boar's tusk or a club is.
pub const INTERRUPTS_FROM: f32 = crate::combat::DAZES_FROM;

/// What a skin torn past saving is cut into instead: two lengths of cord,
/// the rawhide thong a torn skin has always been good for.
pub const CORD_FROM_SCRAP: u32 = 2;

/// Is this a skin the frame takes, and so a skin a knife can scrape?
pub fn is_skin(block: BlockId) -> bool {
    matches!(block_kind(block), BLOCK_HIDE | BLOCK_PELT | BLOCK_BEAR_HIDE)
}

/// The chance a pass of this knife catches and bites twice, 0..0.35.
///
/// **The kind sets the floor and the state does the rest.** A flint edge is
/// a row of tiny teeth and catches where a forged one glides; a worn knife
/// (`Stack::condition`) has lost its line, and a dull one
/// (`tools::edge_factor`) has to be pressed, and a pressed knife slips. Not a
/// knife at all is the worst there is, though the server never opens the
/// work for one.
pub fn knife_slip(knife: Option<Stack>) -> f32 {
    use crate::types::{BLOCK_BRONZE_KNIFE, BLOCK_COPPER_KNIFE, BLOCK_FLINT_KNIFE, BLOCK_IRON_KNIFE};
    let Some(knife) = knife.filter(|stack| crate::types::is_knife(stack.block)) else {
        return 0.35;
    };
    let floor = match block_kind(knife.block) {
        BLOCK_FLINT_KNIFE => 0.08,
        BLOCK_COPPER_KNIFE => 0.05,
        BLOCK_BRONZE_KNIFE => 0.035,
        BLOCK_IRON_KNIFE => 0.02,
        _ => 0.08,
    };
    let worn = 0.10 * (1.0 - knife.condition());
    let dull = 0.25 * (1.0 - crate::tools::edge_factor(knife.block));
    (floor + worn + dull).clamp(0.0, 0.35)
}

/// The hand a skin is scraped with. One rule set for everybody: the only
/// thing that differs between two players is the knife ([`knife_slip`]).
pub fn hand(slip: f32) -> Hand {
    Hand {
        hand_ms: HAND_MS,
        lift_ms: LIFT_MS,
        first_ms: FIRST_MS,
        skip_ms: SKIP_MS,
        slip: slip.clamp(0.0, 1.0),
        limit_ms: WORK_MS,
    }
}

/// A deer's, a boar's, a horse's skin, laid out flat: the spine along the
/// middle, the flanks either side, the belly at the edges and the legs at
/// the corners. The digits are the passes each cell takes before the seed
/// moves them.
const HIDE: [&str; 6] = ["11....11", ".122221.", "12333321", "12333321", ".122221.", "11....11"];

/// A bear's: the same shape, the back a pass thicker with the fat a bear
/// carries into the winter.
const BEAR: [&str; 6] = ["11....11", ".233332.", "23444432", "23444432", ".233332.", "11....11"];

/// A small fur -- a hare's, a fox's, a wolf's, a beaver's: smaller, and
/// thin all over.
const PELT: [&str; 4] = [".1221.", "122221", "122221", ".1221."];

/// The skin `skin` laid on its frame, from the server's seed.
///
/// **The seed moves every cell a layer either way and thins a few flanks**,
/// so no two hides are the same hide and a player cannot learn the one
/// stroke that scrapes them all -- while the shape stays a skin's: the back
/// is always thicker than the belly, because a hide that was thick at the
/// belly would be a hide nobody could read.
pub fn lay_out(seed: u32, skin: BlockId) -> Piece {
    let (rows, deepest): (&[&str], u8) = match block_kind(skin) {
        BLOCK_BEAR_HIDE => (&BEAR, 4),
        BLOCK_PELT => (&PELT, 2),
        _ => (&HIDE, 3),
    };
    // The belly and the legs have no give; anything thicker has one.
    let mut piece = Piece::from_rows(rows, |_, _| 0);
    for (index, cell) in piece.cells.iter_mut().enumerate() {
        let n = index as u32;
        if !cell.present {
            continue;
        }
        let layers = cell.start;
        cell.give = u8::from(layers >= 2);
        let roll = draw(seed, n);
        let moved = if roll < 0.2 {
            layers.saturating_sub(1).max(1)
        } else if roll > 0.8 {
            (layers + 1).min(deepest)
        } else {
            layers
        };
        cell.start = moved;
        cell.left = moved;
        // **A thin patch on a flank**, one cell in eight of those that had
        // give: a scar, a place a strap rubbed. Drawn pale on the screen,
        // so it is a thing to see and steer round rather than a trap.
        if cell.give > 0 && draw(seed, 1_000 + n) < 0.125 {
            cell.give = 0;
        }
    }
    piece
}

/// How many holes make a skin scrap: a seventh of it, and never fewer than
/// three -- five on a deer's hide, three on a hare's.
pub fn holes_to_ruin(cells: u32) -> u32 {
    (cells / 7).max(3)
}

/// What a scraped skin is worth, before the person who scraped it is
/// counted in (`quality::Maker`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Judgement {
    /// 0..1: what goes to `Maker::accuracy`.
    pub accuracy: f32,
    pub holes: u32,
    /// Too many holes: cord, not a hide.
    pub ruined: bool,
}

/// Judges a skin as it comes off the knife.
///
/// **A cell scores what it is worth to a tanner**: clean is the whole of
/// it; thin is most of it (seven tenths -- it will be leather, a weak
/// patch in it); furred is a share of what was taken off, up to six tenths
/// for a cell one layer short; torn is nothing. Divided by the cells there
/// are, so a hare's pelt and a bear's hide are judged on the same scale.
pub fn judge(piece: &Piece) -> Judgement {
    let mut sum = 0.0;
    let mut cells = 0u32;
    let mut holes = 0u32;
    for cell in piece.cells.iter().filter(|cell| cell.present) {
        cells += 1;
        sum += if cell.is_broken() {
            holes += 1;
            0.0
        } else if cell.is_thin() {
            0.7
        } else if cell.left == 0 {
            1.0
        } else {
            0.6 * (1.0 - f32::from(cell.left) / f32::from(cell.start.max(1)))
        };
    }
    let accuracy = if cells == 0 { 0.0 } else { sum / cells as f32 };
    Judgement { accuracy, holes, ruined: holes >= holes_to_ruin(cells) }
}

/// How much leather a skin cures into on the frame, by how it was scraped.
///
/// **One for a skin nobody scraped**, which is every skin before this
/// existed and every skin laced in raw since: the frame's old answer, kept.
/// One for a poor or plain scraping too -- the mini-game is never a worse
/// deal than not playing it, `minigame::verdict`'s promise -- and two for a
/// good or a fine one. What a torn skin costs is the hide itself
/// ([`CORD_FROM_SCRAP`]), which is where the risk is.
pub fn leather_from(quality: Quality) -> u32 {
    match quality.band() {
        None | Some(Band::Poor) | Some(Band::Plain) => 1,
        Some(Band::Good) | Some(Band::Fine) => 2,
    }
}

/// How many points of wear a sitting takes off the knife: one, and one more
/// for every two holes -- a knife that went through the skin went into the
/// frame's lacing behind it.
pub fn knife_wear(holes: u32) -> u32 {
    1 + holes / 2
}

/// How a sitting ended, as the screen is told it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Ending {
    /// Nothing was scraped: the skin is on its frame as it was.
    Untouched,
    /// Scraped, and judged: what it will cure into.
    Scraped { quality: Quality, leather: u8 },
    /// Torn past saving, and cut into cord.
    Ruined { cord: u8 },
}

/// How far the work has got, as the line on the screen says it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    /// Not a pass yet.
    Fresh,
    /// Most of the fur still on.
    Rough,
    /// About half of it off.
    Half,
    /// Nearly clean.
    Mostly,
    /// Clean all over.
    Clean,
}

/// ...and how torn it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tears {
    Whole,
    One,
    Several,
    /// One more hole and it is cord.
    NearScrap,
    Scrap,
}

/// The stage, read off the counts.
pub fn stage(tally: &Tally) -> Stage {
    let taken = tally.start.saturating_sub(tally.left);
    if taken == 0 {
        return Stage::Fresh;
    }
    if tally.left == 0 {
        return Stage::Clean;
    }
    let share = taken as f32 / tally.start.max(1) as f32;
    if share < 0.4 {
        Stage::Rough
    } else if share < 0.75 {
        Stage::Half
    } else {
        Stage::Mostly
    }
}

/// The tears, read off the counts.
pub fn tears(tally: &Tally) -> Tears {
    let ruin = holes_to_ruin(tally.cells);
    match tally.broken {
        0 => Tears::Whole,
        n if n >= ruin => Tears::Scrap,
        n if n + 1 >= ruin => Tears::NearScrap,
        1 => Tears::One,
        _ => Tears::Several,
    }
}

/// How workable the skin still is, `ms` into the sitting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Suppleness {
    Supple,
    Drying,
    Stiffening,
    Stiff,
}

/// See [`Suppleness`]. In words and never a number of seconds, for the
/// reason quality is: a clock with a number on it is a clock a player
/// stares at instead of the hide.
pub fn suppleness(ms: u32) -> Suppleness {
    let share = ms as f32 / WORK_MS as f32;
    if share >= 1.0 {
        Suppleness::Stiff
    } else if share >= 0.85 {
        Suppleness::Stiffening
    } else if share >= 0.6 {
        Suppleness::Drying
    } else {
        Suppleness::Supple
    }
}

#[cfg(test)]
#[path = "scraping_tests.rs"]
mod tests;
