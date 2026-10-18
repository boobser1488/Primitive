//! Fire that gets loose, smoke in a closed room, soot on the ceiling over a
//! hearth, and the clock on a standing torch: the server's half of
//! `primitive_shared::wildfire`, which holds the rules and the reasons for
//! every number. What is here is the clocks and the bounds.
//!
//! ## Why it is its own mechanic and not part of `fire`
//!
//! `fire::Fires` is a map of *hearths*: fuel slots, loads, a temperature,
//! a save file that a kiln full of charcoal lives in. A plank wall that has
//! caught has none of that -- no slot, no heat a batch asks for, no fuel a
//! player put there -- and folding it in would make every question the fire
//! map answers ("is there a fire within reach to cook at") answer yes beside
//! a burning house. So the hearths stay the fire map's, and this reads them
//! as the flames they are.
//!
//! ## What is saved
//!
//! **What is alight and how long it has left, and the standing torches'
//! wads** (`wildfire.bin`), for the fire map's reason: a player who logs out
//! beside a burning wall should not log back in beside a wall that burns
//! for ever because nobody timed it. A burning block this server has no
//! clock for is adopted with a whole burn (`on_block_changed`), which is
//! what an older save or a mod's block gets.
//!
//! **Not the warmth** soaked into a wall, **not the smoke** in a room and
//! **not the soot** gathered towards the next stage. All three rebuild
//! within a minute of play, and the soot's stages that have happened are on
//! the blocks already.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use primitive_shared::protocol::BlockChange;
use primitive_shared::types::{block_kind, BlockId, BLOCK_STANDING_TORCH_LIT, BLOCK_STANDING_TORCH_OUT};
use primitive_shared::weather::{Precipitation, Weather};
use primitive_shared::drought::fire_factor;
use primitive_shared::wildfire::{
    self as rules, alight, blaze_heat, burn_seconds_of, burnt, catch_threshold, ceiling_over, damp_factor, draught,
    fallen_on, fuel, fuel_at, is_blazing, risen_to, licked, licks_as_a_hearth, seasoning, smoke_room, smoke_target, soot, with_soot, Fuel,
    Room,
    COOLING_PER_SECOND, HEARTH_HEAT, MAX_BURNING, MAX_CATCHES_PER_STEP, MAX_WARM_CELLS,
    NEAR_PLAYER, SMOKE_CLEAR_PER_SECOND, SMOKE_RISE_PER_SECOND, SMOKE_STEP_SECONDS, SOOT_STAGES,
    SMOULDER_SMOKE, SOOT_STAGE_SECONDS, STEP_SECONDS, TORCH_SECONDS,
};

use crate::logic::falling::BlockWorld;

/// Its own version, independent of the world's.
const SAVE_FORMAT_VERSION: u32 = 1;

/// A cell, in global block coordinates.
pub type Cell = (i32, i32, i32);

#[derive(Serialize, Deserialize)]
struct SaveFile {
    version: u32,
    /// Burning blocks: where, and seconds left.
    burning: Vec<(Cell, f32)>,
    /// Standing torch tops: where, and seconds of resin left.
    torches: Vec<(Cell, f32)>,
}

/// One hearth's smoke: how thick its room is, and the room.
#[derive(Debug, Default)]
struct Smoke {
    thickness: f32,
    /// The cells it fills, for asking whether a player's head is in one.
    /// Empty while the fire is vented.
    room: HashSet<Cell>,
}

