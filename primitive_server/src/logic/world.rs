//! Authoritative world state. Per the plan: "Никогда не доверяйте
//! клиенту" -- this module, and only this module, decides what the world
//! actually contains.
//!
//! Three design choices here are what make it survivable at high player
//! counts:
//!
//! 1. **Sharded locking.** One global `Mutex<World>` serialises every
//!    chunk read from every player: with 200 players walking around,
//!    that lock *is* the server. Chunks are spread over N independent
//!    shards keyed by position hash, so unrelated chunk accesses proceed
//!    in parallel and contention is roughly 1/N.
//!
//! 2. **Edits live in an overlay, not in the chunk.** Player edits are
//!    stored as a sparse `chunk -> (index -> block)` map, separate from
//!    the generated terrain. Because generation is deterministic, an
//!    evicted chunk can be regenerated and the overlay reapplied to get
//!    a byte-identical result. That's what lets the cache be a *cache*:
//!    RAM is bounded by `max_cached_chunks`, not by how much of the world
//!    players have walked over. It also makes saving cheap -- we persist
//!    a few thousand changed blocks, not a few gigabytes of noise output
//!    that we can recompute for free.
//!
//! 3. **No locks held across `.await`.** Every method here is
//!    synchronous and short. Chunk generation (the genuinely expensive
//!    part) happens outside every lock, on a blocking worker thread; see
//!    `connection::chunk_pump`.

use std::collections::HashMap;
use primitive_shared::wrap::Row;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, RwLock};
use std::time::Instant;

use serde::{Deserialize, Serialize};

use primitive_shared::packed::PackedChunk;
use primitive_shared::types::{
    is_collidable, BlockId, Chunk, ChunkPos, BLOCK_AIR, CHUNK_SIZE_X, CHUNK_SIZE_Y, CHUNK_SIZE_Z, CHUNK_VOLUME,
};
use primitive_shared::worldgen::WorldGen;

/// Number of independent lock shards. Powers of two only (we mask).
const SHARD_COUNT: usize = 32;

/// How many whole cells of clear air a standing player needs.
///
/// The collider is 1.8 tall, so it spans two cells wherever its feet
/// are: rounding up rather than dividing is the point, because a player
/// standing at the bottom of a cell still has their head in the one
/// above it.
const PLAYER_CELLS: i32 = 2;

/// How far above the floor a spawning player is put.
///
/// A hair, not nothing. Landing exactly on a surface leaves the collider
/// and the floor touching, and the first frame's overlap test then has
/// to decide what "exactly touching" means with numbers that have been
/// rounded twice -- the same reason the client's collider keeps a
/// contact skin.
const SPAWN_CLEARANCE: f32 = 0.1;
const SAVE_FORMAT_VERSION: u32 = 1;

struct CachedChunk {
    /// Kept packed, a section at a time (`primitive_shared::packed`).
    ///
    /// A flat chunk is 131 KB at the world's height of 256 and the cache
    /// holds up to `max_cached_chunks` of them. Measured flat: 224 MB for
    /// the 1793 chunks one player at render distance 24 is sent, and a
    /// gigabyte for a full default cache -- which in singleplayer is the
    /// same process as the client and its own copy of the same world. See
    /// `tests/chunk_cache_memory.rs`.
    chunk: Arc<PackedChunk>,
    /// The water its cells hold beside their blocks (`primitive_shared::held`):
    /// what generation gave, with the overlay (`World::held`) over it.
    held: primitive_shared::held::HeldCells,
    /// When this chunk was last read, as milliseconds since the world
    /// was created.
    ///
    /// **Atomic so that reading a block is a read lock.** Touching an
    /// `Instant` field means taking the shard's *write* lock, which is
    /// to say that every block lookup on the server serialised against
    /// every other lookup in the same shard -- for the sake of an LRU
    /// timestamp nobody reads until the shard is full. That was a
    /// slow-burning cost with only players walking about; it stops being
    /// one the moment a mechanic reads the world (see `logic::water`,
    /// which asks about six cells per queued cell, hundreds of cells a
    /// second, from the tick loop).
    ///
    /// Milliseconds rather than an `Instant` because there is no atomic
    /// `Instant`, and millisecond resolution is far finer than an
    /// eviction policy that measures ages in minutes.
    last_access: AtomicU64,
}

#[derive(Default)]
struct Shard {
    chunks: HashMap<ChunkPos, CachedChunk>,
}

/// One cell of a write, worked out before any lock is taken
/// (`World::prepare_write`): where it is, already in the range, and what is
/// really written there.
#[derive(Clone, Copy)]
struct CellWrite {
    at: (i32, i32, i32),
    pos: ChunkPos,
    lx: usize,
    lz: usize,
    index: u32,
    expected: Option<BlockId>,
    block: BlockId,
}

#[derive(Serialize, Deserialize)]
struct SaveFile {
    version: u32,
    seed: u32,
    /// (chunk, [(flat block index, block id)])
    edits: Vec<(ChunkPos, Vec<(u32, BlockId)>)>,
}

/// What runs over a freshly generated chunk before the player edits go
/// back on top of it.
///
/// **A boxed closure rather than the mod API's own function-pointer
/// type**, for one reason: this file is compiled with and without the
/// `mods` feature, and without it `primitive_modapi` does not exist at
/// all. The server installs one of these that reaches the loaded mods
/// (see `crate::install_chunk_decorators`); a build with no mod host
/// installs nothing and the `Option` stays `None`.
pub type Decorator = Box<dyn Fn(ChunkPos, u32, &mut [BlockId]) + Send + Sync>;

/// [`World::climate_held`] when the climate is the generator's: two NaNs,
/// which no held climate is.
const CLIMATE_NOT_HELD: u64 = u64::MAX;

pub struct World {
    shards: Vec<RwLock<Shard>>,
    /// Sparse player edits, applied on top of generated terrain.
    edits: RwLock<HashMap<ChunkPos, HashMap<u32, BlockId>>>,
    gen: WorldGen,
    /// Where players are put down. Not the origin: with real oceans, a
    /// good share of seeds have deep water there. See
    /// `WorldGen::spawn_column`.
    spawn_column: (i32, i32),
    max_cached_chunks: usize,
    dirty: AtomicU64,
    generated_total: AtomicU64,
    evicted_total: AtomicU64,
    /// The climate field held over the whole world for a scenario
    /// ([`World::hold_climate`]): two `f32`s in one word, or
    /// [`CLIMATE_NOT_HELD`].
    climate_held: AtomicU64,
    /// What `CachedChunk::last_access` counts from.
    epoch: Instant,
    /// `stamp()` as of the last `refresh_clock` call. `cached()` is the
    /// funnel for every block read the tick loop does -- item physics,
    /// falling sand, anticheat ground checks -- tens of thousands of
    /// calls a tick, and a clock read per call is measurable where a
    /// relaxed atomic load is not. The tick loop refreshes this once per
    /// tick, which is fifty times finer than an eviction policy that
    /// measures ages in minutes needs.
    coarse_now: AtomicU64,
    /// Installed once, after the mods have loaded, and read on every
    /// generation from whatever thread is doing it.
    ///
    /// **An `RwLock` and not a `OnceLock`**: the client embeds this
    /// crate and starts and stops a world per singleplayer session, and
    /// a cell that could only ever be written once would be a cell the
    /// second world could not write. Read-uncontended in every case that
    /// matters -- one read per chunk, against a writer that runs once at
    /// startup.
    decorator: RwLock<Option<Decorator>>,
    /// **The Rust mods' terrain** (`rustmod::generate_chunk`), when one
    /// wraps it: set once, by the server that owns this world, before the
    /// first chunk. A `OnceLock` where the decorator has an `RwLock`
    /// because a world is made per server and this is never set twice --
    /// and an empty cell is the game's own generator, one load a chunk.
    generator: std::sync::OnceLock<crate::rustmod::generate_chunk::Hook>,
    /// How many edits there have ever been, and where the last
    /// [`RECENT_EDITS`] of them were: what a cache of something worked out
    /// *from* the blocks asks to find out whether it is stale
    /// ([`World::edited_since`]).
    ///
    /// **Here, at the one door every edit comes through**, and not a
    /// notification each mechanic that edits has to remember to send. The
    /// rooms (`logic::shelters`) were the first such cache, and the edits
    /// that change a room come from a player, a fire burning a wall
    /// through, a door swung, sand falling -- a cache invalidated by the
    /// paths that remember to invalidate it is a hut that stays sealed
    /// after the fire has eaten its wall.
    edit_serial: AtomicU64,
    recent_edits: std::sync::Mutex<std::collections::VecDeque<Edit>>,
    /// Chunks with player edits in them that have come into the cache since
    /// the tick last asked ([`World::take_arrivals`]): what a list of cells
    /// that must match the blocks -- the wet walls (`logic::walls`) -- reads
    /// to find what a crash left it without. Only chunks with edits, because
    /// only an edit can be one of those cells, and capped so a world nobody
    /// ticks (a test) cannot grow it without end.
    arrivals: std::sync::Mutex<Vec<ChunkPos>>,
    /// **The world's day, as the tick last said, and an operator's drought**
    /// (`drought::Drought`), as `f32` bits: what `drought_at` answers from.
    ///
    /// Here rather than handed to each thing that asks, for
    /// `BlockWorld::drought`'s reason: the fire, the field, the herd and the
    /// air all hold the world already and ask it of a cell they are looking
    /// at. The clock is the tick's, written once a tick (`note_world_days`);
    /// a held drought is `/drought`'s, and NaN is "not held".
    drought_day: AtomicU32,
    drought_held: AtomicU32,
    /// **The water cells hold beside their blocks** (`primitive_shared::held`),
    /// every level ever written, by chunk and flat index -- noughts too, which
    /// say "dry now" over a holder the generator laid full. The overlay the
    /// block edits are (`edits`), for the same reason: generation gives the
    /// rest (`held::generated`), so an evicted chunk comes back the same.
    held: RwLock<HashMap<ChunkPos, HashMap<u32, u8>>>,
    /// Held levels written since the tick last sent them
    /// ([`World::take_held_changes`]): the block under them did not change,
    /// so no block change carries them to the clients.
    held_changes: std::sync::Mutex<Vec<HeldChange>>,
}

/// A held level written: the cell, and the eighths now in it.
pub type HeldChange = ((i32, i32, i32), u8);

/// The file the held water's overlay is saved in, beside `edits.bin`: a file
/// of its own, so a save written before it reads as one with none, and the
/// edits' format is the one it always was.
const HELD_FILE: &str = "held.bin";
const HELD_FORMAT_VERSION: u32 = 1;

#[derive(Serialize, Deserialize)]
struct HeldFile {
    version: u32,
    /// (chunk, [(flat index, eighths)]), noughts included.
    held: Vec<(ChunkPos, Vec<(u32, u8)>)>,
}

/// The most chunk arrivals kept between two ticks. A tick drains them all;
/// past this a burst is dropped rather than held, and what it held is found
/// the next time the chunk comes in.
const MAX_ARRIVALS: usize = 4096;

/// How many edits [`World::edited_since`] can look back over. Past it, a
/// cache older than the oldest is told it is stale, which is always safe:
/// the cost of a wrong "stale" is one recomputation.
pub const RECENT_EDITS: usize = 1024;

/// One entry of the journal: the edit's serial and its cell.
type Edit = (u64, (i32, i32, i32));

#[derive(Debug, Clone, Copy)]
pub struct WorldStats {
    pub cached_chunks: usize,
    pub edited_chunks: usize,
    pub edited_blocks: usize,
    pub generated_total: u64,
    pub evicted_total: u64,
    pub unsaved_edits: u64,
}

impl World {
    pub fn new(seed: u32, max_cached_chunks: usize) -> Self {
        Self::with_preset(
            seed,
            primitive_shared::worldgen::Preset::Normal,
            max_cached_chunks,
        )
    }

    /// The same, for a world that was generated by something other than
    /// the ordinary terrain generator. See `worldgen::Preset`.
    pub fn with_preset(
        seed: u32,
        preset: primitive_shared::worldgen::Preset,
        max_cached_chunks: usize,
    ) -> Self {
        Self::with_zone(seed, preset, primitive_shared::worldgen::Zone::default(), max_cached_chunks)
    }

