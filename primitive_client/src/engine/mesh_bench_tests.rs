use super::*;
use primitive_shared::lighting::compute_isolated;
use primitive_shared::types::{
    BLOCK_DIRT, BLOCK_GRASS, BLOCK_LEAVES, BLOCK_LOG, BLOCK_STONE, BLOCK_WATER, CHUNK_VOLUME,
};
use std::time::Instant;

/// A chunk that looks like somewhere you would actually stand.
///
/// The shape is the whole point: a solid cube emits almost no faces
/// and a checkerboard emits the maximum, and neither number means
/// anything. This has a surface, a pond, caves and two trees, so it
/// exercises face culling, the liquid pass and cutout leaves.
fn terrain() -> Vec<BlockId> {
    let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
    for z in 0..CHUNK_SIZE_Z {
        for x in 0..CHUNK_SIZE_X {
            let h = 20 + ((x * 7 + z * 13) % 9) + ((x + z) % 3);
            for y in 0..h {
                blocks[Chunk::index(x, y, z)] = BLOCK_STONE;
            }
            blocks[Chunk::index(x, h - 1, z)] = BLOCK_DIRT;
            blocks[Chunk::index(x, h, z)] = BLOCK_GRASS;
            if x < 5 && z < 5 {
                for y in h..=(h + 1) {
                    blocks[Chunk::index(x, y, z)] = BLOCK_WATER;
                }
            }
            for y in 6..10 {
                if (x * 3 + y * 5 + z * 7) % 11 < 4 {
                    blocks[Chunk::index(x, y, z)] = BLOCK_AIR;
                }
            }
        }
    }
    for (tx, tz) in [(4usize, 11usize), (11usize, 4usize)] {
        for y in 30..35 {
            blocks[Chunk::index(tx, y, tz)] = BLOCK_LOG;
        }
        for dy in 0..3 {
            for dz in 0..3 {
                for dx in 0..3 {
                    let (x, z) = (tx + dx, tz + dz);
                    if x >= CHUNK_SIZE_X || z >= CHUNK_SIZE_Z {
                        continue;
                    }
                    let y = 33 + dy;
                    if blocks[Chunk::index(x, y, z)] == BLOCK_AIR {
                        blocks[Chunk::index(x, y, z)] = BLOCK_LEAVES;
                    }
                }
            }
        }
    }
    blocks
}

struct World(Vec<BlockId>);

impl BlockSource for World {
    fn block_at(&self, gx: i32, gy: i32, gz: i32) -> Option<BlockId> {
        if gy < 0 || gy >= CHUNK_SIZE_Y as i32 {
            return Some(BLOCK_AIR);
        }
        let lx = gx.rem_euclid(CHUNK_SIZE_X as i32) as usize;
        let lz = gz.rem_euclid(CHUNK_SIZE_Z as i32) as usize;
        Some(self.0[Chunk::index(lx, gy as usize, lz)])
    }

    // Every chunk answers with the same terrain, so the mesher's
    // cross-chunk sampling reads real blocks instead of the
    // "unloaded" fallback -- which culls far more faces than a
    // loaded world does and would flatter the numbers.
    fn chunk_data(&self, _pos: ChunkPos) -> Option<&[BlockId]> {
        Some(&self.0)
    }
}

