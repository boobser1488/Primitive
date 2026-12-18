//! Voxel lighting: a persistent, world-space light map with incremental
//! updates.
//!
//! ## Why this replaced the previous design
//!
//! The old version lit one chunk at a time into a "chunk + one block of
//! border" volume, rebuilt from scratch every time that chunk was
//! re-meshed. That was wrong *and* slow:
//!
//! * **Wrong.** Light travels up to 15 blocks. A one-block border can't
//!   carry it. A glowstone two blocks inside the neighbouring chunk
//!   simply didn't exist as far as this chunk was concerned, so the seam
//!   between them got a hard lighting discontinuity. Skylight under an
//!   overhang that started in the next chunk had the same problem.
//! * **Slow.** Each rebuild copied and flood-filled 18x64x18 = 20,736
//!   cells. Re-meshing one chunk also re-meshes its 8 neighbours (their
//!   edge faces change), so a single block edit cost nine full light
//!   computations -- roughly 190k cells of BFS for one click.
//!
//! Here light lives in world space and persists between meshings. It is
//! computed once when a chunk loads, and after that only *changed*
//! regions are touched: placing a torch lights the cells it actually
//! reaches, and nothing else. Meshing becomes a pure read.
//!
//! ## The two channels
//!
//! Sky and block light stay separate (packed into one byte, a nibble
//! each) because they behave differently at runtime: skylight is
//! modulated by the time of day, block light isn't. The shader does
//! `max(sky * daylight, block)`, so the day/night cycle costs zero
//! re-meshing.
//!
//! ## Sunlight goes straight down for free
//!
//! Downward propagation at full strength costs nothing, so a shaft of
//! daylight reaches the bottom of a hole undimmed instead of fading with
//! depth. Sideways it attenuates normally. This is the standard voxel
//! trick and it's what makes a lit column look like a lit column.
//!
//! ## What a block is, to the light
//!
//! Four facts and no more: whether it fills its cell and stops light
//! (opaque), how much it dims what crosses it (opacity), what it makes
//! (emission), and whether it holds light (`holds_light`). The light reads
//! them from a [`BlockTable`] the game filled, one load a cell, where it
//! used to call the game's predicates -- each of them a walk through the
//! game's exceptions (a shut door, a step, a pot) for every neighbour of
//! every cell the flood popped. The table is handed to a [`LightMap`] when
//! it is made and to [`compute_isolated`] with the blocks.

use std::collections::{HashMap, HashSet, VecDeque};

use bad_engine_core::packed::{PackedChunk, PackedLight, SECTIONS, SECTION_HEIGHT};
use bad_engine_core::{
    BlockFacts, BlockId, BlockTable, Chunk, ChunkPos, AIR, CHUNK_SIZE_X, CHUNK_SIZE_Y, CHUNK_SIZE_Z, CHUNK_VOLUME,
    MAX_LIGHT,
};

/// Read access to world blocks in global coordinates. `None` means "that
/// chunk isn't loaded", which lighting treats as a wall: light neither
/// enters nor leaves through it, and the region relights itself when the
/// chunk actually arrives.
pub trait BlockSource {
    fn block_at(&self, gx: i32, gy: i32, gz: i32) -> Option<BlockId>;

    /// A whole chunk's blocks at once, if the implementor has them
    /// contiguously.
    ///
    /// Callers that walk many cells of the same chunk should use this:
    /// `block_at` costs a chunk lookup *per cell*, and at 16k cells per
    /// chunk that dominates everything else they do. Defaults to `None`
    /// so simple implementors don't have to care.
    fn chunk_data(&self, _pos: ChunkPos) -> Option<&[BlockId]> {
        None
    }

