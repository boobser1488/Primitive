//! Snow that lies: a snowfall covering the ground round the players, and a
//! thaw taking it back.
//!
//! ## What this is for
//!
//! "Сделай снежную погоду." It already snowed -- the rain turns to flakes
//! wherever the season has pushed the snow line past the ground
//! (`season::falls_as_snow_with_swing`) -- and none of it ever reached the
//! ground: a winter storm over a meadow was a white screen over green grass,
//! and the morning after was the same meadow. Winter was a number on the
//! thermometer and a particle effect. Now a snowfall whitens the ground a
//! column at a time, and a thaw takes it back the same way.
//!
//! ## What it lays, and where
//!
//! **A cover, not a drift** (`BLOCK_SNOW_COVER`): a white sheet on the floor
//! of the air cell over the ground, drawn like ash -- corner to corner, hiding
//! the turf under it. Snow used to come in eighths of a block and does not any
//! more (only liquids carry a depth), and the other thing a snowfall could lay
//! is a whole block of snow, which is a metre of it: a night of that would
//! wall a camp in. A cover is walked through, and a sweep of the hand clears a
//! path.
//!
//! On a level top under open sky only: a whole one, or one lowered a
//! quarter at a time (a lip on a generated slope, a floor dug down), where
//! the cover lies on the real top (`types::coating_rests_at`). Not where a
//! plant or a stone lies (the snow would have to delete it), not on leaves
//! (a crown of white squares), not under a roof, not on water, which is the
//! frost's (`water::Frost`).
//!
//! ## How it deepens
//!
//! "Сделай так, чтобы снег шёл, и добавь ему слои." **A cover that goes on
//! being snowed on becomes a layer** (`dig::is_snow_layer`): a quarter of a
//! block of snow, then a half, then three quarters -- a lowered block of
//! snow, the shape every lip on a hillside already is, so the collider walks
//! up it, the mesher draws it cut to its height and the light lies over it
//! without anything new to learn. One hit of a pass in [`DEEPEN_ODDS`]
//! deepens a cell rather than every one, so a field is white in minutes and
//! knee-deep only after a long fall.
//!
//! **Only on a whole top.** A cover on a lip is drawn on the lip's real top,
//! a quarter or more down its cell (`types::rest_drop`); a layer stands on
//! the floor of its own cell and would float that far over the lip, with the
//! sky showing under it.
//!
//! **Three quarters and no further.** A fourth would be a whole block of
//! snow, and a whole block is what the generator lays on a peak and what a
//! player builds with -- neither of which a thaw may touch, and nothing in
//! the id would tell the thaw which one it was looking at. The next cover
//! would then lie on top of it, and a winter would build a tower.
//!
//! ## What thaws
//!
//! The cover and the layers, a step at a time -- three quarters to a half to
//! a quarter to the cover to the ground -- and nothing else. The generator's snow on a peak is whole
//! blocks, where the line never moves above, and a snow block a player built
//! with is theirs.
//!
//! ## What it costs
//!
//! The frost's shape and for the frost's reasons: a pass a second, a fixed
//! handful of random columns within a radius of each player, each a walk down
//! from above until the sky is blocked. Random columns rather than a sweep, so
//! the snow creeps over a field in the first minutes of a storm rather than
//! arriving on it in one tick.

use primitive_shared::protocol::BlockChange;
use primitive_shared::season;
use primitive_shared::types::{
    block_kind, blocks_the_sky, coating_rests_at, is_cross, is_flat, is_leafy, is_liquid, BlockId, BLOCK_AIR,
    BLOCK_SNOW, BLOCK_SNOW_COVER, CHUNK_SIZE_Y,
};

use crate::logic::falling::BlockWorld;
use crate::logic::rng::Rng;

/// Seconds between passes.
const INTERVAL: f32 = 1.0;

/// Columns each player's neighbourhood is offered a pass.
///
/// **Sixty-four**, half the frost's. The square of [`RADIUS`] is nine
/// thousand columns, so an open field is half white after about two minutes
/// of snowfall and all but covered after ten -- the snow is seen arriving
/// rather than switched on.
const COLUMNS_PER_PLAYER: usize = 64;

