//! The authority's chunks: a cache of them in packed form, the edits made
//! to them kept apart from what was generated, and the one door every write
//! comes through.
//!
//! Three choices here are what make a server survivable at high player
//! counts. They were the game's `World` until Bad Engine step 10b-i, and
//! they are written down where they were made:
//!
//! 1. **Sharded locking.** One global lock over the world serialises every
//!    chunk read from every player: with 200 players walking around, that
//!    lock *is* the server. Chunks are spread over [`SHARD_COUNT`]
//!    independent shards keyed by a hash of their position, so unrelated
//!    chunk accesses proceed in parallel and contention is roughly 1/N.
//!
//! 2. **Edits live in an overlay, not in the chunk.** Edits are stored as a
//!    sparse `chunk -> (index -> block)` map, separate from the generated
//!    terrain. Because generation is deterministic, an evicted chunk can be
//!    generated again and the overlay put back on it to get a byte-identical
//!    result. That is what lets the cache be a *cache*: memory is bounded by
//!    the number of chunks it may hold, not by how much of the world players
//!    have walked over. It also makes saving cheap -- a few thousand changed
//!    blocks, not gigabytes of terrain that can be made again for free.
//!
//! 3. **No lock held across an `.await`.** Every method here is synchronous
//!    and short. Generation (the expensive part) happens outside every lock,
//!    on whatever thread asks for it; [`ChunkStore::insert`] only publishes.
//!
//! ## What the game keeps, and what it hands in
//!
//! The store does not know what a block *is*. A write arrives as a
//! [`Write`] the game has already worked out -- taken into the world's range
//! (a planet's wrap), rewritten if a block means something else in that
//! cell (the snow a thing leaves behind), the chunk generated first if the
//! write compares against it. Beside each cached chunk the store keeps an
//! `X` the game builds when the chunk comes in (the game's: the water its
//! cells hold beside their blocks) and the game is handed it, under the
//! shard's lock, whenever a cell of that chunk is written. Generation is the
//! game's entirely: it asks [`ChunkStore::overlay_onto`] to put the edits
//! on, and hands the result to [`ChunkStore::insert`].
//!
//! Rejected: **a `ChunkSource` trait the store calls to generate**, as the
//! plan first drew it. The game generates from three places -- a stream of
//! chunks for a player, a compare-and-swap that needs the cell first, a
//! load-time fix-up that reads terrain round an old rack -- and each wants
//! it outside every lock of the store, in an order of its own. A store that
//! called out to generate would have to promise which of its locks are not
//! held when it does, which is the promise number 3 already keeps by never
//! calling out at all.

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock, RwLockWriteGuard};
use std::time::Instant;

use bad_engine_core::packed::PackedChunk;
use bad_engine_core::{BlockId, Chunk, ChunkPos, CHUNK_SIZE_X, CHUNK_SIZE_Y, CHUNK_SIZE_Z, CHUNK_VOLUME};

/// Number of independent lock shards.
pub const SHARD_COUNT: usize = 32;

/// How many edits [`ChunkStore::edited_since`] can look back over. Past it,
/// a cache older than the oldest is told it is stale, which is always safe:
/// the cost of a wrong "stale" is one recomputation.
pub const RECENT_EDITS: usize = 1024;

/// The most chunk arrivals kept between two calls to
/// [`ChunkStore::take_arrivals`]. A caller drains them all; past this a
/// burst is dropped rather than held, and what it held is found the next
/// time the chunk comes in.
pub const MAX_ARRIVALS: usize = 4096;

/// A cell of the world.
pub type Cell = (i32, i32, i32);

/// The edits, by chunk and flat index (`Chunk::index`).
pub type Overlay = HashMap<ChunkPos, HashMap<u32, BlockId>>;

/// One entry of the journal: the edit's serial and its cell.
type Edit = (u64, Cell);

