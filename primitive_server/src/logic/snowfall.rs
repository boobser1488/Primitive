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
//! On a top under open sky: a whole one, or one lowered a quarter at a time
//! (a lip on a generated slope, a floor dug down, a slab of a roof), where
//! the cover lies on the real top (`drift::snow_floor`), and a step, whose
//! tread fills to its riser. Not on leaves (a crown of
//! white squares), not under a roof, not on water, which is the frost's
//! (`water::Frost`).
//!
//! **Under a tree's crown, thinner** (`drift::lets_through`): the walk goes
//! on down through the leaves to the ground under them, and lays it to four
//! fifths of the field's depth under a bare oak and a quarter under a fir,
//! never more than `drift::SLUMP` eighths below the snow beside it, so the
//! field's edge slopes in under the boughs and does not stand round them in
//! a wall. It used to stop at the first leaf, and the ground under every
//! small tree was the turf of autumn at the bottom of a white-walled pit. Not *over* a plant, a stone or a stool either -- the
//! snow would have to delete it -- but round it and into its cell, which is
//! not this pass's to write (`drift::drift_in`): the snow in a stool's cell
//! is the snow beside it.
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
//! **On a slope as on a field.** A layer stands on the floor of its own
//! cell, so over a lip it would float a quarter or more over the turf with
//! the sky under it -- and so lips kept a cover while the whole tops round
//! them deepened, and an eight-eighths hillside was a white staircase. Now
//! the lip's hollow under a layer is snow (`drift::fill_from`), and a lip
//! deepens like a whole top: the depth laid over a lowered top is the
//! hollow's eighths less (`Floor::holds`), so the snow's top follows the
//! ground step for step. **A step's tread fills to its riser and no more**
//! (`drift::on_the_tread`): a roof of steps under a deep fall is a white
//! slope, and not a pyramid of layers a block a row.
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
//! column round the players at that depth, whatever the season: a sweep
//! rather than random columns, at the same ceiling a tick rather than a
//! second. For the reason every hook in CLAUDE.md has one: a winter's
//! deepening is an hour of play, and a phone cannot be driven through it.
//!
//! **It snows it, over a minute or two** ([`Snowfall::grow_to_depth`]). It
//! used to lay the depth straight away, a few seconds a view, which is a
//! hook nobody can photograph a winter arriving with: the owner opened his
//! world onto a field that had been green a second before, white to the
//! horizon under a clear sky, and asked for "снегопад и постепенное
//! появление снега". So the hook starts a snowfall (`lib.rs` holds the sky
//! wet while it grows) and every column comes up through the steps a real
//! fall takes -- bare, the cover, one eighth, two -- a step every
//! [`GROW_STEP_SECONDS`], each column late by its own share of
//! [`GROW_SPREAD_SECONDS`], so the white arrives a cell at a time and not
//! as a front. Four eighths is about a minute and a half from green;
//! eight, a little over two. `0` is still the hook's "before", cleared at
//! once, and a scenario that needs a depth now rather than a snowfall still
//! has one ([`Snowfall::hold_depth`]).

use primitive_shared::dig::{fallen_snow, snow_eighths, snow_layer, thinner_snow, SNOW_LAYERS};
use primitive_shared::drift::{lets_through, on_a_step, snow_floor, ON_A_STEP, SLUMP, THROUGH_A_BARE_CROWN};
use primitive_shared::protocol::BlockChange;
use primitive_shared::season;
use primitive_shared::types::{
    blocks_the_sky, is_branch, is_cross, is_flat, is_leafy, is_liquid, BlockId, BLOCK_AIR, BLOCK_SNOW_COVER,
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

/// **Seconds a step of a growing snowfall takes** (`grow_to_depth`): bare to
/// the cover, the cover to an eighth, an eighth to two. Twelve, so four
/// eighths -- five steps -- is a minute, and a whole block nine steps, a
/// little under two. Real snow is slower than this by a factor of thirty;
/// a photograph of it arriving cannot wait an hour.
pub const GROW_STEP_SECONDS: f32 = 12.0;

/// **How late a column may start**, in seconds: its own share of this,
/// read off its place, so neighbours are seconds apart and the field
/// whitens in a speckle that closes up rather than in a ring sweeping out
/// from the player -- which is what a sweep of the view, a few seconds
/// long at the held pace, would otherwise have drawn.
pub const GROW_SPREAD_SECONDS: f32 = 20.0;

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
    /// Seconds a held depth has been growing, or `None` for one laid at
    /// once ([`Self::grow_to_depth`] against [`Self::hold_depth`]).
    growing: Option<f32>,
}

