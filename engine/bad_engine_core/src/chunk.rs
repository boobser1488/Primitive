//! What a block id is, where a chunk is, and how a chunk keeps its blocks.
//!
//! Cut out of the game's `types.rs`, where these sat at the top of eleven
//! thousand lines of what each block *is*. Everything here is a fact about
//! storage, and none of it may change shape: a chunk's serde form is its
//! save file and its wire form, so `Chunk` keeps `pos` before `blocks`,
//! `ChunkPos` keeps `x` before `z`, a block id stays a `u16`, and the index
//! stays y-major -- every index a saved world wrote names the cell it named
//! when it was written.

use serde::{Deserialize, Serialize};

/// A chunk's width, east to west, in blocks.
pub const CHUNK_SIZE_X: usize = 16;
/// **How tall a chunk is: 384 blocks**, the whole height of the world --
/// a chunk is one column, not a stack of sections streamed apart.
///
/// The number is the game's choice and its reasons are written beside its
/// re-export in the game (what it cost in memory, on the wire and in the
/// light pass when it grew from 256, and the two ways rejected). What the
/// engine relies on is only that it is a multiple of
/// [`packed::SECTION_HEIGHT`](crate::packed::SECTION_HEIGHT), which the
/// assertion under it holds at compile time.
pub const CHUNK_SIZE_Y: usize = 384;
const _: () = assert!(CHUNK_SIZE_Y % crate::packed::SECTION_HEIGHT == 0, "a chunk is a whole number of sections");
/// A chunk's depth, north to south, in blocks.
pub const CHUNK_SIZE_Z: usize = 16;
pub const CHUNK_VOLUME: usize = CHUNK_SIZE_X * CHUNK_SIZE_Y * CHUNK_SIZE_Z;

/// One cell of the world: a kind in the low bits and whatever the game
/// keeps in the rest (an orientation, a variant, a wood). **Sixteen bits
/// and no more**: it is what every save and every chunk on the wire is made
/// of, and a wider id would be a new save format.
pub type BlockId = u16;

/// The id of an empty cell. Zero, because a chunk is born as a vector of
/// zeroes and the sky above every column is nothing; the game's own name
/// for it is defined as this, so the two cannot disagree.
pub const AIR: BlockId = 0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ChunkPos {
    pub x: i32,
    pub z: i32,
}

impl ChunkPos {
    pub fn new(x: i32, z: i32) -> Self {
        Self { x, z }
    }

    /// Converts a global block coordinate into (chunk position, local x, local z).
    ///
    /// FIX (per plan warning "Работа с отрицательными координатами"): must use
    /// div_euclid/rem_euclid rather than plain `/` and `%`, otherwise negative
    /// global coordinates map to the wrong chunk/local index.
    pub fn from_global(gx: i32, gz: i32) -> (ChunkPos, usize, usize) {
        let cx = gx.div_euclid(CHUNK_SIZE_X as i32);
        let cz = gz.div_euclid(CHUNK_SIZE_Z as i32);
        let lx = gx.rem_euclid(CHUNK_SIZE_X as i32) as usize;
        let lz = gz.rem_euclid(CHUNK_SIZE_Z as i32) as usize;
        (ChunkPos::new(cx, cz), lx, lz)
    }

    /// Chunk containing a world-space position.
    ///
    /// Takes either float: a position is an `f64` wherever it is kept, and
    /// an `f32` wherever it has already been measured from somewhere near.
    pub fn from_world(x: impl Into<f64>, z: impl Into<f64>) -> ChunkPos {
        let (pos, _, _) = ChunkPos::from_global(x.into().floor() as i32, z.into().floor() as i32);
        pos
    }