/// What a step did.
#[derive(Debug, Default)]
pub struct Stepped {
    /// Cells that changed: caught, burnt out, went out, sooted, a torch
    /// burnt down.
    pub changes: Vec<BlockChange>,
    /// News for whoever is near each place.
    pub news: Vec<(Cell, &'static str)>,
    /// **Pieces of a tree that burnt through** and are air now
    /// (`wildfire::burnt`): what held up whatever stands on them. The
    /// server fells from each (`fell_tree`), so a limb whose twig burnt
    /// from under it comes down rather than standing on nothing -- the
    /// felling is the server's and needs its world, which this file never
    /// holds, so the cells are handed out and not acted on here.
    pub burnt_through: Vec<Cell>,
    /// **A tree's wood that has finished burning** -- charred where it
    /// stood, or burnt through -- for the server to ask whether the whole
    /// tree is out now (`felling::burnt_tree`): the moment a burnt tree
    /// snaps or goes over. Handed out for `burnt_through`'s reason.
    pub wood_out: Vec<Cell>,
}

/// **Takes down the leaves round `around` that nothing holds any more**
/// (`wildfire::unsupported_leaves`), and says what it changed.
///
/// Asked after anything near a crown burns away -- a leaf, a twig -- by the
/// spread here, and again by the server after a burnt tree has been felled,
/// whose fall takes the wood the leaves were holding on by.
pub fn drop_unsupported_leaves(world: &dyn BlockWorld, around: Cell) -> Vec<BlockChange> {
    let look = |x, y, z| world.block(x, y, z);
    let fallen = primitive_shared::wildfire::unsupported_leaves(look, around, primitive_shared::wildfire::LEAF_HOLD_REACH);
    fallen
        .into_iter()
        .map(|at| {
            world.set(at.0, at.1, at.2, primitive_shared::types::BLOCK_AIR);
            change(at, primitive_shared::types::BLOCK_AIR)
        })
        .collect()
}

/// Everything alight that is not a hearth, and the smoke of the hearths.
#[derive(Default)]
pub struct Wildfire {
    /// Burning blocks -> seconds left.
    burning: HashMap<Cell, f32>,
    /// Fuel that flames are licking -> heat gathered so far.
    warm: HashMap<Cell, f32>,
    /// Warm cells already told about, so a wall starting to smoke is said
    /// once and not every second.
    warned: HashSet<Cell>,
    /// Standing torch tops -> seconds of resin left.
    torches: HashMap<Cell, f32>,
    /// Hearths -> their smoke.
    smoke: HashMap<Cell, Smoke>,
    /// Trunk cells scored for resin -> seconds until they bleed again. See
    /// `tap_trunk` on the server for why it is here and not on the block.
    scored: HashMap<Cell, f32>,
    /// Ceilings -> seconds of fire they have had under them.
    soot: HashMap<Cell, f32>,
    pending: Vec<Cell>,
    weather: Weather,
    /// The wind as `raft::Wind::vector`, blowing toward.
    wind: (f32, f32),
    /// Seconds towards the next spread step, and the next look at smoke.
    spread_clock: f32,
    smoke_clock: f32,
    melt_clock: f32,
    dirty: bool,
    /// Hearths burning green or wet fuel. See `set_smouldering`.
    smouldering: HashSet<Cell>,
    /// The burnt trees already settled -- snapped, felled or left standing
    /// (`felling::burnt_tree`) -- by the cell of their foot, so a snag is cut
    /// once and not again a piece shorter every time something beside it
    /// goes out. **Not saved**: what was decided is on the blocks, and a
    /// settled tree is char, which never burns again to be asked about.
    settled: HashSet<Cell>,
    /// The world's age in days, for the season's dryness
    /// (`wildfire::seasoning`). Zero until the tick loop says otherwise,
    /// which is the spring a world opens in -- so a `Wildfire` nobody has
    /// told the date to behaves like one in that spring rather than one
    /// in no season at all.
    world_days: f32,
}

/// Is `at` within reach of anybody? See `wildfire::NEAR_PLAYER`.
fn near_anyone(at: Cell, players: &[(f32, f32, f32)]) -> bool {
    let reach = NEAR_PLAYER as f32;
    players.iter().any(|&(x, _, z)| {
        let (dx, dz) = (at.0 as f32 + 0.5 - x, at.2 as f32 + 0.5 - z);
        dx * dx + dz * dz <= reach * reach
    })
}

/// Can the rain reach this cell? The fire map's own test: nothing solid
/// between it and the top of the world -- and **something wet falling**,
/// which is not the same question as "is the sky wet".
///
/// A storm over hot dry country arrives as dust (`weather::Precipitation`)
/// and dust puts nothing out. That is the whole of why a fire in the
/// desert is a different decision from a fire in a wood: there is no sky
/// to wait for. The snow line is not asked, deliberately -- snow and rain
/// both wet what they land on, so the only branch that can change the
/// answer here is the dust, and asking the season for the rest would be a
/// second copy of the snow line to keep in step with `season`.
fn rained_on(world: &dyn BlockWorld, weather: Weather, at: Cell) -> bool {
    let (temperature, humidity) = world.climate(at.0, at.1, at.2).unwrap_or(TEMPERATE);
    Precipitation::of(weather, false, temperature, humidity).wets()
        && ((at.1 + 1)..primitive_shared::types::CHUNK_SIZE_Y as i32)
            .all(|y| !world.block(at.0, y, at.2).is_some_and(primitive_shared::types::is_collidable))
}

/// What a world that cannot say its climate counts as: the middle of the
/// scale, which is a meadow. See `BlockWorld::climate`.
const TEMPERATE: (f32, f32) = (0.5, 0.5);

fn change((x, y, z): Cell, block: BlockId) -> BlockChange {
    BlockChange {
        global_x: x,
        global_y: y,
        global_z: z,
        block_id: block,
    }
}

impl Wildfire {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    /// How many blocks are alight.
    pub fn burning(&self) -> usize {
        self.burning.len()
    }