impl Default for Snowfall {
    fn default() -> Self {
        Self::new()
    }
}

/// What a column's top is to the snow.
#[derive(Clone, Copy)]
enum Top {
    /// Ground a cover could lie on: this cell over it is air, and what the
    /// ground is to the snow ([`Floor`]).
    Bare(Cell, Floor),
    /// A cover already lying, in this cell, on that floor.
    Covered(Cell, Floor),
    /// A layer of fallen snow this many eighths deep, in this cell, on that
    /// floor.
    Layer(Cell, u8, Floor),
}

/// **What the snow lies on**, which decides how deep it may go.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Floor {
    /// A whole top: a field, a roof of planks.
    Whole,
    /// **A top lowered this many eighths** -- a lip on a slope, a floor dug
    /// down, a slab (`drift::snow_floor`). A layer stands over it with the
    /// hollow under it full of snow (`drift::fill_from`), so it deepens
    /// like a whole top and the slope stays a slope: the snow over the
    /// ground is the hollow's eighths and then the layer's.
    Lowered(u8),
    /// **A step, a stair or a roof of them**: snow on its tread up to its
    /// riser's top, held as a layer in the cell over it
    /// (`drift::on_the_tread`), and never deeper than [`ON_A_STEP`].
    Step,
}

impl Floor {
    /// What snow `depth` eighths deep over the ground is in the cell over
    /// this floor: nothing, the cover, or a layer.
    ///
    /// **On a lowered top, the hollow's depth less**: a lip three quarters
    /// tall under six eighths of snow holds the hollow's two and a layer of
    /// four, so its snow's top stands six eighths over the turf, as the
    /// whole top's beside it does. Laid at the full six over every lip, the
    /// hillside's snow stepped up a quarter more at every lip than its
    /// ground did.
    fn holds(self, depth: u8) -> BlockId {
        match self {
            _ if depth == 0 => BLOCK_AIR,
            Floor::Whole => snow_layer(depth),
            Floor::Lowered(hollow) if depth > hollow => snow_layer(depth - hollow),
            Floor::Lowered(_) => BLOCK_SNOW_COVER,
            Floor::Step => snow_layer(depth.min(ON_A_STEP)),
        }
    }

    /// The deepest layer this floor holds, in eighths.
    fn most(self) -> u8 {
        match self {
            Floor::Step => ON_A_STEP,
            _ => SNOW_LAYERS,
        }
    }
}

impl Top {
    fn cell(self) -> Cell {
        match self {
            Top::Bare(cell, _) | Top::Covered(cell, _) | Top::Layer(cell, ..) => cell,
        }
    }

    fn floor(self) -> Floor {
        match self {
            Top::Bare(_, floor) | Top::Covered(_, floor) | Top::Layer(_, _, floor) => floor,
        }
    }