    /// A whole chunk in the packed form it is kept in, for implementors
    /// that keep it that way -- the client's `ChunkManager` does.
    ///
    /// **A second fast path rather than a replacement for `chunk_data`.**
    /// A packed chunk has no contiguous slice to hand out, so the callers
    /// that want bulk access copy out of it a row at a time
    /// (`PackedChunk::copy_run`) or decode it whole; and the fixtures
    /// that build a world out of plain arrays keep answering
    /// `chunk_data` and need not know this exists. Asked first where
    /// both could answer.
    fn packed_chunk(&self, _pos: ChunkPos) -> Option<&PackedChunk> {
        None
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Channel {
    Sky,
    Block,
}

/// Sky level one cell below a cell at `level`, entering block `id`.
///
/// **This must match what `propagate` does when it steps downward**, or
/// the two disagree and the world lights differently depending on
/// whether a column was computed fresh or updated incrementally. They
/// used to: the column pass charged only the block's opacity, while
/// propagation also charged the usual 1 per step. Identical everywhere
/// sunlight is at full strength (the free-fall case), and different
/// under anything that dims it -- water, leaves -- which is why it took
/// partial-opacity blocks in the property test to surface it.
///
/// For a block that holds light (`holds_light`) this is the level in its
/// own cell; what goes on down the column under it is nought, and the
/// column passes ask [`sky_onward`] for that.
#[inline]
fn sky_below(level: u8, block: BlockFacts) -> u8 {
    if block.is_opaque() {
        return 0;
    }
    let opacity = block.opacity();
    if level == MAX_LIGHT && opacity == 0 {
        // Full-strength sunlight falls without loss.
        MAX_LIGHT
    } else if opacity >= MAX_LIGHT {
        match holds_light(block) {
            Some(sealed) if sealed != UP => {
                if level == MAX_LIGHT {
                    MAX_LIGHT
                } else {
                    level.saturating_sub(1)
                }
            }
            _ => 0,
        }
    } else {
        level.saturating_sub(1u8.saturating_add(opacity))
    }
}

/// What the sky column carries on below a cell whose own level is `here`:
/// `here` itself, unless the cell holds its light and passes none of it on.
#[inline]
fn sky_onward(here: u8, block: BlockFacts) -> u8 {
    if here > 0 && holds_light(block).is_some() {
        0
    } else {
        here
    }
}

/// Index into [`NEIGHBOURS`] of straight up. The two directions of an axis
/// sit side by side there, so the opposite of step `k` is `k ^ 1`.
const UP: u8 = 2;

/// **A block that stops light but does not fill its cell holds light**:
/// the air in the rest of its cell is lit from the cells round it, and
/// none of that light goes on through. `Some(side)` is the one side of the
/// cell the block covers whole -- light cannot come in that way -- as an
/// index into [`NEIGHBOURS`] of the step out of the cell through it.
///
/// "у листвы, когда стоит рядом с неполным, чернеет бок" -- told of the
/// game this light was written for, whose paths these are: the lip of a
/// slope is turf lowered a quarter at a time (`dig::lowered`), and turf's
/// row stops all light, so the flood left the lip's cell at nought -- under
/// open noon sky. Every face that looks into that cell takes its light
/// from it (`mesh`'s ring of nine), so the side of a column of leaves
/// standing beside the lip, of the next whole block up the slope, of the
/// water, was drawn black up to the lip's cell: a black band at the foot
/// of every rise, on the part of the face that stands over the lip in
/// plain daylight. A slab, a step, a roof and a bite out of a wall did the
/// same to whatever they were set against.
///
/// Three ways to let the light in were weighed:
///
/// * *Take the opacity off partial blocks* -- light passes through them
///   like a skin of snow. That lights the cell, and it lights everything
///   past it too: a roof of slabs is the sky over the room, and a cave
///   wall with a bite out of it is a window. "Caves do not get brighter"
///   is not negotiable.
/// * *Read the light over the partial in the mesher* rather than in its
///   own cell. The mesher's neighbourhood is one cell deep, which is
///   exactly the ring a face reads; the cells round *those* are outside
///   it, so a seam would light the same cell two ways. And it mends one
///   reader of many: the model on the lip, the player standing on it, the
///   fire on a slab all read the same cell.
/// * **Let the cell receive and not pass (chosen).** The cell is lit as
///   the air in it is, a level under its brightest open neighbour, and the
///   flood never steps out of it. Nothing beyond it can tell it is lit, so
///   no light reaches anywhere it did not before. The one side the block
///   covers whole is the one side it is not lit through: a bite into a
///   cave's ceiling under a meadow stands in the top of its cell, and the
///   daylight over that is on the other side of the rock.
///
/// Its own glow still leaves it -- `spreads` -- because an emitter's light
/// is made in the cell rather than let through it.
///
/// **Which blocks hold light is the game's**: a row's
/// [`BlockFacts::holds_light`], filled from the game's own list of what
/// stops light without filling its cell (the game's `block_table`, which
/// also says why a shut door is not one). What holding it *means* is the
/// light's, and is this note.
#[inline]
fn holds_light(block: BlockFacts) -> Option<u8> {
    block.holds_light()
}

/// The level a cell at `level` holding `block` gives away to its neighbours:
/// all of it, unless it holds light, when only what it makes itself.
#[inline]
fn spreads(level: u8, block: BlockFacts, channel: Channel) -> u8 {
    if block.holder_code() == 0 {
        level
    } else if channel == Channel::Block {
        block.emission().min(level)
    } else {
        0
    }
}

/// Light arriving at a cell that holds light, through the step `k` of
/// [`NEIGHBOURS`] from a cell at `level`: nought through the side it
/// covers, full sun straight down through an open top, one level less
/// otherwise -- the opacity of the block is not charged, because the light
/// is in the air beside it and not in it.
#[inline]
fn into_holder(level: u8, hold: u8, k: usize, channel: Channel) -> u8 {
    let sealed = hold - 1;
    if usize::from(sealed) == k ^ 1 {
        0
    } else if channel == Channel::Sky && k == 3 && level == MAX_LIGHT {
        MAX_LIGHT
    } else {
        level.saturating_sub(1)
    }
}

const NEIGHBOURS: [(i32, i32, i32); 6] = [
    (1, 0, 0),
    (-1, 0, 0),
    (0, 1, 0),
    (0, -1, 0),
    (0, 0, 1),
    (0, 0, -1),
];

/// Light for every loaded chunk, one byte per cell: sky in the low
/// nibble, block light in the high nibble -- half what two separate
/// channels would cost, and it keeps both values for a cell in the same
/// cache line.
///
/// **Kept a section at a time** (`PackedLight`). At 256 blocks tall a
/// flat array is 64 KB a chunk, and a section of open sky is fifteen in
/// every cell while a section of deep rock is zero in every cell: 77.5%
/// of sections on real terrain are one value and cost one byte. Reads and
/// writes stay a byte at an index; a section is only made dense by a
/// write that changes it. See `bad_engine_core::packed`.
///
/// **It carries the block table it was made with**, rather than taking one
/// on every call: a map is lit by one game's blocks for its whole life, and
/// a table passed per call is a table a caller can get wrong between two
/// edits of the same map. `'static` because a game's table lives as long
/// as the process does, and a borrowed one would put a lifetime on every
/// struct that owns a map.
pub struct LightMap {
    chunks: HashMap<ChunkPos, PackedLight>,
    table: &'static BlockTable,
}

#[inline]
fn split(gx: i32, gy: i32, gz: i32) -> (ChunkPos, usize) {
    let (pos, lx, lz) = ChunkPos::from_global(gx, gz);
    (pos, Chunk::index(lx, gy as usize, lz))
}

impl LightMap {
    pub fn new(table: &'static BlockTable) -> Self {
        Self { chunks: HashMap::new(), table }
    }

    /// The block table this map is lit by.
    #[inline]
    pub fn table(&self) -> &'static BlockTable {
        self.table
    }

    pub fn is_lit(&self, pos: ChunkPos) -> bool {
        self.chunks.contains_key(&pos)
    }

    pub fn loaded_chunks(&self) -> usize {
        self.chunks.len()
    }

    /// Nibble-packed light for one chunk (sky low, block high), whole.
    /// Lets the mesher copy a row at a time instead of doing a hash
    /// lookup per sampled cell.
    #[inline]
    pub fn chunk_light(&self, pos: ChunkPos) -> Option<&PackedLight> {
        self.chunks.get(&pos)
    }

    /// What the map keeps on the heap for light, in bytes -- the cells,
    /// not the hash table. For the F3 panel and the memory measurements.
    pub fn heap_bytes(&self) -> usize {
        self.chunks.values().map(PackedLight::heap_bytes).sum()
    }

    pub fn unload_chunk(&mut self, pos: ChunkPos) {
        self.chunks.remove(&pos);
    }

    /// Sky light at a global coordinate.
    ///
    /// Above the world is open sky. An **unloaded chunk reads as dark**,
    /// not as daylight.
    ///
    /// This used to return `MAX_LIGHT` for unloaded chunks, on the
    /// reasoning that a briefly-too-bright frontier looks better than a
    /// wall of black. That was a rendering decision living in the wrong
    /// place: the propagation code reads through here too, so an
    /// unloaded neighbour behaved like a permanent 15-strength light
    /// source. Sunlight then leaked sideways out of nowhere into sealed
    /// rock -- carve a pocket inside a hill next to an unloaded chunk
    /// and it came out lit. That's the "lighting is sometimes wrong"
    /// symptom, and it only showed up near the edge of the loaded area,
    /// which is why it looked intermittent.
    ///
    /// The frontier still renders bright: the mesher applies that
    /// fallback itself (see `Neighbourhood::fill`), where it belongs.
    #[inline]
    pub fn sky(&self, gx: i32, gy: i32, gz: i32) -> u8 {
        if gy >= CHUNK_SIZE_Y as i32 {
            return MAX_LIGHT;
        }
        if gy < 0 {
            return 0;
        }
        let (pos, idx) = split(gx, gy, gz);
        match self.chunks.get(&pos) {
            Some(data) => data.get(idx) & 0x0F,
            None => 0,
        }
    }

    #[inline]
    pub fn block(&self, gx: i32, gy: i32, gz: i32) -> u8 {
        if gy < 0 || gy >= CHUNK_SIZE_Y as i32 {
            return 0;
        }
        let (pos, idx) = split(gx, gy, gz);
        match self.chunks.get(&pos) {
            Some(data) => (data.get(idx) >> 4) & 0x0F,
            None => 0,
        }
    }

    #[inline]
    fn get(&self, channel: Channel, gx: i32, gy: i32, gz: i32) -> u8 {
        match channel {
            Channel::Sky => self.sky(gx, gy, gz),
            Channel::Block => self.block(gx, gy, gz),
        }
    }

    /// Writes a level, recording which chunk changed. Returns false if
    /// that chunk isn't loaded (light never escapes into unloaded space).
    fn set(
        &mut self,
        channel: Channel,
        gx: i32,
        gy: i32,
        gz: i32,
        level: u8,
        dirty: &mut HashSet<ChunkPos>,
    ) -> bool {
        if gy < 0 || gy >= CHUNK_SIZE_Y as i32 {
            return false;
        }
        let (pos, idx) = split(gx, gy, gz);
        let Some(data) = self.chunks.get_mut(&pos) else {
            return false;
        };
        let level = level.min(MAX_LIGHT);
        let current = data.get(idx);
        let updated = match channel {
            Channel::Sky => (current & 0xF0) | level,
            Channel::Block => (current & 0x0F) | (level << 4),
        };
        // The comparison is also what keeps a uniform section uniform:
        // the flood writes cells to what they already hold all the time,
        // and `PackedLight::set` would make a section dense for that.
        if updated != current {
            data.set(idx, updated);
            dirty.insert(pos);
        }
        true
    }

    /// Computes light for a newly arrived chunk and lets it exchange
    /// light with its already-loaded neighbours. Returns every chunk
    /// whose light changed, i.e. everything the caller must re-mesh.
    ///
    /// Done in two stages, for speed:
    ///
    /// 1. **In isolation, in a local array.** The chunk's own blocks are
    ///    copied once (256 column reads), then sunlight and block light
    ///    are flood-filled inside that array with plain indexing. No
    ///    hash lookups at all.
    /// 2. **Reconcile with the neighbours.** Only the four seams are
    ///    examined, and only cells where the two sides disagree by more
    ///    than one level get queued for the general cross-chunk
    ///    propagation.
    ///
    /// The first version did stage 2's map-based BFS for *every* cell in
    /// the chunk: ~16k queued cells, each doing several hash lookups per
    /// neighbour. That measured at ~130 ms per chunk in a debug build --
    /// the chunk-integration budget was blown by a single chunk, which
    /// is what made the game hitch while streaming terrain.
    pub fn load_chunk<S: BlockSource>(&mut self, src: &S, pos: ChunkPos) -> HashSet<ChunkPos> {
        let data = compute_isolated(&chunk_blocks(src, pos), self.table);
        self.insert_precomputed(src, pos, data)
    }

    /// Stage 2 on its own, for callers that ran `compute_isolated` on a
    /// worker thread (see the client's `mesher` module). Stage 1 is pure
    /// and by far the more expensive half, so it parallelises; this half
    /// touches the shared map and stays on the owning thread.
    pub fn insert_precomputed<S: BlockSource>(
        &mut self,
        src: &S,
        pos: ChunkPos,
        data: Vec<u8>,
    ) -> HashSet<ChunkPos> {
        self.insert_packed(src, pos, PackedLight::pack(&data))
    }

    /// The same, for light a worker has already packed -- which is where
    /// the client packs it, so the frame never walks 64 KB to find out
    /// which sections are sky. See the client's `mesher`.
    pub fn insert_packed<S: BlockSource>(
        &mut self,
        src: &S,
        pos: ChunkPos,
        data: PackedLight,
    ) -> HashSet<ChunkPos> {
        let mut dirty = HashSet::new();
        self.chunks.insert(pos, data);
        dirty.insert(pos);

        // --- stage 2: reconcile across the four seams ---
        let mut sky_queue = VecDeque::new();
        let mut block_queue = VecDeque::new();

        for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            let neighbour = ChunkPos::new(pos.x + dx, pos.z + dz);
            // Both chunks' data are fetched once per seam, not once per
            // cell. Going through `self.sky()`/`self.block()` here meant
            // ~16k hash lookups per chunk, which showed up as a frame
            // rate that sagged in proportion to how fast terrain was
            // streaming in.
            let (Some(mine), Some(theirs)) =
                (self.chunks.get(&pos), self.chunks.get(&neighbour))
            else {
                continue;
            };

            // A column at a time, which walks `y` -- the slowest axis of
            // the layout -- and so reads one byte from each of
            // sixty-four cache lines per column. Sweeping the sixteen
            // pairs plane by plane instead was tried and measured at
            // 4.8% of a scan that costs six microseconds: both light
            // arrays are sixteen kilobytes and sit in cache whichever
            // way round they are read, so there was nothing here for a
            // better order to win. Left as it was.
            //
            // **Then a section at a time, and a pair of uniform sections
            // that cannot disagree is skipped whole.** When the light map
            // became packed, reading a cell stopped being an index into a
            // slice and became a section lookup and a branch, on a scan of
            // 16,384 pairs of reads per seam, four seams a chunk. With the
            // skip, the whole of this reconciliation measures 0.081 ms a
            // chunk over 1793 chunks of the benchmark world, against 0.078
            // when the map was flat (the game's `tests/chunk_memory.rs`, on an idle
            // machine: a reading of 0.214 taken while cargo compiled on
            // the same cores was the machine, not this). Two sections that are each
            // one value are either within a level of each other in both
            // channels, in which case every cell of them passes the test
            // below and nothing would be queued, or they are not, and
            // then they are scanned as before. Most seam sections are sky
            // against sky or rock against rock, so most of the scan is
            // now two comparisons.
            //
            // The queues fill in a different order than they did, a
            // section band at a time rather than a column at a time. The
            // flood only ever raises a level to the brightest path that
            // reaches it, which does not depend on the order it is seeded
            // in -- the property `light_does_not_depend_on_chunk_arrival_
            // order` already holds the whole map to.
            let cells = seam_cells(pos, dx, dz);
            for section in 0..SECTIONS {
                if let (Some(my_value), Some(their_value)) =
                    (mine.uniform_section(section), theirs.uniform_section(section))
                {
                    let apart = |a: u8, b: u8| a > b + 1 || b > a + 1;
                    if !apart(my_value & 0x0F, their_value & 0x0F)
                        && !apart(my_value >> 4, their_value >> 4)
                    {
                        continue;
                    }
                }
                let band = section * SECTION_HEIGHT..(section + 1) * SECTION_HEIGHT;
                for &(my_xz, their_xz) in &cells {
                    let (my_lx, my_lz) = local_of(my_xz);
                    let (their_lx, their_lz) = local_of(their_xz);

                    for gy in band.clone() {
                        let my_cell = mine.get(Chunk::index(my_lx, gy, my_lz));
                        let their_cell = theirs.get(Chunk::index(their_lx, gy, their_lz));

                        let (my_sky, their_sky) = (my_cell & 0x0F, their_cell & 0x0F);
                        if their_sky > my_sky + 1 {
                            sky_queue.push_back((their_xz.0, gy as i32, their_xz.1));
                        } else if my_sky > their_sky + 1 {
                            sky_queue.push_back((my_xz.0, gy as i32, my_xz.1));
                        }

                        let (my_block, their_block) = (my_cell >> 4, their_cell >> 4);
                        if their_block > my_block + 1 {
                            block_queue.push_back((their_xz.0, gy as i32, their_xz.1));
                        } else if my_block > their_block + 1 {
                            block_queue.push_back((my_xz.0, gy as i32, my_xz.1));
                        }
                    }
                }
            }
        }

        self.propagate(src, Channel::Sky, sky_queue, &mut dirty);
        self.propagate(src, Channel::Block, block_queue, &mut dirty);
        dirty
    }