/// **Every id meshes the same whether the mesher asked about it or
/// remembered** (`plain_cube`): every kind, with each of its variant
/// bits and the furniture's wood bits, standing on stone with air
/// round it, meshed once asking every question and once from what
/// that taught the table -- byte for byte the same. A model added to
/// the list that asks the neighbours, or falls through after drawing,
/// would be learned as a cube by the first cell and drawn as one by the
/// next, and this is where it shows.
#[test]
fn every_id_meshes_the_same_whether_the_mesher_asked_or_remembered() {
    let ids: Vec<BlockId> = (1..=primitive_shared::types::KIND_MASK)
        .flat_map(|kind| (0u16..64).map(move |high| kind | (high << 10)))
        // Only woods there are: the bits past the last one name
        // nothing, and a pile of logs of no wood has no bark to draw.
        .filter(|&id| primitive_shared::types::furniture_wood(id) < primitive_shared::wood::WOODS.len())
        .collect();
    // Two cells apart on every axis, so no model leans on another;
    // eight by eight a layer, one layer every other block of height.
    let per_chunk = 8 * 8 * ((CHUNK_SIZE_Y - 2) / 2);
    let layers = FaceLayers::by_kind_for_test();
    let generator = primitive_shared::worldgen::WorldGen::new(0);
    let mut differing = Vec::new();
    for batch in ids.chunks(per_chunk) {
        let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
        for (i, id) in batch.iter().enumerate() {
            let (x, z, y) = ((i % 8) * 2, (i / 8 % 8) * 2, 1 + (i / 64) * 2);
            blocks[Chunk::index(x, y - 1, z)] = BLOCK_STONE;
            blocks[Chunk::index(x, y, z)] = *id;
        }
        let world = World(blocks);
        let pos = ChunkPos::new(0, 0);
        let mut light = LightMap::new();
        light.load_chunk(&world, pos);
        let mut cache = Neighbourhood::default();
        cache.fill(pos, &world, &light);
        let mesh = |ask: bool| {
            plain_cube::ASK_EVERYTHING.with(|flag| flag.set(ask));
            let mut out = MeshBuffers::default();
            build_mesh(pos, &cache, &layers, &generator, &mut out);
            plain_cube::ASK_EVERYTHING.with(|flag| flag.set(false));
            (bytemuck::cast_slice::<Vertex, u8>(&out.vertices).to_vec(), out.indices)
        };
        let asked = mesh(true);
        // Teach the table everything this batch can teach it...
        let _ = mesh(false);
        // ...and draw from it.
        if mesh(false) != asked {
            differing.push(batch[0]);
        }
    }
    assert!(differing.is_empty(), "batches starting at these ids mesh differently from the table: {differing:?}");
}

/// **What every block kind costs when it is built**, one kind at a
/// time: sixty-four of it on a stone floor, two cells apart, and the
/// triangles and mesher time that are more than the bare floor's,
/// per placed cell.
///
/// ```text
/// cargo test --release -p primitive_client --lib what_each_kind_costs_where_it_stands \
///     -- --ignored --nocapture
/// ```
///
/// The generated world holds none of the geometry 1.5 added -- racks,
/// log piles, stake bundles, hide frames, chests -- because players
/// build it, so the benchmark scene cannot say what it costs. This
/// can. The top of the table is where a base gets dear.
#[test]
#[ignore = "a measurement, not an assertion -- run it explicitly"]
fn what_each_kind_costs_where_it_stands() {
    const FLOOR: usize = 10;
    let floor = || {
        let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
        for z in 0..CHUNK_SIZE_Z {
            for x in 0..CHUNK_SIZE_X {
                for y in 0..=FLOOR {
                    blocks[Chunk::index(x, y, z)] = BLOCK_STONE;
                }
            }
        }
        blocks
    };
    let layers = FaceLayers::by_kind_for_test();
    let generator = primitive_shared::worldgen::WorldGen::new(0);
    let mut out = MeshBuffers::default();
    let mut mesh = |blocks: Vec<BlockId>, rounds: usize| -> (usize, f64) {
        let world = World(blocks);
        let pos = ChunkPos::new(0, 0);
        let mut light = LightMap::new();
        light.load_chunk(&world, pos);
        let mut cache = Neighbourhood::default();
        cache.fill(pos, &world, &light);
        build_mesh(pos, &cache, &layers, &generator, &mut out);
        let mut best = f64::MAX;
        for _ in 0..rounds {
            let started = Instant::now();
            build_mesh(pos, &cache, &layers, &generator, &mut out);
            best = best.min(started.elapsed().as_secs_f64());
        }
        (out.indices.len() / 3, best)
    };
    let (bare_tris, bare_time) = mesh(floor(), 5);
    let mut rows = Vec::new();
    for kind in 1..=primitive_shared::types::KIND_MASK {
        let name = primitive_shared::types::block_name(kind);
        if name == primitive_shared::types::block_name(BlockId::MAX & primitive_shared::types::KIND_MASK) || kind == BLOCK_STONE {
            continue;
        }
        let mut blocks = floor();
        for i in 0..64 {
            let (x, z) = ((i % 8) * 2, (i / 8) * 2);
            blocks[Chunk::index(x, FLOOR + 1, z)] = kind;
        }
        let (tris, time) = mesh(blocks, 3);
        rows.push((name, tris.saturating_sub(bare_tris) as f64 / 64.0, (time - bare_time).max(0.0) * 1e6 / 64.0));
    }
    rows.sort_by(|a, b| b.1.total_cmp(&a.1));
    println!("[kind] bare floor: {bare_tris} triangles, {:.3} ms", bare_time * 1e3);
    for (name, tris, us) in rows.iter().take(45) {
        println!("[kind] {name:28} {tris:7.1} triangles a cell  {us:6.2} us a cell");
    }
    rows.sort_by(|a, b| b.2.total_cmp(&a.2));
    for (name, tris, us) in rows.iter().take(25) {
        println!("[kind-time] {name:28} {tris:7.1} triangles a cell  {us:6.2} us a cell");
    }
}