    /// The sky and the wind, once a tick, from the same clock the rafts use.
    pub fn set_weather(&mut self, weather: Weather, wind: (f32, f32)) {
        self.weather = weather;
        self.wind = wind;
    }

    /// What day of the world it is, once a tick, from the same clock the
    /// animals grow by (`Animals::calendar`).
    ///
    /// The season is the whole of how dry the country is here
    /// (`wildfire::seasoning`): a campfire in a meadow is a hazard in
    /// August and a warm place to sit in March, and that is the one thing
    /// about a fire that a player can plan around without being told a
    /// number.
    pub fn set_calendar(&mut self, world_days: f32) {
        self.world_days = world_days;
    }

    /// The hearths burning green or wet fuel, once a tick, from the fire map
    /// (`Fires::smouldering_cells`): they smoke and soot `SMOULDER_SMOKE`
    /// times as hard. Told, because this file sees a hearth only as a lit
    /// block and the fuel is the fire map's.
    pub fn set_smouldering(&mut self, cells: Vec<Cell>) {
        self.smouldering = cells.into_iter().collect();
    }

    /// A cell changed. Queue it; the world is not ours to read here.
    pub fn on_block_changed(&mut self, x: i32, y: i32, z: i32) {
        self.pending.push((x, y, z));
    }

    /// Sets how thick a hearth's smoke is now, for a scenario that cannot
    /// wait the minute and a half a room takes to fill. The room and the
    /// rest are the next step's: it rises or clears from here towards
    /// whatever the room's openings allow, which is the thing under test.
    pub fn set_smoke(&mut self, hearth: Cell, thickness: f32) {
        let thickness = if thickness.is_finite() { thickness.clamp(0.0, 1.0) } else { 0.0 };
        self.smoke.entry(hearth).or_default().thickness = thickness;
    }

    /// How thick the smoke is in the cell a player's eyes are in: the
    /// thickest room they are standing in, or nought.
    pub fn smoke_at(&self, eye: Cell) -> f32 {
        self.smoke
            .values()
            .filter(|smoke| smoke.room.contains(&eye))
            .map(|smoke| smoke.thickness)
            .fold(0.0, f32::max)
    }

    /// A standing torch lit again with a lump of resin: a whole wad. Says
    /// whether there was a burnt-out top there to light.
    pub fn rewad_torch(&mut self, world: &dyn BlockWorld, at: Cell) -> bool {
        if world.block(at.0, at.1, at.2).map(block_kind) != Some(BLOCK_STANDING_TORCH_OUT) {
            return false;
        }
        world.set(at.0, at.1, at.2, BLOCK_STANDING_TORCH_LIT);
        self.torches.insert(at, TORCH_SECONDS);
        self.dirty = true;
        true
    }

    /// A torch put on a wall alight, with what its wad had left in the hand
    /// (`types::BLOCK_WALL_TORCH`): set before the cell is adopted, so the
    /// clock it gets is the torch's own and not a whole wad.
    pub fn light_torch(&mut self, at: Cell, seconds: f32) {
        self.torches.insert(at, seconds.max(0.05));
        self.dirty = true;
    }

    /// Scores the trunk at `at` for resin, if it is not still healing from
    /// the last time; says whether it bled.
    pub fn score_trunk(&mut self, at: Cell, heals_in: f32) -> bool {
        if self.scored.contains_key(&at) {
            return false;
        }
        self.scored.insert(at, heals_in);
        true
    }

