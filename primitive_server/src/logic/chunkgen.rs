//! The chunk generation queue: one place where terrain gets made.
//!
//! **The queue and its pool are Bad Engine's** since step 10a
//! (`bad_engine_server::chunkgen`), with everything this file used to say:
//! why the per-player pump that generated serially, twice and forgetfully
//! was replaced, why nearest first, why a nearer ask moves a chunk up and
//! why OS threads rather than tokio's blocking pool. What is the game's is
//! what a chunk is made *from*, and that is [`World`]: the generator (or a
//! mod's chain over it), the decorator, the edits laid over the terrain,
//! and the shard a packed chunk is published into. The pool reaches it
//! through [`WorldCache`], implemented here, and the name the server has
//! always used is an alias over that one instantiation -- so
//! `ChunkService::start(world, threads)` in `start` and in the tests is the
//! call it was.

use std::sync::Arc;

use primitive_shared::packed::PackedChunk;
use primitive_shared::types::{Chunk, ChunkPos};

use crate::logic::world::World;

pub use bad_engine_server::chunkgen::{ChunkServiceStats, WorldCache};

/// The pool over this game's world. See the module doc.
pub type ChunkService = bad_engine_server::chunkgen::ChunkService<World>;

/// Each method is the world's own, called by the pool exactly where the
/// pool called it when its field was an `Arc<World>`.
impl WorldCache for World {
    fn cached(&self, pos: ChunkPos) -> Option<Arc<PackedChunk>> {
        World::cached(self, pos)
    }

    fn generate(&self, pos: ChunkPos) -> Chunk {
        World::generate(self, pos)
    }

    fn insert(&self, chunk: Chunk) -> Arc<PackedChunk> {
        World::insert(self, chunk)
    }
}

#[cfg(test)]
#[path = "chunkgen_tests.rs"]
mod tests;