/// The cell a chunk and a flat index name: `Chunk::index` undone (x
/// fastest, then z, then y) and put back where the chunk is.
pub fn cell_of(pos: ChunkPos, index: u32) -> Cell {
    let index = index as usize;
    let (x, z, y) = (index % CHUNK_SIZE_X, index / CHUNK_SIZE_X % CHUNK_SIZE_Z, index / (CHUNK_SIZE_X * CHUNK_SIZE_Z));
    (pos.x * CHUNK_SIZE_X as i32 + x as i32, y as i32, pos.z * CHUNK_SIZE_Z as i32 + z as i32)
}

struct Cached<X> {
    /// Kept packed, a section at a time (`bad_engine_core::packed`): a flat
    /// chunk is 131 KB at a height of 256, and a cache of a few thousand of
    /// them was a gigabyte -- in singleplayer, in the same process as the
    /// client's own copy of the same world.
    chunk: Arc<PackedChunk>,
    /// What the game keeps beside the chunk.
    extra: X,
    /// When this chunk was last read, as milliseconds since the store was
    /// made.
    ///
    /// **Atomic so that reading a block is a read lock.** Touching an
    /// `Instant` field means taking the shard's *write* lock, which is to
    /// say that every block lookup serialised against every other lookup in
    /// the same shard -- for the sake of an LRU stamp nobody reads until the
    /// shard is full. That was a slow-burning cost with only players walking
    /// about; it stops being one the moment a mechanic reads the world
    /// (water asks about six cells per queued cell, hundreds a second).
    ///
    /// Milliseconds rather than an `Instant` because there is no atomic
    /// `Instant`, and millisecond resolution is far finer than an eviction
    /// policy that measures ages in minutes.
    last_access: AtomicU64,
}

struct Shard<X> {
    chunks: HashMap<ChunkPos, Cached<X>>,
}

impl<X> Default for Shard<X> {
    fn default() -> Self {
        Self { chunks: HashMap::new() }
    }
}

/// One cell of a write, worked out by the game before any lock is taken:
/// where it is, already in the world's range, and what is really written.
#[derive(Clone, Copy, Debug)]
pub struct Write {
    /// The cell, taken into the world's range.
    pub at: Cell,
    pub pos: ChunkPos,
    pub lx: usize,
    pub lz: usize,
    pub index: u32,
    /// For a compare-and-swap, what the cell must hold.
    pub expected: Option<BlockId>,
    /// What is written. The game may rewrite it after [`Write::new`] (the
    /// snow a thing leaves); [`compare_only`](Self::compare_only) is decided
    /// before that, on what the caller asked for.
    pub block: BlockId,
    /// **Compared and not written**: the caller asked for the block it
    /// expects, which is how it says "and this cell must still be what I
    /// read" for a cell it read to decide but does not take. Written back
    /// over itself it would count as an edit ([`ChunkStore::is_edited`]),
    /// which is what breaks a ruin chest's seal in the game.
    pub compare_only: bool,
}

impl Write {
    /// A write of `block` at `at` -- already in the world's range -- or
    /// `None` past the world's height.
    pub fn new(at: Cell, expected: Option<BlockId>, block: BlockId) -> Option<Self> {
        let (gx, gy, gz) = at;
        if gy < 0 || gy as usize >= CHUNK_SIZE_Y {
            return None;
        }
        let (pos, lx, lz) = ChunkPos::from_global(gx, gz);
        let index = Chunk::index(lx, gy as usize, lz) as u32;
        Some(Self { at, pos, lx, lz, index, expected, block, compare_only: expected == Some(block) })
    }
}

/// What the store holds, counted.
#[derive(Debug, Clone, Copy)]
pub struct StoreStats {
    pub cached_chunks: usize,
    pub edited_chunks: usize,
    pub edited_blocks: usize,
    pub generated_total: u64,
    pub evicted_total: u64,
    pub unsaved_edits: u64,
}