/// The most columns one player is offered a pass at any reach: enough for
/// twenty-four chunks of view at the near pace.
const MAX_COLUMNS_PER_PLAYER: usize = 4096;

/// How far from a player snow lies and thaws, in blocks. Less than the
/// frost's ninety-six: a cover of snow is a small thing, not seen across a
/// valley the way a frozen lake is.
const RADIUS: i32 = 48;

/// How far above and below a player a surface is looked for.
const ABOVE: i32 = 32;
const BELOW: i32 = 32;

/// Snow that thaws has to be this far on the warm side of the line, on the
/// generator's 0..1 climate scale -- the frost's margin, for the frost's
/// reason: a column on the line must not lay and melt every second.
const THAW_MARGIN: f32 = 0.01;

/// One hit in this many deepens a cover or a layer by a quarter (see the
/// module note): at a pass a second and `COLUMNS_PER_PLAYER` columns of the
/// nine thousand round a player, a column is visited every two and a half
/// minutes, so a cover deepens about every ten and three quarters of a block
/// is half an hour of steady snow.
const DEEPEN_ODDS: u32 = 4;

/// The deepest a snowfall builds, in quarters of a block. See the module
/// note for why not four.
const DEEPEST: u8 = primitive_shared::dig::SLICES - 1;

type Cell = (i32, i32, i32);

pub struct Snowfall {
    since: f32,
    rng: Rng,
    /// How far from a player snow lies: `RADIUS` until the server says how
    /// far its players see (`reach_view`).
    radius: i32,
}

impl Default for Snowfall {
    fn default() -> Self {
        Self::new()
    }
}

/// What a column's top is to the snow.
#[derive(Clone, Copy)]
enum Top {
    /// Ground a cover could lie on: this cell over it is air.
    Bare(Cell),
    /// A cover already lying, in this cell, and whether what it lies on has
    /// a whole top -- the one ground a cover may deepen on.
    Covered(Cell, bool),
    /// A layer of fallen snow this many quarters deep, in this cell.
    Layer(Cell, u8),
}

impl Snowfall {
    pub fn new() -> Self {
        Self { since: 0.0, rng: Rng::from_clock(), radius: RADIUS }
    }

    /// Reaches as far as a player is sent chunks, at the pace the near ground
    /// is covered -- the frost's fix (`water::Frost::reach_view`) for the
    /// frost's fault: forty-eight blocks is three chunks, so a snowfall laid
    /// a white square round the player with green ground past its edge.
    pub fn reach_view(&mut self, view_chunks: i32) {
        self.radius = (view_chunks.max(1) * primitive_shared::types::CHUNK_SIZE_X as i32).max(RADIUS);
    }

    /// Columns per pass at this reach: `COLUMNS_PER_PLAYER` per `RADIUS`
    /// square of area, capped.
    fn columns_for(radius: i32) -> usize {
        let scale = (f64::from(radius) / f64::from(RADIUS)).powi(2);
        ((COLUMNS_PER_PLAYER as f64 * scale) as usize).clamp(COLUMNS_PER_PLAYER, MAX_COLUMNS_PER_PLAYER)
    }

    /// The same, repeatable, for tests.
    pub fn seeded(seed: u64) -> Self {
        Self { since: 0.0, rng: Rng::seeded(seed), radius: RADIUS }
    }

    /// Has enough time passed for another pass? See `water::Frost::due`.
    pub fn due(&mut self, dt: f32) -> bool {
        self.since += dt;
        if self.since < INTERVAL {
            return false;
        }
        self.since = (self.since - INTERVAL).min(INTERVAL);
        true
    }