    /// Updates light after one block changed. `src` must already return
    /// the new block. Returns the chunks that need re-meshing.
    ///
    /// This is the whole point of the persistent map: the work is
    /// proportional to the volume the change actually affects, not to
    /// the chunk (let alone nine chunks).
    pub fn set_block<S: BlockSource>(
        &mut self,
        src: &S,
        gx: i32,
        gy: i32,
        gz: i32,
        new_id: BlockId,
    ) -> HashSet<ChunkPos> {
        let mut dirty = HashSet::new();
        if gy < 0 || gy >= CHUNK_SIZE_Y as i32 {
            return dirty;
        }
        let (pos, _) = split(gx, gy, gz);
        if !self.chunks.contains_key(&pos) {
            return dirty;
        }

        // --- block light ---
        let mut refill = self.remove(src, Channel::Block, (gx, gy, gz), &mut dirty);
        let emission = self.table.emission(new_id);
        if emission > 0 {
            self.set(Channel::Block, gx, gy, gz, emission, &mut dirty);
            refill.push_back((gx, gy, gz));
        }
        // Seed from the neighbours as well. Breaking a solid block opens
        // a cell that had no light of its own, so `remove` returns
        // nothing and there is no emission either -- without this the
        // newly opened cell stays black even with a glowstone right next
        // to it, and the darkness spreads as the player keeps digging.
        // The sky pass below has always done this; the block pass didn't.
        for (dx, dy, dz) in NEIGHBOURS {
            let n = (gx + dx, gy + dy, gz + dz);
            if self.get(Channel::Block, n.0, n.1, n.2) > 1 {
                refill.push_back(n);
            }
        }
        self.propagate(src, Channel::Block, refill, &mut dirty);

        // --- sky light ---
        let mut refill = self.remove(src, Channel::Sky, (gx, gy, gz), &mut dirty);
        // Recompute direct sunlight down this column: breaking the block
        // may have opened a shaft, placing one may have closed it.
        let mut level = MAX_LIGHT;
        for y in (0..CHUNK_SIZE_Y as i32).rev() {
            let block = self.table.get(src.block_at(gx, y, gz).unwrap_or(AIR));
            let here = sky_below(level, block);
            if here > self.sky(gx, y, gz) {
                self.set(Channel::Sky, gx, y, gz, here, &mut dirty);
                refill.push_back((gx, y, gz));
            }
            level = sky_onward(here, block);
            if level == 0 {
                break;
            }
        }
        // Neighbouring cells may now light the gap we just opened.
        for (dx, dy, dz) in NEIGHBOURS {
            let n = (gx + dx, gy + dy, gz + dz);
            if self.get(Channel::Sky, n.0, n.1, n.2) > 1 {
                refill.push_back(n);
            }
        }
        self.propagate(src, Channel::Sky, refill, &mut dirty);

        dirty
    }

