//! What a real world asks of the arena, measured without a GPU.
//!
//! ```text
//! cargo test --release -p primitive_client --lib what_a_world_asks_of_the_arena \
//!     -- --ignored --nocapture
//! ```
//!
//! **The arena's size is a fact about the terrain, not about the card**,
//! so it can be measured where the terrain is: the benchmark world
//! (`saves/night`, seed 4242) at render distance 24, streamed as the
//! client streams it -- nearest first, lit through the same `LightMap`,
//! levelled by the same `lod::level_at` with the stock settings, and
//! meshed by the real `build_mesh`. The layers are `numbered_for_test`,
//! one picture per block, which merges a little *less* than the real
//! atlas (where some blocks share a file): an upper bound rather than a
//! flattering one.
//!
//! What a card would hold is then two numbers: what the meshes use, and
//! what the doubling in `claim_vertices` would have grown the buffers to
//! by the time the last of them went in. The gap between those two is
//! memory that is allocated and never drawn from.
//!
//! It stayed in the game when the arena became Bad Engine's (step 5): the
//! arithmetic is the engine's, and the world is this game's.

use bad_engine_render::arena::{grown_capacity, INITIAL_INDICES, INITIAL_VERTICES, MAX_ARENA_BYTES};
use crate::engine::mesh::{build_mesh, MeshBuffers, Neighbourhood, Vertex};
use crate::logic::chunk_manager::ChunkManager;
use primitive_shared::lighting::{compute_isolated, BlockSource, LightMap};
use primitive_shared::types::{BlockId, Chunk, ChunkPos, BLOCK_AIR, CHUNK_SIZE_Y};
use primitive_shared::worldgen::WorldGen;

const RADIUS: i32 = 24;
const MB: f64 = 1024.0 * 1024.0;

/// The same chunks as plain arrays, for timing `fill` against the
/// flat path it took before chunks were kept packed.
///
/// **In the same process, on the same terrain, interleaved with the
/// packed fill**, because the first attempt compared two runs and the
/// runs disagreed with themselves by a fifth: a release test binary
/// runs while the build directory's lock is free, and whatever cargo
/// was queued behind it compiles on the same cores.
struct Flat(std::collections::HashMap<ChunkPos, Chunk>);

impl BlockSource for Flat {
    fn block_at(&self, gx: i32, gy: i32, gz: i32) -> Option<BlockId> {
        if gy < 0 || gy >= CHUNK_SIZE_Y as i32 {
            return Some(BLOCK_AIR);
        }
        let (pos, lx, lz) = ChunkPos::from_global(gx, gz);
        self.0.get(&pos).map(|chunk| chunk.get(lx, gy as usize, lz))
    }
    fn chunk_data(&self, pos: ChunkPos) -> Option<&[BlockId]> {
        self.0.get(&pos).map(|chunk| chunk.blocks.as_slice())
    }
}

fn in_parallel<T: Send + Sync, R: Send>(items: &[T], work: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    let per = items.len().div_ceil(threads).max(1);
    std::thread::scope(|scope| {
        let work = &work;
        let handles: Vec<_> = items
            .chunks(per)
            .map(|batch| scope.spawn(move || batch.iter().map(work).collect::<Vec<R>>()))
            .collect();
        handles.into_iter().flat_map(|h| h.join().unwrap()).collect()
    })
}

/// Final capacity of one buffer after `sizes` are claimed in order
/// with nothing freed, and how many growths it took: exactly the path
/// `claim_vertices` takes while a world streams in for the first
/// time.
///
/// **Measured with doubling, before `grown_capacity` became half
/// again:**
///
/// ```text
/// vertices: 6262274 x 20 B = 119.4 MB used, buffer grown to 160.0 MB
/// indices:  10431786 x 4 B = 39.8 MB used, buffer grown to 64.0 MB
/// arena: 159.2 MB used, 224.0 MB allocated
/// largest chunk: 17262 vertices; 0 chunk(s) past a u16 index
/// ```
///
/// The timings are not in that list on purpose. Two runs of this
/// test disagreed with each other by a fifth when cargo was compiling
/// on the same cores, so `fill` is compared *within* one run instead,
/// against the same chunks held flat -- see `Flat`.
fn grown_to(initial: u64, sizes: impl Iterator<Item = u64>, cap_elements: u64) -> (u64, u32) {
    let (mut capacity, mut used, mut growths) = (initial, 0u64, 0u32);
    for len in sizes {
        while used + len > capacity {
            match grown_capacity(capacity, capacity + len, cap_elements) {
                Some(wanted) => {
                    capacity = wanted;
                    growths += 1;
                }
                None => return (capacity, growths),
            }
        }
        used += len;
    }
    (capacity, growths)
}

