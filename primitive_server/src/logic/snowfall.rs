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
//! "Сделай 8 слоёв снега." **A cover that goes on being snowed on becomes a
//! layer** (`dig::snow_eighths`): an eighth of a block of snow, then two,
//! and so on to a whole block -- a lowered block of snow, the shape every lip
//! on a hillside already is, so the collider walks up it, the mesher draws
//! it cut to its height and the light lies over it without anything new to
//! learn. One hit of a pass in [`DEEPEN_ODDS`] deepens a cell rather than
//! every one, so a field is white in minutes, ankle deep in a quarter of an
//! hour and a block deep only after most of an hour of snow.
//!
//! It was quarters, three of them at the most. Four steps from a dusting to
//! a metre is a winter that rises in jumps a knee high; eight is a field that
//! deepens a hand at a time, where a player walks up the step without a jump
//! (`PLAYER_STEP_HEIGHT` is half a block: four eighths) and a print can be
//! seen going in deeper as the snow deepens (`tracks::print_depth`).
//!
//! **Only on a whole top.** A cover on a lip is drawn on the lip's real top,
//! a quarter or more down its cell (`types::rest_drop`); a layer stands on
//! the floor of its own cell and would float that far over the lip, with the
//! sky showing under it.
//!
//! **A whole block deep, and no further.** The eighth eighth is a whole cube
//! of snow -- but *fallen* snow, an id with the flag that says weather laid
//! it (`dig::snow_eighths`), so the thaw can tell it from the generator's
//! snow on a peak and a player's igloo, neither of which it may touch. A
//! drift that deepened past it would have to start a second cell, and a
//! winter would build a tower.
//!
//! ## What thaws
//!
//! The cover and the layers, a step at a time -- eight eighths down to one,
//! one to the cover, the cover to the ground (`dig::thinner_snow`) -- and
//! nothing else. The generator's snow on a peak is whole blocks, where the
//! line never moves above, and a snow block a player built with is theirs.
//!
//! **Faster in the sun.** A thaw is the air above freezing, which is the
//! season's to say (`season::falls_as_snow_with_swing`: a spring is the line
//! climbing back past the ground); what the sun adds is the melt. A column
//! under a clear day sky loses a step every time it is visited, one at night
//! or under cloud only one visit in [`SHADE_ODDS`] -- so a spring field
//! goes green through the day and stands white overnight. A fire melts the
//! snow round it whatever the air (`wildfire`'s `melt_snow`).
//!
//! ## What it costs
//!
//! The frost's shape and for the frost's reasons: a pass a second, a fixed
//! handful of random columns within a radius of each player, each a walk down
//! from above until the sky is blocked. Random columns rather than a sweep, so
//! the snow creeps over a field in the first minutes of a storm rather than
//! arriving on it in one tick.
//!
//! **And a ceiling over the whole pass, whoever is on the server**
//! ([`CHANGES_PER_PASS`], [`COLUMNS_PER_PASS`]). The per-player share is
//! what one player asks for; ten players on a wide view asked for ten times
//! that in one tick, every change of it a block message to every player in
//! sight and a remesh on each of their screens. Past the ceiling the pass
//! stops where it is, and the columns it did not reach are reached by the
//! next one: a snowfall is minutes long, and a second's delay in a few
//! hundred columns of it is not a thing anybody sees.
//!
//! ## Laid to a depth, for a photograph
//!
//! `PRIMITIVE_SNOW_LAYERS=<0..8>` (the server's, read in `lib.rs`) holds every
//! column round the players at that depth, whatever the sky and the season:
//! a sweep rather than random columns, at the same ceiling a tick rather than
//! a second, so a view is laid in a few seconds and the same picture can be
//! taken at 0, 2, 4 and 8 eighths. For the reason every hook in CLAUDE.md
//! has one: a winter's deepening is an hour of play, and a phone cannot be
//! driven through it.

use primitive_shared::dig::{fallen_snow, snow_eighths, snow_layer, thinner_snow, SNOW_LAYERS};
use primitive_shared::protocol::BlockChange;
use primitive_shared::season;
use primitive_shared::types::{
    blocks_the_sky, coating_rests_at, is_cross, is_flat, is_leafy, is_liquid, BlockId, BLOCK_AIR, BLOCK_SNOW_COVER,
    CHUNK_SIZE_Y,
};

use crate::logic::falling::BlockWorld;
use crate::logic::rng::Rng;

/// Seconds between passes.
const INTERVAL: f32 = 1.0;

/// Seconds between passes while a depth is held (`PRIMITIVE_SNOW_LAYERS`):
/// the server's tick, so a view is laid in seconds and still never more than
/// [`CHANGES_PER_PASS`] at a time.
const HELD_INTERVAL: f32 = 0.05;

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

/// **The most columns one pass walks, for everybody together.** Two players
/// at the widest view take it all; more share it. A walk is a few dozen
/// block reads, so this is the pass's time, and it is bounded whatever the
/// player count. See the module note.
pub const COLUMNS_PER_PASS: usize = 8192;

