//! Boards in the rain, on the server: the clock that greys and rots what
//! is left out. The rules -- what weathers, what is wet, how long a stage
//! takes and what rotten does -- are `primitive_shared::weathering`, with
//! the argument for each; this is where and how often the rain is asked.
//!
//! ## Where it looks
//!
//! **The snow's shape** (`logic::snowfall`): a pass a second, a handful of
//! random columns round each player, each walked down from above to the
//! first thing that stops the sky. If that is a board that still weathers,
//! it rolls for its next stage. Nothing is kept per board, and a dry sky
//! costs one comparison.
//!
//! ## Only near somebody, and why that is not the fish trap's debt
//!
//! A fish trap out of sight is owed its steps (`logic::fishing`), because
//! a trap is *for* working while nobody is there. Rot is the other kind of
//! clock -- the carrion's (`logic::carrion`): a cost, and a cost that is
//! only paid where somebody is looking is a favour, not a cheat. The debt
//! would also need a list of where the boards are, and the boards are
//! everything anybody ever built; a trap is one cell a player chose to set.
//! So a house rots while its owner lives in it, which is the house the
//! owner is deciding about, and a camp abandoned on the other side of the
//! world is as it was left.
//!
//! ## Two players at one house
//!
//! Each player's square is sampled on its own, so a board two players both
//! stand near is looked at twice as often. The chance each look is given is
//! divided by how many squares hold the column, so a house with a guest in
//! it does not rot at twice the rate of the same house alone.

use primitive_shared::protocol::BlockChange;
use primitive_shared::types::{blocks_the_sky, BlockId, CHUNK_SIZE_Y};
use primitive_shared::weathering::{is_wet, stage_chance, weathered, weathering, weathers};

use crate::logic::falling::BlockWorld;
use crate::logic::rng::Rng;

/// Seconds between passes.
const INTERVAL: f32 = 1.0;

/// Columns each player's neighbourhood is looked at, a pass. The snow's
/// number: a roof is looked at every couple of minutes, and a stage is a
/// matter of months, so looking more often would buy nothing but reads.
const COLUMNS_PER_PLAYER: usize = 64;

/// How far from a player boards weather, in blocks: the snow's, which is
/// already about a camp and the fields round it.
const RADIUS: i32 = 48;

/// How far above and below a player a roof is looked for.
const ABOVE: i32 = 32;
const BELOW: i32 = 32;

type Cell = (i32, i32, i32);

pub struct Weathering {
    since: f32,
    /// Seconds since anything last fell. Starts dry: a world loaded in fine
    /// weather has no wet boards to remember.
    dry_for: f32,
    rng: Rng,
}

impl Default for Weathering {
    fn default() -> Self {
        Self::new()
    }
}

impl Weathering {
    pub fn new() -> Self {
        Self { since: 0.0, dry_for: f32::INFINITY, rng: Rng::from_clock() }
    }

    /// The same, repeatable, for tests.
    pub fn seeded(seed: u64) -> Self {
        Self { since: 0.0, dry_for: f32::INFINITY, rng: Rng::seeded(seed) }
    }

    /// Notes the sky for this tick, and says whether a pass is due.
    ///
    /// Every tick, not only on a pass, so the boards start drying the tick
    /// the rain stops rather than up to a second later.
    pub fn due(&mut self, dt: f32, falling: bool) -> bool {
        self.dry_for = if falling { 0.0 } else { self.dry_for + dt };
        self.since += dt;
        if self.since < INTERVAL {
            return false;
        }
        self.since = (self.since - INTERVAL).min(INTERVAL);
        true
    }

    /// One pass: every board it finds wet under the sky rolls for a stage.
    ///
    /// `day_seconds` is the length of the world's day, because a stage is
    /// counted in days (`weathering::WET_DAYS_PER_STAGE`) and a server can
    /// set its own day.
    pub fn pass(&mut self, world: &dyn BlockWorld, around: &[Cell], day_seconds: f32) -> Vec<BlockChange> {
        let mut changed = Vec::new();
        if around.is_empty() || day_seconds.is_nan() || day_seconds <= 0.0 || !is_wet(false, self.dry_for / day_seconds) {
            return changed;
        }
        let span = (RADIUS * 2 + 1) as u32;
        // How much wet time one look at a column stands for: a column is
        // looked at `COLUMNS_PER_PLAYER` times in `span * span` a pass, so
        // on average once every this many passes.
        let look_days = INTERVAL * (span * span) as f32 / COLUMNS_PER_PLAYER as f32 / day_seconds;
        for &(px, py, pz) in around {
            for _ in 0..COLUMNS_PER_PLAYER {
                let x = px + self.rng.below(span) as i32 - RADIUS;
                let z = pz + self.rng.below(span) as i32 - RADIUS;
                let Some((at, board)) = Self::rained_on(world, x, py, z) else {
                    continue;
                };
                // **A butcher's table left out is washed by the rain**, a
                // level of blood a look while it is falling
                // (`butchery::rinsed`) -- a few showers to clean, where a jug
                // does it at once. Only while it falls: a wet table does not
                // scrub itself.
                if primitive_shared::butchery::is_table(board) {
                    if self.dry_for < INTERVAL && primitive_shared::butchery::blood(board) > 0 {
                        let rinsed = primitive_shared::butchery::rinsed(board);
                        world.set(at.0, at.1, at.2, rinsed);
                        changed.push(BlockChange { global_x: at.0, global_y: at.1, global_z: at.2, block_id: rinsed });
                    }
                    continue;
                }
                if !weathers(board) {
                    continue;
                }
                let watchers = around
                    .iter()
                    .filter(|&&(ox, _, oz)| (x - ox).abs() <= RADIUS && (z - oz).abs() <= RADIUS)
                    .count()
                    .max(1);
                if !self.rng.chance(stage_chance(look_days / watchers as f32)) {
                    continue;
                }
                let aged = weathered(board, weathering(board) + 1);
                world.set(at.0, at.1, at.2, aged);
                changed.push(BlockChange { global_x: at.0, global_y: at.1, global_z: at.2, block_id: aged });
            }
        }
        changed
    }

    /// The first thing in a column, walking down from above, that stops the
    /// sky -- which is the thing the rain lands on -- and where it is.
    ///
    /// `None` for a column with nothing in reach, and for one that runs into
    /// a chunk nobody has loaded: unloaded is left alone, as everywhere a
    /// pass reads.
    fn rained_on(world: &dyn BlockWorld, x: i32, from_y: i32, z: i32) -> Option<(Cell, BlockId)> {
        let top = (from_y + ABOVE).min(CHUNK_SIZE_Y as i32 - 1);
        let bottom = (from_y - BELOW).max(0);
        for y in (bottom..=top).rev() {
            let block = world.block(x, y, z)?;
            // ...or a butcher's table, which lets light by and still takes
            // the rain on its top.
            if blocks_the_sky(block) || primitive_shared::butchery::is_table(block) {
                return Some(((x, y, z), block));
            }
        }
        None
    }
}

#[cfg(test)]
#[path = "weathering_tests.rs"]
mod tests;