#[test]
#[ignore = "a measurement, not an assertion -- run it explicitly, in release"]
fn what_a_world_asks_of_the_arena() {
    let settings = crate::settings::ClientSettings::default();
    let generator = WorldGen::new(4242);
    let (sx, sz) = generator.spawn_column();
    let centre = ChunkPos::from_global(sx, sz).0;
    let chunks_manager_probe = ChunkManager::new(RADIUS);
    let mut positions = Vec::new();
    for dx in -RADIUS..=RADIUS {
        for dz in -RADIUS..=RADIUS {
            if chunks_manager_probe.inside(dx, dz) {
                positions.push(ChunkPos::new(centre.x + dx, centre.z + dz));
            }
        }
    }
    let distance = |p: &ChunkPos| {
        let (dx, dz) = ((p.x - centre.x) as f32, (p.z - centre.z) as f32);
        (dx * dx + dz * dz).sqrt()
    };
    positions.sort_by(|a, b| distance(a).total_cmp(&distance(b)));

    let generated: Vec<Chunk> = in_parallel(&positions, |&pos| generator.generate_chunk(pos));
    let isolated: Vec<Vec<u8>> = in_parallel(&generated, |chunk| compute_isolated(&chunk.blocks));
    // Flat copies of the middle of the world only: the 64 nearest and
    // the ring they are filled against are all within six chunks.
    let flat = Flat(
        generated
            .iter()
            .filter(|chunk| distance(&chunk.pos) <= 6.0)
            .map(|chunk| (chunk.pos, chunk.clone()))
            .collect(),
    );
    let mut chunks = ChunkManager::new(RADIUS);
    for chunk in generated {
        chunks.insert(chunk);
    }
    let mut light = LightMap::new();
    for (pos, data) in positions.iter().zip(isolated) {
        light.insert_precomputed(&chunks, *pos, data);
    }

    let layers = crate::engine::texture::FaceLayers::numbered_for_test();
    let lod = settings.lod_distance_chunks;
    let quality = settings.lod_quality;
    let meshed: Vec<(u64, u64)> = in_parallel(&positions, |pos| {
        let mut cache = Box::<Neighbourhood>::default();
        let mut out = Box::<MeshBuffers>::default();
        cache.fill(*pos, &chunks, &light);
        let start = crate::engine::lod::band_start(lod, cache.ceiling());
        let level = crate::engine::lod::level_at(distance(pos), start, 0);
        crate::engine::lod::coarsen(&mut cache, level, quality);
        build_mesh(*pos, &cache, &layers, &generator, &mut out);
        (out.vertices.len() as u64, out.indices.len() as u64)
    });

    let stride = std::mem::size_of::<Vertex>() as u64;
    let vertices: u64 = meshed.iter().map(|m| m.0).sum();
    let indices: u64 = meshed.iter().map(|m| m.1).sum();
    let (vertex_capacity, vertex_growths) = grown_to(
        INITIAL_VERTICES,
        meshed.iter().map(|m| m.0),
        MAX_ARENA_BYTES / stride,
    );
    let (index_capacity, index_growths) =
        grown_to(INITIAL_INDICES, meshed.iter().map(|m| m.1), MAX_ARENA_BYTES / 4);
    let largest = meshed.iter().map(|m| m.0).max().unwrap_or(0);
    let over_u16 = meshed.iter().filter(|m| m.0 > u16::MAX as u64).count();

    println!(
        "{} chunks, render distance {RADIUS}, lod from {lod} chunks ({quality:?}), seed 4242",
        positions.len()
    );
    println!(
        "vertices: {vertices} x {stride} B = {:.1} MB used, buffer grown to {:.1} MB",
        (vertices * stride) as f64 / MB,
        (vertex_capacity * stride) as f64 / MB
    );
    println!(
        "indices:  {indices} x 4 B = {:.1} MB used, buffer grown to {:.1} MB",
        (indices * 4) as f64 / MB,
        (index_capacity * 4) as f64 / MB
    );
    println!(
        "arena: {:.1} MB used, {:.1} MB allocated, after {vertex_growths} vertex and \
         {index_growths} index growth(s)",
        (vertices * stride + indices * 4) as f64 / MB,
        (vertex_capacity * stride + index_capacity * 4) as f64 / MB
    );
    println!("largest chunk: {largest} vertices; {over_u16} chunk(s) past a u16 index");

    // Fill and mesh, one thread, the 64 nearest -- the figure the
    // height change was measured by.
    let mut best = (f64::MAX, f64::MAX, f64::MAX);
    let mut cache = Box::<Neighbourhood>::default();
    let mut out = Box::<MeshBuffers>::default();
    for _ in 0..7 {
        let (mut packed_fill, mut flat_fill, mut mesh) = (0.0, 0.0, 0.0);
        for pos in positions.iter().take(64) {
            let started = std::time::Instant::now();
            cache.fill(*pos, &flat, &light);
            flat_fill += started.elapsed().as_secs_f64();
            let started = std::time::Instant::now();
            cache.fill(*pos, &chunks, &light);
            packed_fill += started.elapsed().as_secs_f64();
            out.clear();
            let started = std::time::Instant::now();
            build_mesh(*pos, &cache, &layers, &generator, &mut out);
            mesh += started.elapsed().as_secs_f64();
        }
        best = (best.0.min(packed_fill), best.1.min(flat_fill), best.2.min(mesh));
    }
    println!(
        "64 nearest, one thread: fill {:.2} ms (the same chunks flat: {:.2} ms), build_mesh {:.1} ms",
        best.0 * 1000.0,
        best.1 * 1000.0,
        best.2 * 1000.0
    );
}