    /// Seconds of resin left in the torch at `at`.
    pub fn torch_seconds_left(&self, at: Cell) -> Option<f32> {
        self.torches.get(&at).copied()
    }

    /// Takes the burnt tree standing on `foot` as settled; says whether it
    /// was not yet. See `settled`.
    pub fn settle(&mut self, foot: Cell) -> bool {
        self.settled.insert(foot)
    }

    /// Seconds a burning block has left.
    pub fn burn_seconds_left(&self, at: Cell) -> Option<f32> {
        self.burning.get(&at).copied()
    }

    /// One tick. `hearths` is every hearth the fire map has alight;
    /// `players` is where everybody's feet are.
    pub fn step(
        &mut self,
        world: &dyn BlockWorld,
        hearths: &[Cell],
        players: &[(f32, f32, f32)],
        dt: f32,
        budget: usize,
    ) -> Stepped {
        let mut out = Stepped::default();
        self.reconcile(world, budget);

        // Scored trunks heal on the clock, wherever they are.
        self.scored.retain(|_, left| {
            *left -= dt;
            *left > 0.0
        });

        // The torches burn on every tick, near anybody or not: they are
        // lights, and a light that waited for a player to come back would
        // be a light that lasts for ever in an empty camp.
        let mut burnt_down = Vec::new();
        for (&at, left) in self.torches.iter_mut() {
            *left -= dt;
            if *left <= 0.0 {
                burnt_down.push(at);
            }
        }
        for at in burnt_down {
            self.torches.remove(&at);
            self.dirty = true;
            // A pole's top, or a torch on a wall (`wildfire::burns_down`).
            if let Some(out_block) = world.block(at.0, at.1, at.2).and_then(primitive_shared::wildfire::burns_down) {
                world.set(at.0, at.1, at.2, out_block);
                out.changes.push(change(at, out_block));
            }
        }

        self.spread_clock += dt;
        if self.spread_clock >= STEP_SECONDS {
            let seconds = self.spread_clock;
            self.spread_clock = 0.0;
            self.spread(world, hearths, players, seconds, &mut out);
        }
        self.smoke_clock += dt;
        if self.smoke_clock >= SMOKE_STEP_SECONDS {
            let seconds = self.smoke_clock;
            self.smoke_clock = 0.0;
            self.fill_rooms(world, hearths, players, seconds, &mut out);
        }
        self.melt_clock += dt;
        if self.melt_clock >= rules::MELT_STEP_SECONDS {
            self.melt_clock = 0.0;
            self.melt_snow(world, hearths, players, &mut out);
        }
        out
    }

    /// **Snow beside a fire melts**, a quarter of a block a step: a cover or
    /// a layer within `wildfire::MELT_REACH` of a lit hearth -- any hearth,
    /// a kiln's walls are hot too -- or of anything alight.
    ///
    /// Here and not in `logic::snowfall`, because that pass reads only the
    /// climate and the season and knows nothing of fires; this file is the
    /// one that has every flame near a player in hand once a second. The
    /// snowfall may lay a cover beside a campfire again in a storm, and this
    /// takes it off within a step: a column is visited by the snowfall every
    /// couple of minutes, so the ring round a fire stays clear.
    ///
    /// Only what a snowfall lays (`dig::is_snow_layer`, the cover). Not a
    /// whole block of snow: that is a peak's or a player's, and an igloo
    /// with a fire in it is a thing somebody built on purpose -- the reason
    /// the thaw leaves whole blocks alone too.
    fn melt_snow(&mut self, world: &dyn BlockWorld, hearths: &[Cell], players: &[(f32, f32, f32)], out: &mut Stepped) {
        use primitive_shared::dig::{is_snow_layer, left, lowered, SLICES};
        use primitive_shared::types::{BLOCK_AIR, BLOCK_SNOW, BLOCK_SNOW_COVER};
        let flames: Vec<Cell> = hearths
            .iter()
            .copied()
            .filter(|&at| world.block(at.0, at.1, at.2).is_some_and(primitive_shared::types::is_burning))
            .chain(self.burning.keys().copied())
            .filter(|&at| near_anyone(at, players))
            .collect();
        // One quarter off a cell a step however many fires reach it: two
        // campfires side by side do not melt the snow between them twice
        // as fast, they just both see it go.
        let mut done: HashSet<Cell> = HashSet::new();
        let reach = rules::MELT_REACH;
        for at in flames {
            for dy in -rules::MELT_BELOW..=1 {
                for dx in -reach..=reach {
                    for dz in -reach..=reach {
                        let cell = (at.0 + dx, at.1 + dy, at.2 + dz);
                        let Some(block) = world.block(cell.0, cell.1, cell.2) else {
                            continue;
                        };
                        let now = if block_kind(block) == BLOCK_SNOW_COVER {
                            BLOCK_AIR
                        } else if is_snow_layer(block) {
                            let quarters = (left(block) * f32::from(SLICES)).round() as u8;
                            if quarters <= 1 {
                                BLOCK_SNOW_COVER
                            } else {
                                lowered(BLOCK_SNOW, quarters - 1)
                            }
                        } else {
                            continue;
                        };
                        if !done.insert(cell) {
                            continue;
                        }
                        world.set(cell.0, cell.1, cell.2, now);
                        out.changes.push(change(cell, now));
                    }
                }
            }
        }
    }

