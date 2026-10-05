//! When a bolt falls and where it lands: the server's half of
//! `primitive_shared::lightning`, which holds the rules and the reasons
//! for every number here.
//!
//! ## What is here
//!
//! A countdown, the same shape as the sky's own (`logic::weather::Sky`):
//! while a storm is overhead it runs down, and when it reaches nothing a
//! bolt is due. It is **not** stepped when the sky is anything else, so
//! a world that never storms never does any of this.
//!
//! And the draw: a handful of columns near a player, their top blocks
//! found, the best one taken. Everything that decides "best" is in the
//! rules (`lightning::attraction`); what is here is the looking, which
//! is the part that costs block reads and therefore the part that has to
//! be bounded.
//!
//! ## What is not here
//!
//! What a strike *does* -- the fire, the scorched turf, the blow to
//! whoever was standing there, the message every client draws a flash
//! from. That is the tick loop's, for the reason a mechanic's block
//! changes always are: it takes locks this file does not hold and it
//! broadcasts, and a simulation that broadcasts is one that cannot be
//! tested without a socket.
//!
//! ## What is not saved
//!
//! The countdown. A storm that was half way to its next bolt when the
//! server stopped starts counting again when it comes back, which is a
//! difference of under two minutes in a thing that is random anyway --
//! and a saved file for it would be a file to version.

use primitive_shared::lightning::{
    attraction, CANDIDATES, NEAREST, REACH, SEARCH_ABOVE, SEARCH_BELOW, STRIKE_GAP_SECONDS,
};
use primitive_shared::types::{is_air, BlockId};
use primitive_shared::weather::Weather;
use primitive_shared::wildfire::fuel;

use crate::logic::falling::BlockWorld;
use crate::logic::rng::Rng;

/// A cell, in global block coordinates. The wildfire's.
pub type Cell = (i32, i32, i32);

/// The storm's clock.
pub struct Storm {
    /// Seconds until the next bolt. Meaningless while the sky is not a
    /// storm -- it is not stepped then.
    remaining: f32,
    rng: Rng,
}

impl Default for Storm {
    fn default() -> Self {
        Self::new()
    }
}

impl Storm {
    pub fn new() -> Self {
        let mut rng = Rng::from_clock();
        let first = rng.range(STRIKE_GAP_SECONDS.start, STRIKE_GAP_SECONDS.end);
        Self { remaining: first, rng }
    }

    /// The same, repeatable. For tests, and for a server whose weather is
    /// the same every run (`weather::Sky::seeded`).
    pub fn seeded(seed: u64) -> Self {
        let mut storm = Self::new();
        storm.rng = Rng::seeded(seed);
        storm.remaining = storm.rng.range(STRIKE_GAP_SECONDS.start, STRIKE_GAP_SECONDS.end);
        storm
    }

    /// Seconds until the next bolt, for `/weather` and the debug line.
    pub fn remaining(&self) -> f32 {
        self.remaining
    }

    /// One tick. `true` means a bolt is due now.
    ///
    /// **Anything but a storm holds the clock where it is** rather than
    /// resetting it: a squall that passes over twice in ten minutes is
    /// one storm as far as a player standing under it is concerned, and a
    /// clock that started again from a fresh roll every time the sky
    /// flickered would put a bolt at the start of each.
    pub fn step(&mut self, weather: Weather, dt: f32) -> bool {
        if weather != Weather::Storm || dt <= 0.0 {
            return false;
        }
        self.remaining -= dt;
        if self.remaining > 0.0 {
            return false;
        }
        self.remaining = self.rng.range(STRIKE_GAP_SECONDS.start, STRIKE_GAP_SECONDS.end);
        true
    }

    /// Which of the players online this bolt is near.
    ///
    /// One bolt near one of them rather than one each: a storm whose
    /// danger scaled with how many people were logged in would be a
    /// storm that punishes a busy server.
    pub fn pick(&mut self, players: usize) -> usize {
        if players <= 1 {
            return 0;
        }
        self.rng.below(players as u32) as usize
    }