    /// The same, laid somewhere on the planet. See `worldgen::Zone`.
    pub fn with_zone(
        seed: u32,
        preset: primitive_shared::worldgen::Preset,
        zone: primitive_shared::worldgen::Zone,
        max_cached_chunks: usize,
    ) -> Self {
        Self::with_scale(seed, preset, zone, primitive_shared::worldgen::Scale::Landforms, max_cached_chunks)
    }

    /// The same, drawn at a scale: the Earth's for a new world, the
    /// regional one for a world made before it. See `worldgen::Scale`.
    pub fn with_scale(
        seed: u32,
        preset: primitive_shared::worldgen::Preset,
        zone: primitive_shared::worldgen::Zone,
        scale: primitive_shared::worldgen::Scale,
        max_cached_chunks: usize,
    ) -> Self {
        Self::with_planet(seed, preset, zone, scale, primitive_shared::worldgen::PlanetSize::default(), max_cached_chunks)
    }

    /// The same, on a planet of a size: read only by `Scale::Planet`, whose
    /// lap the size is. See `worldgen::PlanetSize`.
    pub fn with_planet(
        seed: u32,
        preset: primitive_shared::worldgen::Preset,
        zone: primitive_shared::worldgen::Zone,
        scale: primitive_shared::worldgen::Scale,
        size: primitive_shared::worldgen::PlanetSize,
        max_cached_chunks: usize,
    ) -> Self {
        Self::landed(seed, preset, zone, scale, size, None, max_cached_chunks)
    }

    /// The same, landed where the owner chose from orbit: see
    /// `WorldGen::landed_at`. Every player of the world spawns round that
    /// place, because it is the world's origin and the spawn search runs
    /// round the origin.
    pub fn landed(
        seed: u32,
        preset: primitive_shared::worldgen::Preset,
        zone: primitive_shared::worldgen::Zone,
        scale: primitive_shared::worldgen::Scale,
        size: primitive_shared::worldgen::PlanetSize,
        landing: Option<(f64, f64)>,
        max_cached_chunks: usize,
    ) -> Self {
        let gen = WorldGen::with_planet_landed(seed, preset, zone, scale, size, landing);
        // Found once, at startup: the search walks outwards over a few
        // thousand columns, and every join and every respawn asks for
        // the same answer.
        let spawn_column = gen.spawn_column();
        Self::from_generator(gen, spawn_column, max_cached_chunks)
    }

    /// **A world as a server opens it**: `landed`, with the planet's cut
    /// and the spawn read back from beside the save when they are there,
    /// and found and written there when they are not. See `laid_planet`.
    #[allow(clippy::too_many_arguments)]
    pub fn opened(
        seed: u32,
        preset: primitive_shared::worldgen::Preset,
        zone: primitive_shared::worldgen::Zone,
        scale: primitive_shared::worldgen::Scale,
        size: primitive_shared::worldgen::PlanetSize,
        landing: Option<(f64, f64)>,
        edition: Option<primitive_shared::worldgen::Edition>,
        max_cached_chunks: usize,
        dir: Option<&std::path::Path>,
    ) -> Self {
        if scale != primitive_shared::worldgen::Scale::Planet {
            return Self::landed(seed, preset, zone, scale, size, landing, max_cached_chunks);
        }
        let (gen, spawn_column) = laid_planet(seed, preset, zone, size, landing, edition, dir);
        Self::from_generator(gen, spawn_column, max_cached_chunks)
    }

    /// Grows this world's grass as thick as `density` (`WorldGen::grow_meadow`).
    /// Before any chunk is generated: the cache would hold the old grass.
    pub fn grow_meadow(&mut self, density: primitive_shared::meadow::Density) {
        self.gen.set_meadow(density);
    }

    pub(crate) fn from_generator(gen: WorldGen, spawn_column: (i32, i32), max_cached_chunks: usize) -> Self {
        let mut shards = Vec::with_capacity(SHARD_COUNT);
        for _ in 0..SHARD_COUNT {
            shards.push(RwLock::new(Shard::default()));
        }
        Self {
            shards,
            edits: RwLock::new(HashMap::new()),
            spawn_column,
            gen,
            max_cached_chunks,
            dirty: AtomicU64::new(0),
            generated_total: AtomicU64::new(0),
            evicted_total: AtomicU64::new(0),
            climate_held: AtomicU64::new(CLIMATE_NOT_HELD),
            epoch: Instant::now(),
            coarse_now: AtomicU64::new(0),
            decorator: RwLock::new(None),
            generator: std::sync::OnceLock::new(),
            edit_serial: AtomicU64::new(0),
            recent_edits: std::sync::Mutex::new(std::collections::VecDeque::with_capacity(RECENT_EDITS)),
            arrivals: std::sync::Mutex::new(Vec::new()),
            drought_day: AtomicU32::new(0.0f32.to_bits()),
            drought_held: AtomicU32::new(f32::NAN.to_bits()),
            held: RwLock::new(HashMap::new()),
            held_changes: std::sync::Mutex::new(Vec::new()),
        }
    }

    /// The world's age in days, once a tick, for the drought's calendar.
    pub fn note_world_days(&self, world_days: f32) {
        if world_days.is_finite() {
            self.drought_day.store(world_days.to_bits(), Ordering::Relaxed);
        }
    }

    /// `/drought`: a drought of this severity everywhere, or -- `None` --
    /// the seed's own summers back.
    pub fn hold_drought(&self, held: Option<f32>) {
        let bits = held.filter(|h| h.is_finite()).map_or(f32::NAN, |h| h.clamp(0.0, 1.0)).to_bits();
        self.drought_held.store(bits, Ordering::Relaxed);
    }

    /// The drought as one value, for whoever carries it (`drought::Drought`).
    pub fn drought(&self) -> primitive_shared::drought::Drought {
        let held = f32::from_bits(self.drought_held.load(Ordering::Relaxed));
        primitive_shared::drought::Drought { seed: self.seed(), held: (!held.is_nan()).then_some(held) }
    }

    /// The world's day as the drought last heard it.
    pub fn drought_day(&self) -> f32 {
        f32::from_bits(self.drought_day.load(Ordering::Relaxed))
    }

    /// How hard the drought bites this cell now, 0..1: the seed's summer
    /// against the place's dryness (`drought::severity`), or the operator's.
    pub fn drought_at(&self, gx: i32, gy: i32, gz: i32) -> f32 {
        let drought = self.drought();
        if let Some(held) = drought.held {
            return held;
        }
        let day = self.drought_day();
        // The cheap question first: no spell over the world, no drought
        // anywhere, and no climate sampled to find that out.
        if !primitive_shared::drought::spell_active(drought.seed, day) {
            return 0.0;
        }
        let (temperature, humidity) = self.climate_at(gx, gy, gz);
        // **The ice sheet never dries** (`drought::dryness_in`). Its biome is
        // asked only where the air is cold enough for ice, a sliver of the
        // world, so the rest pays nothing for the question.
        if temperature < primitive_shared::worldgen::CLIMATE_FREEZING {
            return drought.severity_in(day, self.gen.biome_at(gx, gz), temperature, humidity);
        }
        drought.severity(day, temperature, humidity)
    }

    /// Every edited chunk that has arrived in the cache since the last call.
    pub fn take_arrivals(&self) -> Vec<ChunkPos> {
        std::mem::take(&mut *self.arrivals.lock().unwrap_or_else(|e| e.into_inner()))
    }

    /// Every chunk the overlay holds an edit in.
    pub fn edited_chunks(&self) -> Vec<ChunkPos> {
        self.edits.read().unwrap_or_else(|e| e.into_inner()).keys().copied().collect()
    }

    /// The player edits in one chunk, as global cells and what is in them.
    pub fn edits_in(&self, pos: ChunkPos) -> Vec<((i32, i32, i32), BlockId)> {
        let edits = self.edits.read().unwrap_or_else(|e| e.into_inner());
        let Some(chunk) = edits.get(&pos) else {
            return Vec::new();
        };
        chunk
            .iter()
            .filter(|&(&index, _)| (index as usize) < CHUNK_VOLUME)
            .map(|(&index, &block)| {
                let index = index as usize;
                // `Chunk::index` undone, as `insert` undoes it.
                let (x, z, y) = (index % CHUNK_SIZE_X, index / CHUNK_SIZE_X % CHUNK_SIZE_Z, index / (CHUNK_SIZE_X * CHUNK_SIZE_Z));
                let (gx, gz) = (pos.x * CHUNK_SIZE_X as i32 + x as i32, pos.z * CHUNK_SIZE_Z as i32 + z as i32);
                ((gx, y as i32, gz), block)
            })
            .collect()
    }

    /// The count of every edit so far: take it with a computed answer, and
    /// hand it back to [`World::edited_since`] to ask whether the answer
    /// still holds.
    pub fn edit_serial(&self) -> u64 {
        self.edit_serial.load(Ordering::Acquire)
    }

    /// Has any cell from `low` to `high` (corners inclusive) been written
    /// since `serial`? `true` too when the answer is no longer known -- the
    /// edits since then have run off the end of [`RECENT_EDITS`].
    ///
    /// Nothing but an atomic load when nothing has been written, which on
    /// a quiet server is almost every time it is asked.
    pub fn edited_since(&self, serial: u64, low: (i32, i32, i32), high: (i32, i32, i32)) -> bool {
        if self.edit_serial() == serial {
            return false;
        }
        let recent = self.recent_edits.lock().unwrap_or_else(|e| e.into_inner());
        if recent.front().is_none_or(|&(oldest, _)| oldest > serial + 1) {
            return true;
        }
        recent.iter().rev().take_while(|&&(at, _)| at > serial).any(|&(_, (x, y, z))| {
            (low.0..=high.0).contains(&x) && (low.1..=high.1).contains(&y) && (low.2..=high.2).contains(&z)
        })
    }

    /// Hands terrain to something else before the edits go back on.
    ///
    /// Called once, after the mods are loaded, and replaces whatever was
    /// there. See `GenerationApi::register_decorator` for the contract a
    /// decorator is held to -- above all that it must be a pure function
    /// of the coordinates, the seed and the blocks it was given, because
    /// **a chunk is evicted and regenerated whenever the cache is
    /// full**, and a decorator that drew on anything else would produce
    /// a world that changes shape when you walk away from it and come
    /// back.
    /// Puts the Rust mods' terrain chain in front of the generator. Once:
    /// a second call is ignored, since a world that changed generators
    /// half way would be two worlds.
    pub fn set_generator(&self, chain: crate::rustmod::generate_chunk::Hook) {
        let _ = self.generator.set(chain);
    }

    pub fn set_decorator(&self, decorator: Decorator) {
        let mut slot = self.decorator.write().unwrap_or_else(|e| e.into_inner());
        *slot = Some(decorator);
    }

    /// Refresh the coarse clock `cached()` stamps accesses with. Called
    /// once per tick; cheap enough to call anywhere else that wants
    /// fresher eviction stamps.
    pub fn refresh_clock(&self) {
        self.coarse_now.store(self.stamp(), Ordering::Relaxed);
    }

    /// Now, in the units `CachedChunk::last_access` is kept in.
    #[inline]
    fn stamp(&self) -> u64 {
        self.epoch.elapsed().as_millis() as u64
    }

    pub fn seed(&self) -> u32 {
        self.gen.seed()
    }

    /// The surface height of a column, straight through to the
    /// generator. See `climate_at` for why these live here.
    pub fn height_at(&self, gx: i32, gz: i32) -> i32 {
        self.gen.height_at(gx, gz)
    }

    /// Which biome a column belongs to.
    pub fn biome_at(&self, gx: i32, gz: i32) -> primitive_shared::worldgen::Biome {
        self.gen.biome_at(gx, gz)
    }

    /// Whether the generator laid a cave lake in this cell, straight through
    /// for `biome_at`'s reason. What makes that water clean to drink is in
    /// `worldgen::cave_water`.
    pub fn cave_water_at(&self, gx: i32, gy: i32, gz: i32) -> bool {
        self.gen.cave_water_at(gx, gy, gz)
    }