/// The cache, the overlay and the journal. `X` is what the game keeps
/// beside each cached chunk; `()` for a game that keeps nothing.
pub struct ChunkStore<X> {
    shards: Vec<RwLock<Shard<X>>>,
    /// Sparse edits, applied on top of generated terrain.
    edits: RwLock<Overlay>,
    max_cached_chunks: usize,
    dirty: AtomicU64,
    generated_total: AtomicU64,
    evicted_total: AtomicU64,
    /// What `Cached::last_access` counts from.
    epoch: Instant,
    /// `stamp()` as of the last `refresh_clock`. `cached()` is the funnel
    /// for every block read a server's tick does -- item physics, falling
    /// sand, the anticheat's ground checks -- tens of thousands of calls a
    /// tick, and a clock read per call is measurable where a relaxed atomic
    /// load is not. Refreshed once a tick, which is fifty times finer than
    /// an eviction policy that measures ages in minutes needs.
    coarse_now: AtomicU64,
    /// How many edits there have ever been, and where the last
    /// [`RECENT_EDITS`] of them were: what a cache of something worked out
    /// *from* the blocks asks to find out whether it is stale
    /// ([`ChunkStore::edited_since`]).
    ///
    /// **Here, at the one door every edit comes through**, and not a
    /// notification each mechanic that edits has to remember to send. The
    /// game's rooms were the first such cache, and the edits that change a
    /// room come from a player, a fire burning a wall through, a door swung,
    /// sand falling -- a cache invalidated by the paths that remember to
    /// invalidate it is a hut that stays sealed after the fire has eaten its
    /// wall.
    edit_serial: AtomicU64,
    recent_edits: Mutex<VecDeque<Edit>>,
    /// Chunks with edits in them that have come into the cache since the
    /// last [`ChunkStore::take_arrivals`]: what a list of cells that must
    /// match the blocks reads to find what a crash left it without. Only
    /// chunks with edits, because only an edit can be one of those cells,
    /// and capped so a store nobody drains (a test) cannot grow it without
    /// end.
    arrivals: Mutex<Vec<ChunkPos>>,
}

impl<X> ChunkStore<X> {
    /// An empty store that caches up to about `max_cached_chunks` chunks
    /// (a shard never drops below eight).
    pub fn new(max_cached_chunks: usize) -> Self {
        Self {
            shards: (0..SHARD_COUNT).map(|_| RwLock::new(Shard::default())).collect(),
            edits: RwLock::new(HashMap::new()),
            max_cached_chunks,
            dirty: AtomicU64::new(0),
            generated_total: AtomicU64::new(0),
            evicted_total: AtomicU64::new(0),
            epoch: Instant::now(),
            coarse_now: AtomicU64::new(0),
            edit_serial: AtomicU64::new(0),
            recent_edits: Mutex::new(VecDeque::with_capacity(RECENT_EDITS)),
            arrivals: Mutex::new(Vec::new()),
        }
    }

    /// Refresh the coarse clock `cached()` stamps accesses with. Called once
    /// per tick; cheap enough to call anywhere else that wants fresher
    /// eviction stamps.
    pub fn refresh_clock(&self) {
        self.coarse_now.store(self.stamp(), Ordering::Relaxed);
    }

    /// Now, in the units `Cached::last_access` is kept in.
    #[inline]
    fn stamp(&self) -> u64 {
        self.epoch.elapsed().as_millis() as u64
    }

    #[inline]
    fn shard_index(pos: ChunkPos) -> usize {
        // Cheap spatial hash. Mixing both axes matters: `x % N` alone would
        // put a whole north-south corridor of chunks -- exactly what one
        // player walking in a straight line touches -- into one shard.
        let h = (pos.x as u32).wrapping_mul(0x9E37_79B1) ^ (pos.z as u32).wrapping_mul(0x85EB_CA6B);
        (h as usize) % SHARD_COUNT
    }