    /// The `CellMechanic` contract: cells that changed, a budget of them a
    /// tick. A burning block or a lit torch top with no clock is adopted
    /// with a whole one; an entry whose cell is no longer alight is dropped.
    fn reconcile(&mut self, world: &dyn BlockWorld, budget: usize) {
        let batch: Vec<Cell> = self.pending.drain(..budget.min(self.pending.len())).collect();
        for at in batch {
            let Some(block) = world.block(at.0, at.1, at.2) else {
                continue;
            };
            match (burn_seconds_of(block), self.burning.contains_key(&at)) {
                (Some(seconds), false) => {
                    self.burning.insert(at, seconds);
                    self.dirty = true;
                }
                (None, true) => {
                    self.burning.remove(&at);
                    self.dirty = true;
                }
                _ => {}
            }
            let lit_top = primitive_shared::wildfire::burns_down(block).is_some();
            match (lit_top, self.torches.contains_key(&at)) {
                (true, false) => {
                    self.torches.insert(at, primitive_shared::wildfire::whole_wad_seconds(block));
                    self.dirty = true;
                }
                (false, true) => {
                    self.torches.remove(&at);
                    self.dirty = true;
                }
                _ => {}
            }
            // Fuel that is not fuel any more is not warming.
            if fuel(block).is_none() {
                self.warm.remove(&at);
                self.warned.remove(&at);
            }
        }
    }