    /// How good the ground is for growing things, in three grades.
    ///
    /// Straight through to the generator for the same reason
    /// `climate_at` is: it is a pure function of the seed and the place,
    /// and the world is the thing the server already hands around. See
    /// `worldgen::Fertility` for what decides it, and
    /// `logic::growth::Soil` for what reads it.
    pub fn fertility_at(&self, gx: i32, gz: i32) -> primitive_shared::worldgen::Fertility {
        self.gen.fertility_at(gx, gz)
    }

    /// The climate at a cell: how warm and how wet, both 0..1.
    ///
    /// Straight through to the generator, because that is where the two
    /// fields are and they are pure functions of the seed. Exposed here
    /// rather than by handing `logic::climate` a `WorldGen` because the
    /// world is what the server hands around, and one accessor is
    /// cheaper than threading a second reference through the tick loop.
    pub fn climate_at(&self, gx: i32, gy: i32, gz: i32) -> (f32, f32) {
        let held = self.climate_held.load(Ordering::Relaxed);
        if held != CLIMATE_NOT_HELD {
            return (f32::from_bits((held >> 32) as u32), f32::from_bits(held as u32));
        }
        self.gen.climate_at(gx, gy, gz)
    }

    /// **Holds the climate field at `(warmth, humidity)` everywhere**, on the
    /// generator's 0..1 scales, or hands it back with `None`: for a scenario
    /// that has to stand a player in a frost. The test world is one temperate
    /// meadow, and the frost is the season's snow line and the air together,
    /// which only the field moves in step -- so it is the field that is held,
    /// and the snowfall, the air and the flakes on the server all read it
    /// (the terrain does not: it was generated already). The client's flakes
    /// are its own generator's, which a scenario does not draw.
    pub fn hold_climate(&self, held: Option<(f32, f32)>) {
        let word = held.map_or(CLIMATE_NOT_HELD, |(t, h)| (u64::from(t.to_bits()) << 32) | u64::from(h.to_bits()));
        self.climate_held.store(word, Ordering::Relaxed);
    }

    /// The water at a column, as its colour is drawn: how cold, and what is
    /// in it (`worldgen::water_climate_of`). Fishing reads it -- the fish
    /// follow the water's colour (`fishing::Habitat`) -- and it is the
    /// generator's pure function, so the server and the client's mesher
    /// agree about every pond.
    pub fn water_climate(&self, gx: i32, gz: i32, surface_y: i32) -> (f32, f32) {
        self.gen.water_climate(gx, gz, surface_y)
    }

    /// The latitude of a row of this world, which is how much of a winter
    /// it gets. See `WorldGen::latitude_degrees`, `season::seasonal_swing`.
    pub fn latitude_degrees(&self, gz: i32) -> Option<f32> {
        self.gen.latitude_degrees(gz)
    }

    /// Where on the planet this world is laid. Sent in the handshake
    /// beside the preset, for the preset's reason. See `worldgen::Zone`.
    pub fn zone(&self) -> primitive_shared::worldgen::Zone {
        self.gen.zone()
    }

    /// Which scale the country is drawn at. Sent in the handshake beside
    /// the zone, for the zone's reason. See `worldgen::Scale`.
    pub fn scale(&self) -> primitive_shared::worldgen::Scale {
        self.gen.scale()
    }

    /// How big the planet is, or `None` for a world that is not one. Sent in
    /// the handshake beside the scale, for the scale's reason.
    pub fn planet_size(&self) -> Option<primitive_shared::worldgen::PlanetSize> {
        self.gen.planet_size()
    }

    /// Where this world is cut from its planet, for `Welcome`; `None` off a
    /// planet. See `WorldOrigin`.
    pub fn origin(&self) -> Option<primitive_shared::worldgen::WorldOrigin> {
        self.gen.planet_size().map(|_| self.gen.origin())
    }

    /// Where the owner landed this world from orbit, if they did. Sent in
    /// the handshake beside the size, for its reason.
    pub fn landing(&self) -> Option<(f64, f64)> {
        self.gen.landed_place()
    }

    /// How this world closes east to west: a planet's lap and the range
    /// every x is kept in, or a plane. See `primitive_shared::wrap`.
    pub fn wrap(&self) -> primitive_shared::wrap::Wrap {
        self.gen.wrap()
    }


    /// Which generator made it. Sent in the handshake, because the
    /// client builds a generator of its own and the seed alone does not
    /// say which one to build.
    pub fn preset(&self) -> primitive_shared::worldgen::Preset {
        self.gen.preset()
    }

    /// Where to put a player down, in the world as it actually is.
    ///
    /// **This used to ask the generator, and the generator does not know
    /// what is there.** `spawn_y` returns one block above the *terrain
    /// height* -- the shape of the ground before anything was put on it
    /// or built on it -- so a player arrived inside whatever was
    /// occupying that cell. Three ways that happens, and all three are
    /// ordinary rather than exotic:
    ///
    /// * **A tree grew at the spawn column.** Worldgen plants trees
    ///   after it decides the height, so the trunk starts exactly at the
    ///   height the spawn point was computed from. Every player of that
    ///   seed spawns inside a tree, for ever.
    /// * **Somebody built there.** The spawn point is the one place in a
    ///   world that everybody passes through, so it is the one place
    ///   most likely to have a shelter on it -- and the edit overlay is
    ///   invisible to the generator by design.
    /// * **Somebody dug there**, and the answer was a cell of air with a
    ///   hole under it rather than a floor.
    ///
    /// Being inside a block is not a cosmetic problem. The collider
    /// answers "may I move there" and every direction out of a block you
    /// are already in is blocked by that same block, so a player who
    /// spawns inside one is welded in place -- and dying does not help,
    /// because they respawn in exactly the same cell.
    ///
    /// So the column is *read*, and the first place the player fits with
    /// a floor under them is the answer.
    ///
    /// **And not up a tree.** "The first place the player fits with a floor
    /// under them" over a trunk is the top of the trunk: a new player of
    /// three worlds in a hundred and forty-four woke ten to twelve blocks up
    /// a pine, a fir or an oak's bough, in the crown, with a fall to the
    /// ground as the first thing the world offered (`sweep_tests`, the
    /// worldgen sweep). The column is the generator's choice and trees are
    /// planted after it, so a column whose floor is wood is traded for the
    /// nearest one a few blocks off whose floor is not -- a step, not a
    /// different spawn. A tower somebody built of stone is still stood on.
    pub fn spawn_point(&self) -> (f32, f32, f32) {
        let (gx, gz) = self.clear_of_trees(self.spawn_column);
        (
            gx as f32 + 0.5,
            self.standing_height(gx, gz),
            gz as f32 + 0.5,
        )
    }

    /// How far round the spawn column a column out of the trees is looked
    /// for: a tree's own foot is at most a few blocks across.
    const OUT_OF_THE_TREES: i32 = 4;

    /// The spawn column, or the nearest within `OUT_OF_THE_TREES` whose
    /// standing place is not on wood. See `spawn_point`.
    fn clear_of_trees(&self, (gx, gz): (i32, i32)) -> (i32, i32) {
        let up_a_tree = |x: i32, z: i32| {
            let column = self.read_column(x, z);
            let ground = (self.gen.spawn_y(x, z) as i32).max(0);
            Self::standing_in(&column, ground)
                .and_then(|gy| column.get((gy - 1).max(0) as usize).copied())
                .is_some_and(primitive_shared::wood::is_tree_wood)
        };
        if !up_a_tree(gx, gz) {
            return (gx, gz);
        }
        for r in 1..=Self::OUT_OF_THE_TREES {
            for i in -r..=r {
                for (x, z) in [(gx + i, gz - r), (gx + i, gz + r), (gx - r, gz + i), (gx + r, gz + i)] {
                    if !up_a_tree(x, z) {
                        return (x, z);
                    }
                }
            }
        }
        (gx, gz)
    }

    /// A position the player will not be standing inside something at.
    ///
    /// **The place a player logged out of is not somewhere they can
    /// necessarily log back in.** The world moves underneath a saved
    /// position: somebody builds where they were standing, sand falls on
    /// it, water rises over it -- or the generator itself changes, and a
    /// tree that was not there in the version they left grows exactly
    /// where they were.
    ///
    /// The profile already promised to guard against this and only
    /// checked that the coordinates were finite and inside the world's
    /// height, which catches a corrupt file and nothing else. It could
    /// not do better on its own: whether a position is *inside* anything
    /// is a question about the world, and the profile store has never
    /// seen one.
    ///
    /// So the world answers it. The column is kept -- coming back a
    /// thousand blocks from where you left is far worse than coming back
    /// two metres higher -- and only the height moves. A column with no
    /// room in it at all gives up and returns the spawn point, which is
    /// the one position this server guarantees.
    pub fn safe_position(&self, wanted: (f64, f64, f64)) -> (f64, f64, f64) {
        let (x, y, z) = wanted;
        if !x.is_finite() || !y.is_finite() || !z.is_finite() {
            return primitive_shared::geometry::wide(self.spawn_point());
        }
        let (gx, gz) = (x.floor() as i32, z.floor() as i32);
        let column = self.read_column(gx, gz);
        let feet = y.floor() as i32;

        // Already fine: the overwhelmingly common case, and it has to
        // stay free of any nudging. A player who logs out on a ledge and
        // is put back a block higher every time would climb the world.
        if (0..CHUNK_SIZE_Y as i32).contains(&feet) && Self::room_at(&column, feet) {
            return wanted;
        }

        match Self::standing_in(&column, feet.max(0)) {
            Some(gy) => (x, f64::from(gy as f32 + SPAWN_CLEARANCE), z),
            None => primitive_shared::geometry::wide(self.spawn_point()),
        }
    }

    /// Every block of one column, read once.
    fn read_column(&self, gx: i32, gz: i32) -> Vec<BlockId> {
        (0..CHUNK_SIZE_Y as i32)
            .map(|gy| self.block_or_generate(gx, gy, gz))
            .collect()
    }

    /// Is there room for a standing player with their feet here?
    fn room_at(column: &[BlockId], feet: i32) -> bool {
        (0..PLAYER_CELLS).all(|d| {
            let gy = feet + d;
            match column.get(gy as usize) {
                Some(&block) => !is_collidable(block),
                // Above the sky is room; below the floor is not.
                None => gy >= 0,
            }
        })
    }

    /// The lowest height at or above `from` where a player fits *and*
    /// has something to stand on, or -- failing that -- merely fits.
    ///
    /// Two passes, because those are different questions and only the
    /// second always has an answer. A player over a hole should be
    /// dropped into it rather than refused a position.
    fn standing_in(column: &[BlockId], from: i32) -> Option<i32> {
        let top = CHUNK_SIZE_Y as i32 - PLAYER_CELLS;
        let solid = |gy: i32| {
            column
                .get(gy.clamp(0, CHUNK_SIZE_Y as i32 - 1) as usize)
                .is_some_and(|&block| is_collidable(block))
        };
        for gy in from..top {
            if Self::room_at(column, gy) && (gy == 0 || solid(gy - 1)) {
                return Some(gy);
            }
        }
        (from..top).find(|&gy| Self::room_at(column, gy))
    }

    /// The lowest height at this column a player fits at, at or above
    /// where the ground is.
    ///
    /// Searched **upward from the generator's answer** rather than
    /// downward from the sky. Both find somewhere legal; only one of
    /// them finds somewhere sensible. From above, the first floor is the
    /// roof of whatever is there -- so a shelter built over the spawn
    /// point puts everybody on its roof, and a tree puts them on the
    /// canopy. From below, they end up on the ground where the ground is
    /// clear and on top of the obstruction only when there is one.
    ///
    /// Two passes, because "fits" and "fits, standing on something" are
    /// different questions and only the first of them always has an
    /// answer. A player over a hole should be dropped into it rather
    /// than refused a spawn.
    /// **Public because the spawn is no longer the only place somebody
    /// is put down on the ground**: `/biometp` lands a player a kilometre
    /// away in country nobody has loaded, and it has to answer the same
    /// question this does. Answering it with "the generator's height,
    /// plus one" put them inside the turf -- the generator's height is
    /// the *ground*, and what is standing on it (a tuft, a lip of snow,
    /// a fallen log) is exactly what these two passes are for.
    pub fn standing_height(&self, gx: i32, gz: i32) -> f32 {
        // The column, read once. A respawn is not a hot path, but it
        // does happen while the tick loop is holding things, and the
        // difference between one chunk lookup and thirty is free.
        let column = self.read_column(gx, gz);
        let ground = (self.gen.spawn_y(gx, gz) as i32).max(0);
        match Self::standing_in(&column, ground) {
            Some(gy) => gy as f32 + SPAWN_CLEARANCE,
            // Solid to the sky. Nothing here is a good answer; the
            // generator's is at least the one every other part of the
            // server agrees about.
            None => self.gen.spawn_y(gx, gz) + SPAWN_CLEARANCE,
        }
    }