/// What a chunk costs to light, fill and mesh in each kind of country,
/// and how much geometry it hands the GPU.
///
/// ```text
/// cargo test --release -p primitive_client --lib what_each_country_costs_to_mesh \
///     -- --ignored --nocapture
/// ```
///
/// **Every other tool in this module stands on the benchmark's temperate
/// shore**, and the geometry that landed since -- palm trunks drawn a
/// quarter-slice at a time, kelp and coral on the seabed, roots and
/// standing water in the marsh -- lives on tropical beaches, under the sea
/// and in the swamp. A mesher that got dearer only there reads as
/// unchanged from the shore, so this one goes to each country and meshes
/// the three-by-three at its middle, with a ring of real neighbours round
/// it so the seams cull as they do in a streamed world.
#[test]
#[ignore = "a measurement, not an assertion -- run it explicitly, in release"]
fn what_each_country_costs_to_mesh() {
    use primitive_shared::worldgen::{Biome, Preset, Zone};
    let places = [
        ("temperate plains", Zone::Temperate, Biome::Plains),
        ("temperate forest", Zone::Temperate, Biome::Forest),
        ("temperate swamp", Zone::Temperate, Biome::Swamp),
        ("temperate sea", Zone::Temperate, Biome::Ocean),
        ("tropical beach", Zone::Tropics, Biome::Beach),
        ("tropical sea", Zone::Tropics, Biome::Ocean),
        ("dry-belt desert", Zone::DryBelt, Biome::Desert),
        ("northern bog", Zone::North, Biome::Bog),
    ];
    let layers = crate::engine::texture::FaceLayers::numbered_for_test();
    let mut cache = Box::<Neighbourhood>::default();
    let mut out = Box::<MeshBuffers>::default();
    for (name, zone, wanted) in places {
        let generator = WorldGen::with_zone(1234, Preset::Normal, zone);
        let mut nearest: Option<(i64, ChunkPos)> = None;
        for gz in (-3008..3008).step_by(64) {
            for gx in (-3008..3008).step_by(64) {
                let distance = i64::from(gx) * i64::from(gx) + i64::from(gz) * i64::from(gz);
                if nearest.is_some_and(|(best, _)| best <= distance) || generator.biome_at(gx + 8, gz + 8) != wanted {
                    continue;
                }
                nearest = Some((distance, ChunkPos::from_global(gx, gz).0));
            }
        }
        let Some((_, centre)) = nearest else {
            println!("[mesh] {name:17} none within three thousand blocks");
            continue;
        };
        let around: Vec<ChunkPos> = (-2..=2)
            .flat_map(|dz| (-2..=2).map(move |dx| ChunkPos::new(centre.x + dx, centre.z + dz)))
            .collect();
        let generated: Vec<Chunk> = around.iter().map(|&pos| generator.generate_chunk(pos)).collect();
        let mut best_light = f64::MAX;
        for _ in 0..3 {
            let started = std::time::Instant::now();
            for chunk in &generated {
                std::hint::black_box(compute_isolated(&chunk.blocks));
            }
            best_light = best_light.min(started.elapsed().as_secs_f64() / generated.len() as f64);
        }
        let isolated: Vec<Vec<u8>> = generated.iter().map(|chunk| compute_isolated(&chunk.blocks)).collect();
        let mut chunks = ChunkManager::new(4);
        for chunk in generated {
            chunks.insert(chunk);
        }
        let mut light = LightMap::new();
        for (pos, data) in around.iter().zip(isolated) {
            light.insert_precomputed(&chunks, *pos, data);
        }
        let inner: Vec<ChunkPos> = around
            .iter()
            .copied()
            .filter(|pos| (pos.x - centre.x).abs() <= 1 && (pos.z - centre.z).abs() <= 1)
            .collect();
        let (mut best_fill, mut best_mesh, mut vertices, mut indices) = (f64::MAX, f64::MAX, 0usize, 0usize);
        for _ in 0..5 {
            let (mut fill, mut mesh) = (0.0, 0.0);
            (vertices, indices) = (0, 0);
            for pos in &inner {
                let started = std::time::Instant::now();
                cache.fill(*pos, &chunks, &light);
                fill += started.elapsed().as_secs_f64();
                out.clear();
                let started = std::time::Instant::now();
                build_mesh(*pos, &cache, &layers, &generator, &mut out);
                mesh += started.elapsed().as_secs_f64();
                vertices += out.vertices.len();
                indices += out.indices.len();
            }
            best_fill = best_fill.min(fill);
            best_mesh = best_mesh.min(mesh);
        }
        let n = inner.len() as f64;
        println!(
            "[mesh] {name:17} light {:.3} | fill {:.3} | mesh {:.3} ms/chunk | {:.0} vertices, {:.0} triangles a chunk",
            best_light * 1e3,
            best_fill * 1e3 / n,
            best_mesh * 1e3 / n,
            vertices as f64 / n,
            indices as f64 / 3.0 / n
        );
    }
}