    /// What lies in the cell now: nothing, the cover, or a layer.
    fn lying(self) -> BlockId {
        match self {
            Top::Bare(..) => BLOCK_AIR,
            Top::Covered(..) => BLOCK_SNOW_COVER,
            Top::Layer(_, eighths, _) => snow_layer(eighths),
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
        Self { since: 0.0, rng: Rng::from_clock(), radius: RADIUS, held: None, sweep: 0, growing: None }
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
        self.growing = None;
    }

    /// **Snows the ground round the players up to `eighths`**, a step at a
    /// time over a minute or two, and holds it there: `PRIMITIVE_SNOW_LAYERS`.
    /// See the module note. Nought clears at once, as [`Self::hold_depth`].
    pub fn grow_to_depth(&mut self, eighths: u8) {
        self.hold_depth(Some(eighths));
        if eighths > 0 {
            self.growing = Some(0.0);
        }
    }

    /// The depth held, if one is. See [`Self::hold_depth`].
    pub fn held(&self) -> Option<u8> {
        self.held
    }

    /// Is the held depth growing rather than laid at once? See
    /// [`Self::grow_to_depth`].
    pub fn grows(&self) -> bool {
        self.growing.is_some()
    }

    /// Is a growing hold's snowfall still falling? `lib.rs` keeps the sky
    /// wet while it is, and hands it back after.
    pub fn still_growing(&self) -> bool {
        match (self.held, self.growing) {
            (Some(depth), Some(seconds)) => seconds < Self::grown_after(depth),
            _ => false,
        }
    }

    /// Seconds a growing hold takes to reach `depth` in every column.
    pub fn grown_after(depth: u8) -> f32 {
        (f32::from(depth) + 1.0) * GROW_STEP_SECONDS + GROW_SPREAD_SECONDS
    }

    /// Columns per pass at this reach: `COLUMNS_PER_PLAYER` per `RADIUS`
    /// square of area, capped.
    fn columns_for(radius: i32) -> usize {
        let scale = (f64::from(radius) / f64::from(RADIUS)).powi(2);
        ((COLUMNS_PER_PLAYER as f64 * scale) as usize).clamp(COLUMNS_PER_PLAYER, MAX_COLUMNS_PER_PLAYER)
    }

    /// The same, repeatable, for tests.
    pub fn seeded(seed: u64) -> Self {
        Self { since: 0.0, rng: Rng::seeded(seed), radius: RADIUS, held: None, sweep: 0, growing: None }
    }

    /// Has enough time passed for another pass? See `water::Frost::due`.
    pub fn due(&mut self, dt: f32) -> bool {
        let interval = if self.held.is_some() { HELD_INTERVAL } else { INTERVAL };
        if let Some(seconds) = self.growing.as_mut() {
            *seconds += dt;
        }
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
    // Three of them are the world's fields asked a column at a time, each a
    // closure so the tests can hold one still; a struct of closures would be
    // the same eight things under one name.
    #[allow(clippy::too_many_arguments)]
    pub fn pass(
        &mut self,
        world: &dyn BlockWorld,
        around: &[Cell],
        sky: Sky,
        world_time: f32,
        climate: impl Fn(i32, i32, i32) -> f32,
        latitude: impl Fn(i32) -> Option<f32>,
        deepest: impl Fn(i32, i32) -> u8,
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
                let Some((top, through)) = Self::top(world, x, py, z) else {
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
                // **A roof over a fire sheds its snow** (`heated`): no deeper
                // than a cover while it snows, and a thaw as in the sun once
                // it stops, whatever the air.
                let heated = matches!(top, Top::Covered(..) | Top::Layer(..)) && heated(world, cell);
                // **Under a crown, a step of the fall gets through one hit in
                // so many** (`drift::lets_through`), and never past the
                // crown's share of the field -- except where the snow beside
                // stands more than `SLUMP` over it, which slumps in under the
                // boughs whatever the crown lets through.
                if snowing && !heated && through < 1.0 {
                    let now = rank(top.lying());
                    let beside = deepest_beside(world, cell);
                    let behind = now + SLUMP < beside;
                    let room = now < crown_cap(top.floor(), through, beside);
                    if !room || !(behind || self.rng.below(1000) < (through * 1000.0) as u32) {
                        continue;
                    }
                }
                let id = match top {
                    Top::Bare(..) if snowing => BLOCK_SNOW_COVER,
                    // **No deeper than the country holds** (`season::deepest_snow`):
                    // asked last, so the biome is looked up only for a cell
                    // the fall was about to deepen.
                    Top::Covered(..) if snowing && !heated && self.rng.below(DEEPEN_ODDS) == 0 && deepest(x, z) >= 1 => {
                        snow_layer(1)
                    }
                    Top::Layer(_, eighths, floor)
                        if snowing
                            && !heated
                            && eighths < floor.most()
                            && self.rng.below(DEEPEN_ODDS) == 0
                            && eighths < deepest(x, z) =>
                    {
                        snow_layer(eighths + 1)
                    }
                    Top::Layer(..) if snowing && heated => match thinner_snow(top.lying()) {
                        Some(id) => id,
                        None => continue,
                    },
                    Top::Covered(..) | Top::Layer(..)
                        if (thawing || (heated && !snowing))
                            && (sky.sunny || heated || self.rng.below(SHADE_ODDS) == 0) =>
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
            let Some((top, through)) = Self::top(world, x, py, z) else {
                continue;
            };
            let mut want = top.floor().holds(depth);
            if through < 1.0 {
                want = under_a_crown(top, want, depth, through, deepest_beside(world, top.cell()));
            }
            if let Some(seconds) = self.growing {
                want = grown_by(top, want, x, z, seconds);
            }
            if want == top.lying() {
                continue;
            }
            let cell = top.cell();
            world.set(cell.0, cell.1, cell.2, want);
            changed.push(BlockChange { global_x: cell.0, global_y: cell.1, global_z: cell.2, block_id: want });
        }
    }

    /// The top of a column as the sky sees it, walking down from above, and
    /// the share of the fall that reaches it: one under open sky, a crown's
    /// share under one (`drift::lets_through`).
    ///
    /// A plant or a stone lying in a cell stops the walk and answers nothing,
    /// which is what keeps the snow off it rather than deleting it -- the
    /// snow in its cell is the snow round it (`drift::drift_in`). Water
    /// answers nothing: that surface is the frost's. So does anything the sky
    /// shows through without being a floor -- a fence.
    ///
    /// **A crown is walked through**, to the ground under it: never onto a
    /// leaf (a crown of white squares), never into a leaf's cell -- a crown
    /// down on the ground is a bush, whose snow is the field's round it
    /// (`drift::UNDER_A_CROWN`) -- and never onto a bough inside one.
    fn top(world: &dyn BlockWorld, x: i32, from_y: i32, z: i32) -> Option<(Top, f32)> {
        let top = (from_y + ABOVE).min(CHUNK_SIZE_Y as i32 - 2);
        let bottom = (from_y - BELOW).max(1);
        let floor_under = |y: i32| world.block(x, y - 1, z).and_then(floor_of).unwrap_or(Floor::Whole);
        let mut through = 1.0f32;
        let mut over = BLOCK_AIR;
        for y in (bottom..=top).rev() {
            // Unloaded is left alone, as it is everywhere a pass reads.
            let block: BlockId = world.block(x, y, z)?;
            if block == BLOCK_AIR {
                over = block;
                continue;
            }
            match fallen_snow(block) {
                Some(0) => return Some((Top::Covered((x, y, z), floor_under(y)), through)),
                Some(_) => return Some((Top::Layer((x, y, z), snow_eighths(block)?, floor_under(y)), through)),
                None => {}
            }
            // **A limb is walked past as a bare crown is**: a tree's
            // branches are a hand thick, and the snow falls round them.
            // Stopped at, the ground under every limb of a young oak was a
            // bare strip through the white under its crown.
            if is_leafy(block) || is_branch(block) {
                let share = if is_leafy(block) { lets_through(block) } else { THROUGH_A_BARE_CROWN };
                through = through.min(share);
                over = block;
                continue;
            }
            if is_liquid(block) || is_cross(block) || is_flat(block) {
                return None;
            }
            if through < 1.0 && (over != BLOCK_AIR || primitive_shared::wood::is_log(block)) {
                return None;
            }
            // The cell over it was air, or the walk would have stopped there.
            //
            // **A lowered top takes snow like a whole one** -- a lip on a
            // hillside, a floor dug down, a slab of a roof -- and **a step
            // takes a cover** over its tread and its riser ([`Floor`]).
            // Asked for a whole top, every rise of a winter meadow stayed
            // green; asked for a level one, every roof of steps did.
            if !blocks_the_sky(block) || y >= top {
                return None;
            }
            return floor_of(block).map(|floor| (Top::Bare((x, y + 1, z), floor), through));
        }
        None
    }
}

/// **The deepest fallen snow in the eight cells beside `cell`**, as a
/// [`rank`]: nought where none of them holds any. What the snow under a
/// crown slumps toward (`drift::SLUMP`). The same level only: a neighbour a
/// cell up or down is a rise or a drop, which is the ground's step and not
/// the crown's.
fn deepest_beside(world: &dyn BlockWorld, (x, y, z): Cell) -> u8 {
    let mut deepest = 0;
    for dx in -1..=1 {
        for dz in -1..=1 {
            if (dx, dz) != (0, 0) {
                if let Some(block) = world.block(x + dx, y, z + dz) {
                    deepest = deepest.max(rank(block));
                }
            }
        }
    }
    deepest
}

/// **The deepest a snowfall lays the ground under a crown**, as a [`rank`]:
/// the crown's share of the deepest the floor holds (`drift::lets_through`),
/// or the snow beside less `drift::SLUMP`, whichever is deeper -- and never
/// past the floor's own most.
fn crown_cap(floor: Floor, through: f32, beside: u8) -> u8 {
    let own = rank(floor.holds((f32::from(floor.most()) * through).round() as u8));
    own.max(beside.saturating_sub(SLUMP)).min(floor.most() + 1)
}

/// **What a held depth wants under a crown**: the crown's share of `depth`
/// (`drift::lets_through`), brought up to `drift::SLUMP` under the snow
/// beside, and never deeper than `field` -- what the column would hold under
/// open sky.
fn under_a_crown(top: Top, field: BlockId, depth: u8, through: f32, beside: u8) -> BlockId {
    let own = top.floor().holds((f32::from(depth) * through).round() as u8);
    let slumped = beside.saturating_sub(SLUMP);
    let want = if rank(own) >= slumped { own } else { of_rank(slumped) };
    if rank(want) > rank(field) {
        field
    } else {
        want
    }
}

/// The cell that is [`rank`] `r`: nothing, the cover, then a layer of
/// `r - 1` eighths.
fn of_rank(r: u8) -> BlockId {
    match r {
        0 => BLOCK_AIR,
        1 => BLOCK_SNOW_COVER,
        r => snow_layer((r - 1).min(SNOW_LAYERS)),
    }
}

/// How far up the steps of a snowfall a cell's snow is: nothing, the
/// cover, then one more an eighth. The order a growing hold compares in,
/// cell by cell, whatever floor the cell is on (`Floor::holds` keeps it).
fn rank(lying: BlockId) -> u8 {
    match fallen_snow(lying) {
        None => 0,
        Some(eighths) => eighths + 1,
    }
}

/// **What a growing hold wants in this column `seconds` into its
/// snowfall**: the steps the column has had time for since its own start
/// (`GROW_SPREAD_SECONDS`, read off its place), never past `target` -- and
/// never thinner than what lies there already, unless that is deeper than
/// the depth asked, which is taken down to it. A field that had snow on it
/// when the hook was set is snowed on from where it is, not cleared and
/// started again.
fn grown_by(top: Top, target: BlockId, x: i32, z: i32, seconds: f32) -> BlockId {
    let lying = top.lying();
    if rank(lying) >= rank(target) {
        return target;
    }
    let late = column_share(x, z) * GROW_SPREAD_SECONDS;
    let steps = ((seconds - late) / GROW_STEP_SECONDS).floor().max(0.0) as u8;
    let now = match steps {
        0 => BLOCK_AIR,
        1 => BLOCK_SNOW_COVER,
        // The depth over the ground, laid on this floor as the hold lays it.
        over => top.floor().holds(over - 1),
    };
    if rank(now) >= rank(target) {
        target
    } else if rank(now) > rank(lying) {
        now
    } else {
        lying
    }
}

/// A column's own number in `0..1`, the same every pass: how late in a
/// growing snowfall it starts.
fn column_share(x: i32, z: i32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x9E37_79B1) ^ (z as u32).wrapping_mul(0x85EB_CA6B);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2545_F491);
    h ^= h >> 13;
    (h & 0xFFFF) as f32 / 65535.0
}

/// What `ground` is to the snow lying on it, or `None` where it lies on
/// nothing: see [`Floor`].
fn floor_of(ground: BlockId) -> Option<Floor> {
    if on_a_step(ground) {
        return Some(Floor::Step);
    }
    let rest = snow_floor(ground)?;
    Some(if rest >= 1.0 {
        Floor::Whole
    } else {
        Floor::Lowered(((1.0 - rest) * f32::from(SNOW_LAYERS)).round() as u8)
    })
}

/// How far under a roof a fire warms it, in cells, and how far to the side.
const HEAT_BELOW: i32 = 6;
const HEAT_ACROSS: i32 = 2;

/// **Is the snow in this cell lying on a roof over a fire?** Its floor is
/// something built and not ground -- a step, a slab, a block of planks --
/// and a fire burns within [`HEAT_ACROSS`] cells to the side and
/// [`HEAT_BELOW`] under it.
///
/// "Снег на крыше над огнём": a heated house's roof is warm from below, and
/// its snow slides and melts while the barn beside it stays white. Asked of
/// a roof only, so a field is never searched -- a hundred and fifty reads a
/// visit on the few columns that are roofs, at a pass a second. Not in a
/// held depth (`PRIMITIVE_SNOW_LAYERS`), which is a photograph's snow and the
/// same everywhere on purpose.
///
/// Rejected: **the fire's own melt reaching up** (`wildfire`'s
/// `melt_snow`). Its reach is the snow at the hearth's feet, and a ridge is
/// taller than that; stretched to the ridge it would have melted the yard
/// round every campfire as far out as a roof is high.
fn heated(world: &dyn BlockWorld, (x, y, z): Cell) -> bool {
    let Some(roof) = world.block(x, y - 1, z) else {
        return false;
    };
    let built = on_a_step(roof)
        || primitive_shared::drift::is_slab(roof)
        || primitive_shared::types::block_kind(roof) == primitive_shared::types::BLOCK_PLANKS;
    if !built {
        return false;
    }
    for dy in 2..=HEAT_BELOW + 1 {
        for dx in -HEAT_ACROSS..=HEAT_ACROSS {
            for dz in -HEAT_ACROSS..=HEAT_ACROSS {
                if world.block(x + dx, y - dy, z + dz).is_some_and(primitive_shared::types::is_burning) {
                    return true;
                }
            }
        }
    }
    false
}

#[cfg(test)]
#[path = "snowfall_tests.rs"]
mod tests;