    /// BFS light spread. Each step costs 1 plus whatever the destination
    /// absorbs -- except full-strength sunlight travelling straight down,
    /// which is free.
    fn propagate<S: BlockSource>(
        &mut self,
        src: &S,
        channel: Channel,
        mut queue: VecDeque<(i32, i32, i32)>,
        dirty: &mut HashSet<ChunkPos>,
    ) {
        let table = self.table;
        while let Some((gx, gy, gz)) = queue.pop_front() {
            let level = self.get(channel, gx, gy, gz);
            if level <= 1 {
                continue;
            }
            // A cell that holds light gives none of it away (`holds_light`).
            let level = match src.block_at(gx, gy, gz) {
                Some(here) => spreads(level, table.get(here), channel),
                None => level,
            };
            if level <= 1 {
                continue;
            }

            for (k, (dx, dy, dz)) in NEIGHBOURS.into_iter().enumerate() {
                let (nx, ny, nz) = (gx + dx, gy + dy, gz + dz);
                if ny < 0 || ny >= CHUNK_SIZE_Y as i32 {
                    continue;
                }
                let (npos, _) = split(nx, ny, nz);
                if !self.chunks.contains_key(&npos) {
                    continue; // never write into unloaded space
                }
                let Some(id) = src.block_at(nx, ny, nz) else {
                    continue;
                };
                let block = table.get(id);
                if block.is_opaque() {
                    continue;
                }

                let opacity = block.opacity();
                let hold = if opacity >= MAX_LIGHT { block.holder_code() } else { 0 };
                let sunbeam = channel == Channel::Sky && dy == -1 && level == MAX_LIGHT && opacity == 0;
                let new_level = if hold != 0 {
                    into_holder(level, hold, k, channel)
                } else if sunbeam {
                    MAX_LIGHT
                } else {
                    level.saturating_sub(1u8.saturating_add(opacity))
                };
                if new_level == 0 {
                    continue;
                }
                if self.get(channel, nx, ny, nz) < new_level {
                    self.set(channel, nx, ny, nz, new_level, dirty);
                    // Lit, and nothing to pass on: a holder is not queued.
                    if hold == 0 {
                        queue.push_back((nx, ny, nz));
                    }
                }
            }
        }
    }

