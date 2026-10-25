//! Chunks, and their light, kept sixteen blocks of height at a time.
//!
//! **The packing is the engine's** (`bad_engine_core::packed`, Bad Engine
//! step 4), with the measurements that chose it. Re-exported here so
//! `packed::PackedChunk` is the path it always was. What stayed is what
//! needs the game to say: the tests that pack chunks the game's own
//! generator makes.

pub use bad_engine_core::packed::*;

#[cfg(test)]
mod generated_tests {
    use super::*;
    use crate::types::{BlockId, Chunk, ChunkPos, BLOCK_AIR, BLOCK_DIRT, CHUNK_SIZE_X, CHUNK_SIZE_Y, CHUNK_SIZE_Z, CHUNK_VOLUME};

    /// One horizontal slice of a chunk's array: the engine's `PLANE`,
    /// private there.
    const PLANE: usize = CHUNK_SIZE_X * CHUNK_SIZE_Z;

    fn sky(pos: ChunkPos) -> Chunk {
        Chunk { pos, blocks: vec![BLOCK_AIR; CHUNK_VOLUME] }
    }

    #[test]
    fn the_skyline_and_column_heights_agree_with_the_flat_chunk() {
        let generator = crate::worldgen::WorldGen::new(4242);
        let mut cases: Vec<Chunk> = [(0, 0), (5, -3), (-20, 11)]
            .into_iter()
            .map(|(x, z)| generator.generate_chunk(ChunkPos::new(x, z)))
            .collect();
        cases.push(sky(ChunkPos::new(1, 1)));
        let mut roof = sky(ChunkPos::new(2, 2));
        roof.blocks[Chunk::index(4, CHUNK_SIZE_Y - 1, 4)] = BLOCK_DIRT;
        cases.push(roof);
        let mut floor = sky(ChunkPos::new(3, 3));
        floor.blocks[Chunk::index(0, 0, 0)] = BLOCK_DIRT;
        cases.push(floor);

        for chunk in &cases {
            let packed = PackedChunk::pack(chunk);
            let flat = (0..CHUNK_SIZE_Y)
                .rev()
                .find(|&y| chunk.blocks[y * PLANE..(y + 1) * PLANE].iter().any(|&b| b != BLOCK_AIR))
                .map_or(0, |y| y as i32 + 1);
            assert_eq!(packed.skyline(), flat, "chunk {:?}", chunk.pos);
            for (x, z) in [(0, 0), (4, 4), (15, 15), (7, 3)] {
                assert_eq!(packed.height_at(x, z), chunk.height_at(x, z), "chunk {:?} column {x},{z}", chunk.pos);
            }
        }
    }

    #[test]
    fn a_generated_chunk_keeps_less_than_a_fifth_of_its_flat_block_array() {
        // The number the feature exists for, as a floor a regression has
        // to break: real terrain measured at 12.4 KB a chunk against 131,
        // headers and all (`tests/chunk_memory.rs`), and a fifth leaves
        // room for the generator to change without this going red for no
        // reason.
        let generator = crate::worldgen::WorldGen::new(4242);
        let (sx, sz) = generator.spawn_column();
        let chunk = generator.generate_chunk(ChunkPos::from_global(sx, sz).0);
        let packed = PackedChunk::pack(&chunk);
        let flat = CHUNK_VOLUME * std::mem::size_of::<BlockId>();
        assert!(
            packed.heap_bytes() * 5 < flat,
            "{} bytes packed against {flat} flat",
            packed.heap_bytes()
        );
        assert_eq!(packed.to_blocks(), chunk.blocks);
    }
}