    /// Cached lookup only -- never generates. Used on the hot path and by an
    /// anticheat's ground check, which must not be able to trigger terrain
    /// generation, or a malicious client could make the server generate
    /// chunks at will.
    pub fn cached(&self, pos: ChunkPos) -> Option<Arc<PackedChunk>> {
        let guard = self.shards[Self::shard_index(pos)].read().unwrap_or_else(|e| e.into_inner());
        let entry = guard.chunks.get(&pos)?;
        entry.last_access.store(self.coarse_now.load(Ordering::Relaxed), Ordering::Relaxed);
        Some(Arc::clone(&entry.chunk))
    }

    /// What the game keeps beside a cached chunk, read under the shard's
    /// read lock. `None` when the chunk is not cached.
    pub fn with_extra<R>(&self, pos: ChunkPos, read: impl FnOnce(&X) -> R) -> Option<R> {
        let guard = self.shards[Self::shard_index(pos)].read().unwrap_or_else(|e| e.into_inner());
        guard.chunks.get(&pos).map(|entry| read(&entry.extra))
    }

    /// What the game keeps beside a cached chunk, changed under the shard's
    /// write lock -- the lock every write to a block of that chunk takes, so
    /// a change here and a block written are never seen half done. `None`
    /// when the chunk is not cached.
    pub fn with_extra_mut<R>(&self, pos: ChunkPos, change: impl FnOnce(&mut X) -> R) -> Option<R> {
        let mut guard = self.shards[Self::shard_index(pos)].write().unwrap_or_else(|e| e.into_inner());
        guard.chunks.get_mut(&pos).map(|entry| change(&mut entry.extra))
    }

    /// **Puts the edits on a chunk the game has just generated**, and counts
    /// one generation. The game's decorators and mods run before this, never
    /// after: anything after the edits would bulldoze what was built there.
    /// Takes only a brief read of the overlay.
    pub fn overlay_onto(&self, chunk: &mut Chunk) {
        let edits = self.edits.read().unwrap_or_else(|e| e.into_inner());
        if let Some(chunk_edits) = edits.get(&chunk.pos) {
            for (&index, &block) in chunk_edits {
                if (index as usize) < CHUNK_VOLUME {
                    chunk.blocks[index as usize] = block;
                }
            }
        }
        self.generated_total.fetch_add(1, Ordering::Relaxed);
    }