    /// One spread step: heat into what the flames lick, catches, burning
    /// down, and the rain.
    fn spread(
        &mut self,
        world: &dyn BlockWorld,
        hearths: &[Cell],
        players: &[(f32, f32, f32)],
        seconds: f32,
        out: &mut Stepped,
    ) {
        // Every flame near anybody, with how hot it is, and whether it is a
        // block alight -- which drops what burns (`wildfire::fallen_on`) --
        // or a hearth, which does not burn its floor.
        let mut flames: Vec<(Cell, f32, bool)> = Vec::new();
        for &at in hearths {
            if near_anyone(at, players) && world.block(at.0, at.1, at.2).is_some_and(licks_as_a_hearth) {
                flames.push((at, HEARTH_HEAT, false));
            }
        }
        for &at in self.burning.keys() {
            if near_anyone(at, players) {
                let heat = world.block(at.0, at.1, at.2).map_or(0.0, blaze_heat);
                flames.push((at, heat, true));
            }
        }

        // Heat into what they lick.
        let look = |x, y, z| world.block(x, y, z);
        let mut licked_now: HashSet<Cell> = HashSet::new();
        for &(at, heat, drops) in &flames {
            let open_above = world
                .block(at.0, at.1 + 1, at.2)
                .is_some_and(|block| !primitive_shared::types::is_collidable(block));
            let fallen = drops.then(|| fallen_on(look, at)).flatten();
            let risen = drops.then(|| risen_to(look, at)).flatten();
            let reached = licked(at, open_above)
                .map(|(cell, rising)| (cell, draught((cell.0 - at.0, cell.2 - at.2), rising, self.wind)))
                .chain(fallen)
                .chain(risen);
            for (cell, share) in reached {
                if fuel_at(look, cell, !drops).is_none() || self.burning.contains_key(&cell) {
                    continue;
                }
                // Wet fuel gathers nothing: see the module note on the rain.
                if rained_on(world, self.weather, cell) {
                    continue;
                }
                if !self.warm.contains_key(&cell) && self.warm.len() >= MAX_WARM_CELLS {
                    continue;
                }
                *self.warm.entry(cell).or_insert(0.0) += heat * share * seconds;
                licked_now.insert(cell);
            }
        }

        // What nothing licked cools -- but only near somebody, so a wall a
        // player walked away from keeps its warmth for when they are back,
        // exactly as the fire beside it waits.
        self.warm.retain(|cell, heat| {
            if licked_now.contains(cell) || !near_anyone(*cell, players) {
                return true;
            }
            *heat -= COOLING_PER_SECOND * seconds;
            *heat > 0.0
        });
        let warm = &self.warm;
        self.warned.retain(|cell| warm.contains_key(cell));

        // Catches: the hottest first, within the bounds.
        //
        // **The threshold is the rules' one, moved by the year and by how
        // wet the fuel itself is** (`seasoning`, `damp_factor`). Both are
        // multiplies on one number rather than terms scattered through
        // the heat it gathers, so "how close is this to catching" stays a
        // single share a test can state: a green log in March needs six
        // times what a dry one in August does, and that is the whole of
        // the difference between a fire that gets loose and one that does
        // not.
        //
        // ...and **by a drought** (`drought::fire_factor`), a third multiply
        // on the same number: the grass of a drought summer catches from what
        // would only have scorched it in an ordinary August. Asked of the
        // cell, because a drought is the place's.
        let dryness = seasoning(self.world_days);
        let mut worst_drought: f32 = 0.0;
        let mut ready: Vec<(Cell, Fuel, f32)> = self
            .warm
            .iter()
            .filter_map(|(&cell, &heat)| {
                let block = world.block(cell.0, cell.1, cell.2)?;
                let kind = fuel_at(look, cell, false)?;
                let drought = world.drought(cell.0, cell.1, cell.2);
                worst_drought = worst_drought.max(drought);
                let threshold = catch_threshold(kind, cell) * dryness * damp_factor(block) * fire_factor(drought);
                Some((cell, kind, heat / threshold))
            })
            .collect();
        ready.sort_by(|a, b| b.2.total_cmp(&a.2).then(a.0.cmp(&b.0)));
        // **And it runs faster**: the cap on what catches in a second grows
        // with the worst drought the fire is in, so a grass fire in a drought
        // crosses a meadow in half the time and a firebreak cut in front of
        // it is the one thing that stops it.
        let most_catches = MAX_CATCHES_PER_STEP + (MAX_CATCHES_PER_STEP as f32 * worst_drought.clamp(0.0, 1.0)) as usize;
        let mut caught = 0;
        for (cell, kind, share) in ready {
            if share < 1.0 {
                // Half way there is smoke off the boards: the warning a
                // player gets while there is time to move the fire. Timber
                // only (`Fuel::is_timber`): a crown or a tuft is a few
                // seconds from catching, and a wood full of them was a chat
                // full of warnings.
                if share >= 0.5 && kind.is_timber() && self.warned.insert(cell) {
                    out.news.push((cell, "the wood beside the fire is smoking: it will catch"));
                }
                continue;
            }
            if caught >= most_catches || self.burning.len() >= MAX_BURNING {
                break;
            }
            let Some(block) = world.block(cell.0, cell.1, cell.2) else {
                continue;
            };
            // The meadow's blades are the open cell over the turf, which
            // `alight` cannot be asked about: it is air.
            let now = match kind {
                Fuel::Turf => primitive_shared::types::BLOCK_BURNING_GRASS,
                _ => match alight(block) {
                    Some(now) => now,
                    None => continue,
                },
            };
            world.set(cell.0, cell.1, cell.2, now);
            out.changes.push(change(cell, now));
            self.warm.remove(&cell);
            self.warned.remove(&cell);
            self.burning.insert(cell, kind.burn_seconds());
            if kind.is_timber() {
                out.news.push((cell, "the wood has caught fire"));
            }
            self.dirty = true;
            caught += 1;
        }

        // Burning down, and the rain putting out what it reaches.
        let mut done: Vec<Cell> = Vec::new();
        for (&cell, left) in self.burning.iter_mut() {
            if !near_anyone(cell, players) {
                continue;
            }
            if rained_on(world, self.weather, cell) {
                done.push(cell);
                continue;
            }
            *left -= seconds;
            if *left <= 0.0 {
                done.push(cell);
            }
        }
        done.sort_unstable();
        for cell in done {
            self.burning.remove(&cell);
            self.dirty = true;
            let Some(block) = world.block(cell.0, cell.1, cell.2) else {
                continue;
            };
            if !is_blazing(block) {
                continue;
            }
            // **A burnt tuft leaves its ash where it stood** (`burnt`) -- on
            // the ground and nowhere else, because ash is a cover and one in
            // mid-air would be a grey square hanging in a tree. It is the
            // grey a player follows home across a burnt meadow.
            let on_ground = world
                .block(cell.0, cell.1 - 1, cell.2)
                .is_some_and(primitive_shared::types::is_collidable);
            if let Some(left) = burnt(block, on_ground) {
                world.set(cell.0, cell.1, cell.2, left);
                out.changes.push(change(cell, left));
                // **What burnt away may have been holding something**: a
                // twig its leaves and whatever grows on past it, a leaf the
                // leaves it joined to a limb. The leaves are looked at
                // here; the wood is the server's to fell.
                // **A tree's wood that is out** -- a piece charred or burnt
                // through, or a trunk's log charred -- is handed out, and the
                // server asks whether its tree is out with it.
                if primitive_shared::types::is_branch(block) || block_kind(block) == primitive_shared::types::BLOCK_BURNING_LOG {
                    out.wood_out.push(cell);
                }
                if primitive_shared::types::is_air(left) {
                    if primitive_shared::types::is_branch(block) {
                        out.burnt_through.push(cell);
                    }
                    if primitive_shared::types::is_branch(block) || block_kind(block) == primitive_shared::types::BLOCK_BURNING_LEAVES {
                        out.changes.extend(drop_unsupported_leaves(world, cell));
                    }
                }
            }
            // **...and the turf under burnt grass is scorched**, the bolt's
            // own rule (`lightning::scorched`): a burnt meadow is bare earth
            // under its ash, and the blades the client draws on turf are
            // gone with the turf rather than standing green through the ash.
            if primitive_shared::wildfire::flames_in_its_cell(block) {
                let under = (cell.0, cell.1 - 1, cell.2);
                if let Some(bare) = world.block(under.0, under.1, under.2).and_then(primitive_shared::lightning::scorched) {
                    world.set(under.0, under.1, under.2, bare);
                    out.changes.push(change(under, bare));
                }
            }
        }
    }

