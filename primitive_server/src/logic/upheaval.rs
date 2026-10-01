//! The ground moving on its own, on the server: which slope slides, which
//! roof sags, where the quake comes up -- and the warnings before each.
//!
//! What an event *is*, how likely it is and how long its warning lasts are
//! the rules (`primitive_shared::upheaval`, which carries the argument for
//! all of it). This is the clock and the blocks: once a second it looks at
//! the ground round the players, once an hour of the world's clock it rolls
//! the dice for what it found, and when a warning has stood its time it
//! does what it warned of -- or, if a player has held the slope or propped
//! the roof in the meantime, does not.
//!
//! ## Where it looks
//!
//! **Only at loaded ground near somebody**, for the reason the shared
//! module gives: an event nobody could have been warned of is a punishment.
//! Within a view's distance of each player:
//!
//! * **Slopes**: every loaded chunk rolls once an hour while the ground is
//!   soaked (`upheaval::SOAK_THRESHOLD`). The roll is made *first*, against
//!   the best odds any slope could have, and only a chunk whose roll is low
//!   enough to matter is searched for its worst slope -- whose own odds the
//!   same number is then held against. Rolling first is what makes the
//!   search affordable: a few chunks an hour in a wet week, none in a dry
//!   one. Holding the same number against both is what keeps it a fair
//!   roll for the slope that was found.
//! * **Roofs a player dug**: every cell a player digs out is looked up at,
//!   and a roof over it at the edge of what it holds is remembered
//!   (`strained`) and rolled for every hour until it is propped, filled, or
//!   comes down. Remembered rather than searched for, because a hall is a
//!   few cells in a chunk of sixty-five thousand and the dig already said
//!   where it is.
//! * **The world's own caverns**: rolled per chunk like the slopes, a
//!   hundred times more slowly than a dug hall, and searched only on a roll.
//! * **Quakes**: every half-kilometre region within a quake's reach of
//!   somebody rolls once an hour, against how rugged the region is (the
//!   generator's own relief, which is the mountains) and whether the seed
//!   put it on a fault.
//!
//! ## Locks
//!
//! This owns no lock of the world's. It is handed a view of the world and
//! the falling simulation by the tick (`step` in `lib.rs`'s wiring), and
//! hands back what changed and what is to be told, for the tick to send --
//! the shape every cell-watching mechanic here is written to.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use primitive_shared::protocol::BlockChange;
use primitive_shared::types::{
    block_kind, is_branch, is_collidable, is_cross, is_flat, is_leafy, is_liquid, is_prop, BlockId, BLOCK_AIR,
    BLOCK_CLAY, BLOCK_CRACKED_EARTH, BLOCK_CRACKED_TURF, BLOCK_DIRT, BLOCK_DRY_TURF, BLOCK_GRASS, BLOCK_GRAVEL,
    BLOCK_MUD, BLOCK_SAND, BLOCK_SANDY_SOIL, BLOCK_STAKE, CHUNK_SIZE_X, CHUNK_SIZE_Y, CHUNK_SIZE_Z,
};
use primitive_shared::upheaval::{
    self as rules, cave_chance, felt, on_a_fault, quake_chance, quake_of, quake_reach, roll, slide_chance,
    slide_risk, soak_after, thaw_soak, window, Frequency, Kind, Slope, Stage, Told, CAVE_LEAD_DAYS, CAVE_WILD_PER_WINDOW, QUAKE_FELT, QUAKE_LEAD_SECONDS, QUAKE_PER_WINDOW, QUAKE_REGION,
    ROOT_REACH, SALT_CAVE, SALT_DETAIL, SALT_QUAKE, SALT_SLIDE, SLIDE_LEAD_DAYS, SLIDE_PER_WINDOW, SOAK_THRESHOLD,
};
use primitive_shared::weather::Weather;

use crate::logic::falling::{material_looseness, roof_strain_at, BlockWorld, FallingBlocks, Looseness};

type Cell = (i32, i32, i32);

/// Seconds between looks at the ground. The rolls are an hour apart; a
/// look a second is how a warning that has stood its time is acted on
/// within a second, and how a soak follows the sky.
const INTERVAL: f32 = 1.0;

/// How often a standing warning is said again, in seconds: so a player who
/// walks up to a slope a minute into its warning still sees the pebbles.
const WARN_EVERY: f32 = 4.0;

/// The most roofs remembered as strained. A player who digs out a hundred
/// halls has the first four thousand watched; past that a new one waits for
/// an old one to be propped or to fall, which is the safe direction.
const MAX_STRAINED: usize = 4096;

/// The most dug cells waiting to be looked up at between two looks.
const MAX_DUG: usize = 4096;

/// How far above a dug cell its roof is looked for: the ceiling of a hall
/// three high, and no further -- a shaft is not a hall.
const ROOF_SEARCH: i32 = 4;

/// The most cells a slide carries off its crown: three columns along the
/// slope and three across it, two deep. A slide is a bite out of a
/// hillside, not the hillside -- the brief's "часть склона сползает вниз".
const SLIDE_ALONG: i32 = 3;
const SLIDE_ACROSS: i32 = 1;
const SLIDE_DEEP: i32 = 2;

/// How far below the generator's surface hint a top is looked for, and how
/// far above: a player's terrace or spoil heap is within a few blocks of the
/// ground the generator laid.
const TOP_ABOVE: i32 = 24;
const TOP_BELOW: i32 = 48;

/// How far from a player, in chunks, slopes and caverns are rolled for:
/// the view's distance or eight, whichever is less.
///
/// **Eight, and not the whole view**: a slide a hundred and thirty blocks
/// off is across a valley, which is as far as a player can watch one go;
/// past that the warning cannot be seen and the event is a thing that
/// happened to the map. It is also the cost: the rolls are an hour apart
/// and nearly free, but each one that comes up low enough sends a search
/// through a chunk, and twenty-four chunks of view is nine times the
/// chunks of eight.
const EVENT_REACH_CHUNKS: i32 = 8;

/// What the world must answer beyond blocks.
pub struct Ground<'a> {
    pub world: &'a dyn BlockWorld,
    /// The generator's surface height at a column: where a walk down for
    /// the top begins, and what a region's ruggedness is read off.
    pub height: &'a dyn Fn(i32, i32) -> i32,
    /// Whether anything has ever written this cell (`World::is_edited`).
    ///
    /// **Asked only of rock**: whether a cavern's roof cell and a cliff's top
    /// stone are the world's or somebody's. Nothing but a hand writes a cell
    /// of rock -- no drought, snowfall or crack ever turns stone into stone --
    /// so there an edit *is* a player. Of turf and earth it is not (the
    /// drought yellows them, the snow covers them, the crack opens them), and
    /// what the crack and the spring ask instead is what is there
    /// (`made_by_hand`).
    pub edited: &'a dyn Fn(i32, i32, i32) -> bool,
}

/// What one look did.
#[derive(Default, Debug)]
pub struct Outcome {
    /// Cells written: torn turf, healed turf, a crack, a spring, and the
    /// cells the slides and the roofs left. For the tick to broadcast and
    /// to tell the mechanics about -- the water above all, which has a new
    /// hole to run into.
    pub changes: Vec<BlockChange>,
    /// What is to be told, at the source's strength; the tick tells each
    /// listener what they feel of it (`for_listener`).
    pub told: Vec<Told>,
}

/// A warning standing, and what it is a warning of.
#[derive(Debug, Clone, PartialEq)]
struct Pending {
    kind: Kind,
    /// The crown's edge cell, the roof cell, the epicentre's top.
    at: Cell,
    /// World time it is due at.
    due: f32,
    /// What it is made of, for the pebbles, the dust and the sound.
    block: BlockId,
    /// The way the slope falls away, for a slide.
    toward: (i32, i32),
    /// The number the slide was rolled with, so a slope held during its
    /// warning is held by the same odds that warned it (`fire_slide`).
    rolled: f32,
    /// A quake's magnitude, and what it leaves.
    magnitude: f32,
    seconds: f32,
    cracks: bool,
    spring: bool,
    /// Turf this warning tore, to heal if it does not come.
    torn: Vec<Cell>,
}

pub struct Upheaval {
    seed: u32,
    frequency: Frequency,
    /// What the world's settings say (`settings.toml`, or `world.toml` for
    /// a singleplayer world): the frequency it was started with.
    configured: Frequency,
    /// Set by `/events`, and saved with the world beside the setting it was
    /// chosen over (`load`).
    chosen: Option<Frequency>,
    /// How soaked the ground is, 0..1, from the sky (`upheaval::soak_after`).
    soak: f32,
    since: f32,
    warn_in: f32,
    /// The hour last rolled for, so an hour is rolled once -- and, saved,
    /// not rolled again after a restart, which would warn of the same slide
    /// twice.
    last_window: Option<i64>,
    pending: Vec<Pending>,
    /// Roofs over halls a player dug, at the edge of what they hold.
    strained: HashSet<Cell>,
    /// Cells dug since the last look, to be looked up at.
    dug: Vec<Cell>,
    dirty: bool,
}

impl Upheaval {
    pub fn new(seed: u32, frequency: Frequency) -> Self {
        Self {
            seed,
            frequency,
            configured: frequency,
            chosen: None,
            soak: 0.0,
            since: 0.0,
            warn_in: 0.0,
            last_window: None,
            pending: Vec::new(),
            strained: HashSet::new(),
            dug: Vec::new(),
            dirty: false,
        }
    }

    pub fn frequency(&self) -> Frequency {
        self.frequency
    }

