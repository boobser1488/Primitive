//! **What a wood fire leaves of a tree once it is out**: a snag standing
//! shorter than the tree was, with bare black limbs, or a trunk lying in the
//! ash beside its stump.
//!
//! ## What the owner asked for
//!
//! After a forest fire every tree was the same thing: its trunk charred where
//! it stood, every twig and leaf gone, and nothing else -- a column of black
//! cubes a conifer's height, or an oak's black post with a stump of a limb.
//! A burnt wood was a field of identical poles, and "палки из кубов" was the
//! report. A real burn is a mess of heights: snags snapped off at a half or
//! two thirds, a few still nearly whole with their bare branches, and trunks
//! that burnt through at the foot lying every which way in the ash.
//!
//! ## How a tree's fate is chosen: by where it stood
//!
//! [`fate`] reads a hash of the tree's foot -- the cell of its lowest piece
//! of trunk -- and nothing else. Not `Rng::from_clock`, and not the moment
//! it went out:
//!
//! * the server decides, and every client is told the blocks, so the dice
//!   would not split client from server -- but **a save and a load must
//!   agree**, and so must two runs of the same scenario. A tree that went
//!   out after a restart and fell a different way from the one a player
//!   saw on a test run is a bug nobody can repeat.
//! * the hash is of the place, as `wildfire::catch_threshold`'s is, so a
//!   grove does not fall in step: neighbours a cell apart have unrelated
//!   fates, heights and sides, and there are no rows.
//!
//! Rejected: **a fate per wood**, firs falling and oaks standing. It is
//! truer for a few species and it puts the same tree in every place, which
//! is the picture this replaces. Rejected too: **a fate decided when the
//! tree catches**, carried on the fire's books until it goes out. It would
//! be one more thing to save, for no reason a player could see: nothing
//! about a tree changes between catching and going out that the fate needs.
//!
//! ## The two fates, and their shares
//!
//! * [`Fate::Falls`], two trees in five: burnt through at the foot, it goes
//!   over by the felling's own rules (`logic::felling` on the server --
//!   `lay_timber` for the lane, `topple` for where it rests, the same lanes
//!   through walls and over lips an axe gets) and lies as charred logs. A
//!   stump of one piece, or two on a tall trunk, stays where it stood.
//! * [`Fate::Snaps`], the rest: it stands, cut down to between two fifths
//!   and all of its height ([`KEEP_LEAST`]), and the top that broke off
//!   comes down beside it the same way a felled tree does. Bare black
//!   branches ([`stubs`]) stand out of the snag at a few heights -- a burnt
//!   tree's twigs are gone (`wildfire::burnt` takes a twig to air), and
//!   without them a snag was a post.
//!
//! Two in five is about what a stand-replacing fire leaves lying within the
//! first years; more on the ground than standing read as a felled wood, and
//! fewer read as the poles again.
//!
//! **Which side it goes over is the hash's too** ([`Fate`]'s `toward`):
//! a burnt trunk has no crown left to lean it and nobody swung an axe, so
//! the felling's lean and feller would tip every tree in the burn the same
//! way -- its first direction, north. The hashed side is passed to the
//! felling as a palm's lean is (`lay_timber`'s `heading`): tried first, and
//! the others in their order if the tree cannot lie that way.

use crate::types::{piece_in, BlockId, BLOCK_CHARRED_LOG};

/// A cell, in global block coordinates.
pub type Cell = (i32, i32, i32);

/// What becomes of one tree a fire has burnt out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fate {
    /// Burnt through at the foot: it goes over toward `toward`, one step
    /// along x or z, and the lowest `stump` pieces of its trunk stay.
    Falls { stump: i32, toward: (i32, i32) },
    /// It stands, `keep` pieces of its trunk tall; what was over that broke
    /// off and goes over toward `toward`.
    Snaps { keep: i32, toward: (i32, i32) },
}

/// How many trees in [`FALLS_OUT_OF`] fall. See the module note.
pub const FALLS: u32 = 2;
/// See [`FALLS`].
pub const FALLS_OUT_OF: u32 = 5;

/// The least of its height a snag keeps. Two fifths: lower than that and
/// a tall fir is a stump with nothing to read in it, and the wood a fire
/// leaves is tall -- the snags are what is seen of it from a hill.
pub const KEEP_LEAST: f32 = 0.4;

/// The shortest snag, in pieces. A trunk shorter than this stands as it is:
/// a sapling's two black sticks have nothing to break.
pub const SHORTEST: i32 = 3;

/// The trunk a stump of two stands under: shorter trunks leave one.
const TWO_STUMP_FROM: i32 = 8;

/// The four sides, in the felling's order (north, east, south, west).
pub const SIDES: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];

/// A hash of the foot and a salt: the one roll a burnt tree has.
fn roll(foot: Cell, salt: u32) -> u32 {
    let mut h = (foot.0 as u32).wrapping_mul(0x9E37_79B1)
        ^ (foot.1 as u32).wrapping_mul(0x85EB_CA77)
        ^ (foot.2 as u32).wrapping_mul(0xC2B2_AE3D)
        ^ salt.wrapping_mul(0x27D4_EB2F);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297A_2D39);
    h ^ (h >> 15)
}

/// A number in nought to one off the same roll.
fn unit(foot: Cell, salt: u32) -> f32 {
    (roll(foot, salt) & 0xFFFF) as f32 / 65535.0
}