    /// **Publishes a freshly generated chunk**, with what the game keeps
    /// beside it built by `extra` from the chunk as published. If another
    /// task published the same chunk first, that one wins -- generation is
    /// deterministic and the overlay is applied to both, so they are the
    /// same anyway, and keeping the existing `Arc` avoids invalidating
    /// handles other tasks are already holding. `extra` is not called then.
    pub fn insert(&self, chunk: Chunk, extra: impl FnOnce(&PackedChunk) -> X) -> Arc<PackedChunk> {
        let pos = chunk.pos;
        // Packed before the shard lock is taken, not under it. Packing walks
        // every cell of the chunk, and this is the lock every block read in
        // the shard waits on. When another task published the same chunk
        // first the packing is thrown away, which is the rare race and a
        // fraction of a millisecond.
        let mut packed = PackedChunk::pack(&chunk);
        drop(chunk);
        let mut guard = self.shards[Self::shard_index(pos)].write().unwrap_or_else(|e| e.into_inner());
        if let Some(existing) = guard.chunks.get(&pos) {
            existing.last_access.store(self.stamp(), Ordering::Relaxed);
            return Arc::clone(&existing.chunk);
        }
        // **The overlay again, under the shard's lock.** `overlay_onto` read
        // it before this chunk existed anywhere, and an edit that landed in
        // between -- overlay written, then no cached chunk for the write to
        // update -- was lost from the cache: the chunk went in as the
        // generator drew it, and every read said grass where water had been
        // placed. A scenario that filled a river on a field hit it in one
        // full run of two. Read here, a write is either already in the
        // overlay or takes this lock after us and finds the chunk cached.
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
                        let (x, z, y) = (index % CHUNK_SIZE_X, index / CHUNK_SIZE_X % CHUNK_SIZE_Z, index / (CHUNK_SIZE_X * CHUNK_SIZE_Z));
                        if packed.get(x, y, z) != block {
                            packed.set(x, y, z, block);
                        }
                    }
                }
            }
        }
        let extra = extra(&packed);
        let arc = Arc::new(packed);
        guard.chunks.insert(pos, Cached { chunk: Arc::clone(&arc), extra, last_access: AtomicU64::new(self.stamp()) });
        self.evict_if_needed(&mut guard);
        arc
    }

    /// LRU eviction, per shard. Evicting is safe precisely because of the
    /// overlay: the chunk can be made again on demand, edits and all.
    fn evict_if_needed(&self, shard: &mut Shard<X>) {
        let per_shard_cap = (self.max_cached_chunks / SHARD_COUNT).max(8);
        if shard.chunks.len() <= per_shard_cap {
            return;
        }
        let overflow = shard.chunks.len() - per_shard_cap;
        let mut by_age: Vec<(ChunkPos, u64)> =
            shard.chunks.iter().map(|(&pos, entry)| (pos, entry.last_access.load(Ordering::Relaxed))).collect();
        by_age.sort_by_key(|&(_, t)| t);
        for (pos, _) in by_age.into_iter().take(overflow) {
            shard.chunks.remove(&pos);
            self.evicted_total.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// **Writes one cell**, comparing first if the write expects something,
    /// and says whether it did. `then` is handed what the game keeps beside
    /// the chunk, under the same hold of the shard's lock, and answers a
    /// flag the game wants back afterwards (`Some(flag)`; `None` is a
    /// comparison that failed).
    ///
    /// **The overlay and the cached chunk are written under one hold of the
    /// shard's lock**, and the comparison is made under it too. They used to
    /// be written one after the other under separate locks, so two writes to
    /// one cell could land in the overlay in one order and in the cache in
    /// the other -- the cell served one block until the chunk was evicted and
    /// another after. Shard, then overlay, is the order `insert` takes them
    /// in, so no new lock order is made.
    ///
    /// A write that compares against a chunk not cached fails: the game
    /// generates and caches it before asking, and a chunk evicted in the
    /// instant between is refused rather than guessed -- a refused edit is a
    /// correction the client applies, a guessed one is a block out of
    /// nothing.
    pub fn write<F>(&self, write: &Write, then: impl FnOnce(&mut X, &Write) -> F) -> Option<F>
    where
        F: Default,
    {
        let mut guard = self.shards[Self::shard_index(write.pos)].write().unwrap_or_else(|e| e.into_inner());
        if !Self::holds_expected(&guard, write) {
            return None;
        }
        let flag = self.write_locked(&mut guard, write, then);
        drop(guard);
        self.journal(write);
        Some(flag)
    }

    /// **Writes every cell of `writes` only if every one of them still holds
    /// what it expects**, and says whether it did -- the flags `then` answered
    /// for each cell written, `F::default()` for a cell only compared. All or
    /// nothing, under every shard lock the cells live in at once.
    ///
    /// Why it exists, in the game's words: a bed is two cells, a door two, a
    /// drying rack four and a lean-to fifteen, and each of their cells is the
    /// whole thing to a break. Two players breaking the two ends of one bed in
    /// the same instant each claimed their own end, each won, each dropped a
    /// bed. A claim of every cell at once has one winner.
    ///
    /// **The shard locks are taken in the order of their index**, every time.
    /// Two of these over cells in shards 3 and 7 would otherwise be able to
    /// take 3 and 7 from opposite ends and each wait on the other for ever;
    /// one order for every caller is the textbook answer, and the only other
    /// writers of a shard (`write`, `insert`) hold one shard at a time and
    /// never wait for a second, so they cannot close a cycle either. The
    /// overlay is taken after the shards, as `write` takes it.
    ///
    /// A cell named twice is a caller's mistake: both would be compared with
    /// the block before either write, and the second write would win.
    pub fn write_all<F>(&self, writes: &[Write], mut then: impl FnMut(&mut X, &Write) -> F) -> Option<Vec<F>>
    where
        F: Default,
    {
        debug_assert!(
            writes.iter().enumerate().all(|(i, a)| writes[..i].iter().all(|b| (a.pos, a.index) != (b.pos, b.index))),
            "write_all was given one cell twice"
        );
        let mut order: Vec<usize> = writes.iter().map(|write| Self::shard_index(write.pos)).collect();
        order.sort_unstable();
        order.dedup();
        let mut guards: Vec<(usize, RwLockWriteGuard<'_, Shard<X>>)> =
            order.into_iter().map(|shard| (shard, self.shards[shard].write().unwrap_or_else(|e| e.into_inner()))).collect();
        let at: Vec<usize> = writes
            .iter()
            .map(|write| {
                let shard = Self::shard_index(write.pos);
                guards.iter().position(|(held, _)| *held == shard).expect("every shard was locked above")
            })
            .collect();
        if !writes.iter().zip(&at).all(|(write, &g)| Self::holds_expected(&guards[g].1, write)) {
            return None;
        }
        let flags: Vec<Option<F>> = writes
            .iter()
            .zip(&at)
            .map(|(write, &g)| (!write.compare_only).then(|| self.write_locked(&mut guards[g].1, write, &mut then)))
            .collect();
        drop(guards);
        Some(
            writes
                .iter()
                .zip(flags)
                .map(|(write, flag)| match flag {
                    Some(flag) => {
                        self.journal(write);
                        flag
                    }
                    None => F::default(),
                })
                .collect(),
        )
    }

    /// Under the shard's lock: whether the cell still holds what the write
    /// expects. Always for a plain overwrite; never for a chunk not cached.
    fn holds_expected(shard: &Shard<X>, write: &Write) -> bool {
        let Some(expected) = write.expected else {
            return true;
        };
        shard.chunks.get(&write.pos).is_some_and(|entry| entry.chunk.get(write.lx, write.at.1 as usize, write.lz) == expected)
    }

    /// Under the shard's lock: the overlay and the cached chunk written, and
    /// the game handed what it keeps beside the chunk.
    ///
    /// `Arc::make_mut` clones only when another task is mid-send with the old
    /// version, which is exactly the behaviour wanted: no reader ever sees a
    /// chunk change underneath it.
    fn write_locked<F: Default>(&self, shard: &mut Shard<X>, write: &Write, then: impl FnOnce(&mut X, &Write) -> F) -> F {
        {
            let mut edits = self.edits.write().unwrap_or_else(|e| e.into_inner());
            edits.entry(write.pos).or_default().insert(write.index, write.block);
        }
        self.dirty.fetch_add(1, Ordering::Relaxed);
        match shard.chunks.get_mut(&write.pos) {
            Some(entry) => {
                Arc::make_mut(&mut entry.chunk).set(write.lx, write.at.1 as usize, write.lz, write.block);
                *entry.last_access.get_mut() = self.stamp();
                then(&mut entry.extra, write)
            }
            None => F::default(),
        }
    }

    /// After the shard's lock is let go: the journal.
    ///
    /// **The journal after the cache, not before it.** A reader takes a
    /// serial, reads blocks, and later asks `edited_since` whether its answer
    /// still holds. Journalled before the cache was written, an edit could
    /// carry a serial the reader had already taken while the reader still
    /// read the old block -- and then nothing after that serial said the
    /// answer was stale. Under the journal's lock, so a serial and the entry
    /// that carries it are never seen apart.
    fn journal(&self, write: &Write) {
        let mut recent = self.recent_edits.lock().unwrap_or_else(|e| e.into_inner());
        let serial = self.edit_serial.fetch_add(1, Ordering::AcqRel) + 1;
        if recent.len() == RECENT_EDITS {
            recent.pop_front();
        }
        recent.push_back((serial, write.at));
    }

    /// Counts a change the game keeps beside the blocks (its held water) as
    /// unsaved, so [`has_unsaved_changes`](Self::has_unsaved_changes) says so.
    pub fn mark_dirty(&self) {
        self.dirty.fetch_add(1, Ordering::Relaxed);
    }

    /// The count of every edit so far: take it with a computed answer, and
    /// hand it back to [`edited_since`](Self::edited_since) to ask whether
    /// the answer still holds.
    pub fn edit_serial(&self) -> u64 {
        self.edit_serial.load(Ordering::Acquire)
    }

    /// Has any cell from `low` to `high` (corners inclusive) been written
    /// since `serial`? `true` too when the answer is no longer known -- the
    /// edits since then have run off the end of [`RECENT_EDITS`].
    ///
    /// Nothing but an atomic load when nothing has been written, which on a
    /// quiet server is almost every time it is asked.
    pub fn edited_since(&self, serial: u64, low: Cell, high: Cell) -> bool {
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

    /// Every edited chunk that has arrived in the cache since the last call.
    pub fn take_arrivals(&self) -> Vec<ChunkPos> {
        std::mem::take(&mut *self.arrivals.lock().unwrap_or_else(|e| e.into_inner()))
    }

    /// Whether anything has ever been written to this cell -- the same block
    /// written back still counts, which is the whole use of it.
    pub fn is_edited(&self, pos: ChunkPos, index: u32) -> bool {
        self.edits.read().unwrap_or_else(|e| e.into_inner()).get(&pos).is_some_and(|chunk| chunk.contains_key(&index))
    }

    /// Every chunk the overlay holds an edit in.
    pub fn edited_chunks(&self) -> Vec<ChunkPos> {
        self.edits.read().unwrap_or_else(|e| e.into_inner()).keys().copied().collect()
    }

    /// The edits in one chunk, as cells and what is in them.
    pub fn edits_in(&self, pos: ChunkPos) -> Vec<(Cell, BlockId)> {
        let edits = self.edits.read().unwrap_or_else(|e| e.into_inner());
        let Some(chunk) = edits.get(&pos) else {
            return Vec::new();
        };
        chunk
            .iter()
            .filter(|&(&index, _)| (index as usize) < CHUNK_VOLUME)
            .map(|(&index, &block)| (cell_of(pos, index), block))
            .collect()
    }

    /// The whole overlay, read under its lock: what a save copies and what a
    /// load-time fix-up looks through. Nothing of the store may be called
    /// from inside `read` that writes.
    pub fn with_edits<R>(&self, read: impl FnOnce(&Overlay) -> R) -> R {
        read(&self.edits.read().unwrap_or_else(|e| e.into_inner()))
    }

    /// Puts saved edits back into the overlay, before any chunk is cached.
    /// Answers how many cells.
    pub fn load_edits(&self, saved: impl IntoIterator<Item = (ChunkPos, Vec<(u32, BlockId)>)>) -> usize {
        let mut edits = self.edits.write().unwrap_or_else(|e| e.into_inner());
        let mut count = 0;
        for (pos, blocks) in saved {
            let entry = edits.entry(pos).or_default();
            for (index, block) in blocks {
                entry.insert(index, block);
                count += 1;
            }
        }
        count
    }

    pub fn stats(&self) -> StoreStats {
        let cached_chunks = self.shards.iter().map(|s| s.read().unwrap_or_else(|e| e.into_inner()).chunks.len()).sum();
        let edits = self.edits.read().unwrap_or_else(|e| e.into_inner());
        StoreStats {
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

    /// Everything is on disk: the count of unsaved changes back to nought.
    pub fn mark_saved(&self) {
        self.dirty.store(0, Ordering::Relaxed);
    }
}

#[cfg(test)]
#[path = "store_tests.rs"]
mod tests;
