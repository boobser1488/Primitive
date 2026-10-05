use super::*;
use crate::logic::chunk_manager::ChunkManager;
use primitive_shared::types::{ChunkPos, BLOCK_STONE, CHUNK_VOLUME};
use primitive_shared::worldgen::WorldGen;

/// Nine chunks of real generated terrain, lit.
///
/// Generated rather than hand-built because the thing under test is
/// what happens *above* the skyline, and a fixture with a flat roof
/// has one skyline rather than 256 of them.
fn terrain_around(pos: ChunkPos, seed: u32) -> (ChunkManager, LightMap) {
    let generator = WorldGen::new(seed);
    let mut chunks = ChunkManager::new(4);
    let mut light = LightMap::new();
    for dz in -1..=1 {
        for dx in -1..=1 {
            chunks.insert(generator.generate_chunk(ChunkPos::new(pos.x + dx, pos.z + dz)));
        }
    }
    for dz in -1..=1 {
        for dx in -1..=1 {
            light.load_chunk(&chunks, ChunkPos::new(pos.x + dx, pos.z + dz));
        }
    }
    (chunks, light)
}

/// `Neighbourhood::fill` written the plain way: every padded column,
/// every cell of it, addressed one at a time through `Chunk::index`.
///
/// Slow and obviously right. The real one copies whole rows and stops
/// at the skyline -- two arguments about *how much has to be touched*,
/// and this is what makes them checkable rather than merely argued.
fn plainly(pos: ChunkPos, blocks: &ChunkManager, light: &LightMap) -> (Vec<BlockId>, Vec<u8>, i32) {
    let mut out_blocks = vec![BLOCK_AIR; PADDED_X * CHUNK_SIZE_Y * PADDED_Z];
    let mut out_light = vec![0u8; PADDED_X * CHUNK_SIZE_Y * PADDED_Z];
    let mut ceiling = 0;
    let origin_x = pos.x * CHUNK_SIZE_X as i32;
    let origin_z = pos.z * CHUNK_SIZE_Z as i32;

    for pz in 0..PADDED_Z {
        for px in 0..PADDED_X {
            let is_ours = px >= PAD as usize
                && pz >= PAD as usize
                && px < PADDED_X - PAD as usize
                && pz < PADDED_Z - PAD as usize;
            let gx = origin_x + px as i32 - PAD;
            let gz = origin_z + pz as i32 - PAD;
            let (cpos, lx, lz) = ChunkPos::from_global(gx, gz);
            for y in 0..CHUNK_SIZE_Y {
                let idx = padded_index(px, y, pz);
                let cell = Chunk::index(lx, y, lz);
                out_blocks[idx] = match blocks.chunk_data(cpos) {
                    Some(data) => data[cell],
                    None => blocks.block_at(gx, y as i32, gz).unwrap_or(UNKNOWN_BLOCK),
                };
                if is_ours && out_blocks[idx] != BLOCK_AIR {
                    ceiling = ceiling.max(y as i32 + 1);
                }
                out_light[idx] = match light.chunk_light(cpos) {
                    Some(data) => data.get(cell),
                    None => 0x0F,
                };
            }
        }
    }
    (out_blocks, out_light, ceiling)
}

#[test]
fn copying_rows_fills_the_neighbourhood_the_same_as_copying_cells() {
    for seed in [1337u32, 7, 2024] {
        let pos = ChunkPos::new(3, -5);
        let (chunks, light) = terrain_around(pos, seed);
        let (want_blocks, want_light, want_ceiling) = plainly(pos, &chunks, &light);

        let mut cache = Neighbourhood::default();
        cache.fill(pos, &chunks, &light);
        assert_eq!(cache.ceiling(), want_ceiling, "seed {seed}: skyline");

        // Only up to the plane the face loop can reach. Above it the
        // fill deliberately leaves the array alone -- which is the
        // point of the next test.
        let planes = (want_ceiling as usize + 1).min(CHUNK_SIZE_Y);
        let reach = planes * PADDED_X * PADDED_Z;
        assert_eq!(&cache.blocks[..reach], &want_blocks[..reach], "seed {seed}: blocks");
        assert_eq!(&cache.light[..reach], &want_light[..reach], "seed {seed}: light");
    }
}

#[test]
fn a_recycled_neighbourhood_meshes_the_same_as_a_fresh_one() {
    // The mesher keeps a pool of these and hands the same allocation
    // to chunk after chunk (see `mesher::Mesher::take_cache`), and
    // the fill now stops at the skyline instead of writing the sky.
    // So a chunk with a low skyline inherits whatever the last chunk
    // left above it, and the whole safety of that rests on the face
    // loop never reading up there. This is that claim, checked
    // against the geometry rather than against the argument.
    let pos = ChunkPos::new(3, -5);
    let (chunks, light) = terrain_around(pos, 1337);

    // Something tall enough to write every plane, so the recycled
    // neighbourhood is as dirty as it can be.
    let mut tall = ChunkManager::new(4);
    let filled = ChunkPos::new(900, 900);
    tall.insert(Chunk {
        pos: filled,
        blocks: vec![BLOCK_STONE; CHUNK_VOLUME],
    });
    let mut tall_light = LightMap::new();
    tall_light.load_chunk(&tall, filled);

    let layers = crate::engine::texture::FaceLayers::empty_for_test();
    let generator = WorldGen::new(1337);

    let mut recycled = Neighbourhood::default();
    recycled.fill(filled, &tall, &tall_light);
    assert_eq!(recycled.ceiling(), CHUNK_SIZE_Y as i32, "the dirtying fill must reach the roof");
    recycled.fill(pos, &chunks, &light);
    let mut from_recycled = MeshBuffers::default();
    build_mesh(pos, &recycled, &layers, &generator, &mut from_recycled);

    let mut fresh = Neighbourhood::default();
    fresh.fill(pos, &chunks, &light);
    let mut from_fresh = MeshBuffers::default();
    build_mesh(pos, &fresh, &layers, &generator, &mut from_fresh);

    assert!(!from_fresh.indices.is_empty(), "the fixture has to mesh to something");
    assert_eq!(
        bytemuck::cast_slice::<Vertex, u8>(&from_recycled.vertices),
        bytemuck::cast_slice::<Vertex, u8>(&from_fresh.vertices),
        "a chunk's vertices must not depend on what the pooled neighbourhood held before it"
    );
    assert_eq!(from_recycled.indices, from_fresh.indices, "...nor its indices");
}

#[test]
#[ignore = "a measurement, not an assertion -- run it explicitly"]
fn bench_fill() {
    use std::time::Instant;
    const ROUNDS: usize = 400;
    const BATCHES: usize = 9;

    let pos = ChunkPos::new(3, -5);
    let (chunks, light) = terrain_around(pos, 1337);
    let mut cache = Neighbourhood::default();

    // The fastest batch, for the reason `bench_meshing` gives.
    let mut best = f64::MAX;
    for _ in 0..BATCHES {
        let started = Instant::now();
        for _ in 0..ROUNDS {
            cache.fill(pos, &chunks, &light);
            std::hint::black_box(&cache);
        }
        best = best.min(started.elapsed().as_secs_f64() * 1000.0 / ROUNDS as f64);
    }
    println!(
        "\nNeighbourhood::fill: {best:.4} ms per chunk (MAIN THREAD), skyline {}",
        cache.ceiling()
    );
}