/// **What becomes of the tree whose trunk stood on `foot`**, `height`
/// pieces of it in a straight column. Pure: the same foot and height give
/// the same fate on every server, every client and every load.
pub fn fate(foot: Cell, height: i32) -> Fate {
    let toward = SIDES[(roll(foot, 1) % 4) as usize];
    if height < SHORTEST {
        return Fate::Snaps { keep: height.max(0), toward };
    }
    if roll(foot, 2) % FALLS_OUT_OF < FALLS {
        let stump = if height >= TWO_STUMP_FROM && roll(foot, 3) & 1 == 1 { 2 } else { 1 };
        return Fate::Falls { stump, toward };
    }
    let share = KEEP_LEAST + (1.0 - KEEP_LEAST) * unit(foot, 4);
    let keep = ((height as f32 * share).round() as i32).clamp(SHORTEST.min(height), height);
    Fate::Snaps { keep, toward }
}

/// How wide a burnt conifer's trunk is drawn at `level` (one is the foot)
/// of a trunk `height` pieces tall, in sixteenths: fourteen at the foot down
/// to eight at the top. A snag is given the widths of the tree it was, so it
/// is thick where it broke.
///
/// **A conifer's trunk is a column of log cubes** (`worldgen::place_conifer`)
/// and it chars as cubes (`wildfire::charred`). Left so, every burnt fir was
/// a black pillar a cell square: the column the owner called sticks of
/// cubes. Standing on, it is turned into the charred bark's own pieces
/// (`types::OWN_BARK`), which taper as a trunk does, join the bare branches
/// out of its sides and are walked into at their width -- the oak's and the
/// birch's trunks already are pieces and keep their own widths.
///
/// Rejected: keeping the cubes and only adding branches. The branches join
/// a cube as a stub out of bark (`branch::joins`), so it would draw, and it
/// would still be a pillar from any distance, which is the whole complaint.
pub fn trunk_width(level: i32, height: i32) -> u8 {
    let top = (height - 1).max(1);
    let k = (level - 1).clamp(0, top);
    let width = 14 - (6 * k + top / 2) / top;
    (width as u8) & !1
}

/// One bare branch out of a snag: the trunk's `level` it grows from (one is
/// the foot), the side it points to, how many cells it reaches out (one or
/// two), and whether its end turns up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stub {
    pub level: i32,
    pub side: (i32, i32),
    pub reach: i32,
    pub rises: bool,
}

/// **The bare branches a snag `keep` tall stands with**: two to four, at
/// different heights from a third of the way up to two under its broken
/// top, never two to the same side one above the other.
///
/// What a fire leaves of a crown is its thick wood: the twigs are gone
/// (`wildfire::burnt`) and the boughs stand black. A conifer's branches were
/// never pieces at all -- they were its needles -- and an oak's limbs often
/// burnt through at the twig they narrowed to, so without these a snag of
/// either is a post. Out of the trunk's side, a cell or two, the end of one
/// in two turned up the way a limb grows (`worldgen::branches`), so the
/// silhouette is a tree's and not a coat rack's.
pub fn stubs(foot: Cell, keep: i32) -> Vec<Stub> {
    if keep < SHORTEST {
        return Vec::new();
    }
    // The highest a cell under the break, or two on a snag of five or more:
    // a branch straight under a broken top is a cross on a post, and a snag
    // reads as a snag when its top stands bare over the last branch.
    let low = (keep / 3).max(2);
    let high = if keep >= 5 { keep - 2 } else { keep - 1 };
    if high < low {
        return Vec::new();
    }
    let count = 2 + roll(foot, 10) % 3;
    let span = (high - low + 1) as u32;
    let mut out: Vec<Stub> = Vec::new();
    let mut side = roll(foot, 11) % 4;
    for i in 0..count * 3 {
        if out.len() as u32 == count {
            break;
        }
        let level = low + (roll(foot, 20 + i) % span) as i32;
        // A quarter or a half turn from the last, never the same side: a
        // snag with all its branches to the east is a flag.
        side = (side + 1 + roll(foot, 40 + i) % 2) % 4;
        let stub = Stub {
            level,
            side: SIDES[side as usize],
            reach: 1 + (roll(foot, 60 + i) % 2) as i32,
            rises: roll(foot, 80 + i).is_multiple_of(2),
        };
        // One branch to a cell of trunk, and not one straight over another
        // on the same side, which reads as a ladder.
        if out.iter().any(|s| s.level == level || (s.side == stub.side && (s.level - level).abs() <= 1)) {
            continue;
        }
        out.push(stub);
    }
    out.sort_by_key(|s| s.level);
    out
}

/// The cells of one bare branch out of the trunk piece at `from`, `width`
/// sixteenths across, and the charred piece for each, from the trunk out.
///
/// The first cell is a bough of eight on a trunk of twelve or more and a
/// twig of six on a thinner one, the rest a twig of four: thick where it
/// leaves the trunk, as every branch the generator grows is.
pub fn stub_cells(from: Cell, stub: Stub, width: u8) -> Vec<(Cell, BlockId)> {
    let (dx, dz) = stub.side;
    let first = if width >= 12 { 8 } else { 6 };
    let mut out = vec![((from.0 + dx, from.1, from.2 + dz), piece_in(BLOCK_CHARRED_LOG, first))];
    if stub.reach >= 2 {
        out.push(((from.0 + 2 * dx, from.1, from.2 + 2 * dz), piece_in(BLOCK_CHARRED_LOG, 4)));
    }
    if stub.rises {
        let (ex, ey, ez) = out[out.len() - 1].0;
        out.push(((ex, ey + 1, ez), piece_in(BLOCK_CHARRED_LOG, 4)));
    }
    out
}

#[cfg(test)]
#[path = "snag_tests.rs"]
mod tests;