    /// Where the frequency in force came from, for the line the server
    /// prints at startup and `/events` answers with.
    pub fn frequency_source(&self) -> &'static str {
        if self.chosen.is_some() {
            "an operator's /events, saved with the world"
        } else {
            "the world's settings"
        }
    }

    /// How soaked the ground is, for `/events` and the tests.
    pub fn soak(&self) -> f32 {
        self.soak
    }

    pub fn set_soak(&mut self, soak: f32) {
        self.soak = soak.clamp(0.0, 1.0);
    }

    /// `/events`: how often the ground moves. Turned off, every standing
    /// warning is withdrawn -- a warning for what will not come is a lie --
    /// and the turf it tore is healed on the next look.
    pub fn set_frequency(&mut self, frequency: Frequency) {
        self.frequency = frequency;
        self.chosen = Some(frequency);
        self.dirty = true;
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    /// How many warnings are standing, of each kind. For `/events` and the
    /// tests.
    pub fn standing(&self) -> Vec<(Kind, Cell, f32)> {
        self.pending.iter().map(|p| (p.kind, p.at, p.due)).collect()
    }

    /// A cell changed. If it is now open, its roof is looked at on the next
    /// look. Cheap: a push.
    pub fn on_block_changed(&mut self, gx: i32, gy: i32, gz: i32) {
        if self.frequency != Frequency::Off && self.dug.len() < MAX_DUG {
            self.dug.push((gx, gy, gz));
        }
    }

    /// Has a second gone by? The tick only gathers everybody's position on a
    /// tick that says yes.
    pub fn due(&mut self, dt: f32) -> bool {
        self.since += dt;
        if self.since < INTERVAL {
            return false;
        }
        self.since = (self.since - INTERVAL).min(INTERVAL);
        true
    }

    /// One look. `seconds` is how long since the last one; `around` is where
    /// everybody is; `view_chunks` how far round them the ground is loaded.
    #[allow(clippy::too_many_arguments)]
    pub fn pass(
        &mut self,
        ground: &Ground<'_>,
        falling: &mut FallingBlocks,
        around: &[Cell],
        view_chunks: i32,
        world_days: f32,
        weather: Weather,
        day_seconds: f32,
        seconds: f32,
    ) -> Outcome {
        let mut out = Outcome::default();
        let day_seconds = if day_seconds.is_finite() && day_seconds > 0.0 { day_seconds } else { 1800.0 };
        self.soak = soak_after(self.soak, weather, seconds / day_seconds);

        if self.frequency == Frequency::Off {
            for pending in std::mem::take(&mut self.pending) {
                heal(ground.world, &pending.torn, &mut out.changes);
            }
            self.strained.clear();
            self.dug.clear();
            return out;
        }

        self.look_up_at_dug(ground.world);

        if !around.is_empty() {
            let now_window = window(world_days);
            if self.last_window != Some(now_window) {
                self.last_window = Some(now_window);
                self.dirty = true;
                self.roll_slides(ground, around, view_chunks, world_days, now_window, &mut out);
                self.roll_dug_roofs(ground.world, world_days, now_window, &mut out);
                self.roll_wild_roofs(ground, around, view_chunks, world_days, now_window, &mut out);
                self.roll_quakes(ground, around, world_days, now_window, day_seconds, &mut out);
            }
        }

        // What has stood its time.
        let (due, standing): (Vec<Pending>, Vec<Pending>) =
            std::mem::take(&mut self.pending).into_iter().partition(|p| p.due <= world_days);
        self.pending = standing;
        for pending in due {
            self.dirty = true;
            match pending.kind {
                Kind::Landslide => self.fire_slide(ground, falling, pending, &mut out),
                Kind::CaveIn => fire_cave(ground.world, falling, &pending, &mut self.strained, &mut out),
                Kind::Quake => self.fire_quake(ground, falling, &pending, world_days, &mut out),
            }
        }

        // ...and what is still standing is said again, for whoever has come
        // up since.
        self.warn_in -= seconds;
        if self.warn_in <= 0.0 {
            self.warn_in = WARN_EVERY;
            for p in &self.pending {
                if p.kind != Kind::Quake {
                    out.told.push(warning(p, world_days, day_seconds));
                }
            }
        }
        out
    }

    // ---- slopes ----

    fn roll_slides(&mut self, ground: &Ground<'_>, around: &[Cell], view_chunks: i32, world_days: f32, w: i64, out: &mut Outcome) {
        // The best odds any slope has this hour: a bare cliff, soaked
        // through. Nothing below can roll lower than a number over this.
        let ceiling = SLIDE_PER_WINDOW * self.frequency.scale();
        for (cx, cz) in chunks_round(around, view_chunks.min(EVENT_REACH_CHUNKS), ground.world.wrap()) {
            let r = roll(self.seed, SALT_SLIDE, i64::from(cx), i64::from(cz), w);
            if r >= ceiling {
                continue;
            }
            let centre = (cx * CHUNK_SIZE_X as i32 + 8, cz * CHUNK_SIZE_Z as i32 + 8);
            // A world that cannot say its climate is a meadow, which has a
            // winter and so a thaw.
            let (temperature, _) =
                ground.world.climate(centre.0, (ground.height)(centre.0, centre.1), centre.1).unwrap_or((0.5, 0.5));
            let soak = self.soak.max(thaw_soak(temperature, world_days));
            if soak < SOAK_THRESHOLD {
                continue;
            }
            let Some(found) = worst_slope(ground, cx, cz, soak) else {
                continue;
            };
            if r >= slide_chance(found.risk, self.frequency) {
                continue;
            }
            if self.pending.iter().any(|p| p.kind == Kind::Landslide && near(p.at, found.edge, 6)) {
                continue;
            }
            let torn = tear(ground.world, &found, &mut out.changes);
            let pending = Pending {
                kind: Kind::Landslide,
                at: found.edge,
                due: world_days + SLIDE_LEAD_DAYS,
                block: found.block,
                toward: found.toward,
                rolled: r,
                magnitude: 0.0,
                seconds: 0.0,
                cracks: false,
                spring: false,
                torn,
            };
            out.told.push(warning(&pending, world_days, 0.0));
            self.pending.push(pending);
        }
    }

    /// The slope at a warned crown again, as it stands now, held against the
    /// number that warned of it.
    ///
    /// **This is where a player's hour of warning is spent**: a tree planted
    /// on the crown, a course of stone set into it, and the same roll that
    /// was low enough for the bare slope may not be low enough for the held
    /// one -- and then the turf knits and nothing happens. The soak is taken
    /// at its worst, deliberately: a warning stands for the slope, not for
    /// the weather, and a slope that the sun dried in the hour after the
    /// pebbles fell was always going to be the one in a million that held.
    fn fire_slide(&mut self, ground: &Ground<'_>, falling: &mut FallingBlocks, pending: Pending, out: &mut Outcome) {
        let held = measure(ground, pending.at, pending.toward)
            .map(|slope| slide_chance(slide_risk(&slope.slope, 1.0), self.frequency))
            .is_none_or(|chance| pending.rolled >= chance);
        if held {
            heal(ground.world, &pending.torn, &mut out.changes);
            return;
        }
        let mut moved = 0;
        let (dx, dz) = pending.toward;
        // Across the slope, then up it from the edge, then down from the top
        // of each column: the lip goes first, as it does.
        let (ax, az) = (dz, dx);
        for along in 0..SLIDE_ALONG {
            for across in -SLIDE_ACROSS..=SLIDE_ACROSS {
                let (x, z) = (pending.at.0 - dx * along + ax * across, pending.at.2 - dz * along + az * across);
                let Some((top, _)) = top_of(ground.world, x, z, pending.at.1 + 4, pending.at.1 - 4) else {
                    continue;
                };
                for depth in 0..SLIDE_DEEP {
                    let y = top - depth;
                    let Some(block) = ground.world.block(x, y, z) else { break };
                    if !slides(block) || built_over(ground.world, (x, y + 1, z)) {
                        break;
                    }
                    // **Earth from further up the slope goes further out**:
                    // the lip falls at the foot of the face, the earth
                    // behind it rides over it and lands beyond. Thrown all
                    // into the one column in front, the first version stood
                    // the whole slide up against the face as a wall of earth
                    // six high -- a slope turned into a cliff, which is the
                    // opposite of a slide. Spread over as many columns as
                    // there were cells along and down, it lies as a fan.
                    // Nearer if the far column is not open.
                    let thrown = (1..=1 + along + depth).rev().find_map(|reach| {
                        let over = (pending.at.0 + dx * reach + ax * across, pending.at.2 + dz * reach + az * across);
                        let changes = falling.throw_over(ground.world, (x, y, z), over, as_spoil(block));
                        (!changes.is_empty()).then_some(changes)
                    });
                    let Some(changes) = thrown else {
                        break;
                    };
                    moved += 1;
                    out.changes.extend(changes);
                }
            }
        }
        // Torn turf the slide did not take knits back.
        heal(ground.world, &pending.torn, &mut out.changes);
        if moved > 0 {
            out.told.push(Told {
                kind: Kind::Landslide,
                stage: Stage::Event,
                at: centre_of(pending.at),
                strength: 1.0,
                seconds: 1.5,
                block: pending.block,
            });
        }
    }

    // ---- roofs ----

    fn look_up_at_dug(&mut self, world: &dyn BlockWorld) {
        for (x, y, z) in std::mem::take(&mut self.dug) {
            if !world.block(x, y, z).is_some_and(|b| b == BLOCK_AIR) {
                continue;
            }
            for up in 1..=ROOF_SEARCH {
                let Some(above) = world.block(x, y + up, z) else { break };
                if above == BLOCK_AIR {
                    continue;
                }
                if roof_strain_at(world, x, y + up, z).is_some() && self.strained.len() < MAX_STRAINED {
                    self.strained.insert((x, y + up, z));
                    self.dirty = true;
                }
                break;
            }
        }
    }

    fn roll_dug_roofs(&mut self, world: &dyn BlockWorld, world_days: f32, w: i64, out: &mut Outcome) {
        let mut roofs: Vec<Cell> = self.strained.iter().copied().collect();
        // A set's order is the hasher's; the dice must not be.
        roofs.sort_unstable();
        for roof in roofs {
            // Unloaded is kept and asked again when it is back.
            if world.block(roof.0, roof.1, roof.2).is_none() {
                continue;
            }
            let Some(strain) = roof_strain_at(world, roof.0, roof.1, roof.2) else {
                // Propped, filled, or gone: nothing to watch.
                self.strained.remove(&roof);
                continue;
            };
            if self.pending.iter().any(|p| p.kind == Kind::CaveIn && near(p.at, roof, 3)) {
                continue;
            }
            let r = roll(self.seed, SALT_CAVE, i64::from(roof.0), i64::from(roof.2), w * 256 + i64::from(roof.1));
            if r >= cave_chance(strain, true, self.frequency) {
                continue;
            }
            self.warn_cave(world, roof, world_days, out);
        }
    }

    fn roll_wild_roofs(&mut self, ground: &Ground<'_>, around: &[Cell], view_chunks: i32, world_days: f32, w: i64, out: &mut Outcome) {
        let ceiling = CAVE_WILD_PER_WINDOW * self.frequency.scale();
        for (cx, cz) in chunks_round(around, view_chunks.min(EVENT_REACH_CHUNKS), ground.world.wrap()) {
            let r = roll(self.seed, SALT_CAVE, i64::from(cx), i64::from(cz), w);
            if r >= ceiling {
                continue;
            }
            let Some((roof, strain)) = worst_roof(ground, cx, cz) else {
                continue;
            };
            if r >= cave_chance(strain, false, self.frequency) {
                continue;
            }
            if self.pending.iter().any(|p| p.kind == Kind::CaveIn && near(p.at, roof, 3)) {
                continue;
            }
            self.warn_cave(ground.world, roof, world_days, out);
        }
    }

    fn warn_cave(&mut self, world: &dyn BlockWorld, roof: Cell, world_days: f32, out: &mut Outcome) {
        let block = world.block(roof.0, roof.1, roof.2).unwrap_or(BLOCK_DIRT);
        let pending = Pending {
            kind: Kind::CaveIn,
            at: roof,
            due: world_days + CAVE_LEAD_DAYS,
            block,
            toward: (0, 0),
            rolled: 0.0,
            magnitude: 0.0,
            seconds: 0.0,
            cracks: false,
            spring: false,
            torn: Vec::new(),
        };
        out.told.push(warning(&pending, world_days, 0.0));
        self.pending.push(pending);
    }

    // ---- quakes ----

    fn roll_quakes(&mut self, ground: &Ground<'_>, around: &[Cell], world_days: f32, w: i64, day_seconds: f32, out: &mut Outcome) {
        let ceiling = QUAKE_PER_WINDOW * self.frequency.scale();
        let mut regions: Vec<(i32, i32)> = Vec::new();
        for &(px, _, pz) in around {
            let reach = QUAKE_FELT as i32;
            for rx in (px - reach).div_euclid(QUAKE_REGION)..=(px + reach).div_euclid(QUAKE_REGION) {
                for rz in (pz - reach).div_euclid(QUAKE_REGION)..=(pz + reach).div_euclid(QUAKE_REGION) {
                    if !regions.contains(&(rx, rz)) {
                        regions.push((rx, rz));
                    }
                }
            }
        }
        regions.sort_unstable();
        for region in regions {
            let r = roll(self.seed, SALT_QUAKE, i64::from(region.0), i64::from(region.1), w);
            if r >= ceiling {
                continue;
            }
            let chance = quake_chance(ruggedness(ground, region), on_a_fault(self.seed, region), self.frequency);
            if r >= chance {
                continue;
            }
            let quake = quake_of(self.seed, region, w);
            self.warn_quake(ground, around, quake, world_days, day_seconds, out);
        }
    }

    /// **A slide warned at a crown, now**, whatever the dice would say: the
    /// torn turf and the pebbles, and the slide after its two hours. For the
    /// scenarios, which cannot wait out a wet week for one -- the same door
    /// `/quake` is for the quakes. `None` if there is no slope there.
    pub fn warn_slide_at(&mut self, ground: &Ground<'_>, edge: Cell, toward: (i32, i32), world_days: f32) -> Option<Outcome> {
        let measured = measure(ground, edge, toward)?;
        let found = Found { edge, toward, block: measured.block, risk: 1.0 };
        let mut out = Outcome::default();
        let torn = tear(ground.world, &found, &mut out.changes);
        let pending = Pending {
            kind: Kind::Landslide,
            at: edge,
            due: world_days + SLIDE_LEAD_DAYS,
            block: measured.block,
            toward,
            rolled: 0.0,
            magnitude: 0.0,
            seconds: 0.0,
            cracks: false,
            spring: false,
            torn,
        };
        out.told.push(warning(&pending, world_days, 0.0));
        self.pending.push(pending);
        self.dirty = true;
        Some(out)
    }

    /// Brings every standing warning to its end now. For the scenarios, on
    /// `Server::advance_growth`'s argument: two hours of the world's clock is
    /// not a thing a test waits for -- and the warning has already been told,
    /// which is the property the test is there to see.
    pub fn hurry(&mut self, world_days: f32) {
        for p in &mut self.pending {
            p.due = p.due.min(world_days);
        }
    }

    /// A quake at a column, now: the rumble, and the shaking after it. What
    /// `/quake` calls, and what the dice call.
    #[allow(clippy::too_many_arguments)]
    pub fn start_quake(
        &mut self,
        ground: &Ground<'_>,
        around: &[Cell],
        epicentre: (i32, i32),
        magnitude: f32,
        world_days: f32,
        day_seconds: f32,
    ) -> Outcome {
        let mut out = Outcome::default();
        let magnitude = if magnitude.is_finite() { magnitude.clamp(0.1, 1.0) } else { 0.6 };
        let at = |n: i64| roll(self.seed, SALT_DETAIL, i64::from(epicentre.0), i64::from(epicentre.1) + n, window(world_days));
        let quake = rules::Quake {
            epicentre,
            magnitude,
            seconds: rules::quake_seconds(magnitude),
            // **A strong quake asked for by name always cracks the ground**:
            // an operator, or a scenario, shaking the world to see what a
            // quake does wants to see all of it. The dice's quakes keep the
            // dice's odds (`quake_of`).
            cracks: magnitude >= 0.75 || at(1) < 0.25 + 0.5 * magnitude,
            spring: at(2) < 0.3,
        };
        self.warn_quake(ground, around, quake, world_days, day_seconds, &mut out);
        out
    }

    fn warn_quake(&mut self, ground: &Ground<'_>, around: &[Cell], quake: rules::Quake, world_days: f32, day_seconds: f32, out: &mut Outcome) {
        let (ex, ez) = quake.epicentre;
        // Felt by somebody, or it is a quake under an empty continent and
        // the world beyond the players waits.
        let felt_by_anyone = around.iter().any(|&(x, _, z)| {
            felt(quake.magnitude, (((x - ex) as f32).powi(2) + ((z - ez) as f32).powi(2)).sqrt()) > 0.0
        });
        if !felt_by_anyone {
            return;
        }
        let y = top_of(ground.world, ex, ez, (ground.height)(ex, ez) + TOP_ABOVE, (ground.height)(ex, ez) - TOP_BELOW)
            .map_or_else(|| (ground.height)(ex, ez), |(y, _)| y);
        let day_seconds = if day_seconds > 0.0 { day_seconds } else { 1800.0 };
        let pending = Pending {
            kind: Kind::Quake,
            at: (ex, y, ez),
            due: world_days + QUAKE_LEAD_SECONDS / day_seconds,
            block: primitive_shared::types::BLOCK_STONE,
            toward: (0, 0),
            rolled: 0.0,
            magnitude: quake.magnitude,
            seconds: quake.seconds,
            cracks: quake.cracks,
            spring: quake.spring,
            torn: Vec::new(),
        };
        out.told.push(Told {
            kind: Kind::Quake,
            stage: Stage::Warning,
            at: centre_of(pending.at),
            strength: quake.magnitude,
            seconds: QUAKE_LEAD_SECONDS,
            block: pending.block,
        });
        self.pending.push(pending);
    }

    /// The shaking, and what it shakes loose.
    ///
    /// **Everything it does is the world's own**: rock at the edge of a
    /// natural cliff, a crack through untouched ground, water let out of a
    /// natural hollow -- and a slope or a roof that was *already* warning.
    /// That last is the one way a quake reaches what a player made, and it
    /// reaches it only through a warning that was already standing: the
    /// pebbles were falling before the ground shook.
    fn fire_quake(&mut self, ground: &Ground<'_>, falling: &mut FallingBlocks, quake: &Pending, world_days: f32, out: &mut Outcome) {
        out.told.push(Told {
            kind: Kind::Quake,
            stage: Stage::Event,
            at: centre_of(quake.at),
            strength: quake.magnitude,
            seconds: quake.seconds,
            block: quake.block,
        });
        let reach = quake_reach(quake.magnitude);
        let (ex, _, ez) = quake.at;
        let w = window(world_days);
        let dice = |n: i64| roll(self.seed, SALT_DETAIL, i64::from(ex) + n * 131, i64::from(ez), w);

        // Rock off the cliffs: looked for along sixteen spokes out from the
        // centre, a step of two at a time and a cell either side of each
        // step, the first rock at each place that will go.
        //
        // **Spokes and not random columns**, which was the first way and
        // found nothing: a cliff edge is a line one cell wide, and a column
        // drawn anywhere in a disc a hundred blocks across lands on it about
        // one time in a hundred. A spoke crosses every line it meets.
        let rocks = 4 + (12.0 * quake.magnitude) as usize;
        let mut fallen = 0;
        let turn = dice(0) * std::f32::consts::TAU;
        'spokes: for spoke in 0..16 {
            let angle = turn + spoke as f32 * std::f32::consts::TAU / 16.0;
            let (dx, dz) = (angle.cos(), angle.sin());
            for step in (0..=reach).step_by(2) {
                if fallen >= rocks {
                    break 'spokes;
                }
                let x = ex + (dx * step as f32).round() as i32;
                let z = ez + (dz * step as f32).round() as i32;
                for (ox, oz) in [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1)] {
                    let changes = rockfall(ground, falling, x + ox, z + oz);
                    if !changes.is_empty() {
                        fallen += 1;
                        out.changes.extend(changes);
                        break;
                    }
                }
            }
        }

        if quake.cracks {
            let angle = dice(-1) * std::f32::consts::TAU;
            let length = 5 + (10.0 * quake.magnitude) as i32;
            crack(ground, (ex, ez), (angle.cos(), angle.sin()), length, &mut out.changes);
        }
        if quake.spring {
            spring(ground, (ex, ez), &mut out.changes);
        }

        // What was already warning near it goes now.
        for pending in &mut self.pending {
            if pending.kind != Kind::Quake && near(pending.at, quake.at, reach) {
                pending.due = pending.due.min(world_days);
            }
        }
    }

    // ---- saving ----

    fn save_path(dir: &Path) -> PathBuf {
        dir.join("upheaval.txt")
    }

    /// Writes the soak, the hour last rolled, the warnings standing and the
    /// roofs watched -- as text, a line each, for the reason `clock.txt` is
    /// text: an operator reading why a hillside went has a file to read.
    pub fn save(&mut self, dir: &Path) -> std::io::Result<usize> {
        std::fs::create_dir_all(dir)?;
        let mut text = String::new();
        text.push_str(&format!("soak {}\n", self.soak));
        if let Some(chosen) = self.chosen {
            text.push_str(&format!("frequency {} over {}\n", chosen.name(), self.configured.name()));
        }
        if let Some(w) = self.last_window {
            text.push_str(&format!("window {w}\n"));
        }
        for p in &self.pending {
            let torn: Vec<String> = p.torn.iter().map(|c| format!("{},{},{}", c.0, c.1, c.2)).collect();
            text.push_str(&format!(
                "pending {} {} {} {} {} {} {} {} {} {} {} {} {} {} {}\n",
                p.kind.name(),
                p.at.0,
                p.at.1,
                p.at.2,
                p.due,
                p.block,
                p.toward.0,
                p.toward.1,
                p.rolled,
                p.magnitude,
                p.seconds,
                u8::from(p.cracks),
                u8::from(p.spring),
                torn.len(),
                torn.join(";"),
            ));
        }
        let mut roofs: Vec<&Cell> = self.strained.iter().collect();
        roofs.sort_unstable();
        for c in roofs {
            text.push_str(&format!("strained {} {} {}\n", c.0, c.1, c.2));
        }
        let path = Self::save_path(dir);
        let tmp = path.with_extension("txt.tmp");
        std::fs::write(&tmp, text)?;
        std::fs::rename(&tmp, &path)?;
        self.dirty = false;
        Ok(self.pending.len() + self.strained.len())
    }

    /// Reads them back. A missing or unreadable file is a dry ground with
    /// nothing warning -- which costs a player at most a warning they would
    /// have seen again within the hour.
    pub fn load(&mut self, dir: &Path) -> std::io::Result<usize> {
        let text = match std::fs::read_to_string(Self::save_path(dir)) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(0),
            Err(e) => return Err(e),
        };
        for line in text.lines() {
            let parts: Vec<&str> = line.split_whitespace().collect();
            match parts.as_slice() {
                ["soak", value] => self.soak = value.parse::<f32>().ok().filter(|s| s.is_finite()).unwrap_or(0.0).clamp(0.0, 1.0),
                ["window", value] => self.last_window = value.parse().ok(),
                // **An operator's `/events` outlives a restart -- until the
                // world's own setting is changed.** The choice is saved with
                // the setting it was made over; a world whose setting still
                // says that keeps the operator's choice, and one whose setting
                // has since been changed (the form, `settings.toml`) takes the
                // new setting, because that change is the later word. Without
                // the second half, a world set to "off" after an operator once
                // typed `/events lifelike` went on moving for ever and nothing
                // said why.
                ["frequency", name, "over", was] => {
                    if let (Some(f), Some(was)) = (Frequency::parse(name), Frequency::parse(was)) {
                        if was == self.configured {
                            self.frequency = f;
                            self.chosen = Some(f);
                        }
                    }
                }
                ["strained", x, y, z] => {
                    if let (Ok(x), Ok(y), Ok(z)) = (x.parse(), y.parse(), z.parse()) {
                        self.strained.insert((x, y, z));
                    }
                }
                ["pending", rest @ ..] if rest.len() >= 14 => {
                    if let Some(p) = parse_pending(rest) {
                        self.pending.push(p);
                    }
                }
                _ => {}
            }
        }
        Ok(self.pending.len() + self.strained.len())
    }
}

