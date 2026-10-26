//! Light, as the game asks for it: the engine's flood
//! (`bad_engine_voxel::lighting` -- Bad Engine step 6) lit by this game's
//! blocks (`block_table`).
//!
//! The flood, the light map, the seams, the column passes and every "why"
//! about them moved to the engine with the file. What stayed is what only
//! the game can say: which table the light reads, and the tests that hold
//! the light to the game's own blocks and its generated terrain.

use std::ops::{Deref, DerefMut};

pub use bad_engine_voxel::lighting::{chunk_blocks, BlockSource, Channel};

use crate::block_table::block_table;
use crate::types::BlockId;

// What the tests below this file's wrapper read through `super::*`, as
// they did when the flood was written here.
#[cfg(test)]
use {
    crate::types::{
        light_emission, Chunk, ChunkPos, BLOCK_AIR, CHUNK_SIZE_X, CHUNK_SIZE_Y, CHUNK_SIZE_Z, CHUNK_VOLUME, MAX_LIGHT,
    },
    std::collections::HashMap,
};

/// The engine's light map, made with the game's block table.
///
/// **A wrapper, so that `LightMap::new()` still takes nothing.** The
/// engine's map is handed its table when it is made, and some two hundred
/// and sixty places in three crates make one -- nearly all of them tests
/// that light a few chunks. Three ways were weighed:
///
/// * *Pass the table at every one of them* (`LightMap::new(block_table())`):
///   correct, and two hundred and sixty lines that say nothing but "this
///   game's blocks", in code that is already this game's.
/// * *A process-wide table the game sets once in the engine*: the step-5
///   lesson (`bad_engine_render::switch`) -- a map made before the set
///   reads the wrong table, silently, for its whole life.
/// * **This (chosen).** One type at the old path whose `new` names the
///   table, and `Deref` to the engine's map for every method, so a call
///   site reads exactly as it did.
pub struct LightMap(bad_engine_voxel::lighting::LightMap);

impl LightMap {
    pub fn new() -> Self {
        Self(bad_engine_voxel::lighting::LightMap::new(block_table()))
    }
}

impl Default for LightMap {
    fn default() -> Self {
        Self::new()
    }
}