    /// Clears the light that flowed out of `start`, and collects the
    /// cells at the edge of the cleared region that are still lit -- they
    /// seed the refill pass that fills the hole back in from whatever
    /// other sources remain.
    fn remove<S: BlockSource>(
        &mut self,
        src: &S,
        channel: Channel,
        start: (i32, i32, i32),
        dirty: &mut HashSet<ChunkPos>,
    ) -> VecDeque<(i32, i32, i32)> {
        let mut refill = VecDeque::new();
        let start_level = self.get(channel, start.0, start.1, start.2);
        if start_level == 0 {
            return refill;
        }
        self.set(channel, start.0, start.1, start.2, 0, dirty);

        let table = self.table;
        let mut lamps = Vec::new();
        let mut queue = VecDeque::from([(start, start_level)]);
        while let Some(((gx, gy, gz), level)) = queue.pop_front() {
            // **Nothing was lit by a cell that holds light** (`holds_light`),
            // so clearing one clears nothing round it: every lit neighbour
            // is a way the light may come back in, and is kept. Not asked of
            // the cell the edit is at -- the block there now is not the
            // block the light flowed out of.
            let holder = (gx, gy, gz) != start
                && src.block_at(gx, gy, gz).is_some_and(|id| table.get(id).holder_code() != 0);
            if holder {
                if channel == Channel::Block {
                    let glow = src.block_at(gx, gy, gz).map_or(0, |id| table.emission(id));
                    if glow > 0 {
                        self.set(channel, gx, gy, gz, glow, dirty);
                        refill.push_back((gx, gy, gz));
                    }
                }
                for (dx, dy, dz) in NEIGHBOURS {
                    let (nx, ny, nz) = (gx + dx, gy + dy, gz + dz);
                    if ny < 0 || ny >= CHUNK_SIZE_Y as i32 || !self.chunks.contains_key(&split(nx, ny, nz).0) {
                        continue;
                    }
                    if self.get(channel, nx, ny, nz) > 0 {
                        refill.push_back((nx, ny, nz));
                    }
                }
                continue;
            }
            for (dx, dy, dz) in NEIGHBOURS {
                let (nx, ny, nz) = (gx + dx, gy + dy, gz + dz);
                if ny < 0 || ny >= CHUNK_SIZE_Y as i32 {
                    continue;
                }
                let (npos, _) = split(nx, ny, nz);
                if !self.chunks.contains_key(&npos) {
                    continue;
                }
                let neighbour_level = self.get(channel, nx, ny, nz);
                if neighbour_level == 0 {
                    continue;
                }

                // A full-strength sunbeam below the removed cell was lit
                // *by* it even though its level isn't lower -- without
                // this case a filled-in hole leaves a lit column hanging
                // underneath it.
                let sunbeam = channel == Channel::Sky
                    && dy == -1
                    && level == MAX_LIGHT
                    && neighbour_level == MAX_LIGHT;

                if neighbour_level < level || sunbeam {
                    self.set(channel, nx, ny, nz, 0, dirty);
                    queue.push_back(((nx, ny, nz), neighbour_level));
                    if channel == Channel::Block {
                        let glow = src.block_at(nx, ny, nz).map_or(0, |id| table.emission(id));
                        if glow > 0 {
                            lamps.push(((nx, ny, nz), glow));
                        }
                    }
                } else {
                    refill.push_back((nx, ny, nz));
                }
            }
        }
        // **A dimmer light the clearing swept over is still a light.** A
        // torch beside a brighter stone reads lower than the stone, so the
        // clearing took it for the stone's own spill and put it out -- and
        // only a holder ever had its glow given back (above). Breaking the
        // stone left the torch burning at nothing. Given back after the
        // sweep, not during it, or the sweep would find it lit again and
        // clear it a second time.
        for ((x, y, z), glow) in lamps {
            if self.get(channel, x, y, z) < glow {
                self.set(channel, x, y, z, glow, dirty);
            }
            refill.push_back((x, y, z));
        }
        refill
    }
}