    /// A block from the cache, generating the chunk if it is not there.
    ///
    /// The spawn column is exactly the place that may *not* be cached --
    /// the first player to join has not been sent anything yet -- and a
    /// spawn point that silently reads air for an unloaded chunk is the
    /// bug this is here to fix, wearing a different hat.
    fn block_or_generate(&self, gx: i32, gy: i32, gz: i32) -> BlockId {
        if let Some(block) = self.cached_block(gx, gy, gz) {
            return block;
        }
        if gy < 0 || gy as usize >= CHUNK_SIZE_Y {
            return BLOCK_AIR;
        }
        let (pos, lx, lz) = ChunkPos::from_global(self.gen.wrap().wrap_block(gx, Row::of_block(gz)), gz);
        let chunk = self.insert(self.generate(pos));
        chunk.get(lx, gy as usize, lz)
    }

    #[inline]
    fn shard_index(pos: ChunkPos) -> usize {
        // Cheap spatial hash. Mixing both axes matters: `x % N` alone
        // would put a whole north-south corridor of chunks -- exactly what
        // one player walking in a straight line touches -- into one shard.
        let h = (pos.x as u32).wrapping_mul(0x9E37_79B1)
            ^ (pos.z as u32).wrapping_mul(0x85EB_CA6B);
        (h as usize) % SHARD_COUNT
    }

    /// Cached lookup only -- never generates. Used on the hot path and by
    /// the anti-cheat's ground check (which must not be able to trigger
    /// terrain generation, or a malicious client could make the server
    /// generate chunks at will).
    pub fn cached(&self, pos: ChunkPos) -> Option<Arc<PackedChunk>> {
        let shard = &self.shards[Self::shard_index(pos)];
        let guard = shard.read().unwrap_or_else(|e| e.into_inner());
        let entry = guard.chunks.get(&pos)?;
        entry
            .last_access
            .store(self.coarse_now.load(Ordering::Relaxed), Ordering::Relaxed);
        Some(Arc::clone(&entry.chunk))
    }

    /// Generates a chunk *without touching any lock* except a brief read
    /// of the edit overlay. Safe (and intended) to call from a blocking
    /// worker thread.
    pub fn generate(&self, pos: ChunkPos) -> Chunk {
        // **The drainage regions round this chunk, started ahead** on a
        // thread of their own (`WorldGen::foresee_chunk`): a region is
        // seconds to build, and built here, when the first chunk of it is
        // wanted, it was a pause of seconds for a player riding into it.
        // Nothing at all in a world whose rivers are not drainage networks.
        self.gen.foresee_chunk(pos);
        let mut chunk = match self.generator.get() {
            Some(chain) => chain.call(crate::rustmod::native_generate_chunk, &self.gen, pos),
            None => self.gen.generate_chunk(pos),
        };
        // **Between the generator and the overlay, and that order is the
        // whole of it.** A decorator that ran after the edits would
        // bulldoze whatever the player has built there since; one that
        // ran before the generator would have nothing to decorate. The
        // lock is let go before the edits are taken, so a decorator that
        // calls back into the host never meets a world lock this thread
        // is holding.
        {
            let decorator = self.decorator.read().unwrap_or_else(|e| e.into_inner());
            if let Some(decorate) = decorator.as_ref() {
                decorate(pos, self.gen.seed(), &mut chunk.blocks);
            }
        }
        let edits = self.edits.read().unwrap_or_else(|e| e.into_inner());
        if let Some(chunk_edits) = edits.get(&pos) {
            for (&index, &block) in chunk_edits {
                if (index as usize) < CHUNK_VOLUME {
                    chunk.blocks[index as usize] = block;
                }
            }
        }
        self.generated_total.fetch_add(1, Ordering::Relaxed);
        chunk
    }

    /// Publishes a freshly generated chunk. If another task generated the
    /// same chunk concurrently, that one wins -- generation is
    /// deterministic and the overlay is applied to both, so they're
    /// identical anyway, and keeping the existing `Arc` avoids
    /// invalidating handles other tasks are already holding.
    pub fn insert(&self, chunk: Chunk) -> Arc<PackedChunk> {
        let pos = chunk.pos;
        // Packed before the shard lock is taken, not under it. Packing
        // walks every cell of the chunk, and this is the lock every block
        // read in the shard waits on -- item physics, water, the
        // anticheat. When another task published the same chunk first
        // the packing is thrown away, which is the rare race and a
        // fraction of a millisecond.
        let packed = PackedChunk::pack(&chunk);
        drop(chunk);
        let shard = &self.shards[Self::shard_index(pos)];
        let mut guard = shard.write().unwrap_or_else(|e| e.into_inner());
        if let Some(existing) = guard.chunks.get(&pos) {
            existing.last_access.store(self.stamp(), Ordering::Relaxed);
            return Arc::clone(&existing.chunk);
        }
        // **The overlay again, under the shard's lock.** `generate` read it
        // before this chunk existed anywhere, and an edit that landed in
        // between -- overlay written, then no cached chunk for `set_block`
        // to update -- was lost from the cache: the chunk went in as the
        // generator drew it, and every read said grass where water had been
        // placed. A scenario that filled a river on a field hit it in one full
        // run of two. Read here, a `set_block` is either already in the
        // overlay or takes this lock after us and finds the chunk cached.
        let mut packed = packed;
        {
            let edits = self.edits.read().unwrap_or_else(|e| e.into_inner());
            if let Some(chunk_edits) = edits.get(&pos).filter(|edits| !edits.is_empty()) {
                let mut arrivals = self.arrivals.lock().unwrap_or_else(|e| e.into_inner());
                if arrivals.len() < MAX_ARRIVALS {
                    arrivals.push(pos);
                }
                drop(arrivals);
                for (&index, &block) in chunk_edits {
                    let index = index as usize;
                    if index < CHUNK_VOLUME {
                        // `Chunk::index` undone: x fastest, then z, then y.
                        let (x, z, y) = (index % CHUNK_SIZE_X, index / CHUNK_SIZE_X % CHUNK_SIZE_Z, index / (CHUNK_SIZE_X * CHUNK_SIZE_Z));
                        if packed.get(x, y, z) != block {
                            packed.set(x, y, z, block);
                        }
                    }
                }
            }
        }
        // **The water its holders hold**: what generation gives them, read off
        // the blocks as they now stand (`held::generated`), and every level
        // written since over it. A palette check per section finds the
        // holders, so a chunk with none costs a few dozen lookups.
        let mut held = primitive_shared::held::HeldCells::new();
        packed.cells_where(primitive_shared::held::holds, |x, y, z| {
            if primitive_shared::held::generated_at(x, y, z, |x, y, z| packed.get(x, y, z)) {
                // Full to the holder's own capacity: a lip at a lake's brim
                // holds the eighths over its top, not eight (`held::generated`).
                held.push((Chunk::index(x, y, z) as u32, primitive_shared::held::capacity(packed.get(x, y, z))));
            }
        });
        held.sort_unstable();
        if let Some(written) = self.held.read().unwrap_or_else(|e| e.into_inner()).get(&pos) {
            for (&index, &depth) in written {
                primitive_shared::held::set_level(&mut held, index, depth);
            }
        }
        let arc = Arc::new(packed);
        guard.chunks.insert(
            pos,
            CachedChunk {
                chunk: Arc::clone(&arc),
                held,
                last_access: AtomicU64::new(self.stamp()),
            },
        );
        self.evict_if_needed(&mut guard);
        arc
    }