    /// Smoke and soot, every `SMOKE_STEP_SECONDS`.
    fn fill_rooms(
        &mut self,
        world: &dyn BlockWorld,
        hearths: &[Cell],
        players: &[(f32, f32, f32)],
        seconds: f32,
        out: &mut Stepped,
    ) {
        let look = |x, y, z| world.block(x, y, z);
        let lit: HashSet<Cell> = hearths
            .iter()
            .copied()
            .filter(|&at| near_anyone(at, players) && world.block(at.0, at.1, at.2).is_some_and(licks_as_a_hearth))
            .collect();

        for &at in &lit {
            // Green or wet fuel: thicker and faster, and sooner black. See
            // `SMOULDER_SMOKE`.
            let thick = if self.smouldering.contains(&at) { SMOULDER_SMOKE } else { 1.0 };
            let smoke = self.smoke.entry(at).or_default();
            match smoke_room(look, at) {
                Room::Vented => {
                    smoke.thickness = (smoke.thickness - SMOKE_CLEAR_PER_SECOND * seconds).max(0.0);
                    if smoke.thickness <= 0.0 {
                        smoke.room.clear();
                    }
                }
                room @ (Room::Closed(_) | Room::Leaky(..)) => {
                    let (cells, kept) = match room {
                        Room::Leaky(cells, kept) => (cells, kept),
                        Room::Closed(cells) => (cells, 1.0),
                        Room::Vented => unreachable!(),
                    };
                    let target = (smoke_target(cells.len()) * kept * thick).min(1.0);
                    smoke.thickness = if smoke.thickness < target {
                        (smoke.thickness + SMOKE_RISE_PER_SECOND * thick * seconds).min(target)
                    } else {
                        (smoke.thickness - SMOKE_CLEAR_PER_SECOND * seconds).max(target)
                    };
                    smoke.room = cells.into_iter().collect();
                }
            }

            // Soot on the ceiling over it.
            if let Some(ceiling) = ceiling_over(look, at) {
                if let Some(block) = world.block(ceiling.0, ceiling.1, ceiling.2) {
                    if rules::may_carry_soot(block) {
                        let had = soot(block);
                        let gathered = self
                            .soot
                            .entry(ceiling)
                            .or_insert(f32::from(had) * SOOT_STAGE_SECONDS);
                        *gathered += seconds * thick;
                        let stage = ((*gathered / SOOT_STAGE_SECONDS) as u8).min(SOOT_STAGES);
                        // ...and not onto a board the weather has greyed,
                        // which `with_soot` hands back unchanged (see
                        // `primitive_shared::weathering`): written anyway, it
                        // was a change every step that changed nothing.
                        let sooted = with_soot(block, stage);
                        if stage > had && sooted != block {
                            world.set(ceiling.0, ceiling.1, ceiling.2, sooted);
                            out.changes.push(change(ceiling, sooted));
                        }
                    }
                }
            }
        }

        // A hearth that is out, or out of anybody's reach, clears.
        self.smoke.retain(|at, smoke| {
            if lit.contains(at) {
                return true;
            }
            smoke.thickness -= SMOKE_CLEAR_PER_SECOND * seconds;
            smoke.thickness > 0.0
        });
        // Soot on a ceiling with no fire under it any more is forgotten; the
        // stages it reached are on the block.
        let ceilings: HashSet<Cell> = lit.iter().filter_map(|&at| ceiling_over(look, at)).collect();
        self.soot.retain(|at, _| ceilings.contains(at));
    }