/// Local (x, z) inside whichever chunk a global (x, z) belongs to.
#[inline]
fn local_of((gx, gz): (i32, i32)) -> (usize, usize) {
    (
        gx.rem_euclid(CHUNK_SIZE_X as i32) as usize,
        gz.rem_euclid(CHUNK_SIZE_Z as i32) as usize,
    )
}

/// Pairs of ((x, z) inside `pos`, (x, z) just across the seam) along the
/// side facing (dx, dz), in global coordinates.
fn seam_cells(pos: ChunkPos, dx: i32, dz: i32) -> Vec<((i32, i32), (i32, i32))> {
    let ox = pos.x * CHUNK_SIZE_X as i32;
    let oz = pos.z * CHUNK_SIZE_Z as i32;
    let last_x = CHUNK_SIZE_X as i32 - 1;
    let last_z = CHUNK_SIZE_Z as i32 - 1;
    let mut cells = Vec::with_capacity(CHUNK_SIZE_X);
    match (dx, dz) {
        (1, 0) => {
            for lz in 0..CHUNK_SIZE_Z as i32 {
                cells.push(((ox + last_x, oz + lz), (ox + last_x + 1, oz + lz)));
            }
        }
        (-1, 0) => {
            for lz in 0..CHUNK_SIZE_Z as i32 {
                cells.push(((ox, oz + lz), (ox - 1, oz + lz)));
            }
        }
        (0, 1) => {
            for lx in 0..CHUNK_SIZE_X as i32 {
                cells.push(((ox + lx, oz + last_z), (ox + lx, oz + last_z + 1)));
            }
        }
        _ => {
            for lx in 0..CHUNK_SIZE_X as i32 {
                cells.push(((ox + lx, oz), (ox + lx, oz - 1)));
            }
        }
    }
    cells
}

/// Copies one chunk's blocks out of the world into a flat array.
///
/// Note this costs a `block_at` call per cell. If you already hold the
/// `Chunk` (because it just arrived, say), clone its `blocks` instead --
/// going through here is 16,384 chunk lookups for data you're holding.
/// Kept for callers that genuinely only have a `BlockSource`.
pub fn chunk_blocks<S: BlockSource>(src: &S, pos: ChunkPos) -> Vec<BlockId> {
    // A decode of sixteen sections when the implementor keeps it packed,
    // which is a few hundred microseconds against the 65,536 chunk
    // lookups of the per-cell path below.
    if let Some(packed) = src.packed_chunk(pos) {
        return packed.to_blocks();
    }
    // One memcpy when the implementor has the chunk contiguously --
    // that is the whole reason `chunk_data` exists.
    if let Some(data) = src.chunk_data(pos) {
        return data.to_vec();
    }
    let origin_x = pos.x * CHUNK_SIZE_X as i32;
    let origin_z = pos.z * CHUNK_SIZE_Z as i32;
    let mut blocks = vec![AIR; CHUNK_VOLUME];
    for lz in 0..CHUNK_SIZE_Z {
        for lx in 0..CHUNK_SIZE_X {
            let gx = origin_x + lx as i32;
            let gz = origin_z + lz as i32;
            for y in 0..CHUNK_SIZE_Y {
                blocks[Chunk::index(lx, y, lz)] =
                    src.block_at(gx, y as i32, gz).unwrap_or(AIR);
            }
        }
    }
    blocks
}