    /// LRU eviction, per shard. Evicting is safe precisely because of the
    /// overlay: the chunk can be rebuilt on demand, edits and all.
    fn evict_if_needed(&self, shard: &mut Shard) {
        let per_shard_cap = (self.max_cached_chunks / SHARD_COUNT).max(8);
        if shard.chunks.len() <= per_shard_cap {
            return;
        }
        let overflow = shard.chunks.len() - per_shard_cap;
        let mut by_age: Vec<(ChunkPos, u64)> = shard
            .chunks
            .iter()
            .map(|(&pos, entry)| (pos, entry.last_access.load(Ordering::Relaxed)))
            .collect();
        by_age.sort_by_key(|&(_, t)| t);
        for (pos, _) in by_age.into_iter().take(overflow) {
            shard.chunks.remove(&pos);
            self.evicted_total.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// Applies an authoritative block change. Returns false if the
    /// coordinate is out of the world's vertical range.
    ///
    /// The edit is recorded in the overlay *first*, so it survives the
    /// chunk being evicted a moment later.
    ///
    /// **An overwrite, whatever the cell held.** Right for the water, the
    /// falling sand, a fire going out -- a mechanic that means "this cell is
    /// now that". Wrong for anything a player is paid for: a handler that read
    /// the cell, decided, and then wrote is two handlers that both read the
    /// same chest, both decided to break it, and both dropped it. Those ask
    /// [`World::replace_block`].
    pub fn set_block(&self, gx: i32, gy: i32, gz: i32, block: BlockId) -> bool {
        self.write_block(gx, gy, gz, None, block)
    }

    /// **Writes `block` only if the cell still holds `expected`**, and says
    /// whether it did: a compare-and-swap under the shard's write lock, the
    /// lock every write to that cell takes.
    ///
    /// Why it exists: every handler that pays a player for a change to a cell
    /// -- a break that drops the block, a slice that drops a handful, a cleaver
    /// pulled out of a table -- used to read the cell, check it, and then
    /// `set_block` unconditionally. Two players (or one player on two
    /// connections) acting on the same cell in the same instant both read the
    /// chest, both passed every check, both wrote air, and both were paid: a
    /// placed station broken twice was two stations. With this, only the one
    /// whose write lands on the cell it read is paid; the other is told what
    /// is really there. **Pay only when this answers true.**
    ///
    /// A cell in a chunk that is not cached is generated and cached first, so
    /// the comparison is always against the block the world serves. If the
    /// chunk is evicted in the instant between, this refuses rather than
    /// guess -- a refused edit is a correction the client applies, a guessed
    /// one is a block out of nothing.
    pub fn replace_block(&self, gx: i32, gy: i32, gz: i32, expected: BlockId, block: BlockId) -> bool {
        self.write_block(gx, gy, gz, Some(expected), block)
    }

    /// **Writes every cell of `cells` -- `(cell, expected, block)` -- only if
    /// every one of them still holds what it expects**, and says whether it
    /// did: [`World::replace_block`] for a thing that stands in several cells.
    /// All or nothing, under every shard lock the cells live in at once.
    ///
    /// Why it exists: a bed is two cells, a door two, a drying rack four and a
    /// lean-to fifteen, and each of their cells is the whole thing to a break
    /// -- broken at any one, it drops the thing and takes the rest with it. The
    /// break used to claim only the cell it was swung at. Two players breaking
    /// the two ends of one bed in the same instant each claimed their own end,
    /// each won, each dropped a bed, and each then found the other half already
    /// gone: one bed in, two out. A claim of every cell at once has one winner,
    /// and the other finds its own end already taken by the first.
    ///
    /// **The shard locks are taken in the order of their index**, every time.
    /// Two of these over cells in shards 3 and 7 would otherwise be able to take
    /// 3 and 7 from opposite ends and each wait on the other for ever; one
    /// order for every caller is the textbook answer, and the only other
    /// writer of a shard (`write_block`, `insert`) holds one shard at a time
    /// and never waits for a second, so it cannot close a cycle either. The
    /// overlay is taken after the shards, as `write_block` takes it.
    ///
    /// Weighed and rejected: **claiming one cell of the thing first** -- its
    /// anchor, with `replace_block` -- and letting only the winner take the
    /// rest. It needs every multi-cell thing to have one cell that both
    /// breakers agree on, and a lone half from an older save has none; and
    /// between the claim and the rest, any other writer (a collapse, the
    /// water, a mod) sees half a thing standing, which is the state this exists
    /// to make unreachable. One claim of the whole has neither problem.
    ///
    /// **A cell whose block is its expected one is compared and not
    /// written**: that is how a caller says "and this cell must still be what
    /// I read", for a cell it read to decide what to take but does not take.
    /// Written back over itself it would count as an edit (`is_edited`), which
    /// is what breaks a ruin chest's seal.
    ///
    /// A cell named twice is a caller's mistake: both would be compared with
    /// the block before either write, and the second write would win.
    pub fn replace_blocks(&self, cells: &[((i32, i32, i32), BlockId, BlockId)]) -> bool {
        let mut writes = Vec::with_capacity(cells.len());
        let mut kept = Vec::with_capacity(cells.len());
        for &((gx, gy, gz), expected, block) in cells {
            match self.prepare_write(gx, gy, gz, Some(expected), block) {
                Some(write) => {
                    writes.push(write);
                    kept.push(block == expected);
                }
                None => return false,
            }
        }
        debug_assert!(
            writes.iter().enumerate().all(|(i, a)| writes[..i].iter().all(|b| (a.pos, a.index) != (b.pos, b.index))),
            "replace_blocks was given one cell twice"
        );
        let mut order: Vec<usize> = writes.iter().map(|write| Self::shard_index(write.pos)).collect();
        order.sort_unstable();
        order.dedup();
        let mut guards: Vec<(usize, std::sync::RwLockWriteGuard<'_, Shard>)> = order
            .into_iter()
            .map(|shard| (shard, self.shards[shard].write().unwrap_or_else(|e| e.into_inner())))
            .collect();
        let guard_for = |pos: ChunkPos| {
            let shard = Self::shard_index(pos);
            guards.iter().position(|(held, _)| *held == shard).expect("every shard was locked above")
        };
        let at: Vec<usize> = writes.iter().map(|write| guard_for(write.pos)).collect();
        if !writes.iter().zip(&at).all(|(write, &g)| Self::holds_expected(&guards[g].1, write)) {
            return false;
        }
        let spilled: Vec<Option<bool>> = writes
            .iter()
            .zip(&at)
            .zip(&kept)
            .map(|((write, &g), &kept)| (!kept).then(|| self.write_locked(&mut guards[g].1, write)))
            .collect();
        drop(guards);
        for (write, spilled) in writes.iter().zip(spilled) {
            if let Some(spilled) = spilled {
                self.written(write, spilled);
            }
        }
        true
    }

    fn write_block(&self, gx: i32, gy: i32, gz: i32, expected: Option<BlockId>, block: BlockId) -> bool {
        let Some(write) = self.prepare_write(gx, gy, gz, expected, block) else {
            return false;
        };
        // **The overlay and the cached chunk are written under one hold of the
        // shard's lock**, and the comparison is made under it too. They used
        // to be written one after the other under separate locks, so two
        // writes to one cell could land in the overlay in one order and in the
        // cache in the other -- the cell served one block until the chunk was
        // evicted and another after. Shard, then overlay, is the order
        // `insert` already takes them in, so no new lock order is made.
        let shard = &self.shards[Self::shard_index(write.pos)];
        let mut guard = shard.write().unwrap_or_else(|e| e.into_inner());
        if !Self::holds_expected(&guard, &write) {
            return false;
        }
        let spilled = self.write_locked(&mut guard, &write);
        drop(guard);
        self.written(&write, spilled);
        true
    }

    /// Everything a write works out before it takes a lock: the cell taken
    /// into the range, what it really writes, and -- for a comparison -- the
    /// chunk generated, so there is a cell to compare. `None` past the
    /// world's height.
    fn prepare_write(&self, gx: i32, gy: i32, gz: i32, expected: Option<BlockId>, block: BlockId) -> Option<CellWrite> {
        if gy < 0 || gy as usize >= CHUNK_SIZE_Y {
            return None;
        }
        // **On a planet, the block taken into the range first**, here and in
        // every read beside this one (`cached_block`, `block_or_generate`,
        // `is_edited`). Everything the server keeps is in the range already
        // (`primitive_shared::wrap`), but a body standing a hand's width
        // west of the date line feels for the block east of its feet at an
        // x one past the range -- and an edit stored there, or a chunk
        // cached there, would be a second copy of the block the rest of the
        // world never sees. The identity on a plane.
        let gx = self.gen.wrap().wrap_block(gx, Row::of_block(gz));
        let block = self.left_in_the_snow(gx, gy, gz, block);
        let (pos, lx, lz) = ChunkPos::from_global(gx, gz);
        let index = Chunk::index(lx, gy as usize, lz) as u32;
        // The comparison needs the cell the world serves, which is the cached
        // chunk's: generated here, outside every lock, as `block_or_generate`
        // does.
        if expected.is_some() && self.cached(pos).is_none() {
            self.insert(self.generate(pos));
        }
        Some(CellWrite { at: (gx, gy, gz), pos, lx, lz, index, expected, block })
    }

    /// Under the shard's lock: whether the cell still holds what the write
    /// expects. Always for a plain overwrite; never for a chunk evicted since
    /// `prepare_write` cached it (see `replace_block`).
    fn holds_expected(shard: &Shard, write: &CellWrite) -> bool {
        let Some(expected) = write.expected else {
            return true;
        };
        shard.chunks.get(&write.pos).is_some_and(|entry| entry.chunk.get(write.lx, write.at.1 as usize, write.lz) == expected)
    }

    /// Under the shard's lock: the overlay and the cached chunk written.
    /// Answers whether the cell's held water was let go with its holder.
    ///
    /// `Arc::make_mut` clones only when another task is mid-send with the
    /// old version, which is exactly the behaviour we want: no reader ever
    /// sees a chunk mutate underneath it.
    fn write_locked(&self, shard: &mut Shard, write: &CellWrite) -> bool {
        let CellWrite { pos, lx, lz, index, block, at, .. } = *write;
        {
            let mut edits = self.edits.write().unwrap_or_else(|e| e.into_inner());
            edits.entry(pos).or_default().insert(index, block);
        }
        self.dirty.fetch_add(1, Ordering::Relaxed);
        let mut spilled = false;
        if let Some(entry) = shard.chunks.get_mut(&pos) {
            Arc::make_mut(&mut entry.chunk).set(lx, at.1 as usize, lz, block);
            *entry.last_access.get_mut() = self.stamp();
            // **Held water is the holder's**: a cell whose holder is gone holds
            // none. What the holder held is the writer's to put back as water
            // (`held::left_behind`); this only makes sure the layer never
            // keeps a level for a block that cannot hold it.
            if !primitive_shared::held::holds(block) && primitive_shared::held::level_at(&entry.held, index) > 0 {
                primitive_shared::held::set_level(&mut entry.held, index, 0);
                spilled = true;
            }
        }
        spilled
    }

    /// After the shard's lock is let go: the journal, and the held water a
    /// holder took with it.
    fn written(&self, write: &CellWrite, spilled: bool) {
        {
            // **The journal after the cache, not before it.** A reader takes
            // a serial, reads blocks, and later asks `edited_since` whether
            // its answer still holds. Journalled before the cache was
            // written, an edit could carry a serial the reader had already
            // taken while the reader still read the old block -- and then
            // nothing after that serial said the answer was stale.
            //
            // Under the journal's lock, so a serial and the entry that
            // carries it are never seen apart.
            let mut recent = self.recent_edits.lock().unwrap_or_else(|e| e.into_inner());
            let serial = self.edit_serial.fetch_add(1, Ordering::AcqRel) + 1;
            if recent.len() == RECENT_EDITS {
                recent.pop_front();
            }
            recent.push_back((serial, write.at));
        }
        if spilled {
            self.write_held(write.pos, write.index, write.at, 0);
        }
    }

    /// **How much water a cell holds beside its block** (`primitive_shared::held`),
    /// in eighths; `None` where the chunk is not loaded. Nought for every cell
    /// that is not a holder.
    pub fn held_water(&self, gx: i32, gy: i32, gz: i32) -> Option<u8> {
        if gy < 0 || gy as usize >= CHUNK_SIZE_Y {
            return Some(0);
        }
        let gx = self.gen.wrap().wrap_block(gx, Row::of_block(gz));
        let (pos, lx, lz) = ChunkPos::from_global(gx, gz);
        let shard = &self.shards[Self::shard_index(pos)];
        let guard = shard.read().unwrap_or_else(|e| e.into_inner());
        let entry = guard.chunks.get(&pos)?;
        Some(primitive_shared::held::level_at(&entry.held, Chunk::index(lx, gy as usize, lz) as u32))
    }

    /// **The cell as a body in it meets it** (`held::as_water`): the cached
    /// block, or the water a holder in it holds, as plain water at its level.
    /// What the breath, the waist and the anticheat's buoyancy read, so a
    /// flooded torch's cell is water to a swimmer's head and not a breath of
    /// air. The layer is read only for a holder, so a cell of anything else
    /// costs what `cached_block` costs.
    pub fn wet_block(&self, gx: i32, gy: i32, gz: i32) -> Option<BlockId> {
        let block = self.cached_block(gx, gy, gz)?;
        if !primitive_shared::held::holds(block) {
            return Some(block);
        }
        Some(primitive_shared::held::as_water(block, self.held_water(gx, gy, gz).unwrap_or(0)))
    }

    /// Writes the water a holder holds, and tells the clients on the next tick
    /// ([`World::take_held_changes`]). False out of the world's height or where
    /// the cell holds no holder.
    pub fn set_held_water(&self, gx: i32, gy: i32, gz: i32, depth: u8) -> bool {
        if gy < 0 || gy as usize >= CHUNK_SIZE_Y {
            return false;
        }
        let gx = self.gen.wrap().wrap_block(gx, Row::of_block(gz));
        let Some(holder) = self.cached_block(gx, gy, gz).filter(|&b| primitive_shared::held::holds(b)) else {
            return false;
        };
        let depth = depth.min(primitive_shared::held::capacity(holder));
        let (pos, lx, lz) = ChunkPos::from_global(gx, gz);
        let index = Chunk::index(lx, gy as usize, lz) as u32;
        {
            let shard = &self.shards[Self::shard_index(pos)];
            let mut guard = shard.write().unwrap_or_else(|e| e.into_inner());
            if let Some(entry) = guard.chunks.get_mut(&pos) {
                primitive_shared::held::set_level(&mut entry.held, index, depth);
            }
        }
        self.write_held(pos, index, (gx, gy, gz), depth);
        true
    }

    /// Into the overlay, the journal of what to tell, and the count of what
    /// is unsaved.
    fn write_held(&self, pos: ChunkPos, index: u32, at: (i32, i32, i32), depth: u8) {
        self.held.write().unwrap_or_else(|e| e.into_inner()).entry(pos).or_default().insert(index, depth);
        self.held_changes.lock().unwrap_or_else(|e| e.into_inner()).push((at, depth));
        self.dirty.fetch_add(1, Ordering::Relaxed);
    }

    /// Every cell of a cached chunk that holds water, for the message that
    /// follows the chunk to a client (`ServerMessage::HeldWater`). Empty for a
    /// chunk that is not cached or holds none.
    pub fn held_in(&self, pos: ChunkPos) -> primitive_shared::held::HeldCells {
        let shard = &self.shards[Self::shard_index(pos)];
        let guard = shard.read().unwrap_or_else(|e| e.into_inner());
        guard.chunks.get(&pos).map(|entry| entry.held.clone()).unwrap_or_default()
    }

    /// The held levels written since the last call, for the tick to send.
    pub fn take_held_changes(&self) -> Vec<HeldChange> {
        std::mem::take(&mut *self.held_changes.lock().unwrap_or_else(|e| e.into_inner()))
    }

    /// **What `set_block` writes for `block` here**: `block` -- except air
    /// written over a thing standing in the snow (`drift::holds_drift`: a
    /// stool, a crop, a torch, a cell of a rack or a bed, a sapling, a
    /// bush), which is the snow it stood in (`drift::left_behind`), level
    /// with the field round it.
    ///
    /// "Яма, где вещь пропала не от удара": the player's break was the one
    /// removal that left the snow (`net::connection`), and a torch that
    /// burnt away, a crop a boar ate, the other three cells of a rack, the
    /// sapling a tree grew out of, each left a pit the thing's shape in a
    /// white field until the next snowfall happened to visit the column.
    /// The snow in a thing's cell is not the thing's -- it is stored nowhere
    /// and read off the field round it -- so "nothing here now" over a thing
    /// in the snow *means* the field's snow, whoever says it.
    ///
    /// **Only over a thing.** Air written over snow is snow dug, shovelled,
    /// melted by a fire or thawed, and stays air; air over air, over ground
    /// or over water is what it says. A chunk loaded or generated is not
    /// written through here at all.
    ///
    /// Weighed and rejected: **the rule at every caller that removes a
    /// thing**, as the break handler has it. A dozen places do, the growth,
    /// the animals, the wildfire, the racks and the beds among them, and the
    /// next one written would be the next pit. And **this, with the
    /// broadcast left saying air**: every caller tells the clients what it
    /// asked for, so `broadcast_block` and `broadcast_changes` read back
    /// what was written for an air change (`Context`'s choke points), or
    /// the clients would draw the pit the server no longer has.
    fn left_in_the_snow(&self, gx: i32, gy: i32, gz: i32, block: BlockId) -> BlockId {
        use primitive_shared::{drift, types::BLOCK_AIR};
        if block != BLOCK_AIR {
            return block;
        }
        match self.cached_block(gx, gy, gz) {
            Some(was) if drift::holds_drift(was) => drift::left_behind(was, |dx, dy, dz| {
                self.cached_block(gx + dx, gy + dy, gz + dz).unwrap_or(BLOCK_AIR)
            }),
            _ => block,
        }
    }

    /// Whether anything has ever been written to this cell since the
    /// world was generated -- by a player, a fire, falling sand, or a
    /// ruin chest being opened (see `unseal_ruin_chest`, which is what
    /// asks). An edit that wrote the same block back still counts: that
    /// is the whole use of it.
    pub fn is_edited(&self, gx: i32, gy: i32, gz: i32) -> bool {
        if gy < 0 || gy as usize >= CHUNK_SIZE_Y {
            return false;
        }
        let (pos, lx, lz) = ChunkPos::from_global(self.gen.wrap().wrap_block(gx, Row::of_block(gz)), gz);
        let index = Chunk::index(lx, gy as usize, lz) as u32;
        let edits = self.edits.read().unwrap_or_else(|e| e.into_inner());
        edits.get(&pos).is_some_and(|chunk| chunk.contains_key(&index))
    }

    /// The generator this world's terrain comes from, for a question
    /// only it can answer -- what a ruin's chest was left holding.
    pub fn generator(&self) -> &WorldGen {
        &self.gen
    }

    /// Block lookup that only consults the cache; `None` means "not
    /// loaded, and I'm not going to generate it to find out".
    /// One column of a cached chunk, for the sweep (`Cells`): the chunk is
    /// asked for once and read down, as the client's store does.
    pub fn cached_column(&self, gx: i32, gz: i32) -> Option<WorldColumn> {
        let (pos, lx, lz) = ChunkPos::from_global(self.gen.wrap().wrap_block(gx, Row::of_block(gz)), gz);
        Some(WorldColumn { chunk: self.cached(pos)?, lx, lz })
    }

    pub fn cached_block(&self, gx: i32, gy: i32, gz: i32) -> Option<BlockId> {
        if gy < 0 || gy as usize >= CHUNK_SIZE_Y {
            return None;
        }
        let (pos, lx, lz) = ChunkPos::from_global(self.gen.wrap().wrap_block(gx, Row::of_block(gz)), gz);
        let chunk = self.cached(pos)?;
        Some(chunk.get(lx, gy as usize, lz))
    }

    pub fn stats(&self) -> WorldStats {
        let cached_chunks = self
            .shards
            .iter()
            .map(|s| s.read().unwrap_or_else(|e| e.into_inner()).chunks.len())
            .sum();
        let edits = self.edits.read().unwrap_or_else(|e| e.into_inner());
        WorldStats {
            cached_chunks,
            edited_chunks: edits.len(),
            edited_blocks: edits.values().map(|m| m.len()).sum(),
            generated_total: self.generated_total.load(Ordering::Relaxed),
            evicted_total: self.evicted_total.load(Ordering::Relaxed),
            unsaved_edits: self.dirty.load(Ordering::Relaxed),
        }
    }

    pub fn has_unsaved_changes(&self) -> bool {
        self.dirty.load(Ordering::Relaxed) > 0
    }

    fn save_path(dir: &Path) -> PathBuf {
        dir.join("edits.bin")
    }

    /// Writes the edit overlay to disk. Atomic: written to a temp file and
    /// renamed, so a crash mid-save can't leave a truncated world behind.
    pub fn save(&self, dir: &Path) -> std::io::Result<usize> {
        std::fs::create_dir_all(dir)?;

        // **Copied here, sorted and serialised later** (`stores::put_later`):
        // a save takes its picture with the whole game held still, and on a
        // world of two hundred thousand edits the sort and the bincode were
        // nine tenths of that pause. The copy is the picture; the rest can
        // happen once the game is moving again.
        let mut payload = {
            let edits = self.edits.read().unwrap_or_else(|e| e.into_inner());
            SaveFile {
                version: SAVE_FORMAT_VERSION,
                seed: self.gen.seed(),
                edits: edits
                    .iter()
                    .map(|(&pos, blocks)| (pos, blocks.iter().map(|(&i, &b)| (i, b)).collect::<Vec<(u32, BlockId)>>()))
                    .collect(),
            }
        };
        let block_count: usize = payload.edits.iter().map(|(_, v)| v.len()).sum();

        let final_path = Self::save_path(dir);
        crate::stores::put_later(&final_path, move || {
            for (_, v) in &mut payload.edits {
                v.sort_unstable(); // stable file bytes for the same world
            }
            bincode::serialize(&payload).map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))
        })?;

        // **The held water beside it**, the same way: written whole, then
        // renamed over the old one.
        let held = {
            let held = self.held.read().unwrap_or_else(|e| e.into_inner());
            HeldFile {
                version: HELD_FORMAT_VERSION,
                held: held
                    .iter()
                    .map(|(&pos, cells)| {
                        let mut v: Vec<(u32, u8)> = cells.iter().map(|(&i, &d)| (i, d)).collect();
                        v.sort_unstable();
                        (pos, v)
                    })
                    .collect(),
            }
        };
        let bytes = bincode::serialize(&held).map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        let held_path = dir.join(HELD_FILE);
        crate::stores::put(&held_path, &bytes)?;

        self.dirty.store(0, Ordering::Relaxed);
        Ok(block_count)
    }

    /// Reads the held water's overlay back (`HELD_FILE`). A missing file is a
    /// world with none, which every world saved before it is.
    fn load_held(&self, dir: &Path) -> std::io::Result<()> {
        let bytes = match std::fs::read(dir.join(HELD_FILE)) {
            Ok(b) => b,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(e),
        };
        let file: HeldFile = bincode::deserialize(&bytes).map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        if file.version != HELD_FORMAT_VERSION {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                format!("held water is format v{}, this server speaks v{}", file.version, HELD_FORMAT_VERSION),
            ));
        }
        let mut held = self.held.write().unwrap_or_else(|e| e.into_inner());
        for (pos, cells) in file.held {
            held.entry(pos).or_default().extend(cells);
        }
        Ok(())
    }

    /// Loads a previously saved overlay. A missing file is not an error
    /// (that's just a brand new world).
    pub fn load(&self, dir: &Path) -> std::io::Result<usize> {
        let path = Self::save_path(dir);
        let bytes = match std::fs::read(&path) {
            Ok(b) => b,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(0),
            Err(e) => return Err(e),
        };
        let save: SaveFile = bincode::deserialize(&bytes)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        if save.version != SAVE_FORMAT_VERSION {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                format!(
                    "world save is format v{}, this server speaks v{}",
                    save.version, SAVE_FORMAT_VERSION
                ),
            ));
        }
        if save.seed != self.gen.seed() {
            eprintln!(
                "warning: world save was generated with seed {} but settings say {} -- \
                 terrain under existing edits will not match",
                save.seed,
                self.gen.seed()
            );
        }

        self.load_held(dir)?;
        let mut count = 0;
        {
            let mut edits = self.edits.write().unwrap_or_else(|e| e.into_inner());
            for (pos, blocks) in save.edits {
                let entry = edits.entry(pos).or_default();
                for (index, block) in blocks {
                    entry.insert(index, block);
                    count += 1;
                }
            }
        }
        let framed = self.frame_lone_racks();
        if framed > 0 {
            println!("[world] {framed} lone drying rack(s) from an older save are hide frames now");
        }
        let cleared = self.clear_old_lean_tos();
        if cleared > 0 {
            println!("[world] {cleared} cell(s) of two-cell lean-tos from an older build are gone");
        }
        let retired = self.replace_retired_blocks();
        if retired > 0 {
            println!("[world] {retired} block(s) the game no longer has are what they became (a barter stall is a chest)");
        }
        Ok(count)
    }

    /// **Every block the game no longer has becomes what it is now**, as the
    /// world is read (`types::retired_as`). Answers how many.
    ///
    /// The barter stall is the one there is: each becomes a chest in its own
    /// cell, facing the way it faced. The container store keys by the cell,
    /// so the counter and the till -- the first twenty squares of the
    /// chest-sized inventory the stall kept there -- are the chest's squares
    /// now, with nothing spilled and nothing to be told. Only edits are
    /// asked, because nothing generates a stall.
    ///
    /// **Here, once, for the frames' reason** (`frame_lone_racks`): rewritten
    /// lazily, an untouched old stall would stay a block with no row in
    /// `blocks`, which draws as nothing anybody made and breaks into nothing.
    fn replace_retired_blocks(&self) -> usize {
        let mut old = Vec::new();
        {
            let edits = self.edits.read().unwrap_or_else(|e| e.into_inner());
            for (pos, cells) in edits.iter() {
                for (&index, &block) in cells {
                    let Some(now) = primitive_shared::types::retired_as(block) else {
                        continue;
                    };
                    let index = index as usize;
                    let x = index % CHUNK_SIZE_X;
                    let z = (index / CHUNK_SIZE_X) % CHUNK_SIZE_Z;
                    let y = index / (CHUNK_SIZE_X * CHUNK_SIZE_Z);
                    let at = (pos.x * CHUNK_SIZE_X as i32 + x as i32, y as i32, pos.z * CHUNK_SIZE_Z as i32 + z as i32);
                    old.push((at, now));
                }
            }
        }
        for &((x, y, z), now) in &old {
            self.set_block(x, y, z, now);
        }
        old.len()
    }

    /// **A lean-to of two cells, from a build before the hut had fifteen, is
    /// taken down** as the world is read. Answers how many cells.
    ///
    /// Its two cells read now as the hut's mouth and middle (`lean_to::PARTS`),
    /// and the middle draws the whole hut: fifteen cells of thatch over two
    /// that collide, a roof a player walks through. Growing it into fifteen
    /// is the rack's rejected answer again -- a tent put up against a wall
    /// has no room to grow -- and a one-night shelter is worth less than the
    /// question: it would have fallen in the next morning anyway. Only edits
    /// are asked, because nothing generates a lean-to.
    fn clear_old_lean_tos(&self) -> usize {
        use primitive_shared::lean_to;
        let mut old = Vec::new();
        {
            let edits = self.edits.read().unwrap_or_else(|e| e.into_inner());
            let at_of = |pos: &ChunkPos, index: u32| {
                let index = index as usize;
                let x = index % CHUNK_SIZE_X;
                let z = (index / CHUNK_SIZE_X) % CHUNK_SIZE_Z;
                let y = index / (CHUNK_SIZE_X * CHUNK_SIZE_Z);
                (pos.x * CHUNK_SIZE_X as i32 + x as i32, y as i32, pos.z * CHUNK_SIZE_Z as i32 + z as i32)
            };
            let edited = |cell: (i32, i32, i32)| {
                if cell.1 < 0 || cell.1 as usize >= CHUNK_SIZE_Y {
                    return None;
                }
                let (pos, lx, lz) = ChunkPos::from_global(cell.0, cell.2);
                edits.get(&pos).and_then(|chunk| chunk.get(&(Chunk::index(lx, cell.1 as usize, lz) as u32))).copied()
            };
            for (pos, cells) in edits.iter() {
                for (&index, &block) in cells {
                    let at = at_of(pos, index);
                    if lean_to::is_lean_to(block) && !lean_to::whole(at, block, edited) {
                        old.push(at);
                    }
                }
            }
        }
        for &(x, y, z) in &old {
            self.set_block(x, y, z, primitive_shared::types::BLOCK_AIR);
        }
        old.len()
    }

    /// **Every lone cell of a drying rack becomes a hide frame**, as the
    /// world is read. Answers how many.
    ///
    /// A save from before the rack of two by two -- or from before the hide
    /// frame came back -- holds racks of one cell, which were the frame in
    /// all but id (`types::BLOCK_HIDE_FRAME`). They become it here, with
    /// their facing and their skin bit (`RACK_LOADED` is the same bit on
    /// both), in the same cell: the container store and the rack file key by
    /// the cell, so whatever was laced in one is still in it and still
    /// drying, and nothing else has to be told.
    ///
    /// **Here, once, and not wherever a rack is next touched.** The lazy
    /// way was the first sketch -- rewrite a lone cell the next time the
    /// server looks at it -- and it leaves an untouched old rack to be
    /// broken as the big rack's item, opened at the wrong cell (a loaded
    /// lone cell carries `RACK_TOP`, and `rack_anchor` reads that as "the
    /// cell under me"), and taking larder goods it was never built for.
    ///
    /// **Whole is asked of the world as it will be**, edits over terrain:
    /// a rack a player built is four edits, but the test world's generator
    /// draws whole racks of its own, and a cell of one of those that a
    /// player's goods rewrote is an edit whose partners are terrain. The
    /// terrain is generated only for a rack cell that needs it -- a handful
    /// of chunks in the rare save that has one -- and kept for the pass.
    fn frame_lone_racks(&self) -> usize {
        use primitive_shared::types::{
            block_kind, rack_whole, BLOCK_DRYING_RACK, BLOCK_HIDE_FRAME, KIND_MASK,
        };
        // A cell: `rack_whole` asks through an `Fn`, and the terrain it fills
        // on the way is a cache, not a result.
        let terrain: std::cell::RefCell<HashMap<ChunkPos, Chunk>> = std::cell::RefCell::new(HashMap::new());
        let mut lone = Vec::new();
        {
            let edits = self.edits.read().unwrap_or_else(|e| e.into_inner());
            let racks: Vec<((i32, i32, i32), BlockId)> = edits
                .iter()
                .flat_map(|(pos, cells)| {
                    cells.iter().filter(|(_, &block)| block_kind(block) == BLOCK_DRYING_RACK).map(move |(&index, &block)| {
                        let index = index as usize;
                        let x = index % CHUNK_SIZE_X;
                        let z = (index / CHUNK_SIZE_X) % CHUNK_SIZE_Z;
                        let y = index / (CHUNK_SIZE_X * CHUNK_SIZE_Z);
                        let at = (
                            pos.x * CHUNK_SIZE_X as i32 + x as i32,
                            y as i32,
                            pos.z * CHUNK_SIZE_Z as i32 + z as i32,
                        );
                        (at, block)
                    })
                })
                .collect();
            for (at, block) in racks {
                let whole = rack_whole(at, block, |cell| {
                    if cell.1 < 0 || cell.1 as usize >= CHUNK_SIZE_Y {
                        return None;
                    }
                    let (pos, lx, lz) = ChunkPos::from_global(cell.0, cell.2);
                    let index = Chunk::index(lx, cell.1 as usize, lz);
                    if let Some(&edited) = edits.get(&pos).and_then(|chunk| chunk.get(&(index as u32))) {
                        return Some(edited);
                    }
                    let mut terrain = terrain.borrow_mut();
                    let chunk = terrain.entry(pos).or_insert_with(|| self.gen.generate_chunk(pos));
                    chunk.blocks.get(index).copied()
                });
                if !whole {
                    lone.push((at, block));
                }
            }
        }
        for &(at, block) in &lone {
            // The kind swapped and every bit above it kept: the facing and
            // the skin. `RACK_FAR` and the goods bits are never set on a
            // lone cell -- `rack_goods` is only written on a whole rack.
            self.set_block(at.0, at.1, at.2, (block & !KIND_MASK) | BLOCK_HIDE_FRAME);
        }
        lone.len()
    }
}