/// **The most cells one pass changes**, for everybody together: every one of
/// them a block message to whoever can see it and a remesh on their screen.
/// A thousand is about what a player walking into new country is sent in a
/// second anyway; past it the pass stops and the next one carries on.
pub const CHANGES_PER_PASS: usize = 1024;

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

/// One hit in this many deepens a cover or a layer by an eighth (see the
/// module note): at a pass a second and `COLUMNS_PER_PLAYER` columns of the
/// nine thousand round a player, a column is visited every two and a half
/// minutes, so a layer deepens about every five and a whole block of fallen
/// snow is three quarters of an hour of steady snow.
const DEEPEN_ODDS: u32 = 2;

/// Out of the sun -- at night, under cloud -- a thaw takes a step one visit
/// in this many; in it, every visit. See the module note.
const SHADE_ODDS: u32 = 3;

type Cell = (i32, i32, i32);

pub struct Snowfall {
    since: f32,
    rng: Rng,
    /// How far from a player snow lies: `RADIUS` until the server says how
    /// far its players see (`reach_view`).
    radius: i32,
    /// The depth held round the players (`PRIMITIVE_SNOW_LAYERS`), and where
    /// the sweep that lays it has got to.
    held: Option<u8>,
    sweep: usize,
}

impl Default for Snowfall {
    fn default() -> Self {
        Self::new()
    }
}

/// What a column's top is to the snow.
#[derive(Clone, Copy)]
enum Top {
    /// Ground a cover could lie on: this cell over it is air. And whether
    /// the ground has a whole top -- the one ground a cover may deepen on.
    Bare(Cell, bool),
    /// A cover already lying, in this cell, and whether what it lies on has
    /// a whole top.
    Covered(Cell, bool),
    /// A layer of fallen snow this many eighths deep, in this cell.
    Layer(Cell, u8),
}

impl Top {
    fn cell(self) -> Cell {
        match self {
            Top::Bare(cell, _) | Top::Covered(cell, _) | Top::Layer(cell, _) => cell,
        }
    }

    /// What lies in the cell now: nothing, the cover, or a layer.
    fn lying(self) -> BlockId {
        match self {
            Top::Bare(..) => BLOCK_AIR,
            Top::Covered(..) => BLOCK_SNOW_COVER,
            Top::Layer(_, eighths) => snow_layer(eighths),
        }
    }

    /// Whether a layer may stand here: on a whole top, or on itself.
    fn whole(self) -> bool {
        match self {
            Top::Bare(_, whole) | Top::Covered(_, whole) => whole,
            Top::Layer(..) => true,
        }
    }
}

/// What the weather and the light are doing over a pass, as the server
/// hands them in.
#[derive(Clone, Copy, Debug)]
pub struct Sky {
    /// The sky's own word: rain or storm. Whether that is snow is decided per
    /// column -- see [`Snowfall::pass`].
    pub precipitating: bool,
    /// Day, and nothing falling: the sun is on the snow.
    pub sunny: bool,
}

impl Snowfall {
    pub fn new() -> Self {
        Self { since: 0.0, rng: Rng::from_clock(), radius: RADIUS, held: None, sweep: 0 }
    }

    /// Reaches as far as a player is sent chunks, at the pace the near ground
    /// is covered -- the frost's fix (`water::Frost::reach_view`) for the
    /// frost's fault: forty-eight blocks is three chunks, so a snowfall laid
    /// a white square round the player with green ground past its edge.
    pub fn reach_view(&mut self, view_chunks: i32) {
        self.radius = (view_chunks.max(1) * primitive_shared::types::CHUNK_SIZE_X as i32).max(RADIUS);
    }

    /// **Holds the snow round the players at `eighths`** (0 clears it, 8 is a
    /// whole block; `None` lets the weather have it back). See the module
    /// note: `PRIMITIVE_SNOW_LAYERS`.
    pub fn hold_depth(&mut self, eighths: Option<u8>) {
        self.held = eighths.map(|e| e.min(SNOW_LAYERS));
        self.sweep = 0;
    }

    /// The depth held, if one is. See [`Self::hold_depth`].
    pub fn held(&self) -> Option<u8> {
        self.held
    }

    /// Columns per pass at this reach: `COLUMNS_PER_PLAYER` per `RADIUS`
    /// square of area, capped.
    fn columns_for(radius: i32) -> usize {
        let scale = (f64::from(radius) / f64::from(RADIUS)).powi(2);
        ((COLUMNS_PER_PLAYER as f64 * scale) as usize).clamp(COLUMNS_PER_PLAYER, MAX_COLUMNS_PER_PLAYER)
    }

    /// The same, repeatable, for tests.
    pub fn seeded(seed: u64) -> Self {
        Self { since: 0.0, rng: Rng::seeded(seed), radius: RADIUS, held: None, sweep: 0 }
    }

    /// Has enough time passed for another pass? See `water::Frost::due`.
    pub fn due(&mut self, dt: f32) -> bool {
        let interval = if self.held.is_some() { HELD_INTERVAL } else { INTERVAL };
        self.since += dt;
        if self.since < interval {
            return false;
        }
        self.since = (self.since - interval).min(interval);
        true
    }