    /// Chebyshev distance in chunks -- the natural metric for a square
    /// render/interest area.
    ///
    /// **Worked out in `i64` because one side of it comes off a socket.**
    /// A `ChunkPos` is two `i32`s that a client picks, and the very first
    /// thing done with a `RequestChunk` is to measure it against where
    /// the player is (`anticheat::check_chunk_request`). Subtracting
    /// `i32::MIN` from a chunk near the origin overflows: in a debug
    /// build that is a panic on the reader task -- a disconnect for one
    /// malformed packet -- and in release it wraps to a *negative*
    /// distance, which passes the range check and lets a client have the
    /// server generate terrain anywhere it likes.
    ///
    /// Saturating at `i32::MAX` rather than returning the true `i64`:
    /// every caller compares against a view distance of a few dozen, so
    /// "further than anything" is the whole of the answer they need.
    pub fn chebyshev_distance(&self, other: ChunkPos) -> i32 {
        let dx = (self.x as i64 - other.x as i64).abs();
        let dz = (self.z as i64 - other.z as i64).abs();
        dx.max(dz).min(i32::MAX as i64) as i32
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Chunk {
    pub pos: ChunkPos,
    // FIX: a fixed-size array ([T; 256]) is the "flat array, not Vec<Vec<T>>"
    // layout the plan calls for, but serde's built-in derive only covers
    // arrays up to length 32 without pulling in an extra crate (e.g.
    // serde_arrays). A single Vec<BlockId> of exactly CHUNK_VOLUME elements
    // keeps the same one-flat-buffer property (contiguous, no nesting,
    // O(1) indexed access) while staying trivially (de)serializable.
    //
    // **Run-length encoded on the wire, flat in memory.** A column two
    // hundred and fifty-six blocks tall is stone at the bottom, air at
    // the top and a thin crust of everything interesting between, and
    // sent raw that is 131 KB a chunk -- four times what it cost at
    // sixty-four, for a quarter more information. Measured over real
    // generated chunks it is about eleven hundred runs, which is four
    // and a half kilobytes: the same chunk at a twenty-ninth of the
    // bandwidth. See `rle_blocks`.
    #[serde(with = "rle_blocks")]
    pub blocks: Vec<BlockId>,
}

/// How a chunk's block array travels: as `(run length, block)` pairs.
///
/// Chosen over a general compressor for three reasons that are all about
/// this data rather than about compression. A chunk's array is laid out
/// y-first (`Chunk::index`), so a layer of air or stone is one long run
/// by construction; run-length needs no dictionary and no dependency; and
/// decoding is a loop of copies with no state a malicious length could
/// blow up -- the total is checked against `CHUNK_VOLUME` before a single
/// cell is written.
mod rle_blocks {
    use super::{BlockId, CHUNK_VOLUME};
    use serde::{de::Error, Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<S: Serializer>(blocks: &[BlockId], s: S) -> Result<S::Ok, S::Error> {
        let mut runs: Vec<(u32, BlockId)> = Vec::new();
        for &block in blocks {
            match runs.last_mut() {
                Some((count, last)) if *last == block => *count += 1,
                _ => runs.push((1, block)),
            }
        }
        runs.serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<BlockId>, D::Error> {
        let runs: Vec<(u32, BlockId)> = Vec::deserialize(d)?;
        // Summed before anything is allocated: a packet claiming a run of
        // four billion stone must be refused, not attempted.
        let total: u64 = runs.iter().map(|(count, _)| *count as u64).sum();
        if total > CHUNK_VOLUME as u64 {
            return Err(D::Error::custom(format!(
                "a chunk of {total} cells, and a chunk holds {CHUNK_VOLUME}"
            )));
        }
        let mut blocks = Vec::with_capacity(total as usize);
        for (count, block) in runs {
            blocks.extend(std::iter::repeat_n(block, count as usize));
        }
        // A *short* chunk is still let through, deliberately: the length
        // check lives in `Chunk::is_well_formed`, on receipt, where the
        // client already turns a malformed chunk into an error rather
        // than a panic. Two places deciding that would disagree one day.
        Ok(blocks)
    }
}

impl Chunk {
    #[inline]
    pub fn index(x: usize, y: usize, z: usize) -> usize {
        (y * CHUNK_SIZE_Z + z) * CHUNK_SIZE_X + x
    }

    /// Whether this chunk has the block array its accessors assume.
    ///
    /// **The one thing a `Vec` costs that a fixed-size array would not.**
    /// The field is a `Vec` because serde's derive stops at arrays of
    /// thirty-two (see the note on the field), and the price of that is
    /// that a chunk arriving over a socket carries its own length --
    /// whatever the sender felt like putting there. Every accessor here
    /// indexes straight into it, so a chunk one element short is a panic
    /// in `get`, which for a client means the game closing on a packet.
    ///
    /// Deserialisation cannot check this: bincode is being asked for a
    /// `Vec<BlockId>` and a short one is a perfectly good `Vec`. So it
    /// is checked on receipt, where inventories are already checked with
    /// `sanitize` and for the same reason -- everything off a wire is a
    /// claim until something has looked at it.
    ///
    /// A predicate rather than a repair: an inventory can be sensibly
    /// clamped back into shape, but a chunk of the wrong size is not a
    /// chunk with a mistake in it, it is terrain nobody can reconstruct.
    /// Padding it with air would draw a hole in the world and let the
    /// player walk into it.
    #[inline]
    pub fn is_well_formed(&self) -> bool {
        self.blocks.len() == CHUNK_VOLUME
    }

    #[inline]
    pub fn get(&self, x: usize, y: usize, z: usize) -> BlockId {
        self.blocks[Self::index(x, y, z)]
    }

    #[inline]
    pub fn set(&mut self, x: usize, y: usize, z: usize, id: BlockId) {
        self.blocks[Self::index(x, y, z)] = id;
    }

    /// Highest non-air block in a column, or -1 for an entirely empty
    /// column. Used by the server to pick a safe spawn height.
    pub fn height_at(&self, x: usize, z: usize) -> i32 {
        for y in (0..CHUNK_SIZE_Y).rev() {
            if self.get(x, y, z) != AIR {
                return y as i32;
            }
        }
        -1
    }

    /// A chunk of sky with one layer of `floor` at y = 0: the trivial
    /// world, for tests and as a fallback when there is no generator.
    ///
    /// **The floor is the caller's.** In the game this was
    /// `Chunk::generate_flat`, which laid the game's grass; an engine that
    /// named a block would be an engine with one game's blocks in it, so
    /// the game passes its own (`Chunk::flat(pos, BLOCK_GRASS)`).
    pub fn flat(pos: ChunkPos, floor: BlockId) -> Self {
        let mut blocks = vec![AIR; CHUNK_VOLUME];
        for x in 0..CHUNK_SIZE_X {
            for z in 0..CHUNK_SIZE_Z {
                blocks[Self::index(x, 0, z)] = floor;
            }
        }
        Self { pos, blocks }
    }
}

#[cfg(test)]
#[path = "chunk_tests.rs"]
mod tests;