/// Lets the falling-block simulation read and write the world without
/// knowing about shards, caching or the edit overlay.
impl crate::logic::falling::BlockWorld for World {
    fn block(&self, gx: i32, gy: i32, gz: i32) -> Option<BlockId> {
        self.cached_block(gx, gy, gz)
    }

    fn set(&self, gx: i32, gy: i32, gz: i32, block: BlockId) {
        self.set_block(gx, gy, gz, block);
    }

    fn held(&self, gx: i32, gy: i32, gz: i32) -> Option<u8> {
        self.held_water(gx, gy, gz)
    }

    fn set_held(&self, gx: i32, gy: i32, gz: i32, depth: u8) {
        self.set_held_water(gx, gy, gz, depth);
    }

    fn keeps_held(&self) -> bool {
        true
    }

    /// Straight from the generator: a pure function of the seed and the
    /// column, so it costs noise and no lock. The spawner asks it once per
    /// attempt -- see `BlockWorld::biome`.
    fn biome(&self, gx: i32, gz: i32) -> Option<primitive_shared::worldgen::Biome> {
        Some(self.biome_at(gx, gz))
    }

    /// The same, for the two numbers the biome is made of. See
    /// `BlockWorld::climate` for why the wildfire asks this at all.
    fn climate(&self, gx: i32, gy: i32, gz: i32) -> Option<(f32, f32)> {
        Some(self.climate_at(gx, gy, gz))
    }