    /// One pass: covers the ground if snow is falling, clears it if warm.
    ///
    /// `precipitating` is the sky's own word (rain or storm); whether that is
    /// snow is decided per column, from the column's climate, the season and
    /// the latitude -- the questions `water::Frost::pass` asks, handed in the
    /// same way and for the same reasons.
    pub fn pass(
        &mut self,
        world: &dyn BlockWorld,
        around: &[Cell],
        precipitating: bool,
        world_time: f32,
        climate: impl Fn(i32, i32, i32) -> f32,
        latitude: impl Fn(i32) -> Option<f32>,
    ) -> Vec<BlockChange> {
        let mut changed = Vec::new();
        let radius = self.radius;
        let span = (radius * 2 + 1) as u32;
        let columns = Self::columns_for(radius);
        for &(px, py, pz) in around {
            for _ in 0..columns {
                let x = px + self.rng.below(span) as i32 - radius;
                let z = pz + self.rng.below(span) as i32 - radius;
                let Some(top) = Self::top(world, x, py, z) else {
                    continue;
                };
                let swing = season::seasonal_swing(latitude(z));
                let (cell, quarters) = match top {
                    Top::Bare(cell) => (cell, None),
                    Top::Covered(cell, _) => (cell, Some(0)),
                    Top::Layer(cell, quarters) => (cell, Some(quarters)),
                };
                let warmth = climate(cell.0, cell.1, cell.2);
                let snowing = precipitating && season::falls_as_snow_with_swing(warmth, world_time, swing);
                // Not while it is still coming down, and not while the air
                // would still make snow of it.
                let thawing =
                    !precipitating && !season::falls_as_snow_with_swing(warmth - THAW_MARGIN, world_time, swing);
                let id = match (top, quarters) {
                    (Top::Bare(_), _) if snowing => BLOCK_SNOW_COVER,
                    (Top::Covered(_, whole), _) if snowing && whole && self.rng.below(DEEPEN_ODDS) == 0 => {
                        primitive_shared::dig::lowered(BLOCK_SNOW, 1)
                    }
                    (Top::Layer(_, q), _) if snowing && q < DEEPEST && self.rng.below(DEEPEN_ODDS) == 0 => {
                        primitive_shared::dig::lowered(BLOCK_SNOW, q + 1)
                    }
                    (_, Some(0)) if thawing => BLOCK_AIR,
                    (_, Some(1)) if thawing => BLOCK_SNOW_COVER,
                    (_, Some(q)) if thawing => primitive_shared::dig::lowered(BLOCK_SNOW, q - 1),
                    _ => continue,
                };
                let at = cell;
                world.set(at.0, at.1, at.2, id);
                changed.push(BlockChange { global_x: at.0, global_y: at.1, global_z: at.2, block_id: id });
            }
        }
        changed
    }

    /// The top of a column as the sky sees it, walking down from above.
    ///
    /// A plant or a stone lying in a cell stops the walk and answers nothing,
    /// which is what keeps the snow off it rather than deleting it. Water
    /// answers nothing: that surface is the frost's. So does anything the sky
    /// shows through without being a floor -- a fence, a crown of leaves.
    fn top(world: &dyn BlockWorld, x: i32, from_y: i32, z: i32) -> Option<Top> {
        let top = (from_y + ABOVE).min(CHUNK_SIZE_Y as i32 - 2);
        let bottom = (from_y - BELOW).max(1);
        for y in (bottom..=top).rev() {
            // Unloaded is left alone, as it is everywhere a pass reads.
            let block: BlockId = world.block(x, y, z)?;
            if block == BLOCK_AIR {
                continue;
            }
            if block_kind(block) == BLOCK_SNOW_COVER {
                let whole = y > 0 && world.block(x, y - 1, z).is_some_and(|under| coating_rests_at(under) == Some(1.0));
                return Some(Top::Covered((x, y, z), whole));
            }
            if primitive_shared::dig::is_snow_layer(block) {
                let quarters = (primitive_shared::dig::left(block) * f32::from(primitive_shared::dig::SLICES)).round() as u8;
                return Some(Top::Layer((x, y, z), quarters));
            }
            if is_liquid(block) || is_cross(block) || is_flat(block) || is_leafy(block) {
                return None;
            }
            // The cell over it was air, or the walk would have stopped there.
            //
            // **A lowered top takes snow like a whole one** -- a lip on a
            // hillside, a floor dug down (`types::coating_rests_at`). The
            // cover goes in the cell over it as it always did and is drawn
            // on the lip's real top (`types::rest_drop`). Asked for a whole
            // top, every rise of a winter meadow stayed green.
            return (blocks_the_sky(block) && coating_rests_at(block).is_some() && y < top)
                .then_some(Top::Bare((x, y + 1, z)));
        }
        None
    }
}

#[cfg(test)]
#[path = "snowfall_tests.rs"]
mod tests;