    /// One pass: covers and deepens the ground if snow is falling, takes it
    /// back if warm -- never more than [`CHANGES_PER_PASS`] cells and
    /// [`COLUMNS_PER_PASS`] columns of it, however many players ask.
    ///
    /// Whether the sky's rain is snow is decided per column, from the
    /// column's climate, the season and the latitude -- the questions
    /// `water::Frost::pass` asks, handed in the same way and for the same
    /// reasons.
    pub fn pass(
        &mut self,
        world: &dyn BlockWorld,
        around: &[Cell],
        sky: Sky,
        world_time: f32,
        climate: impl Fn(i32, i32, i32) -> f32,
        latitude: impl Fn(i32) -> Option<f32>,
    ) -> Vec<BlockChange> {
        let mut changed = Vec::new();
        let radius = self.radius;
        let span = (radius * 2 + 1) as u32;
        if let Some(depth) = self.held {
            self.hold_pass(world, around, depth, span, &mut changed);
            return changed;
        }
        let columns = Self::columns_for(radius).min(COLUMNS_PER_PASS / around.len().max(1)).max(1);
        'players: for &(px, py, pz) in around {
            for _ in 0..columns {
                if changed.len() >= CHANGES_PER_PASS {
                    break 'players;
                }
                let x = px + self.rng.below(span) as i32 - radius;
                let z = pz + self.rng.below(span) as i32 - radius;
                let Some(top) = Self::top(world, x, py, z) else {
                    continue;
                };
                let swing = season::seasonal_swing(latitude(z));
                let cell = top.cell();
                let warmth = climate(cell.0, cell.1, cell.2);
                let snowing = sky.precipitating && season::falls_as_snow_with_swing(warmth, world_time, swing);
                // Not while it is still coming down, and not while the air
                // would still make snow of it.
                let thawing =
                    !sky.precipitating && !season::falls_as_snow_with_swing(warmth - THAW_MARGIN, world_time, swing);
                let id = match top {
                    Top::Bare(..) if snowing => BLOCK_SNOW_COVER,
                    Top::Covered(_, true) if snowing && self.rng.below(DEEPEN_ODDS) == 0 => snow_layer(1),
                    Top::Layer(_, eighths) if snowing && eighths < SNOW_LAYERS && self.rng.below(DEEPEN_ODDS) == 0 => {
                        snow_layer(eighths + 1)
                    }
                    Top::Covered(..) | Top::Layer(..)
                        if thawing && (sky.sunny || self.rng.below(SHADE_ODDS) == 0) =>
                    {
                        match thinner_snow(top.lying()) {
                            Some(id) => id,
                            None => continue,
                        }
                    }
                    _ => continue,
                };
                world.set(cell.0, cell.1, cell.2, id);
                changed.push(BlockChange { global_x: cell.0, global_y: cell.1, global_z: cell.2, block_id: id });
            }
        }
        changed
    }

    /// A pass of a held depth: the square round each player swept in order,
    /// each column set to the depth straight away, to the ceiling.
    fn hold_pass(&mut self, world: &dyn BlockWorld, around: &[Cell], depth: u8, span: u32, changed: &mut Vec<BlockChange>) {
        let per_player = (span * span) as usize;
        let total = per_player * around.len();
        if total == 0 {
            return;
        }
        let mut walked = 0;
        while walked < COLUMNS_PER_PASS.min(total) && changed.len() < CHANGES_PER_PASS {
            let at = self.sweep % total;
            self.sweep = self.sweep.wrapping_add(1);
            walked += 1;
            let (px, py, pz) = around[at / per_player];
            let column = (at % per_player) as u32;
            let x = px + (column % span) as i32 - self.radius;
            let z = pz + (column / span) as i32 - self.radius;
            let Some(top) = Self::top(world, x, py, z) else {
                continue;
            };
            let want = match depth {
                0 => BLOCK_AIR,
                _ if top.whole() => snow_layer(depth),
                _ => BLOCK_SNOW_COVER,
            };
            if want == top.lying() {
                continue;
            }
            let cell = top.cell();
            world.set(cell.0, cell.1, cell.2, want);
            changed.push(BlockChange { global_x: cell.0, global_y: cell.1, global_z: cell.2, block_id: want });
        }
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
        let whole_under =
            |y: i32| y > 0 && world.block(x, y - 1, z).is_some_and(|under| coating_rests_at(under) == Some(1.0));
        for y in (bottom..=top).rev() {
            // Unloaded is left alone, as it is everywhere a pass reads.
            let block: BlockId = world.block(x, y, z)?;
            if block == BLOCK_AIR {
                continue;
            }
            match fallen_snow(block) {
                Some(0) => return Some(Top::Covered((x, y, z), whole_under(y))),
                Some(_) => return Some(Top::Layer((x, y, z), snow_eighths(block)?)),
                None => {}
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
            let rests = coating_rests_at(block);
            return (blocks_the_sky(block) && rests.is_some() && y < top)
                .then_some(Top::Bare((x, y + 1, z), rests == Some(1.0)));
        }
        None
    }
}

#[cfg(test)]
#[path = "snowfall_tests.rs"]
mod tests;