/// Lights one chunk as if it were alone in the world, into a fresh
/// nibble-packed array. Pure array indexing -- this is the fast path that
/// does the bulk of the work; the seams are reconciled afterwards.
pub fn compute_isolated(blocks: &[BlockId], table: &BlockTable) -> Vec<u8> {
    let mut data = vec![0u8; CHUNK_VOLUME];
    let mut sky_queue: VecDeque<usize> = VecDeque::new();
    let mut block_queue: VecDeque<usize> = VecDeque::new();

    // **The open sky over the chunk's highest block is fifteen, written in
    // one fill, and no pass below walks it.** Measured when the world went
    // from 256 to 384 tall: the sweep and the seeding walked every plane of
    // air cell by cell, and the benchmark world's isolated pass went from
    // 0.99 ms a chunk to 1.53 for a hundred and twenty-eight planes of
    // nothing. Sunlight falls through air without loss (`sky_below`), no
    // cell of a plane of air at fifteen has a darker neighbour beside it to
    // seed, and air emits nothing -- so above the skyline every answer is
    // known before it is asked.
    const PLANE: usize = CHUNK_SIZE_X * CHUNK_SIZE_Z;
    let skyline = (0..CHUNK_SIZE_Y)
        .rev()
        .find(|&y| blocks[y * PLANE..(y + 1) * PLANE].iter().any(|&id| id != AIR))
        .map_or(0, |y| y + 1);
    data[skyline * PLANE..].fill(MAX_LIGHT);

    // Direct sunlight, top down. Levels only: what gets *queued* is
    // decided afterwards, and it is far less than this.
    //
    // **A plane at a time, not a column at a time**, with the level each
    // column has reached carried in a 256-byte side array. Sunlight is a
    // column rule -- each cell's level comes from the one above it -- but
    // walking it as a column steps through `blocks` and `data` in strides
    // of a whole plane, so all 64 reads of a column land on 64 different
    // cache lines and every one of the 256 columns pays that again.
    // Sweeping downward plane by plane touches both arrays strictly
    // sequentially instead, and the carried levels are small enough to
    // stay in L1 throughout.
    //
    // `alive` counts the columns sunlight has not yet been stopped in, so
    // a chunk of solid rock under a shallow skyline stops the sweep
    // instead of walking to the bedrock: the columns that are already
    // dark contribute nothing but zeroes to an array that starts full of
    // them.
    {
        const COLUMNS: usize = CHUNK_SIZE_X * CHUNK_SIZE_Z;
        let mut level = [MAX_LIGHT; COLUMNS];
        let mut alive = COLUMNS;
        for y in (0..skyline).rev() {
            if alive == 0 {
                break;
            }
            let plane = y * COLUMNS;
            for column in 0..COLUMNS {
                if level[column] == 0 {
                    continue;
                }
                let block = table.get(blocks[plane + column]);
                let next = sky_below(level[column], block);
                level[column] = sky_onward(next, block);
                // A whole byte rather than the low nibble of one: block
                // light has not been written yet, so the high nibble is
                // still the zero the array was made with. The emission
                // pass below is the one that has to preserve what is
                // already there.
                data[plane + column] = next;
                if level[column] == 0 {
                    alive -= 1;
                }
            }
        }
    }

    // Seed the flood with the cells that can actually give light away.
    //
    // The column pass above already leaves every *vertical* pair
    // consistent -- each cell's level is derived from the one above it
    // through the same rule the flood would apply -- so the only cells
    // with anything to contribute are those whose *horizontal*
    // neighbours are darker. Under open sky that is almost none of them:
    // the previous version queued every lit cell, which on a chunk with
    // a normal skyline is ten thousand pushes and pops that each
    // discover their four neighbours are already at fifteen.
    //
    // Walked plane by plane for the same reason the sunlight sweep above
    // is: `y` is the slowest axis of the layout, so a loop with it
    // innermost reads one byte from each of 64 cache lines per column and
    // then does it again for the next one. Every cell is visited either
    // way; only the order changes.
    for y in 0..skyline {
        let plane = y * CHUNK_SIZE_X * CHUNK_SIZE_Z;
        for lz in 0..CHUNK_SIZE_Z {
            for lx in 0..CHUNK_SIZE_X {
                let idx = plane + lz * CHUNK_SIZE_X + lx;
                let level = data[idx] & 0x0F;
                if level <= 1 {
                    continue;
                }
                if spreads_sideways(blocks, &data, plane, lx, lz, level, table) {
                    sky_queue.push_back(idx);
                }
            }
        }
    }

    for (idx, &id) in blocks[..skyline * PLANE].iter().enumerate() {
        let emission = table.emission(id);
        if emission > 0 {
            data[idx] = (data[idx] & 0x0F) | (emission << 4);
            block_queue.push_back(idx);
        }
    }

    flood_local(blocks, &mut data, sky_queue, Channel::Sky, table);
    flood_local(blocks, &mut data, block_queue, Channel::Block, table);
    data
}