impl Deref for LightMap {
    type Target = bad_engine_voxel::lighting::LightMap;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for LightMap {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

/// [`bad_engine_voxel::lighting::compute_isolated`] over the game's blocks.
pub fn compute_isolated(blocks: &[BlockId]) -> Vec<u8> {
    bad_engine_voxel::lighting::compute_isolated(blocks, block_table())
}

#[cfg(test)]
pub(crate) mod tests_support {
    pub use super::tests::*;

    use crate::types::BlockId;
    pub fn world_block(world: &super::tests::World, gx: i32, gy: i32, gz: i32) -> BlockId {
        use crate::lighting::BlockSource;
        world.block_at(gx, gy, gz).unwrap()
    }
}

#[cfg(test)]
#[path = "lighting_tests.rs"]
pub(crate) mod tests;

#[cfg(test)]
mod regression_tests {
    use super::tests_support::*;
    use super::*;
    use crate::types::{BLOCK_GLOWSTONE, BLOCK_STONE};

    /// The first of the two "sometimes wrong" bugs: an unloaded chunk
    /// used to read as full daylight, so sunlight leaked sideways out of
    /// nothing into sealed rock. Only visible near the frontier of the
    /// loaded area, which is why it seemed intermittent.
    #[test]
    fn light_does_not_leak_in_from_an_unloaded_neighbour() {
        let pos = ChunkPos::new(0, 0);
        let (mut world, mut light) = world_with(&[pos]);

        // Carve a sealed pocket deep inside the slab, right against the
        // seam with the (unloaded) chunk to the east.
        world.set(15, 20, 8, BLOCK_AIR);
        light.set_block(&world, 15, 20, 8, BLOCK_AIR);

        assert_eq!(
            light.sky(15, 20, 8),
            0,
            "a sealed pocket inside rock must be dark, even next to unloaded space"
        );
    }

    /// The second: breaking a block opens a cell with no light of its
    /// own, so nothing seeded the refill and the new cell stayed black
    /// however close the light source was.
    #[test]
    fn a_newly_broken_cell_is_lit_by_a_nearby_source() {
        let pos = ChunkPos::new(0, 0);
        let (mut world, mut light) = world_with(&[pos]);

        // A glowstone in a pocket, and solid stone beside it.
        world.set(8, 20, 8, BLOCK_AIR);
        light.set_block(&world, 8, 20, 8, BLOCK_AIR);
        world.set(8, 20, 8, BLOCK_GLOWSTONE);
        light.set_block(&world, 8, 20, 8, BLOCK_GLOWSTONE);

        // Dig the neighbouring block out.
        assert_eq!(world_block(&world, 9, 20, 8), BLOCK_STONE);
        world.set(9, 20, 8, BLOCK_AIR);
        light.set_block(&world, 9, 20, 8, BLOCK_AIR);

        assert!(
            light.block(9, 20, 8) > 0,
            "the cell next to a glowstone must light up when opened"
        );
    }
}

#[cfg(test)]
#[path = "lighting_recheck_tests.rs"]
mod recheck_tests;

#[cfg(test)]
#[path = "lighting_real_terrain_lighting_tests.rs"]
mod real_terrain_lighting;

#[cfg(test)]
mod bench {
    use super::*;
    use std::time::Instant;

    /// What it costs to light one chunk of real terrain, in isolation.
    ///
    /// A measurement rather than an assertion -- run it with
    /// `cargo test -p primitive_shared --release bench_lighting -- --ignored --nocapture`.
    /// Real generated terrain rather than a slab, because the cost is
    /// dominated by how much of the column is rock with caves in it, and
    /// a flat slab has neither.
    #[test]
    #[ignore = "a measurement, not an assertion -- run it explicitly"]
    fn bench_lighting() {
        const ROUNDS: usize = 200;
        const BATCHES: usize = 9;

        let gen = crate::worldgen::WorldGen::new(1337);
        let chunks: Vec<_> = [(5, 5), (0, 0), (-3, 7), (11, -2)]
            .map(|(cx, cz)| gen.generate_chunk(ChunkPos::new(cx, cz)))
            .into_iter()
            .collect();

        // The fastest batch, not the average of all of them: a desktop
        // measuring itself is interrupted constantly, and interruptions
        // only ever make a batch slower. Same argument as the client's
        // `bench_meshing`.
        let mut best = f64::MAX;
        for _ in 0..BATCHES {
            let started = Instant::now();
            for _ in 0..ROUNDS {
                for chunk in &chunks {
                    std::hint::black_box(compute_isolated(std::hint::black_box(&chunk.blocks)));
                }
            }
            best = best.min(started.elapsed().as_secs_f64() * 1000.0 / ROUNDS as f64);
        }
        println!("\ncompute_isolated: {:.4} ms per chunk", best / chunks.len() as f64);
    }

    /// A world that hands its chunks out whole, as the client's
    /// `ChunkManager` and the server's store do -- the per-cell
    /// `block_at` fallback of the test fixture would put 65,536 hash
    /// lookups a chunk into what is meant to be the light's own cost.
    struct Region {
        chunks: HashMap<ChunkPos, Chunk>,
    }

    impl BlockSource for Region {
        fn block_at(&self, gx: i32, gy: i32, gz: i32) -> Option<BlockId> {
            if gy < 0 || gy >= CHUNK_SIZE_Y as i32 {
                return Some(BLOCK_AIR);
            }
            let (pos, lx, lz) = ChunkPos::from_global(gx, gz);
            self.chunks.get(&pos).map(|c| c.get(lx, gy as usize, lz))
        }
        fn chunk_data(&self, pos: ChunkPos) -> Option<&[BlockId]> {
            self.chunks.get(&pos).map(|c| c.blocks.as_slice())
        }
    }

    impl Region {
        fn set(&mut self, gx: i32, gy: i32, gz: i32, id: BlockId) {
            let (pos, lx, lz) = ChunkPos::from_global(gx, gz);
            if let Some(c) = self.chunks.get_mut(&pos) {
                c.set(lx, gy as usize, lz, id);
            }
        }
    }

    /// FNV-1a over every light byte of `positions`, in the order given.
    fn light_hash(light: &LightMap, positions: &[ChunkPos]) -> u64 {
        let mut hash = 0xcbf2_9ce4_8422_2325u64;
        for &pos in positions {
            let data = light.chunk_light(pos).expect("lit");
            for idx in 0..CHUNK_VOLUME {
                hash ^= u64::from(data.get(idx));
                hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
            }
        }
        hash
    }

    /// **The light of a whole region, as the game pays for it**: every
    /// chunk lit alone, then joined to its neighbours at the seams, then a
    /// run of edits -- shafts dug down from the surface, a glowstone at the
    /// foot of each, and the shaft filled back in. The three phases are the
    /// three ways the light engine is entered (`compute_isolated` on a
    /// worker, `load_chunk` on the owning thread, `set_block` for a
    /// player's click), and the hash at the end is the light itself: a
    /// change to how the engine learns what a block is must leave it
    /// byte for byte where it was, which a hash printed by the binary
    /// before and the binary after says without a fixture to keep.
    ///
    /// A measurement, not an assertion -- run it with
    /// `cargo test -p primitive_shared --release bench_light_region -- --ignored --nocapture`,
    /// and compare two builds as interleaved runs of their test binaries
    /// (`engine_gates/baseline.md`).
    #[test]
    #[ignore = "a measurement, not an assertion -- run it explicitly"]
    fn bench_light_region() {
        const SIDE: i32 = 6;
        const BATCHES: usize = 7;

        let gen = crate::worldgen::WorldGen::new(1337);
        let positions: Vec<ChunkPos> =
            (0..SIDE).flat_map(|cx| (0..SIDE).map(move |cz| ChunkPos::new(cx - 2, cz + 3))).collect();
        let pristine = Region { chunks: positions.iter().map(|&p| (p, gen.generate_chunk(p))).collect() };

        // Phase 1: every chunk alone.
        let mut isolated = f64::MAX;
        for _ in 0..BATCHES {
            let started = Instant::now();
            for pos in &positions {
                std::hint::black_box(compute_isolated(std::hint::black_box(&pristine.chunks[pos].blocks)));
            }
            isolated = isolated.min(started.elapsed().as_secs_f64() * 1000.0);
        }

        // Phase 2: the region loaded into one map, seams and all.
        let mut loaded = f64::MAX;
        let mut load_hash = 0;
        for _ in 0..BATCHES {
            let started = Instant::now();
            let mut light = LightMap::new();
            for &pos in &positions {
                std::hint::black_box(light.load_chunk(&pristine, pos));
            }
            loaded = loaded.min(started.elapsed().as_secs_f64() * 1000.0);
            load_hash = light_hash(&light, &positions);
        }

        // Phase 3: edits. Columns spread over the inner chunks, so every
        // shaft has loaded ground on all four sides of it.
        let columns: Vec<(i32, i32)> =
            (0..24).map(|i| (-16 + (i * 37) % 64 + 3, 3 * 16 + (i * 53) % 64 + 5)).collect();
        let mut edited = f64::MAX;
        let mut edit_hash = 0;
        let mut edits = 0;
        for _ in 0..BATCHES {
            let mut world = Region { chunks: pristine.chunks.clone() };
            let mut light = LightMap::new();
            for &pos in &positions {
                light.load_chunk(&world, pos);
            }
            edits = 0;
            let started = Instant::now();
            for &(gx, gz) in &columns {
                let top = (0..CHUNK_SIZE_Y as i32)
                    .rev()
                    .find(|&y| world.block_at(gx, y, gz).is_some_and(|id| id != BLOCK_AIR))
                    .unwrap_or(0);
                let foot = (top - 12).max(1);
                let mut dug = Vec::new();
                for y in (foot..=top).rev() {
                    dug.push((y, world.block_at(gx, y, gz).unwrap_or(BLOCK_AIR)));
                    world.set(gx, y, gz, BLOCK_AIR);
                    light.set_block(&world, gx, y, gz, BLOCK_AIR);
                    edits += 1;
                }
                world.set(gx, foot, gz, crate::types::BLOCK_GLOWSTONE);
                light.set_block(&world, gx, foot, gz, crate::types::BLOCK_GLOWSTONE);
                edits += 1;
                // Half the shafts are filled back in, the glowstone too.
                if gx % 2 == 0 {
                    for &(y, id) in dug.iter().rev() {
                        world.set(gx, y, gz, id);
                        light.set_block(&world, gx, y, gz, id);
                        edits += 1;
                    }
                }
            }
            edited = edited.min(started.elapsed().as_secs_f64() * 1000.0);
            edit_hash = light_hash(&light, &positions);
        }

        let n = positions.len() as f64;
        println!(
            "\n[light-region] isolated {:.4} ms/chunk  loaded {:.4} ms/chunk  edits {:.4} ms/edit ({edits})  \
             hash load {load_hash:016x} edit {edit_hash:016x}",
            isolated / n,
            loaded / n,
            edited / edits as f64,
        );
    }
}