/// **Whose triangles the benchmark scene is made of**, by block kind and
/// by pass: the fine-meshed ring (`lod_distance_chunks`, ten) of world
/// `night` round the pinned benchmark spawn.
///
/// ```text
/// cargo test --release -p primitive_client --lib what_the_benchmark_scene_is_made_of \
///     -- --ignored --nocapture
/// ```
///
/// The frame is bound by the solid pass and the solid pass by
/// triangles (CHANGELOG, "Кадр легче для процессора"), so "what got
/// dearer" is first "whose triangles are these" -- and the F3 line only
/// says how many. `FaceLayers::by_kind_for_test` makes every face's
/// layer its block kind, so a mesh reads back as a census. Pieces of
/// models drawn in another block's picture (a pole in the log's) count
/// as that block: the table is of pictures, which is close enough to
/// point at a culprit and is said here so nobody reads it as exact.
#[test]
#[ignore = "a measurement, not an assertion -- run it explicitly, in release"]
fn what_the_benchmark_scene_is_made_of() {
    use primitive_shared::worldgen::{Preset, Scale, Zone};
    // `saves/night/world.toml`: seed 4242, normal, temperate,
    // regional; spawn pinned at -16,24 by the benchmark
    // (`PRIMITIVE_TEST_SPAWN`).
    let generator = WorldGen::with_scale(4242, Preset::Normal, Zone::Temperate, Scale::Regional);
    let centre = ChunkPos::from_global(-16, 24).0;
    const FINE: i32 = 10;
    let around: Vec<ChunkPos> = (-(FINE + 1)..=FINE + 1)
        .flat_map(|dz| (-(FINE + 1)..=FINE + 1).map(move |dx| ChunkPos::new(centre.x + dx, centre.z + dz)))
        .collect();
    let generated: Vec<Chunk> = around.iter().map(|&pos| generator.generate_chunk(pos)).collect();
    let isolated: Vec<Vec<u8>> = generated.iter().map(|chunk| compute_isolated(&chunk.blocks)).collect();
    let mut chunks = ChunkManager::new(FINE + 2);
    for chunk in generated {
        chunks.insert(chunk);
    }
    let mut light = LightMap::new();
    for (pos, data) in around.iter().zip(isolated) {
        light.insert_precomputed(&chunks, *pos, data);
    }
    let layers = crate::engine::texture::FaceLayers::by_kind_for_test();
    let mut cache = Box::<Neighbourhood>::default();
    let mut out = Box::<MeshBuffers>::default();
    // [solid, the rest] triangles by layer.
    let mut census = vec![[0usize; 2]; crate::engine::mesh::MAX_TEXTURE_LAYERS as usize];
    let (mut meshing, mut meshed) = (0.0f64, 0usize);
    for pos in around.iter().filter(|p| (p.x - centre.x).abs() <= FINE && (p.z - centre.z).abs() <= FINE) {
        cache.fill(*pos, &chunks, &light);
        // As the game lays them out with the benchmark's settings
        // (`relief_chunks = 4`, `transparent_leaves_chunks = 6`), or
        // the census counts stones in relief nine chunks out that the
        // game lays flat past four.
        let distance = (((pos.x - centre.x).pow(2) + (pos.z - centre.z).pow(2)) as f32).sqrt();
        cache.lay_stones(crate::engine::lod::stones_at(distance, 4, crate::engine::lod::StoneDetail::Full));
        cache.draw_leaves_solid(!crate::engine::lod::leaves_see_through_at(distance, 6, true));
        out.clear();
        let started = std::time::Instant::now();
        build_mesh(*pos, &cache, &layers, &generator, &mut out);
        meshing += started.elapsed().as_secs_f64();
        meshed += 1;
        for (i, tri) in out.indices.chunks_exact(3).enumerate() {
            let pass = usize::from(i * 3 >= out.solid_index_count as usize);
            census[out.vertices[tri[0] as usize].tex_layer() as usize][pass] += 1;
        }
    }
    // **The same ring meshed asking every model question per cell and
    // from `mesh::plain_cube`**, alternated and best of three each, so
    // the table's saving is measured on this ground rather than
    // assumed from a synthetic chunk.
    let inner: Vec<ChunkPos> = around.iter().copied().filter(|p| (p.x - centre.x).abs() <= FINE && (p.z - centre.z).abs() <= FINE).collect();
    let mut best = [f64::MAX; 2];
    for round in 0..6 {
        for flag in [round % 2 == 0, round % 2 != 0] {
            crate::engine::mesh::plain_cube::ASK_EVERYTHING.with(|ask| ask.set(!flag));
            let mut spent = 0.0;
            for pos in &inner {
                cache.fill(*pos, &chunks, &light);
                let distance = (((pos.x - centre.x).pow(2) + (pos.z - centre.z).pow(2)) as f32).sqrt();
                cache.lay_stones(crate::engine::lod::stones_at(distance, 4, crate::engine::lod::StoneDetail::Full));
                cache.draw_leaves_solid(!crate::engine::lod::leaves_see_through_at(distance, 6, true));
                let started = std::time::Instant::now();
                build_mesh(*pos, &cache, &layers, &generator, &mut out);
                spent += started.elapsed().as_secs_f64();
            }
            let slot = usize::from(flag);
            best[slot] = best[slot].min(spent * 1e3 / inner.len() as f64);
        }
    }
    crate::engine::mesh::plain_cube::ASK_EVERYTHING.with(|ask| ask.set(false));
    println!("[scene] build_mesh asking every question {:.3} ms a chunk, from the table {:.3}", best[0], best[1]);
    let total: [usize; 2] = census.iter().fold([0, 0], |a, c| [a[0] + c[0], a[1] + c[1]]);
    println!(
        "[scene] {meshed} chunks, {:.3} ms a chunk: {}k solid + {}k other triangles",
        meshing * 1e3 / meshed as f64,
        total[0] / 1000,
        total[1] / 1000
    );
    let mut rows: Vec<(usize, [usize; 2])> = census.into_iter().enumerate().filter(|(_, c)| c[0] + c[1] > 0).collect();
    rows.sort_by_key(|(_, c)| std::cmp::Reverse(c[0] + c[1]));
    for (layer, [solid, other]) in rows.into_iter().take(40) {
        let name = if (1..=1024).contains(&layer) {
            primitive_shared::types::block_name((layer - 1) as BlockId).to_string()
        } else {
            format!("extra/animal layer {layer}")
        };
        println!("[scene] {name:32} solid {:7} other {:7} ({:.1}%)", solid, other, (solid + other) as f64 * 100.0 / (total[0] + total[1]) as f64);
    }
}