fn parse_pending(parts: &[&str]) -> Option<Pending> {
    let kind = match parts[0] {
        "landslide" => Kind::Landslide,
        "cave-in" => Kind::CaveIn,
        "quake" => Kind::Quake,
        _ => return None,
    };
    let int = |i: usize| parts.get(i)?.parse::<i32>().ok();
    let float = |i: usize| parts.get(i)?.parse::<f32>().ok().filter(|v| v.is_finite());
    let torn = parts
        .get(14)
        .map(|list| {
            list.split(';')
                .filter_map(|c| {
                    let v: Vec<i32> = c.split(',').filter_map(|n| n.parse().ok()).collect();
                    (v.len() == 3).then(|| (v[0], v[1], v[2]))
                })
                .collect()
        })
        .unwrap_or_default();
    Some(Pending {
        kind,
        at: (int(1)?, int(2)?, int(3)?),
        due: float(4)?,
        block: parts[5].parse().ok()?,
        toward: (int(6)?, int(7)?),
        rolled: float(8)?,
        magnitude: float(9)?,
        seconds: float(10)?,
        cracks: parts[11] == "1",
        spring: parts[12] == "1",
        torn,
    })
}

/// What a warning tells, as it stands now.
fn warning(p: &Pending, world_days: f32, day_seconds: f32) -> Told {
    let left_seconds = if day_seconds > 0.0 { ((p.due - world_days) * day_seconds).max(0.0) } else { 0.0 };
    Told {
        kind: p.kind,
        stage: Stage::Warning,
        at: centre_of(p.at),
        strength: if p.kind == Kind::Quake { p.magnitude } else { 1.0 },
        seconds: if p.kind == Kind::Quake { left_seconds } else { 0.0 },
        block: p.block,
    }
}