    fn wrap(&self) -> primitive_shared::wrap::Wrap {
        World::wrap(self)
    }

    /// The seed's summer here, now. See `World::drought_at`.
    fn drought(&self, gx: i32, gy: i32, gz: i32) -> f32 {
        self.drought_at(gx, gy, gz)
    }
}

/// A column of the server's cached world, as the engine's sweep reads one.
pub struct WorldColumn {
    chunk: Arc<PackedChunk>,
    lx: usize,
    lz: usize,
}

impl primitive_shared::collider::CellColumn for WorldColumn {
    /// Outside the world is air, as the client's column answers.
    #[inline]
    fn block(&self, y: i32) -> BlockId {
        if y < 0 || y as usize >= CHUNK_SIZE_Y {
            return primitive_shared::types::BLOCK_AIR;
        }
        self.chunk.get(self.lx, y as usize, self.lz)
    }
}

/// **The server's world is cells to the same sweep the client walks**
/// (`bad_engine_voxel::collide`, over `collider::BodyBoxes`), so what a body
/// can walk into is asked of one function on both sides; the client's
/// `physics_anticheat_agreement_tests` hold the two to the same boxes.
impl primitive_shared::collider::Cells for World {
    type Column<'a> = WorldColumn;
    #[inline]
    fn column(&self, bx: i32, bz: i32) -> Option<WorldColumn> {
        self.cached_column(bx, bz)
    }
    #[inline]
    fn block_at(&self, x: i32, y: i32, z: i32) -> Option<BlockId> {
        self.cached_block(x, y, z)
    }
}

#[cfg(test)]
#[path = "world_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "loading_tests.rs"]
mod loading_tests;

/// The file beside a planet world's save that holds where it is cut from
/// the planet. See `laid_planet`.
pub const ORIGIN_FILE: &str = "origin.txt";
/// ...and the one that holds where a player without a bed wakes.
pub const SPAWN_FILE: &str = "spawn.txt";

/// **A planet world's generator and spawn, searched for once in its life.**
///
/// Both searches used to run at every start of the server: the cut
/// (`WorldGen::landed_at`, or the zone's coast search with no landing) and
/// the spawn (`WorldGen::spawn_column`). On the Earth-sized planet, at the
/// owner's own world 70.4° north, the first read nine thousand columns and
/// found no dry ground, the second three kilometres of ground nobody could
/// wake on: 108 s and 66 s, measured on a busy machine, every time the
/// world was opened. Now the answers are written beside the save and read
/// back.
///
/// **Which search a world is cut with is a fact about the world, not about
/// this build.** A save made before the cut was stored is one whose
/// buildings stand on `landed_at`'s ground, so it is cut with `landed_at`
/// -- slowly, once -- and that answer is stored. Only a world with nothing
/// saved yet gets the bounded searches (`WorldGen::laid_new`), which may
/// put it somewhere else. Told apart by the files a save writes: a world
/// that was played and never saved has nothing standing to move.
///
/// The spawn is stored for the same reason and is the number the search
/// gives. `PRIMITIVE_TEST_SPAWN` is a request for a different one, so with
/// it set nothing is read or written.
fn laid_planet(
    seed: u32,
    preset: primitive_shared::worldgen::Preset,
    zone: primitive_shared::worldgen::Zone,
    size: primitive_shared::worldgen::PlanetSize,
    landing: Option<(f64, f64)>,
    edition: Option<primitive_shared::worldgen::Edition>,
    dir: Option<&std::path::Path>,
) -> (WorldGen, (i32, i32)) {
    use primitive_shared::worldgen::making::{self, Stage};
    use primitive_shared::worldgen::Scale;
    let stored = dir.and_then(|d| read_origin(&d.join(ORIGIN_FILE)));
    // **Where the making is, for the screen waiting on it** (`making`):
    // each stage begun here, and the seam's own share told by its search.
    // A world whose origin and spawn are both read back reports nothing,
    // so opening an old world shows no stages it is not going through.
    let reports = stored.is_none() || dir.is_none_or(|d| !d.join(SPAWN_FILE).exists());
    let report = |stage: Stage| {
        if reports {
            making::report(stage, 0.0);
        }
    };
    report(Stage::Landing);
    let gen = match stored {
        Some(origin) => {
            let gen = WorldGen::with_origin(seed, preset, zone, Scale::Planet, size, origin);
            // **A globe whose file has no seam** -- written by a build
            // before the seam was kept -- finds it now, once, and keeps
            // it: the next start reads it back like any other.
            if origin.edition == primitive_shared::worldgen::Edition::Globe && origin.seam.is_none() {
                if let Some(d) = dir {
                    if let Err(e) = write_origin(&d.join(ORIGIN_FILE), gen.origin()) {
                        eprintln!("[world] could not keep the world's seam: {e}");
                    }
                }
            }
            gen
        }
        None => {
            // **A server with no folder at all -- a test's, a scenario's --
            // is a world made now**, and is cut the way a new world is.
            // It used to keep the old search, because the date-line
            // scenarios went red under the new one and nobody had found
            // why; that left every scenario playing a cut no new world
            // has. The why was the harness's, not the game's: the new cut
            // put the line past half a lap from the spawn, and a teleport
            // lands on the copy nearest the player (see `Scenario::
            // stand_at`). One path for both, so what the scenarios play
            // is what a friend joining a new planet world gets.
            let saved_before = dir.is_some_and(|d| d.join("players.bin").exists() || d.join("edits.bin").exists());
            let gen = if saved_before {
                WorldGen::with_planet_landed(seed, preset, zone, Scale::Planet, size, landing)
            } else {
                let edition = edition.unwrap_or_else(primitive_shared::worldgen::Edition::for_new_worlds);
                WorldGen::laid_new_in(edition, seed, preset, zone, Scale::Planet, size, landing)
            };
            if let Some(d) = dir {
                if let Err(e) = write_origin(&d.join(ORIGIN_FILE), gen.origin()) {
                    eprintln!("[world] could not keep the world's origin: {e}");
                }
            }
            gen
        }
    };
    let forced = std::env::var_os("PRIMITIVE_TEST_SPAWN").is_some();
    let spawn_file = dir.filter(|_| !forced).map(|d| d.join(SPAWN_FILE));
    let spawn = match spawn_file.as_deref().and_then(read_spawn) {
        Some(spawn) => spawn,
        None => {
            // The seam first, if this is a globe whose seam is not kept
            // yet, then the planet's rivers, each a stage of its own: the
            // spawn search would ask for both on its first column, and
            // the screen would say "a place to wake" through all three.
            report(Stage::Seam);
            let _ = gen.seam();
            report(Stage::Rivers);
            gen.lay_rivers();
            report(Stage::Spawn);
            let spawn = gen.spawn_column();
            if let Some(path) = &spawn_file {
                if let Err(e) = write_text(path, format!("{} {}\n", spawn.0, spawn.1)) {
                    eprintln!("[world] could not keep the spawn: {e}");
                }
            }
            spawn
        }
    };
    if reports {
        making::finish();
    }
    (gen, spawn)
}