/// What every coarse cell would cost on the same streamed world, split
/// by LOD band and by how tall the chunk stands.
///
/// ```text
/// cargo test --release -p primitive_client --lib what_the_mountains_cost_band_by_band \
///     -- --ignored --nocapture
/// ```
///
/// `lod::CELL` was measured on a world sixty-four blocks tall, over
/// meadow and shore, and it says 4x4 loses to 2x2. A world of 256 with
/// ranges ninety blocks over the sea is a different question, and the
/// answer can differ by terrain: so every chunk is meshed at every
/// candidate cell and the table is cut by band and by height.
#[test]
#[ignore = "a measurement, not an assertion -- run it explicitly, in release"]
fn what_the_mountains_cost_band_by_band() {
    let generator = WorldGen::new(4242);
    let (sx, sz) = generator.spawn_column();
    measure_band_by_band(&generator, ChunkPos::from_global(sx, sz).0, "the benchmark's spawn");

    // The benchmark stands on a shore with hills and not one peak, so
    // it cannot say anything about a range: the same table again,
    // centred on the highest ground within a day's walk.
    let (mut peak, mut at) = (i32::MIN, (0, 0));
    for gz in (-1500..1500).step_by(24) {
        for gx in (-1500..1500).step_by(24) {
            let h = generator.height_at(gx, gz);
            if h > peak {
                (peak, at) = (h, (gx, gz));
            }
        }
    }
    measure_band_by_band(
        &generator,
        ChunkPos::from_global(at.0, at.1).0,
        &format!("the highest ground, {peak} at {at:?}"),
    );
}