/// What one listener feels of something told, or `None` if they are out of
/// its reach. A quake is felt by distance (`upheaval::felt`); a slope's or a
/// roof's noise is heard within its reach at full strength, and fades only
/// in how loud the client plays it.
pub fn for_listener(told: &Told, listener: (f32, f32, f32)) -> Option<Told> {
    let (dx, dy, dz) = (listener.0 - told.at.0, listener.1 - told.at.1, listener.2 - told.at.2);
    let flat = (dx * dx + dz * dz).sqrt();
    match told.kind {
        Kind::Quake => {
            let strength = felt(told.strength, flat);
            (strength > 0.0).then_some(Told { strength, ..*told })
        }
        kind => ((flat * flat + dy * dy).sqrt() <= kind.heard_within()).then_some(*told),
    }
}

fn centre_of(c: Cell) -> (f32, f32, f32) {
    (c.0 as f32 + 0.5, c.1 as f32 + 0.5, c.2 as f32 + 0.5)
}

fn near(a: Cell, b: Cell, within: i32) -> bool {
    (a.0 - b.0).abs() <= within && (a.1 - b.1).abs() <= within && (a.2 - b.2).abs() <= within
}

/// The loaded chunks within `view_chunks` of anybody, in a fixed order.
///
/// **Named in the world's range on a planet** (`primitive_shared::wrap`): a
/// player by the date line reaches chunks a lap past it, and a chunk rolled
/// under that number is rolled again under its own by a player on the far
/// side -- one slope with two dice -- and is not in the cache under either.
fn chunks_round(around: &[Cell], view_chunks: i32, wrap: primitive_shared::wrap::Wrap) -> Vec<(i32, i32)> {
    let reach = view_chunks.max(1);
    let mut chunks: Vec<(i32, i32)> = Vec::new();
    for &(x, _, z) in around {
        let (cx, cz) = (x.div_euclid(CHUNK_SIZE_X as i32), z.div_euclid(CHUNK_SIZE_Z as i32));
        for dx in -reach..=reach {
            for dz in -reach..=reach {
                chunks.push((wrap.wrap_chunk(cx + dx), cz + dz));
            }
        }
    }
    chunks.sort_unstable();
    chunks.dedup();
    chunks
}