#[test]
#[ignore = "a measurement, not an assertion -- run it explicitly"]
fn what_the_mesher_spends_its_time_on() {
    // **Where the 2.7 ms of a chunk goes**, asked because the merge
    // ablation said the pass costs 0.99 ms of it and saves 5.7% of the
    // vertices -- a trade worth knowing the inside of before touching.
    // Everything not named below is the face loop, which is why the
    // total is measured the same way and the remainder is printed as
    // one line rather than assumed.
    //
    // **The clock is on for this test and this test only**, and the
    // total below is therefore the mesher *plus* the stopwatch: two
    // `Instant::now()` calls a cell. That is the price of a breakdown
    // and it is paid here on purpose; the tests that report a plain
    // ms-a-chunk figure (`how_long_meshing_takes`,
    // `measure_real_terrain`) leave it off so that what they time is
    // the mesher. See `phase_clock::ENABLED`.
    phase_clock::ENABLED.with(|on| on.set(true));
    const ROUNDS: usize = 200;
    let blocks = terrain();
    let world = World(blocks.clone());
    let pos = ChunkPos::new(0, 0);
    let mut light = LightMap::new();
    light.load_chunk(&world, pos);
    let mut cache = Neighbourhood::default();
    cache.fill(pos, &world, &light);
    let layers = FaceLayers::empty_for_test();
    let mut out = MeshBuffers::default();

    // Warm, and thrown away: the first build grows every buffer.
    build_mesh(pos, &cache, &layers, &primitive_shared::worldgen::WorldGen::new(0), &mut out);
    let _ = phase_clock::take();

    // **The fastest batch, not the average** -- `bench_meshing` says
    // why, and the first version of this tool ignored it and reported
    // a 33% swing between two runs of identical code.
    const BATCHES: usize = 7;
    let (mut total, mut phases) = (f64::MAX, [0u64; phase_clock::NAMES.len()]);
    for _ in 0..BATCHES {
        let _ = phase_clock::take();
        let started = Instant::now();
        for _ in 0..ROUNDS {
            build_mesh(pos, &cache, &layers, &primitive_shared::worldgen::WorldGen::new(0), &mut out);
        }
        let per_round = started.elapsed().as_secs_f64() * 1000.0 / ROUNDS as f64;
        let taken = phase_clock::take();
        if per_round < total {
            total = per_round;
            phases = taken;
        }
    }

    let mut named = 0.0;
    println!("build_mesh {total:.3} ms/chunk, {} vertices", out.vertices.len());
    for (name, ns) in phase_clock::NAMES.iter().zip(phases) {
        let ms = ns as f64 / 1e6 / ROUNDS as f64;
        named += ms;
        println!("  {name:<24} {ms:.3} ms  ({:.0}%)", ms / total * 100.0);
    }
    println!("  {:<24} {:.3} ms  ({:.0}%)", "the face loop, and all", total - named, (total - named) / total * 100.0);

    // **The same chunk lit flat**, which is what a coarse chunk gets
    // (`Neighbourhood::mark_coarse`). The difference is the price of
    // smooth lighting and ambient occlusion: eighteen samples a face
    // against one, gathered out of two arrays, on every face that is
    // drawn. It is the one number that says whether this loop is
    // thinking or fetching.
    let mut flat = Neighbourhood::default();
    flat.fill(pos, &world, &light);
    flat.mark_coarse();
    let mut best_flat = f64::MAX;
    for _ in 0..BATCHES {
        let started = Instant::now();
        for _ in 0..ROUNDS {
            build_mesh(pos, &flat, &layers, &primitive_shared::worldgen::WorldGen::new(0), &mut out);
        }
        best_flat = best_flat.min(started.elapsed().as_secs_f64() * 1000.0 / ROUNDS as f64);
    }
    let _ = phase_clock::take();
    println!("  {:<24} {best_flat:.3} ms  ({} vertices)", "...the same, lit flat", out.vertices.len());
    // Put back: the harness hands this thread the next test, and a
    // stopwatch left running would be charged to it.
    phase_clock::ENABLED.with(|on| on.set(false));
}