fn measure_band_by_band(generator: &WorldGen, centre: ChunkPos, label: &str) {
    use crate::engine::lod::{coarsen_cells, keeps_sprites, level_at, MAX_LEVEL};
    use primitive_shared::worldgen::SEA_LEVEL;

    let settings = crate::settings::ClientSettings::default();
    let probe = ChunkManager::new(RADIUS);
    let mut positions = Vec::new();
    for dx in -RADIUS..=RADIUS {
        for dz in -RADIUS..=RADIUS {
            if probe.inside(dx, dz) {
                positions.push(ChunkPos::new(centre.x + dx, centre.z + dz));
            }
        }
    }
    let distance = |p: &ChunkPos| {
        let (dx, dz) = ((p.x - centre.x) as f32, (p.z - centre.z) as f32);
        (dx * dx + dz * dz).sqrt()
    };
    positions.sort_by(|a, b| distance(a).total_cmp(&distance(b)));
    let generated: Vec<Chunk> = in_parallel(&positions, |&pos| generator.generate_chunk(pos));
    let isolated: Vec<Vec<u8>> = in_parallel(&generated, |chunk| compute_isolated(&chunk.blocks));
    let mut chunks = ChunkManager::new(RADIUS);
    for chunk in generated {
        chunks.insert(chunk);
    }
    let mut light = LightMap::new();
    for (pos, data) in positions.iter().zip(isolated) {
        light.insert_precomputed(&chunks, *pos, data);
    }

    let layers = crate::engine::texture::FaceLayers::numbered_for_test();
    let (lod, quality) = (settings.lod_distance_chunks, settings.lod_quality);
    const CELLS: [(usize, usize); 7] = [(1, 1), (2, 1), (4, 1), (2, 2), (4, 2), (8, 1), (8, 2)];
    // Band, skyline, then solid, every-pass and top-face triangles at
    // each of `CELLS`.
    type PerCell = [u64; 7];
    let rows: Vec<(u8, i32, PerCell, PerCell, PerCell)> = in_parallel(&positions, |pos| {
        let mut cache = Box::<Neighbourhood>::default();
        let mut out = Box::<MeshBuffers>::default();
        let band = level_at(distance(pos), lod, 0);
        let (mut solid, mut all, mut tops, mut ceiling) = ([0u64; 7], [0u64; 7], [0u64; 7], 0);
        for (i, cell) in CELLS.iter().enumerate() {
            cache.fill(*pos, &chunks, &light);
            ceiling = cache.ceiling();
            coarsen_cells(&mut cache, *cell, keeps_sprites(band.max(1), quality), quality.flat_light());
            out.clear();
            build_mesh(*pos, &cache, &layers, generator, &mut out);
            solid[i] = (out.solid_index_count / 3) as u64;
            // Face group 0 is +Y (see `mesh::faces()`): the tops, so
            // the rest of `solid` is walls and undersides.
            tops[i] = ((out.solid_groups[1] - out.solid_groups[0]) / 3) as u64;
            all[i] = (out.indices.len() / 3) as u64;
        }
        (band, ceiling, solid, all, tops)
    });

    println!();
    println!("{label}: {} chunks, lod from {lod} ({quality:?}); solid triangles in thousands", rows.len());
    println!("band  skyline          chunks   {:?}", CELLS);
    let classes = [
        ("low  < sea+32", i32::MIN, SEA_LEVEL + 32),
        ("hill < sea+64", SEA_LEVEL + 32, SEA_LEVEL + 64),
        ("peak >= sea+64", SEA_LEVEL + 64, i32::MAX),
    ];
    for band in 0..=MAX_LEVEL {
        for (name, lo, hi) in classes {
            let picked: Vec<_> = rows
                .iter()
                .filter(|r| r.0 == band && r.1 >= lo && r.1 < hi)
                .collect();
            let sums: Vec<u64> = (0..CELLS.len())
                .map(|i| picked.iter().map(|r| r.2[i]).sum::<u64>() / 1000)
                .collect();
            let tops: Vec<u64> = (0..CELLS.len())
                .map(|i| picked.iter().map(|r| r.4[i]).sum::<u64>() / 1000)
                .collect();
            println!("{band:4}  {name:15}  {:6}   {sums:?}  tops {tops:?}", picked.len());
        }
    }
    // The same chunks under a mountain-aware start: the first band
    // starts nearer for a chunk whose skyline is tall. A coarse
    // chunk is costed at its stock cell, 2x2.
    let policy = |start_for: &dyn Fn(i32) -> i32| -> (u64, usize) {
        let (mut solid, mut fine) = (0u64, 0usize);
        for (pos, row) in positions.iter().zip(&rows) {
            let level = level_at(distance(pos), start_for(row.1), 0);
            solid += row.2[if level == 0 { 0 } else { 1 }];
            fine += usize::from(level == 0);
        }
        (solid / 1000, fine)
    };
    let (solid, fine) = policy(&|_| lod);
    println!("solid, the bands where the setting puts them: {solid}k ({fine} chunks at full detail)");
    for tall_from in [SEA_LEVEL + 24, SEA_LEVEL + 32, SEA_LEVEL + 42] {
        for share in [0.4f32, 0.5, 0.6, 0.7] {
            let (solid, fine) =
                policy(&|skyline| crate::engine::lod::band_start_with(lod, skyline, tall_from, share));
            println!(
                "  tall from sea+{}, first band at {share} of the setting: {solid}k ({fine} fine)",
                tall_from - SEA_LEVEL
            );
        }
    }
    let (solid, fine) = policy(&|skyline| crate::engine::lod::band_start(lod, skyline));
    println!("  as shipped, `lod::band_start`: {solid}k ({fine} fine)");

    // What the stock table draws, all passes, for comparison with the
    // `tris=` total on the F3 line.
    let stock: u64 = rows
        .iter()
        .map(|r| r.3[if r.0 == 0 { 0 } else { 1 }])
        .sum();
    println!("stock policy, every pass: {}k triangles", stock / 1000);
}
