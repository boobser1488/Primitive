use crate::engine::mesh::{build_mesh, MeshBuffers, Neighbourhood};
use crate::engine::texture::FaceLayers;
use crate::logic::chunk_manager::ChunkManager;
use primitive_shared::lighting::{compute_isolated, LightMap};
use primitive_shared::types::{is_flat, BlockId, Chunk, ChunkPos};
use primitive_shared::worldgen::{Biome, Preset, WorldGen, Zone};

/// A name, a picture table, and which chunks (by distance) get reliefs.
type Variant<'a> = (&'a str, &'a FaceLayers, &'a dyn Fn(f32) -> bool);

struct Sample {
    triangles: usize,
    sprite_triangles: usize,
    vertices: usize,
    seconds: f64,
}

fn mesh_all(
    positions: &[ChunkPos],
    chunks: &ChunkManager,
    light: &LightMap,
    layers: &FaceLayers,
    generator: &WorldGen,
) -> Sample {
    let mut cache = Box::<Neighbourhood>::default();
    let mut out = Box::<MeshBuffers>::default();
    let mut sample = Sample { triangles: 0, sprite_triangles: 0, vertices: 0, seconds: 0.0 };
    for pos in positions {
        cache.fill(*pos, chunks, light);
        out.clear();
        let started = std::time::Instant::now();
        build_mesh(*pos, &cache, layers, generator, &mut out);
        sample.seconds += started.elapsed().as_secs_f64();
        sample.triangles += out.indices.len() / 3;
        sample.sprite_triangles += (out.sprite_end - out.leaf_end) as usize / 3;
        sample.vertices += out.vertices.len();
    }
    sample
}