/// The ground a slide carries: earth, turf, clay, sand and gravel, whoever
/// put them there. See the shared module's note on buildings.
fn slides(block: BlockId) -> bool {
    matches!(
        primitive_shared::ground::as_common(block_kind(block)),
        BLOCK_GRASS
            | BLOCK_DIRT
            | BLOCK_DRY_TURF
            | BLOCK_CRACKED_TURF
            | BLOCK_CRACKED_EARTH
            | BLOCK_CLAY
            | BLOCK_SAND
            | BLOCK_GRAVEL
            | BLOCK_SANDY_SOIL
            | BLOCK_MUD
    )
}

/// What a cell of slope lands as: turf comes down as earth -- a sod is a
/// skin, and a skin does not survive the fall -- and the rest as itself.
fn as_spoil(block: BlockId) -> BlockId {
    match block_kind(block) {
        BLOCK_GRASS | BLOCK_DRY_TURF | BLOCK_CRACKED_TURF | BLOCK_CRACKED_EARTH => BLOCK_DIRT,
        _ => primitive_shared::dig::whole(block),
    }
}

/// Is this ground: the earth and rock a top is made of, as against a
/// tree, a plant or a thing somebody put there.
fn is_ground(block: BlockId) -> bool {
    slides(block) || matches!(material_looseness(block), Some(Looseness::Firm))
}

/// What a walk down a column passes through on its way to the ground: air,
/// what a body walks through, and a tree.
fn passes(block: BlockId) -> bool {
    !is_collidable(block)
        || is_leafy(block)
        || is_cross(block)
        || is_flat(block)
        || primitive_shared::wood::is_log(block)
        || is_branch(block)
}

/// The top of the ground in a column, between two heights: `None` if a
/// thing somebody put there stands over it (a floor, a wall, a roof), if
/// water is over it, or if any of it is not loaded.
fn top_of(world: &dyn BlockWorld, x: i32, z: i32, from: i32, to: i32) -> Option<(i32, BlockId)> {
    let from = from.min(CHUNK_SIZE_Y as i32 - 1);
    let to = to.max(1);
    for y in (to..=from).rev() {
        let block = world.block(x, y, z)?;
        if is_liquid(block) {
            return None;
        }
        if is_ground(block) {
            return Some((y, block));
        }
        if !passes(block) {
            return None;
        }
    }
    None
}

/// Is something a player put up standing on this cell -- anything solid
/// that is not ground, a plant or a tree?
fn built_over(world: &dyn BlockWorld, at: Cell) -> bool {
    world.block(at.0, at.1, at.2).is_some_and(|b| is_collidable(b) && !passes(b) && !is_ground(b))
}

/// A slope found, and how bad it is.
struct Found {
    /// The edge of the crown: the last cell of ground before the face.
    edge: Cell,
    toward: (i32, i32),
    block: BlockId,
    risk: f32,
}

/// A measured slope at a crown, falling away `toward`.
struct Measured {
    slope: Slope,
    block: BlockId,
}

const SIDES: [(i32, i32); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];

/// What the slope at this edge, falling away this way, is -- or `None` if
/// it is no slope: not loose at the top, built over, not open in front.
fn measure(ground: &Ground<'_>, edge: Cell, toward: (i32, i32)) -> Option<Measured> {
    let world = ground.world;
    let (x, y, z) = edge;
    let block = world.block(x, y, z)?;
    if !slides(block) || built_over(world, (x, y + 1, z)) {
        return None;
    }
    let (dx, dz) = toward;
    // The cell in front at the crown's height has to be open, or there is
    // nowhere for the earth to go.
    if !world.block(x + dx, y, z + dz).is_some_and(|b| !is_collidable(b)) {
        return None;
    }
    let near_top = |step: i32| top_of(world, x + dx * step, z + dz * step, y, y - 16).map(|(t, _)| t);
    let below = near_top(1).into_iter().chain(near_top(2)).min()?;
    let drop = y - below;
    // No slope, and the expensive half -- the roots and the stones, eighty
    // cells round the crown -- is not paid for one.
    if drop < rules::SLIDE_MIN_DROP {
        return None;
    }
    let mut loose = 0;
    let (ax, az) = (dz, dx);
    for along in 0..SLIDE_ALONG {
        for across in -SLIDE_ACROSS..=SLIDE_ACROSS {
            let (cx, cz) = (x - dx * along + ax * across, z - dz * along + az * across);
            for depth in 0..SLIDE_DEEP {
                if world.block(cx, y - depth, cz).is_some_and(slides) {
                    loose += 1;
                }
            }
        }
    }
    let mut roots = 0;
    let mut anchors = 0;
    for ox in -ROOT_REACH..=ROOT_REACH {
        for oz in -ROOT_REACH..=ROOT_REACH {
            // Trunks standing on the slope: a tree's foot is at the ground
            // or a step above it.
            for oy in 1..=3 {
                if world.block(x + ox, y + oy, z + oz).is_some_and(|b| primitive_shared::wood::is_log(b) || is_branch(b)) {
                    roots += 1;
                    break;
                }
            }
            // What is set into the crown: stone, a post, a pile.
            for oy in -1..=0 {
                if world.block(x + ox, y + oy, z + oz).is_some_and(anchors_earth) {
                    anchors += 1;
                }
            }
        }
    }
    Some(Measured { slope: Slope { drop, loose, roots, anchors }, block })
}

/// Does this, set into a slope, hold the earth round it? Rock and a
/// player's stone or brick, a log driven in, a stake, a pit prop.
fn anchors_earth(block: BlockId) -> bool {
    matches!(material_looseness(block), Some(Looseness::Firm | Looseness::Built))
        || primitive_shared::wood::is_log(block)
        || is_prop(block)
        || block_kind(block) == BLOCK_STAKE
}

/// The worst slope in a chunk.
fn worst_slope(ground: &Ground<'_>, cx: i32, cz: i32, soak: f32) -> Option<Found> {
    let mut best: Option<Found> = None;
    for lx in 0..CHUNK_SIZE_X as i32 {
        for lz in 0..CHUNK_SIZE_Z as i32 {
            let (x, z) = (cx * CHUNK_SIZE_X as i32 + lx, cz * CHUNK_SIZE_Z as i32 + lz);
            let hint = (ground.height)(x, z);
            let Some((y, block)) = top_of(ground.world, x, z, hint + TOP_ABOVE, hint - TOP_BELOW) else {
                continue;
            };
            if !slides(block) {
                continue;
            }
            for toward in SIDES {
                let Some(measured) = measure(ground, (x, y, z), toward) else {
                    continue;
                };
                let risk = slide_risk(&measured.slope, soak);
                if risk > best.as_ref().map_or(0.0, |b| b.risk) {
                    best = Some(Found { edge: (x, y, z), toward, block: measured.block, risk });
                }
            }
        }
    }
    best
}

/// Tears the turf along the crown -- the warning written into the ground --
/// and says which cells it tore.
fn tear(world: &dyn BlockWorld, found: &Found, changes: &mut Vec<BlockChange>) -> Vec<Cell> {
    let mut torn = Vec::new();
    let (dx, dz) = found.toward;
    let (ax, az) = (dz, dx);
    for across in -SLIDE_ACROSS..=SLIDE_ACROSS {
        // The crack runs along the back of what will go, where a real one
        // opens: the far side of the crown from the edge.
        let (x, z) = (found.edge.0 - dx * (SLIDE_ALONG - 1) + ax * across, found.edge.2 - dz * (SLIDE_ALONG - 1) + az * across);
        for y in (found.edge.1 - 2..=found.edge.1 + 2).rev() {
            let Some(block) = world.block(x, y, z) else { break };
            if block == BLOCK_GRASS {
                world.set(x, y, z, BLOCK_CRACKED_TURF);
                changes.push(BlockChange { global_x: x, global_y: y, global_z: z, block_id: BLOCK_CRACKED_TURF });
                torn.push((x, y, z));
                break;
            }
            if is_ground(block) {
                break;
            }
        }
    }
    torn
}

/// Knits torn turf back into turf, where it is still torn.
fn heal(world: &dyn BlockWorld, torn: &[Cell], changes: &mut Vec<BlockChange>) {
    for &(x, y, z) in torn {
        if world.block(x, y, z) == Some(BLOCK_CRACKED_TURF) {
            world.set(x, y, z, BLOCK_GRASS);
            changes.push(BlockChange { global_x: x, global_y: y, global_z: z, block_id: BLOCK_GRASS });
        }
    }
}