    /// Where the next bolt goes, near this player, or `None` if there was
    /// nothing worth striking -- which is what a player deep underground
    /// or out at sea in unloaded country gets.
    ///
    /// `metal` is whether they are carrying metal (`types::tool_tier`);
    /// the caller has already asked whether the sky can see them, because
    /// "I was in a cave and lightning hit me" is the report that makes a
    /// mechanic feel arbitrary.
    ///
    /// **Bounded by construction**: `CANDIDATES` columns, each scanned
    /// over a fixed window of height. A storm therefore costs a few
    /// hundred block reads a minute and nothing between bolts. See the
    /// module note in `primitive_shared::lightning` on the charge map
    /// this is instead of.
    pub fn draw(&mut self, world: &dyn BlockWorld, feet: (f32, f32, f32), metal: bool) -> Option<Cell> {
        let (px, py, pz) = (feet.0.floor() as i32, feet.1.floor() as i32, feet.2.floor() as i32);
        let mut best: Option<(f32, Cell)> = None;
        // The player's own column first, and only when they are carrying
        // metal in the open: an empty-handed player in a field is not a
        // target, which is what keeps a storm a risk rather than a
        // punishment for being outdoors. See `lightning::METAL`.
        let consider = |score: f32, at: Cell, best: &mut Option<(f32, Cell)>| {
            if best.is_none_or(|(had, _)| score > had) {
                *best = Some((score, at));
            }
        };
        // ...and only when they are the top of their own column, which
        // is what "in the open" means and what makes this safe to ask
        // without a sky test of its own: a player in a cave or under a
        // roof has a hill or a ceiling above them, and the bolt that
        // lands on it is not theirs.
        if metal {
            if let Some(top) = top_of(world, px, pz, py) {
                if top.1 <= py {
                    consider(attraction(top.1, py, false, true), top, &mut best);
                }
            }
        }
        for _ in 0..CANDIDATES {
            // A ring rather than a disc: a bolt is a thing that happens
            // over there. The player's own column gets in only by the
            // branch above, and on its own terms.
            let (dx, dz) = self.offset();
            let (gx, gz) = (px + dx, pz + dz);
            let Some(top) = top_of(world, gx, gz, py) else {
                continue;
            };
            let burns = world
                .block(top.0, top.1, top.2)
                .is_some_and(|block| fuel(block).is_some());
            consider(attraction(top.1, py, burns, false), top, &mut best);
        }
        best.map(|(_, at)| at)
    }

    /// Where one candidate is, relative to the player: anywhere within
    /// reach that is not right on top of them.
    ///
    /// **The hole in the middle is round, and it was square.** Drawing
    /// each axis in `NEAREST..REACH` separately excludes the whole cross
    /// through the player -- so the tree eight blocks due east of them,
    /// the one thing a storm ought to hit, could not be drawn at all
    /// while a tree eight north *and* eight east could. A round hole is
    /// the rule as it was meant: a bolt falls somewhere near, but not on
    /// a player who has given it no reason to.
    ///
    /// Bounded tries rather than a loop until it lands: four rejections
    /// in a row is a chance in a thousand, and the fallback is a point on
    /// the ring, which is a perfectly good candidate.
    fn offset(&mut self) -> (i32, i32) {
        for _ in 0..4 {
            let dx = self.rng.range(-(REACH as f32), REACH as f32) as i32;
            let dz = self.rng.range(-(REACH as f32), REACH as f32) as i32;
            if dx * dx + dz * dz >= NEAREST * NEAREST {
                return (dx, dz);
            }
        }
        (REACH, 0)
    }
}

/// The top block of a column: the highest cell in the search window that
/// is not air, with its height. `None` where the chunk is not loaded or
/// the whole window is empty.
///
/// The window is a band round the player's own height (`SEARCH_ABOVE`,
/// `SEARCH_BELOW`) rather than the whole column, which is what keeps this
/// a fixed cost per candidate. A bolt therefore cannot find the roof of a
/// mountain a player is standing at the foot of -- correctly: what they
/// can see is the country they are in.
fn top_of(world: &dyn BlockWorld, gx: i32, gz: i32, feet: i32) -> Option<Cell> {
    let top = (feet + SEARCH_ABOVE).min(primitive_shared::types::CHUNK_SIZE_Y as i32 - 1);
    let bottom = (feet - SEARCH_BELOW).max(0);
    (bottom..=top)
        .rev()
        .find(|&y| world.block(gx, y, gz).is_some_and(|block: BlockId| !is_air(block)))
        .map(|y| (gx, y, gz))
}

#[cfg(test)]
#[path = "lightning_tests.rs"]
mod tests;