#[test]
#[ignore = "a measurement, not an assertion -- run it explicitly, in release"]
fn what_stones_cost_the_mesher() {
    let after = FaceLayers::numbered_for_test();
    let before = FaceLayers::numbered_for_test().without_reliefs();
    let places = [
        ("temperate plains", Zone::Temperate, Biome::Plains),
        ("temperate forest", Zone::Temperate, Biome::Forest),
        ("birch forest", Zone::Temperate, Biome::BirchForest),
        ("dead forest", Zone::Temperate, Biome::DeadForest),
        ("taiga", Zone::North, Biome::Taiga),
        ("tropical savanna", Zone::Tropics, Biome::Savanna),
        ("dry-belt savanna", Zone::DryBelt, Biome::Savanna),
        ("tropical beach", Zone::Tropics, Biome::Beach),
    ];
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
            println!("[stones] {name:17} none within three thousand blocks");
            continue;
        };
        let around: Vec<ChunkPos> = (-2..=2)
            .flat_map(|dz| (-2..=2).map(move |dx| ChunkPos::new(centre.x + dx, centre.z + dz)))
            .collect();
        let generated: Vec<Chunk> = around.iter().map(|&pos| generator.generate_chunk(pos)).collect();
        let inner: Vec<ChunkPos> = around
            .iter()
            .copied()
            .filter(|pos| (pos.x - centre.x).abs() <= 1 && (pos.z - centre.z).abs() <= 1)
            .collect();
        let count = |wanted: &dyn Fn(BlockId) -> bool| -> usize {
            generated
                .iter()
                .filter(|chunk| inner.contains(&chunk.pos))
                .map(|chunk| chunk.blocks.iter().filter(|&&b| wanted(b)).count())
                .sum()
        };
        let lying = count(&super::has_relief);
        let coatings = count(&|b| is_flat(b) && !super::has_relief(b));
        let isolated: Vec<Vec<u8>> = generated.iter().map(|chunk| compute_isolated(&chunk.blocks)).collect();
        let mut chunks = ChunkManager::new(4);
        for chunk in generated {
            chunks.insert(chunk);
        }
        let mut light = LightMap::new();
        for (pos, data) in around.iter().zip(isolated) {
            light.insert_precomputed(&chunks, *pos, data);
        }
        let (mut was, mut now) = (f64::MAX, f64::MAX);
        let (mut old, mut new) = (None, None);
        for _ in 0..7 {
            let a = mesh_all(&inner, &chunks, &light, &before, &generator);
            let b = mesh_all(&inner, &chunks, &light, &after, &generator);
            was = was.min(a.seconds);
            now = now.min(b.seconds);
            (old, new) = (Some(a), Some(b));
        }
        let (old, new) = (old.unwrap(), new.unwrap());
        let n = inner.len() as f64;
        println!(
            "[stones] {name:17} {:.1} things lying, {:.1} coatings a chunk | triangles {:.0} -> {:.0} a chunk \
             (sprites {:.0} -> {:.0}) | vertices {:.0} -> {:.0} | mesh {:.3} -> {:.3} ms/chunk",
            lying as f64 / n,
            coatings as f64 / n,
            old.triangles as f64 / n,
            new.triangles as f64 / n,
            old.sprite_triangles as f64 / n,
            new.sprite_triangles as f64 / n,
            old.vertices as f64 / n,
            new.vertices as f64 / n,
            was * 1e3 / n,
            now * 1e3 / n,
        );
    }

    // The benchmark world, streamed whole.
    const RADIUS: i32 = 24;
    let settings = crate::settings::ClientSettings::default();
    let generator = WorldGen::new(4242);
    let (sx, sz) = generator.spawn_column();
    let centre = ChunkPos::from_global(sx, sz).0;
    let probe = ChunkManager::new(RADIUS);
    let mut positions = Vec::new();
    for dx in -RADIUS..=RADIUS {
        for dz in -RADIUS..=RADIUS {
            if probe.inside(dx, dz) {
                positions.push(ChunkPos::new(centre.x + dx, centre.z + dz));
            }
        }
    }
    let distance = |p: &ChunkPos| (((p.x - centre.x).pow(2) + (p.z - centre.z).pow(2)) as f32).sqrt();
    let generated: Vec<Chunk> = positions.iter().map(|&pos| generator.generate_chunk(pos)).collect();
    let isolated: Vec<Vec<u8>> = generated.iter().map(|chunk| compute_isolated(&chunk.blocks)).collect();
    let mut chunks = ChunkManager::new(RADIUS);
    for chunk in generated {
        chunks.insert(chunk);
    }
    let mut light = LightMap::new();
    for (pos, data) in positions.iter().zip(isolated) {
        light.insert_precomputed(&chunks, *pos, data);
    }
    let stride = std::mem::size_of::<crate::engine::mesh::Vertex>();
    // Flat everywhere (before), solid everywhere (what was measured first,
    // and why there is a line), and solid inside `lod::RELIEF_CHUNKS` as
    // the game meshes it.
    let everywhere = |_: f32| true;
    let ring = |d: f32| {
        crate::engine::lod::stones_at(d, crate::engine::lod::RELIEF_CHUNKS, crate::engine::lod::StoneDetail::Full)
            != crate::engine::lod::StoneDetail::Flat
    };
    let variants: [Variant; 3] =
        [("flat", &before, &everywhere), ("solid everywhere", &after, &everywhere), ("solid near", &after, &ring)];
    for (label, layers, near) in variants {
        let mut cache = Box::<Neighbourhood>::default();
        let mut out = Box::<MeshBuffers>::default();
        let (mut vertices, mut indices, mut sprites, mut close) = (0usize, 0usize, 0usize, 0usize);
        let mut seconds = 0.0;
        for pos in &positions {
            cache.fill(*pos, &chunks, &light);
            let start = crate::engine::lod::band_start(settings.lod_distance_chunks, cache.ceiling());
            let level = crate::engine::lod::level_at(distance(pos), start, 0);
            crate::engine::lod::coarsen(&mut cache, level, settings.lod_quality);
            cache.lay_stones(if near(distance(pos)) { crate::engine::lod::StoneDetail::Full } else { crate::engine::lod::StoneDetail::Flat });
            out.clear();
            let started = std::time::Instant::now();
            build_mesh(*pos, &cache, layers, &generator, &mut out);
            seconds += started.elapsed().as_secs_f64();
            vertices += out.vertices.len();
            indices += out.indices.len();
            let s = (out.sprite_end - out.leaf_end) as usize / 3;
            sprites += s;
            if distance(pos) <= 3.0 {
                close += s;
            }
        }
        println!(
            "[stones] world 4242 r{RADIUS} {label:16}: {} chunks, {:.2} M triangles ({:.0} k in sprites, {:.0} k of \
             them within three chunks), arena {:.1} MB, mesh {:.0} ms one thread",
            positions.len(),
            indices as f64 / 3.0 / 1e6,
            sprites as f64 / 1e3,
            close as f64 / 1e3,
            (vertices * stride + indices * 4) as f64 / (1024.0 * 1024.0),
            seconds * 1e3
        );
    }
}