/// The most strained roof in a chunk of the world's own caverns: a walk
/// down every column, every ceiling it passes asked how hard it works.
/// Only on a roll, and the walk stops at the first roof strained as hard as
/// a roof can be.
fn worst_roof(ground: &Ground<'_>, cx: i32, cz: i32) -> Option<(Cell, u8)> {
    let mut best: Option<(Cell, u8)> = None;
    for lx in 0..CHUNK_SIZE_X as i32 {
        for lz in 0..CHUNK_SIZE_Z as i32 {
            let (x, z) = (cx * CHUNK_SIZE_X as i32 + lx, cz * CHUNK_SIZE_Z as i32 + lz);
            let from = ((ground.height)(x, z) + TOP_ABOVE).min(CHUNK_SIZE_Y as i32 - 2);
            // Unloaded ends the column's walk, not the chunk's.
            let Some(mut above) = ground.world.block(x, from + 1, z) else {
                continue;
            };
            for y in (2..=from).rev() {
                let Some(here) = ground.world.block(x, y, z) else {
                    break;
                };
                if here == BLOCK_AIR && material_looseness(above).is_some() && !(ground.edited)(x, y + 1, z) {
                    if let Some(strain) = roof_strain_at(ground.world, x, y + 1, z) {
                        if best.is_none_or(|(_, s)| strain > s) {
                            best = Some(((x, y + 1, z), strain));
                            if strain >= 2 {
                                return best;
                            }
                        }
                    }
                }
                above = here;
            }
        }
    }
    best
}

/// Lets a sagging roof go, if it is still sagging.
fn fire_cave(world: &dyn BlockWorld, falling: &mut FallingBlocks, pending: &Pending, strained: &mut HashSet<Cell>, out: &mut Outcome) {
    strained.remove(&pending.at);
    // **A prop set during the warning holds it**: the strain is asked again,
    // and a roof with a post under it, or a span a pillar has cut short, is
    // a roof that has stopped creaking.
    if roof_strain_at(world, pending.at.0, pending.at.1, pending.at.2).is_none() {
        return;
    }
    let changes = falling.let_go_roof(world, pending.at);
    if changes.is_empty() {
        return;
    }
    out.changes.extend(changes);
    out.told.push(Told {
        kind: Kind::CaveIn,
        stage: Stage::Event,
        at: centre_of(pending.at),
        strength: 1.0,
        seconds: 1.0,
        block: pending.block,
    });
}

/// How rugged a region is, 0..1: the relief of the generator's own surface
/// over a five-by-five grid of it. Ninety-six blocks of relief is a range.
fn ruggedness(ground: &Ground<'_>, region: (i32, i32)) -> f32 {
    let step = QUAKE_REGION / 4;
    let mut low = i32::MAX;
    let mut high = i32::MIN;
    for i in 0..=4 {
        for j in 0..=4 {
            let h = (ground.height)(region.0 * QUAKE_REGION + i * step, region.1 * QUAKE_REGION + j * step);
            low = low.min(h);
            high = high.max(h);
        }
    }
    ((high - low) as f32 / 96.0).clamp(0.1, 1.0)
}

/// A rock off the edge of a natural cliff at this column, if there is one:
/// rock on top, nothing of anybody's in the column or on it, and a drop of
/// three in front of it.
fn rockfall(ground: &Ground<'_>, falling: &mut FallingBlocks, x: i32, z: i32) -> Vec<BlockChange> {
    let hint = (ground.height)(x, z);
    let Some((y, block)) = top_of(ground.world, x, z, hint + TOP_ABOVE, hint - TOP_BELOW) else {
        return Vec::new();
    };
    if material_looseness(block) != Some(Looseness::Firm) || (ground.edited)(x, y, z) || built_over(ground.world, (x, y + 1, z)) {
        return Vec::new();
    }
    for (dx, dz) in SIDES {
        if !ground.world.block(x + dx, y, z + dz).is_some_and(|b| !is_collidable(b)) {
            continue;
        }
        let Some((below, _)) = top_of(ground.world, x + dx, z + dz, y, y - 16) else {
            continue;
        };
        if y - below < 3 {
            continue;
        }
        return falling.throw_over(ground.world, (x, y, z), (x + dx, z + dz), primitive_shared::dig::whole(block));
    }
    Vec::new()
}

/// A crack across the world's own ground: a line from the epicentre, each
/// column along it opened two to four deep -- and stopped short of anything
/// anybody built, so it never runs under a wall.
///
/// **What it stops at is what is there, not whether anything was ever
/// written.** It asked `World::is_edited`, and an edit is not a player: the
/// crack's own cells became edits the moment it opened them, so the next
/// quake's crack stopped dead at the first one and the ground round every
/// epicentre was protected for the life of the world -- and a drought
/// yellowing the turf, a snowfall laying its cover and a tuft drying are
/// edits too, so after one summer nearly every meadow read as somebody's.
/// It asks [`somebodys`] of the cells round each step instead: a floor, a
/// wall, a field, a cobbled path, rock a player laid stop it; the world's
/// own earth, turf, plants, trees and water do not, whoever last wrote them.
fn crack(ground: &Ground<'_>, from: (i32, i32), direction: (f32, f32), length: i32, changes: &mut Vec<BlockChange>) {
    for step in 0..length {
        let x = from.0 + (direction.0 * step as f32).round() as i32;
        let z = from.1 + (direction.1 * step as f32).round() as i32;
        let hint = (ground.height)(x, z);
        let Some((y, _)) = top_of(ground.world, x, z, hint + TOP_ABOVE, hint - TOP_BELOW) else {
            break;
        };
        let depth = 2 + (step % 3).min(2);
        let touched = (-1..=1).any(|ox| {
            (-1..=1).any(|oz| (y - depth..=y + 2).any(|cy| somebodys(ground, (x + ox, cy, z + oz))))
        });
        if touched {
            break;
        }
        for cy in (y - depth + 1..=y).rev() {
            let Some(block) = ground.world.block(x, cy, z) else { break };
            if !is_ground(block) {
                break;
            }
            ground.world.set(x, cy, z, BLOCK_AIR);
            changes.push(BlockChange { global_x: x, global_y: cy, global_z: z, block_id: BLOCK_AIR });
        }
        // The turf either side of the crack is split too.
        for (sx, sz) in [(-direction.1.round() as i32, direction.0.round() as i32), (direction.1.round() as i32, -direction.0.round() as i32)] {
            if (sx, sz) == (0, 0) {
                continue;
            }
            if ground.world.block(x + sx, y, z + sz) == Some(BLOCK_GRASS) {
                ground.world.set(x + sx, y, z + sz, BLOCK_CRACKED_TURF);
                changes.push(BlockChange { global_x: x + sx, global_y: y, global_z: z + sz, block_id: BLOCK_CRACKED_TURF });
            }
        }
    }
}

/// Is this something a player put there, as far as a quake is concerned?
///
/// Anything solid that is not the world's own ground, a plant, a tree or a
/// leaf -- a floor, a wall, a step, a chest, a field's tilled earth -- and,
/// of the ground, the cobble a path is laid in and the timber and brick the
/// collapse calls built. Earth, turf, sand, gravel, clay and rock are the
/// world's, whoever last dug or yellowed them: a player who piled earth
/// piled the world's earth, and a slide would carry it the same.
fn made_by_hand(block: BlockId) -> bool {
    if !is_collidable(block) || passes(block) || slides(block) {
        return false;
    }
    match material_looseness(block) {
        Some(Looseness::Firm) => {
            primitive_shared::ground::as_common(block_kind(block)) == primitive_shared::types::BLOCK_COBBLESTONE
        }
        _ => true,
    }
}

/// Is this cell somebody's, as far as a quake is concerned: a thing made by
/// hand ([`made_by_hand`]), or rock somebody put there -- which an edit says,
/// because nothing but a hand ever writes a cell of rock (`Ground::edited`).
/// Unloaded counts as somebody's, the direction every refusal here goes.
fn somebodys(ground: &Ground<'_>, (x, y, z): Cell) -> bool {
    match ground.world.block(x, y, z) {
        None => true,
        Some(block) => {
            made_by_hand(block) || (material_looseness(block) == Some(Looseness::Firm) && (ground.edited)(x, y, z))
        }
    }
}