fn write_text(path: &std::path::Path, text: String) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    crate::stores::replace_synced(path, text.as_bytes())
}

/// `x z degrees` and, for a world landed from orbit, `latitude longitude`
/// on a second line -- written with Rust's shortest round-trip formatting,
/// so the mark read back is the mark that was written, bit for bit -- and,
/// for a world drawn by any edition but the first, `edition <name>` on a
/// third (`worldgen::Edition`).
///
/// **The edition is a third line, the second left empty for a world with no
/// landing**, so the file a build before the editions reads back is still
/// the cut it understood. A file with no third line is the first edition:
/// every planet whose origin was written before there were editions.
///
/// **A globe's seam is a fourth line**, `seam <north> <drowned> <leans>`
/// (`SeamPath::to_text`), after the edition, which a globe always has. A
/// build before it reads three lines and stops; a globe's file without it
/// is a globe whose seam is found again, once, and then kept
/// (`laid_planet`).
fn write_origin(path: &std::path::Path, origin: primitive_shared::worldgen::WorldOrigin) -> std::io::Result<()> {
    let mut text = format!("{} {} {}\n", origin.planet_origin.0, origin.planet_origin.1, origin.origin_degrees);
    if let Some((latitude, longitude)) = origin.landed {
        text.push_str(&format!("{latitude:?} {longitude:?}\n"));
    }
    if origin.edition != primitive_shared::worldgen::Edition::Waves {
        if origin.landed.is_none() {
            text.push('\n');
        }
        text.push_str(&format!("edition {}\n", origin.edition.name()));
        if let Some(seam) = origin.seam {
            text.push_str(&format!("seam {}\n", seam.to_text()));
        }
    }
    write_text(path, text)
}

fn read_origin(path: &std::path::Path) -> Option<primitive_shared::worldgen::WorldOrigin> {
    use primitive_shared::worldgen::Edition;
    let text = std::fs::read_to_string(path).ok()?;
    let mut lines = text.lines();
    let first: Vec<i32> = lines.next()?.split_whitespace().map(str::parse).collect::<Result<_, _>>().ok()?;
    let [x, z, degrees] = first[..] else { return None };
    let landed = match lines.next().map(str::trim).filter(|l| !l.is_empty()) {
        Some(line) => {
            let pair: Vec<f64> = line.split_whitespace().map(str::parse).collect::<Result<_, _>>().ok()?;
            let [latitude, longitude] = pair[..] else { return None };
            Some((latitude, longitude))
        }
        None => None,
    };
    let edition = match lines.next().map(str::trim).and_then(|l| l.strip_prefix("edition")) {
        // An edition this build has never heard of is a world it cannot
        // draw: no origin at all, rather than a wrong one.
        Some(name) => Edition::parse(name.trim())?,
        None => Edition::Waves,
    };
    let seam = match lines.next().map(str::trim).and_then(|l| l.strip_prefix("seam")) {
        // A seam line that does not read is a cut this build cannot place:
        // no origin, as for an unknown edition, rather than a seam searched
        // again somewhere else under the world's rafts.
        Some(text) => Some(primitive_shared::worldgen::SeamPath::parse(text)?),
        None => None,
    };
    Some(primitive_shared::worldgen::WorldOrigin { planet_origin: (x, z), origin_degrees: degrees, landed, edition, seam })
}

fn read_spawn(path: &std::path::Path) -> Option<(i32, i32)> {
    let text = std::fs::read_to_string(path).ok()?;
    let pair: Vec<i32> = text.split_whitespace().map(str::parse).collect::<Result<_, _>>().ok()?;
    let [x, z] = pair[..] else { return None };
    Some((x, z))
}

#[cfg(test)]
mod origin_tests {
    use super::*;
    use primitive_shared::worldgen::{PlanetSize, Preset, Zone};

    fn scratch(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("primitive-origin-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn a_saved_planet_world_reopens_with_the_same_origin_and_spawn_without_searching() {
        let dir = scratch("reopen");
        let landing = Some((-12.0, 100.0));
        let (first, spawn) = laid_planet(7, Preset::Normal, Zone::Temperate, PlanetSize::Small, landing, None, Some(&dir));
        assert!(dir.join(ORIGIN_FILE).is_file() && dir.join(SPAWN_FILE).is_file());
        let started = std::time::Instant::now();
        let (again, spawn_again) = laid_planet(7, Preset::Normal, Zone::Temperate, PlanetSize::Small, landing, None, Some(&dir));
        let took = started.elapsed();
        assert_eq!(again.origin(), first.origin());
        assert_eq!(spawn_again, spawn);
        // Read back, not searched: building a generator from three numbers
        // and reading two files is nothing next to a search.
        assert!(took < std::time::Duration::from_secs(2), "reopening searched again: {took:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_save_made_before_the_origin_was_kept_is_cut_where_it_always_was() {
        // A world already played stands on `landed_at`'s ground; the bounded
        // search must not move it.
        let dir = scratch("old");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("players.bin"), b"").unwrap();
        let landing = Some((45.0, 170.0));
        let (gen, _) = laid_planet(7, Preset::Normal, Zone::Temperate, PlanetSize::Small, landing, None, Some(&dir));
        let old = WorldGen::with_planet(7, Preset::Normal, Zone::Temperate, primitive_shared::worldgen::Scale::Planet, PlanetSize::Small)
            .landed_at(45.0, 170.0);
        assert_eq!(gen.origin(), old.origin());
        assert_eq!(read_origin(&dir.join(ORIGIN_FILE)), Some(old.origin()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_server_with_no_folder_cuts_its_world_the_way_a_new_world_is_cut() {
        // What every scenario plays has to be what a friend joining a new
        // planet world gets; the old search here hid the cut new worlds have
        // from every test of the date line.
        for landing in [None, Some((-12.0, 100.0))] {
            let (gen, _) = laid_planet(7, Preset::Normal, Zone::Temperate, PlanetSize::Small, landing, None, None);
            let new = WorldGen::laid_new(7, Preset::Normal, Zone::Temperate, primitive_shared::worldgen::Scale::Planet, PlanetSize::Small, landing);
            assert_eq!(gen.origin(), new.origin(), "landing {landing:?}");
        }
    }

    #[test]
    fn an_origin_is_read_back_exactly_as_it_was_written() {
        let dir = scratch("text");
        let origin = primitive_shared::worldgen::WorldOrigin {
            planet_origin: (-123_456, 7_890),
            origin_degrees: 70,
            landed: Some((70.408_370_971_679_69, 81.445_777_893_066_4)),
            edition: primitive_shared::worldgen::Edition::Waves,
            seam: None,
        };
        write_origin(&dir.join(ORIGIN_FILE), origin).unwrap();
        assert_eq!(read_origin(&dir.join(ORIGIN_FILE)), Some(origin));
        let unlanded = primitive_shared::worldgen::WorldOrigin { landed: None, ..origin };
        write_origin(&dir.join(ORIGIN_FILE), unlanded).unwrap();
        assert_eq!(read_origin(&dir.join(ORIGIN_FILE)), Some(unlanded));
        // Every later edition by its name, the globe among them: a globe
        // read back as anything else is a cylinder drawn under its edits.
        for edition in [primitive_shared::worldgen::Edition::Catchments, primitive_shared::worldgen::Edition::Globe] {
            for landed in [None, origin.landed] {
                let drained = primitive_shared::worldgen::WorldOrigin { landed, edition, ..origin };
                write_origin(&dir.join(ORIGIN_FILE), drained).unwrap();
                assert_eq!(read_origin(&dir.join(ORIGIN_FILE)), Some(drained));
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_origin_file_without_an_edition_is_still_waves() {
        // What every planet already on a disk has: the cut and no edition.
        // Its unexplored chunks must come out of the generator its explored
        // ones did, or its rivers stop dead at the edge of the explored map.
        let dir = scratch("before_editions");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(ORIGIN_FILE), "-123456 7890 70\n").unwrap();
        let origin = read_origin(&dir.join(ORIGIN_FILE)).unwrap();
        assert_eq!(origin.edition, primitive_shared::worldgen::Edition::Waves);
        std::fs::write(dir.join(ORIGIN_FILE), "-123456 7890 70\n70.5 81.25\n").unwrap();
        assert_eq!(read_origin(&dir.join(ORIGIN_FILE)).unwrap().edition, primitive_shared::worldgen::Edition::Waves);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// **A globe's seam is the file's, not a search's**: the seam a world
    /// was made with is written beside it and read back to the bit, and a
    /// generator rebuilt from the file draws that seam and searches for
    /// none -- the path here runs straight down a meridian, which no search
    /// would lay through the land it crosses, so a search would be seen.
    #[test]
    fn a_globe_world_reads_its_seam_back_from_its_origin_file() {
        use primitive_shared::worldgen::{Edition, Scale, SeamPath, WorldOrigin};
        let dir = scratch("globe_seam");
        let straight = SeamPath::parse(&format!("100 0 {}", "4".repeat(179))).expect("a seam line");
        let origin = WorldOrigin {
            planet_origin: (12_288, -2_048),
            origin_degrees: 45,
            landed: Some((45.0, 30.0)),
            edition: Edition::Globe,
            seam: Some(straight),
        };
        write_origin(&dir.join(ORIGIN_FILE), origin).unwrap();
        let text = std::fs::read_to_string(dir.join(ORIGIN_FILE)).unwrap();
        assert!(text.lines().nth(3).is_some_and(|l| l.starts_with("seam 100 0 4444")), "the seam is not the fourth line: {text}");
        let read = read_origin(&dir.join(ORIGIN_FILE)).expect("the origin reads back");
        assert_eq!(read, origin);
        let started = std::time::Instant::now();
        let gen = WorldGen::with_origin(7, Preset::Normal, Zone::Temperate, Scale::Planet, PlanetSize::Small, read);
        let seam = gen.seam().expect("a globe has a seam");
        assert_eq!(seam.path(), straight, "the generator drew another seam than its file's");
        assert!((seam.longitude_at(30.0) - 100.5 / 360.0).abs() < 1e-12, "the kept seam is not where its file puts it");
        assert_eq!(gen.origin(), origin, "the world would write back another origin than it read");
        assert!(started.elapsed() < std::time::Duration::from_secs(2), "the seam was searched for: {:?}", started.elapsed());
        // A seam line this build cannot read is no origin at all, as an
        // unknown edition is: never a seam searched again elsewhere.
        std::fs::write(dir.join(ORIGIN_FILE), text.replace("seam 100 0 4", "seam 100 0 9")).unwrap();
        assert_eq!(read_origin(&dir.join(ORIGIN_FILE)), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_new_planet_is_drawn_by_the_newest_edition_and_an_old_save_by_the_first() {
        let (new, _) = laid_planet(7, Preset::Normal, Zone::Temperate, PlanetSize::Small, None, None, None);
        // The newest, or what `PRIMITIVE_EDITION` names for a run that set it.
        assert_eq!(new.edition(), primitive_shared::worldgen::Edition::for_new_worlds());
        let dir = scratch("old_edition");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("edits.bin"), b"").unwrap();
        let (old, _) = laid_planet(7, Preset::Normal, Zone::Temperate, PlanetSize::Small, None, None, Some(&dir));
        assert_eq!(old.edition(), primitive_shared::worldgen::Edition::Waves);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