/// Whether a sky-lit cell has a horizontal neighbour it could brighten.
///
/// Only horizontal: see the seeding loop in `compute_isolated`. Cells on
/// the chunk's edge are not seeded on account of what is outside it --
/// the seam pass in `LightMap::insert_precomputed` owns that.
///
/// `plane` is the index the cell's y layer starts at, so a neighbour is
/// an add rather than three coordinates put back through `Chunk::index`.
fn spreads_sideways(
    blocks: &[BlockId],
    data: &[u8],
    plane: usize,
    lx: usize,
    lz: usize,
    level: u8,
    table: &BlockTable,
) -> bool {
    // The four horizontal steps, as their indices in `NEIGHBOURS`.
    for (k, (dx, dz)) in [(0usize, (1i32, 0i32)), (1, (-1, 0)), (4, (0, 1)), (5, (0, -1))] {
        let nx = lx as i32 + dx;
        let nz = lz as i32 + dz;
        if nx < 0 || nz < 0 || nx >= CHUNK_SIZE_X as i32 || nz >= CHUNK_SIZE_Z as i32 {
            continue;
        }
        let nidx = plane + nz as usize * CHUNK_SIZE_X + nx as usize;
        // **What the neighbour already has, before what it is made of.**
        //
        // Light arriving from here is at most one step down -- an opacity
        // only takes more off -- so a neighbour already that bright can
        // never be brightened from this cell, whatever block is in it.
        // Answering from the light array alone skips the two table
        // lookups below, and under open sky, where every cell is at
        // fifteen and so is everything beside it, that is the entire
        // test for the great majority of the chunk.
        let current = data[nidx] & 0x0F;
        if current + 1 >= level {
            continue;
        }
        let block = table.get(blocks[nidx]);
        if block.is_opaque() {
            continue;
        }
        let opacity = block.opacity();
        let arriving = if opacity >= MAX_LIGHT {
            match block.holder_code() {
                0 => 0,
                hold => into_holder(level, hold, k, Channel::Sky),
            }
        } else {
            level.saturating_sub(1u8.saturating_add(opacity))
        };
        if arriving > current {
            // ...and only if this cell gives light away at all.
            return table.get(blocks[plane + lz * CHUNK_SIZE_X + lx]).holder_code() == 0;
        }
    }
    false
}

fn flood_local(
    blocks: &[BlockId],
    data: &mut [u8],
    mut queue: VecDeque<usize>,
    channel: Channel,
    table: &BlockTable,
) {
    let sx = CHUNK_SIZE_X;
    let sy = CHUNK_SIZE_Y;
    let sz = CHUNK_SIZE_Z;

    while let Some(idx) = queue.pop_front() {
        let level = match channel {
            Channel::Sky => data[idx] & 0x0F,
            Channel::Block => (data[idx] >> 4) & 0x0F,
        };
        // A cell that holds light gives none of it away (`holds_light`).
        let level = spreads(level, table.get(blocks[idx]), channel);
        if level <= 1 {
            continue;
        }

        // Recover local coordinates from the flat index.
        let x = idx % sx;
        let z = (idx / sx) % sz;
        let y = idx / (sx * sz);

        for (k, (dx, dy, dz)) in NEIGHBOURS.into_iter().enumerate() {
            let nx = x as i32 + dx;
            let ny = y as i32 + dy;
            let nz = z as i32 + dz;
            // Outside the chunk: left for the seam reconciliation pass.
            if nx < 0 || ny < 0 || nz < 0
                || nx >= sx as i32 || ny >= sy as i32 || nz >= sz as i32
            {
                continue;
            }
            let nidx = Chunk::index(nx as usize, ny as usize, nz as usize);
            let block = table.get(blocks[nidx]);
            if block.is_opaque() {
                continue;
            }

            let opacity = block.opacity();
            let hold = if opacity >= MAX_LIGHT { block.holder_code() } else { 0 };
            let sunbeam = channel == Channel::Sky && dy == -1 && level == MAX_LIGHT && opacity == 0;
            let new_level = if hold != 0 {
                into_holder(level, hold, k, channel)
            } else if sunbeam {
                MAX_LIGHT
            } else {
                level.saturating_sub(1u8.saturating_add(opacity))
            };
            if new_level == 0 {
                continue;
            }

            let current = match channel {
                Channel::Sky => data[nidx] & 0x0F,
                Channel::Block => (data[nidx] >> 4) & 0x0F,
            };
            if current < new_level {
                data[nidx] = match channel {
                    Channel::Sky => (data[nidx] & 0xF0) | new_level,
                    Channel::Block => (data[nidx] & 0x0F) | (new_level << 4),
                };
                // Lit, and nothing to pass on: a holder is not queued.
                if hold == 0 {
                    queue.push_back(nidx);
                }
            }
        }
    }
}

/// `compute_isolated` written the plain way: a column at a time, and
/// every lit cell queued rather than only the ones with a darker
/// neighbour.
///
/// Slow and obviously right, which is the entire job. The real one
/// sweeps planes instead of columns and decides what to seed from the
/// light array alone -- two arguments about *order* and *what can be
/// skipped*, neither of which is visible in the answer. This is what
/// makes "neither of which is visible" a thing the test suite checks
/// rather than a thing the comments claim. Public under `test-support`
/// because the terrain worth checking it over is a game's.
#[cfg(any(test, feature = "test-support"))]
pub fn plainly(blocks: &[BlockId], table: &BlockTable) -> Vec<u8> {
    let mut data = vec![0u8; CHUNK_VOLUME];
    let mut sky = VecDeque::new();
    let mut block = VecDeque::new();

    for lz in 0..CHUNK_SIZE_Z {
        for lx in 0..CHUNK_SIZE_X {
            let mut level = MAX_LIGHT;
            for y in (0..CHUNK_SIZE_Y).rev() {
                let idx = Chunk::index(lx, y, lz);
                let facts = table.get(blocks[idx]);
                let here = sky_below(level, facts);
                data[idx] = (data[idx] & 0xF0) | here;
                level = sky_onward(here, facts);
                if level == 0 {
                    break;
                }
            }
        }
    }
    for (idx, cell) in data.iter().enumerate() {
        if cell & 0x0F > 1 {
            sky.push_back(idx);
        }
    }
    for (idx, &id) in blocks.iter().enumerate() {
        let emission = table.emission(id);
        if emission > 0 {
            data[idx] = (data[idx] & 0x0F) | (emission << 4);
            block.push_back(idx);
        }
    }
    flood_local(blocks, &mut data, sky, Channel::Sky, table);
    flood_local(blocks, &mut data, block, Channel::Block, table);
    data
}

#[cfg(test)]
#[path = "lighting_tests.rs"]
mod tests;