/// Water out of the ground: the lowest natural hollow near the epicentre
/// gets the water a crack let up -- a cell and a half of it, which the flow
/// spreads over the hollow's floor.
///
/// **Finite, like all water here**: a quake does not make a spring that
/// runs for ever, which would be the endless source the water rules took
/// out. It lets out what was in the rock, once, and the pond it makes dries
/// or drains like any other.
fn spring(ground: &Ground<'_>, near: (i32, i32), changes: &mut Vec<BlockChange>) {
    let mut lowest: Option<(i32, i32, i32)> = None;
    for ox in (-12..=12).step_by(3) {
        for oz in (-12..=12).step_by(3) {
            let (x, z) = (near.0 + ox, near.1 + oz);
            let hint = (ground.height)(x, z);
            let Some((y, _)) = top_of(ground.world, x, z, hint + TOP_ABOVE, hint - TOP_BELOW) else {
                continue;
            };
            // The world's own ground, for the crack's reason: asked what it
            // is, not whether anything ever wrote it -- a drought's yellowed
            // turf is a hollow as much as a green one is.
            if somebodys(ground, (x, y, z)) || !ground.world.block(x, y + 1, z).is_some_and(|b| b == BLOCK_AIR)
            {
                continue;
            }
            let hollow = SIDES.iter().all(|&(dx, dz)| {
                top_of(ground.world, x + dx, z + dz, y + 4, y - 4).is_some_and(|(t, _)| t >= y)
            });
            if hollow && lowest.is_none_or(|(_, ly, _)| y < ly) {
                lowest = Some((x, y, z));
            }
        }
    }
    let Some((x, y, z)) = lowest else { return };
    let full = primitive_shared::fluid::with_depth(primitive_shared::fluid::SOURCE_DEPTH);
    ground.world.set(x, y + 1, z, full);
    changes.push(BlockChange { global_x: x, global_y: y + 1, global_z: z, block_id: full });
    let half = primitive_shared::fluid::with_depth(primitive_shared::fluid::SOURCE_DEPTH / 2);
    for (dx, dz) in SIDES {
        if ground.world.block(x + dx, y + 1, z + dz) == Some(BLOCK_AIR)
            && top_of(ground.world, x + dx, z + dz, y + 1, y - 2).is_some_and(|(t, _)| t == y)
        {
            ground.world.set(x + dx, y + 1, z + dz, half);
            changes.push(BlockChange { global_x: x + dx, global_y: y + 1, global_z: z + dz, block_id: half });
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logic::falling::tests::TestWorld;
    use primitive_shared::types::{BLOCK_LOG, BLOCK_PROP, BLOCK_STONE};

    const SEED: u32 = 20261001;
    const DAY: f32 = 1800.0;

    fn flat(_: i32, _: i32) -> i32 {
        20
    }
    fn untouched(_: i32, _: i32, _: i32) -> bool {
        false
    }

    /// A steep bare hillside: turf over dirt, a crown at y 20 for x <= 0,
    /// falling away to y 12 for x >= 1, stone under everything.
    fn hillside() -> TestWorld {
        let world = TestWorld::default();
        for x in -12..=12 {
            for z in -12..=12 {
                let top = if x <= 0 { 20 } else { 12 };
                for y in 0..=top {
                    let block = if y == top {
                        BLOCK_GRASS
                    } else if y + 4 >= top {
                        BLOCK_DIRT
                    } else {
                        BLOCK_STONE
                    };
                    world.put(x, y, z, block);
                }
            }
        }
        world
    }

    fn ground(world: &TestWorld) -> Ground<'_> {
        Ground { world, height: &flat, edited: &untouched }
    }

    /// Runs the ground forward an hour at a time for `hours`, looking every
    /// second of the last few of each, and collects every message told.
    fn run(upheaval: &mut Upheaval, world: &TestWorld, from_day: f32, hours: usize) -> (Vec<(f32, Told)>, Vec<BlockChange>) {
        let mut falling = FallingBlocks::new();
        let mut told = Vec::new();
        let mut changes = Vec::new();
        let g = ground(world);
        let around = [(0, 20, 0)];
        for hour in 0..hours {
            for tick in 0..4 {
                let day = from_day + hour as f32 / 24.0 + tick as f32 / 96.0;
                upheaval.set_soak(1.0);
                let out = upheaval.pass(&g, &mut falling, &around, 1, day, Weather::Storm, DAY, 0.1);
                told.extend(out.told.into_iter().map(|t| (day, t)));
                changes.extend(out.changes);
                changes.extend(falling.ground_all(world));
            }
        }
        (told, changes)
    }

    #[test]
    fn a_soaked_bare_slope_slides_and_the_earth_lands_below() {
        let world = hillside();
        let mut upheaval = Upheaval::new(SEED, Frequency::Lifelike);
        let (told, _) = run(&mut upheaval, &world, 20.0, 24 * 40);
        let slides = told.iter().filter(|(_, t)| t.kind == Kind::Landslide && t.stage == Stage::Event).count();
        assert!(slides > 0, "forty soaked days on a bare cliff and it never slid");
        // Something lies on the low ground in front of the cliff that was
        // not there: the spoil.
        let landed = (-12..=12).any(|z| (1..=3).any(|x| world.get(x, 13, z) == BLOCK_DIRT));
        assert!(landed, "the slope went and nothing landed below it");
    }

    #[test]
    fn the_warning_always_comes_before_the_slide() {
        let world = hillside();
        let mut upheaval = Upheaval::new(SEED, Frequency::Lifelike);
        let (told, _) = run(&mut upheaval, &world, 20.0, 24 * 40);
        let mut events = 0;
        for (day, event) in told.iter().filter(|(_, t)| t.stage == Stage::Event) {
            events += 1;
            let lead = match event.kind {
                Kind::Landslide => SLIDE_LEAD_DAYS,
                Kind::CaveIn => CAVE_LEAD_DAYS,
                Kind::Quake => QUAKE_LEAD_SECONDS / DAY,
            };
            let warned = told.iter().any(|(warned_at, w)| {
                w.stage == Stage::Warning
                    && w.kind == event.kind
                    && (w.at.0 - event.at.0).abs() < 0.01
                    && (w.at.2 - event.at.2).abs() < 0.01
                    && day - warned_at >= lead * 0.75
            });
            assert!(warned, "{:?} at {:?} on day {day} came with no warning before it", event.kind, event.at);
        }
        assert!(events > 0, "nothing happened to check");
    }

    #[test]
    fn trees_on_the_slope_mean_fewer_slides_from_the_same_dice() {
        let count = |wooded: bool| {
            let world = hillside();
            if wooded {
                for z in (-12..=12).step_by(3) {
                    for x in [-3, -1] {
                        for y in 21..=24 {
                            world.put(x, y, z, BLOCK_LOG);
                        }
                    }
                }
            }
            let mut upheaval = Upheaval::new(SEED, Frequency::Lifelike);
            let (told, _) = run(&mut upheaval, &world, 20.0, 24 * 60);
            told.iter().filter(|(_, t)| t.kind == Kind::Landslide && t.stage == Stage::Warning).count()
        };
        let (bare, wooded) = (count(false), count(true));
        assert!(bare > 0, "the bare slope never even warned");
        assert!(wooded < bare, "the wooded slope warned {wooded} times, the bare one {bare}");
    }

    #[test]
    fn the_same_seed_and_hours_move_the_same_ground() {
        let first = {
            let world = hillside();
            let mut upheaval = Upheaval::new(SEED, Frequency::Lifelike);
            run(&mut upheaval, &world, 20.0, 24 * 20).0
        };
        let second = {
            let world = hillside();
            let mut upheaval = Upheaval::new(SEED, Frequency::Lifelike);
            run(&mut upheaval, &world, 20.0, 24 * 20).0
        };
        assert_eq!(first, second, "two runs of one world disagreed about what the ground did");
        assert!(!first.is_empty());
    }

    #[test]
    fn a_world_set_to_off_never_moves_or_warns() {
        let world = hillside();
        let mut upheaval = Upheaval::new(SEED, Frequency::Off);
        let (told, changes) = run(&mut upheaval, &world, 20.0, 24 * 40);
        assert!(told.is_empty(), "a world set to off told {told:?}");
        assert!(changes.is_empty());
    }

    /// A hall four wide in stone, dug: floor at y 10, two high, roof at 12.
    fn hall() -> TestWorld {
        let world = TestWorld::default();
        for x in -10..=10 {
            for z in -10..=10 {
                for y in 0..=20 {
                    world.put(x, y, z, BLOCK_STONE);
                }
            }
        }
        for x in 0..4 {
            for z in -6..=6 {
                world.put(x, 10, z, BLOCK_AIR);
                world.put(x, 11, z, BLOCK_AIR);
            }
        }
        world
    }

    fn dig_the_hall(upheaval: &mut Upheaval) {
        for x in 0..4 {
            for z in -6..=6 {
                upheaval.on_block_changed(x, 11, z);
            }
        }
    }

    #[test]
    fn a_hall_at_the_limit_creaks_and_then_its_roof_comes_down() {
        let world = hall();
        let mut upheaval = Upheaval::new(SEED, Frequency::Lifelike);
        dig_the_hall(&mut upheaval);
        let (told, _) = run(&mut upheaval, &world, 20.0, 24 * 30);
        let warned = told.iter().position(|(_, t)| t.kind == Kind::CaveIn && t.stage == Stage::Warning);
        let fell = told.iter().position(|(_, t)| t.kind == Kind::CaveIn && t.stage == Stage::Event);
        let (Some(warned), Some(fell)) = (warned, fell) else {
            panic!("a four-wide hall stood a month without a creak: {told:?}");
        };
        assert!(warned < fell, "the roof fell before the dust came off it");
        let open_roof = (0..4).any(|x| (-6..=6).any(|z| world.get(x, 12, z) == BLOCK_AIR));
        assert!(open_roof, "the roof was said to have fallen and is all there");
    }

    #[test]
    fn props_hold_a_roof_that_is_creaking() {
        let world = hall();
        // A prop down the middle of the hall, every few cells: the span is
        // two either side and nothing is strained.
        for z in -6..=6 {
            world.put(2, 10, z, BLOCK_PROP);
        }
        let mut upheaval = Upheaval::new(SEED, Frequency::Lifelike);
        dig_the_hall(&mut upheaval);
        let (told, _) = run(&mut upheaval, &world, 20.0, 24 * 30);
        assert!(
            !told.iter().any(|(_, t)| t.kind == Kind::CaveIn),
            "a propped hall creaked: {:?}",
            told.iter().find(|(_, t)| t.kind == Kind::CaveIn)
        );
        assert!((0..4).all(|x| (-6..=6).all(|z| world.get(x, 12, z) == BLOCK_STONE)));
    }

    #[test]
    fn a_prop_set_while_the_dust_falls_saves_the_roof() {
        let world = hall();
        let mut upheaval = Upheaval::new(SEED, Frequency::Lifelike);
        dig_the_hall(&mut upheaval);
        let mut falling = FallingBlocks::new();
        let g = ground(&world);
        let around = [(0, 20, 0)];
        // Run until the first creak, then prop the whole hall.
        let mut day = 20.0;
        let mut creaked = false;
        for _ in 0..(24 * 60) {
            let out = upheaval.pass(&g, &mut falling, &around, 1, day, Weather::Clear, DAY, 1.0);
            if out.told.iter().any(|t| t.kind == Kind::CaveIn && t.stage == Stage::Warning) {
                creaked = true;
                break;
            }
            day += 1.0 / 24.0;
        }
        assert!(creaked, "the hall never creaked to be propped");
        for z in -6..=6 {
            world.put(2, 10, z, BLOCK_PROP);
        }
        for _ in 0..8 {
            day += 1.0 / 48.0;
            let out = upheaval.pass(&g, &mut falling, &around, 1, day, Weather::Clear, DAY, 1.0);
            assert!(
                !out.told.iter().any(|t| t.kind == Kind::CaveIn && t.stage == Stage::Event),
                "the roof fell on the props"
            );
        }
        assert!((0..4).all(|x| (-6..=6).all(|z| world.get(x, 12, z) == BLOCK_STONE)));
    }

    #[test]
    fn a_hall_one_short_of_the_limit_never_creaks() {
        let world = hall();
        for z in -6..=6 {
            world.put(3, 10, z, BLOCK_STONE);
            world.put(3, 11, z, BLOCK_STONE);
        }
        let mut upheaval = Upheaval::new(SEED, Frequency::Lifelike);
        dig_the_hall(&mut upheaval);
        let (told, _) = run(&mut upheaval, &world, 20.0, 24 * 60);
        assert!(!told.iter().any(|(_, t)| t.kind == Kind::CaveIn), "a three-wide hall creaked");
    }

    #[test]
    fn a_quake_rumbles_first_and_then_shakes_and_both_are_felt_by_distance() {
        let world = hillside();
        let mut upheaval = Upheaval::new(SEED, Frequency::Rare);
        let g = ground(&world);
        let around = [(0, 20, 0), (60, 12, 0)];
        let start = upheaval.start_quake(&g, &around, (0, 0), 0.8, 20.0, DAY);
        let rumble = start.told.iter().find(|t| t.kind == Kind::Quake).expect("no rumble");
        assert_eq!(rumble.stage, Stage::Warning);
        let mut falling = FallingBlocks::new();
        // Twelve seconds of rumble is this much of a day.
        let early = upheaval.pass(&g, &mut falling, &around, 1, 20.0 + 1.0 / DAY, Weather::Clear, DAY, 1.0);
        assert!(!early.told.iter().any(|t| t.stage == Stage::Event), "it shook before the rumble had run");
        let later = upheaval.pass(&g, &mut falling, &around, 1, 20.0 + 13.0 / DAY, Weather::Clear, DAY, 1.0);
        let shake = later.told.iter().find(|t| t.kind == Kind::Quake && t.stage == Stage::Event).expect("it never shook");
        let near = for_listener(shake, (0.5, 21.0, 0.5)).expect("the near player felt nothing");
        let far = for_listener(shake, (60.5, 13.0, 0.5)).expect("the far player felt nothing");
        assert!(near.strength > far.strength, "felt {} near and {} far", near.strength, far.strength);
        assert!(for_listener(shake, (1000.0, 13.0, 0.0)).is_none(), "a quake was felt a kilometre off");
    }

    #[test]
    fn a_quake_breaks_rock_off_a_natural_cliff_and_not_off_a_wall() {
        // A stone cliff: stone to 20 for x <= 0, to 12 beyond.
        let world = TestWorld::default();
        for x in -40..=40 {
            for z in -40..=40 {
                let top = if x <= 0 { 20 } else { 12 };
                for y in 0..=top {
                    world.put(x, y, z, BLOCK_STONE);
                }
            }
        }
        let g = ground(&world);
        let mut upheaval = Upheaval::new(SEED, Frequency::Rare);
        let around = [(0, 20, 0)];
        upheaval.start_quake(&g, &around, (0, 0), 1.0, 20.0, DAY);
        let mut falling = FallingBlocks::new();
        let out = upheaval.pass(&g, &mut falling, &around, 1, 20.0 + 13.0 / DAY, Weather::Clear, DAY, 1.0);
        let fallen = out.changes.iter().filter(|c| c.block_id == BLOCK_AIR && c.global_x == 0).count();
        assert!(fallen > 0, "a quake by a stone cliff shook nothing off it");

        // The same cliff, every cell of it somebody's: nothing comes off.
        let world = TestWorld::default();
        for x in -40..=40 {
            for z in -40..=40 {
                let top = if x <= 0 { 20 } else { 12 };
                for y in 0..=top {
                    world.put(x, y, z, BLOCK_STONE);
                }
            }
        }
        let everything = |_: i32, _: i32, _: i32| true;
        let g = Ground { world: &world, height: &flat, edited: &everything };
        let mut upheaval = Upheaval::new(SEED, Frequency::Rare);
        upheaval.start_quake(&g, &around, (0, 0), 1.0, 20.0, DAY);
        let out = upheaval.pass(&g, &mut falling, &around, 1, 20.0 + 13.0 / DAY, Weather::Clear, DAY, 1.0);
        assert!(
            out.changes.iter().all(|c| c.global_x != 0 || c.block_id != BLOCK_AIR),
            "a quake broke a built wall: {:?}",
            out.changes
        );
    }

    #[test]
    fn a_second_quakes_crack_runs_on_through_the_first_and_stops_at_a_field() {
        // A meadow of turf over earth.
        let world = TestWorld::default();
        for x in -30..=30 {
            for z in -30..=30 {
                for y in 0..=9 {
                    world.put(x, y, z, BLOCK_DIRT);
                }
                world.put(x, 10, z, BLOCK_GRASS);
            }
        }
        // Every cell anything ever wrote reads as edited, as the server's
        // world does -- which is the whole of what went wrong.
        let written = std::cell::RefCell::new(HashSet::new());
        let edited = |x: i32, y: i32, z: i32| written.borrow().contains(&(x, y, z));
        let height = |_: i32, _: i32| 10;
        let g = Ground { world: &world, height: &height, edited: &edited };
        let mut first = Vec::new();
        crack(&g, (0, -12), (0.0, 1.0), 24, &mut first);
        written.borrow_mut().extend(first.iter().map(|c| (c.global_x, c.global_y, c.global_z)));
        let mut second = Vec::new();
        crack(&g, (-12, 0), (1.0, 0.0), 24, &mut second);
        let across = second.iter().filter(|c| c.block_id == BLOCK_AIR).map(|c| c.global_x).max();
        assert!(across.is_some_and(|x| x > 4), "the second crack stopped at the first: it reached {across:?}");

        // ...and a field in its way stops it short.
        for x in 3..=6 {
            world.put(x, 10, 8, primitive_shared::types::BLOCK_FARMLAND);
        }
        let mut third = Vec::new();
        crack(&g, (-12, 8), (1.0, 0.0), 24, &mut third);
        assert!(
            third.iter().all(|c| c.global_x < 2),
            "the crack ran into a field: {:?}",
            third.iter().map(|c| c.global_x).max()
        );
    }

    #[test]
    fn a_slide_does_not_take_the_ground_from_under_a_building() {
        let world = hillside();
        // A plank floor laid over the whole crown.
        for x in -12..=0 {
            for z in -12..=12 {
                world.put(x, 21, z, primitive_shared::types::BLOCK_PLANKS);
            }
        }
        let mut upheaval = Upheaval::new(SEED, Frequency::Lifelike);
        let (told, _) = run(&mut upheaval, &world, 20.0, 24 * 40);
        assert!(told.iter().all(|(_, t)| t.kind != Kind::Landslide), "earth slid out from under a floor");
    }

    #[test]
    fn warnings_and_watched_roofs_survive_a_restart() {
        let world = hall();
        let mut upheaval = Upheaval::new(SEED, Frequency::Lifelike);
        dig_the_hall(&mut upheaval);
        let mut falling = FallingBlocks::new();
        let g = ground(&world);
        upheaval.pass(&g, &mut falling, &[(0, 20, 0)], 1, 20.0, Weather::Clear, DAY, 1.0);
        upheaval.pending.push(Pending {
            kind: Kind::Landslide,
            at: (1, 2, 3),
            due: 21.5,
            block: BLOCK_DIRT,
            toward: (1, 0),
            rolled: 0.001,
            magnitude: 0.0,
            seconds: 0.0,
            cracks: false,
            spring: false,
            torn: vec![(0, 2, 3), (-1, 2, 3)],
        });
        let dir = std::env::temp_dir().join(format!("primitive-upheaval-{}", std::process::id()));
        upheaval.save(&dir).expect("saved");
        // A world set to "rare", and an operator's `/events lifelike` on it.
        upheaval.configured = Frequency::Rare;
        upheaval.set_frequency(Frequency::Lifelike);
        upheaval.save(&dir).expect("saved again");
        // The same world, its setting unchanged: the operator's choice holds.
        let mut back = Upheaval::new(SEED, Frequency::Rare);
        back.load(&dir).expect("loaded");
        // ...and a world whose setting has since been changed to "off" is
        // off, whatever the operator once chose.
        let mut changed = Upheaval::new(SEED, Frequency::Off);
        changed.load(&dir).expect("loaded");
        assert_eq!(changed.frequency(), Frequency::Off, "a choice from the file beat the world's changed setting");
        assert_eq!(changed.frequency_source(), "the world's settings");
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(back.pending, upheaval.pending);
        assert_eq!(back.strained, upheaval.strained);
        assert_eq!(back.last_window, upheaval.last_window);
        assert_eq!(back.frequency(), Frequency::Lifelike, "an operator's /events did not outlive the restart");
        assert_eq!(back.frequency_source(), "an operator's /events, saved with the world");
        assert!(!back.strained.is_empty(), "the dug hall was not being watched");
    }
}