    fn save_path(dir: &Path) -> PathBuf {
        dir.join("wildfire.bin")
    }

    /// Writes what is alight and the torches, atomically.
    pub fn save(&mut self, dir: &Path) -> std::io::Result<usize> {
        std::fs::create_dir_all(dir)?;
        let mut burning: Vec<(Cell, f32)> = self.burning.iter().map(|(&c, &s)| (c, s)).collect();
        let mut torches: Vec<(Cell, f32)> = self.torches.iter().map(|(&c, &s)| (c, s)).collect();
        burning.sort_by_key(|(c, _)| *c);
        torches.sort_by_key(|(c, _)| *c);
        let count = burning.len() + torches.len();
        let bytes = bincode::serialize(&SaveFile {
            version: SAVE_FORMAT_VERSION,
            burning,
            torches,
        })
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        let final_path = Self::save_path(dir);
        let tmp_path = final_path.with_extension("bin.tmp");
        std::fs::write(&tmp_path, &bytes)?;
        std::fs::rename(&tmp_path, &final_path)?;
        self.dirty = false;
        Ok(count)
    }

    /// Reads them back. A missing or unreadable file is nothing alight --
    /// the fire map's reasoning: every burning block and torch it would
    /// have held is adopted with a whole clock the first time its cell is
    /// looked at, which costs a fire a few minutes and nobody anything.
    pub fn load(&mut self, dir: &Path) -> std::io::Result<usize> {
        let bytes = match std::fs::read(Self::save_path(dir)) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(0),
            Err(e) => return Err(e),
        };
        let Ok(save) = bincode::deserialize::<SaveFile>(&bytes) else {
            return Ok(0);
        };
        if save.version != SAVE_FORMAT_VERSION {
            return Ok(0);
        }
        // Off a disk an operator can edit: a clock of `NaN` never runs out.
        let usable = |s: f32| s.is_finite() && s > 0.0;
        self.burning = save.burning.into_iter().filter(|&(_, s)| usable(s)).collect();
        self.torches = save
            .torches
            .into_iter()
            .filter(|&(_, s)| usable(s))
            .map(|(c, s)| (c, s.min(TORCH_SECONDS)))
            .collect();
        Ok(self.burning.len() + self.torches.len())
    }
}

#[cfg(test)]
#[path = "wildfire_tests.rs"]
mod tests;