#[test]
#[ignore = "a measurement, not an assertion -- run it explicitly"]
fn bench_meshing() {
    const ROUNDS: usize = 300;
    // `MESH_BENCH_PARTS_DRY=1` meshes with no part block asked whether it
    // stands in water (`PARTS_DRY_AS_BEFORE`): the price of that question, in
    // pairs from one binary.
    if std::env::var("MESH_BENCH_PARTS_DRY").is_ok() {
        PARTS_DRY_AS_BEFORE.with(|dry| dry.set(true));
    }

    let blocks = terrain();
    let solid = blocks.iter().filter(|b| **b != BLOCK_AIR).count();
    let world = World(blocks.clone());
    let pos = ChunkPos::new(0, 0);
    let mut light = LightMap::new();
    light.load_chunk(&world, pos);

    // The fastest batch, not the average of all of them.
    //
    // A desktop measuring itself is interrupted constantly, and
    // interruptions only ever make a batch *slower* -- so the mean
    // drifts with whatever else the machine is doing, and two runs
    // of the same code differ by a fifth. The minimum is the batch
    // that got the fewest interruptions, which is the closest thing
    // to the cost of the code itself.
    const BATCHES: usize = 7;
    let time = |rounds: usize, f: &mut dyn FnMut()| {
        let mut best = f64::MAX;
        for _ in 0..BATCHES {
            let started = Instant::now();
            for _ in 0..rounds {
                f();
            }
            let per_round = started.elapsed().as_secs_f64() * 1000.0 / rounds as f64;
            best = best.min(per_round);
        }
        best
    };

    let per_light = time(ROUNDS, &mut || {
        std::hint::black_box(compute_isolated(std::hint::black_box(&blocks)));
    });

    let mut cache = Neighbourhood::default();
    let per_fill = time(ROUNDS, &mut || {
        cache.fill(pos, &world, &light);
        std::hint::black_box(&cache);
    });

    let layers = FaceLayers::empty_for_test();
    let mut out = MeshBuffers::default();
    let per_mesh = time(ROUNDS, &mut || {
        build_mesh(pos, &cache, &layers, &primitive_shared::worldgen::WorldGen::new(0), &mut out);
        std::hint::black_box(&out);
    });

    let sky = World(vec![BLOCK_AIR; CHUNK_VOLUME]);
    let mut sky_light = LightMap::new();
    sky_light.load_chunk(&sky, pos);
    let mut sky_cache = Neighbourhood::default();
    sky_cache.fill(pos, &sky, &sky_light);
    let per_sky = time(ROUNDS, &mut || {
        build_mesh(pos, &sky_cache, &layers, &primitive_shared::worldgen::WorldGen::new(0), &mut out);
        std::hint::black_box(&out);
    });

    build_mesh(pos, &cache, &layers, &primitive_shared::worldgen::WorldGen::new(0), &mut out);
    let bytes: &[u8] = bytemuck::cast_slice(&out.vertices);
    let mut checksum: u64 = 0xcbf29ce484222325;
    for b in bytes {
        checksum ^= *b as u64;
        checksum = checksum.wrapping_mul(0x100000001b3);
    }
    println!("checksum {checksum:016x}");
    println!();
    println!(
        "chunk: {solid} solid of {CHUNK_VOLUME} cells, {} vertices, {} indices",
        out.vertices.len(),
        out.indices.len()
    );
    println!("light  {per_light:7.3} ms/chunk   (worker)");
    println!("fill   {per_fill:7.3} ms/chunk   (MAIN THREAD)");
    println!("mesh   {per_mesh:7.3} ms/chunk   (worker)");
    println!("sky    {per_sky:7.3} ms/chunk   (all air)");
    println!("total  {:7.3} ms/chunk", per_light + per_fill + per_mesh);
    println!();
}
