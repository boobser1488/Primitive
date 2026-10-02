//! **The planet, photographed**: the horizon falling away under the curve,
//! the dune ridges of a sand sea, the ice of a polar cap, the date line seen
//! across from one side to the other, and the whole planet from above --
//! through the real mesher and the real terrain shader, and for the map,
//! through `WorldGen::planet_overview` alone.
//!
//! ```text
//! GPU_REPRO_DIR=C:/absolute/dir \
//!     cargo test --release -p primitive_client --lib what_the_planet_looks_like -- --ignored --nocapture
//! GPU_REPRO_DIR=C:/absolute/dir \
//!     cargo test --release -p primitive_client --lib the_planet_from_above -- --ignored --nocapture
//! cargo test --release -p primitive_client --lib what_the_curve_costs -- --ignored --nocapture
//! ```
//!
//! **Give `GPU_REPRO_DIR` an absolute directory**: a test runs in the crate's
//! own directory, and a relative one lands there.

use super::view_distance_repro::{in_parallel, mesh_world, World};
use super::*;
use crate::engine::curvature::Curvature;
use crate::engine::sky::Sky;
use crate::logic::chunk_manager::ChunkManager;
use crate::settings::ClientSettings;
use glam::DVec3;
use primitive_shared::lighting::LightMap;
use primitive_shared::types::{is_collidable, is_liquid, ChunkPos, CHUNK_SIZE_Y};
use primitive_shared::worldgen::{Biome, PlanetSize, Preset, Scale, WorldGen, Zone, SEA_LEVEL};

const SIZE: (u32, u32) = (1280, 720);
const SHADER: &str = include_str!("shader.wgsl");

fn planet(seed: u32, size: PlanetSize) -> WorldGen {
    WorldGen::with_planet(seed, Preset::Normal, Zone::Temperate, Scale::Planet, size)
}

/// The disc a streamer keeps round `centre`, generated from any generator
/// and lit: `terrain_repro`'s, which is private to it.
fn stream(generator: WorldGen, centre: ChunkPos, radius: i32) -> World {
    let probe = ChunkManager::new(radius);
    let mut positions = Vec::new();
    for dz in -radius..=radius {
        for dx in -radius..=radius {
            if probe.inside(dx, dz) {
                positions.push(ChunkPos::new(centre.x + dx, centre.z + dz));
            }
        }
    }
    let generated = in_parallel(&positions, |&pos| generator.generate_chunk(pos));
    let isolated = in_parallel(&generated, |chunk| primitive_shared::lighting::compute_isolated(&chunk.blocks));
    let mut chunks = ChunkManager::new(radius);
    for chunk in generated {
        chunks.insert(chunk);
    }
    let mut light = LightMap::new();
    for (pos, data) in positions.iter().zip(isolated) {
        light.insert_precomputed(&chunks, *pos, data);
    }
    World { generator, chunks, light, positions }
}

/// The top of the ground at a column of a streamed world.
fn top(world: &World, x: i32, z: i32) -> i32 {
    (1..CHUNK_SIZE_Y as i32)
        .rev()
        .find(|&y| world.chunks.block_at(x, y, z).is_some_and(|b| is_collidable(b) || is_liquid(b)))
        .unwrap_or(SEA_LEVEL)
}

fn settings(radius: i32) -> ClientSettings {
    ClientSettings { render_distance_chunks: radius, fov_degrees: 80.0, msaa: 4, ..ClientSettings::default() }
}

fn out_dir() -> std::path::PathBuf {
    let dir = std::env::var("GPU_REPRO_DIR").expect("GPU_REPRO_DIR, an absolute directory for the pictures");
    let dir = std::path::PathBuf::from(dir);
    std::fs::create_dir_all(&dir).expect("the picture directory");
    dir
}

/// One picture from `eye` toward `at`, the horizon bent by `curve` blocks of
/// drop per square block (`engine::curvature`).
#[allow(clippy::too_many_arguments)]
fn photograph(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    textures: &TextureManager,
    settings: &ClientSettings,
    sky: &Sky,
    meshes: &[(ChunkPos, crate::engine::mesh::MeshBuffers)],
    eye: DVec3,
    at: DVec3,
    curve: f32,
) -> image::RgbaImage {
    let mut camera = Camera::new(eye, SIZE.0 as f32 / SIZE.1 as f32);
    let d = at - eye;
    camera.yaw = d.z.atan2(d.x) as f32;
    camera.pitch = d.y.atan2(d.x.hypot(d.z)) as f32;
    camera.fov_y_radians = settings.fov_degrees.to_radians();
    super::offscreen_repro::OFFSCREEN_CURVE.with(|c| c.set(curve));
    let mut picture = super::offscreen_repro::draw_scene(
        device,
        queue,
        textures,
        settings,
        &camera,
        sky,
        meshes,
        SIZE,
        SHADER,
        Some(ChunkManager::reach_blocks(settings.render_distance_chunks)),
        None,
        false,
        settings.msaa.max(1),
    );
    super::offscreen_repro::OFFSCREEN_CURVE.with(|c| c.set(0.0));
    for pixel in picture.pixels_mut() {
        pixel.0[3] = 255;
    }
    picture
}

/// **What the planet looks like**: five places, each through the real
/// passes. See the module note for how to run it.
///
/// * `horizon-*.png`: from sixty blocks over the coast of the small planet
///   toward the sea, flat, as it is, and stronger -- the far country going
///   under the horizon as the curve grows.
/// * `dunes.png`: a sand sea of the large planet from a corridor, looking
///   across the ridges along the wind; `dunes-along.png` down the corridor.
/// * `polar-cap.png`: the ice sheet of the small planet at eighty-four
///   degrees.
/// * `date-line.png`: the small planet's date line from twenty blocks west
///   of it, looking east over it, the chunks on both sides streamed as the
///   client streams them; `date-line-above.png` from over it, looking down
///   the line.
#[test]
#[ignore = "a tool: needs a GPU; photographs the planet"]
fn what_the_planet_looks_like() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let dir = out_dir();
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let base = settings(20);
    let textures = TextureManager::load(device, queue, assets, base.anisotropy).expect("textures load");
    let layers = textures.face_layers();
    let sky = Sky::new(0.42, 900.0);

    // ---- the horizon ----
    {
        let gen = planet(1337, PlanetSize::Small);
        let (sx, sz) = gen.spawn_column();
        // Toward whichever way has the most sea within three hundred blocks:
        // the sea is where a curve shows best, a flat line that bends.
        let bearing = (0..8)
            .map(|i| f64::from(i) * std::f64::consts::FRAC_PI_4)
            .max_by_key(|&b| {
                (60..320)
                    .step_by(10)
                    .filter(|&d| gen.biome_at(sx + (b.cos() * f64::from(d)) as i32, sz + (b.sin() * f64::from(d)) as i32) == Biome::Ocean)
                    .count()
            })
            .expect("bearings");
        let radius = 20;
        let world = stream(gen, ChunkPos::from_world(sx, sz), radius);
        let settings = settings(radius);
        let meshes = mesh_world(&world, &layers, &settings, ChunkPos::from_world(sx, sz), true).meshes;
        let ground = top(&world, sx, sz);
        let eye = DVec3::new(f64::from(sx) + 0.5, f64::from(ground + 60), f64::from(sz) + 0.5);
        let at = eye + DVec3::new(bearing.cos() * 300.0, -40.0, bearing.sin() * 300.0);
        let radius_of = Some(PlanetSize::Small.radius());
        for (name, curve) in [("off", Curvature::Off), ("as-is", Curvature::AsIs), ("strong", Curvature::Strong)] {
            let picture = photograph(device, queue, &textures, &settings, &sky, &meshes, eye, at, curve.drop_per_square_block(radius_of));
            let path = dir.join(format!("horizon-{name}.png"));
            picture.save(&path).expect("write png");
            println!("[planet] {}", path.display());
        }
    }

    // ---- the dunes ----
    {
        let gen = planet(2024, PlanetSize::Large);
        let lap = gen.circumference().expect("a planet");
        let (dx, dz) = (|| {
            for degrees in [22.0, -22.0, 27.0, -27.0, 18.0, -18.0, 32.0, -32.0] {
                for longitude in (0..360).map(|l| f64::from(l) - 180.0) {
                    let (x, z) = gen.world_column_at(degrees, longitude).expect("a planet");
                    if gen.sand_sea_at(x, z) > 0.95 && gen.height_at(x, z) > SEA_LEVEL + 3 {
                        return (x, z);
                    }
                }
            }
            panic!("no sand sea on a planet of {lap}");
        })();
        let radius = 12;
        let world = stream(gen, ChunkPos::from_world(dx, dz), radius);
        let settings = settings(radius);
        let meshes = mesh_world(&world, &layers, &settings, ChunkPos::from_world(dx, dz), true).meshes;
        let (east, north) = world.generator.prevailing_wind_at(dz).expect("a planet");
        let across = north.atan2(east);
        // Into a corridor: the lowest column within a wave of the spot.
        let (cx, cz) = (-80..80)
            .map(|i| (dx + (across.cos() * f64::from(i)) as i32, dz + (across.sin() * f64::from(i)) as i32))
            .min_by_key(|&(x, z)| top(&world, x, z))
            .expect("columns");
        let ground = top(&world, cx, cz);
        let eye = DVec3::new(f64::from(cx) + 0.5, f64::from(ground) + 6.0, f64::from(cz) + 0.5);
        for (name, bearing) in [("dunes", across), ("dunes-along", across + std::f64::consts::FRAC_PI_2)] {
            let at = eye + DVec3::new(bearing.cos() * 120.0, -6.0, bearing.sin() * 120.0);
            let picture = photograph(device, queue, &textures, &settings, &sky, &meshes, eye, at, 0.0);
            let path = dir.join(format!("{name}.png"));
            picture.save(&path).expect("write png");
            println!("[planet] {} (the wind toward {east:.2},{north:.2})", path.display());
        }
    }

    // ---- the polar cap ----
    {
        let gen = planet(31337, PlanetSize::Small);
        let (x, z) = gen.world_column_at(84.0, 10.0).expect("a planet");
        let radius = 14;
        let world = stream(gen, ChunkPos::from_world(x, z), radius);
        let settings = settings(radius);
        let meshes = mesh_world(&world, &layers, &settings, ChunkPos::from_world(x, z), true).meshes;
        let ground = top(&world, x, z);
        let eye = DVec3::new(f64::from(x) + 0.5, f64::from(ground) + 8.0, f64::from(z) + 0.5);
        // North, toward the pole, where the sheet rises.
        let at = eye + DVec3::new(30.0, -6.0, 200.0);
        let picture = photograph(device, queue, &textures, &settings, &sky, &meshes, eye, at, 0.0);
        let path = dir.join("polar-cap.png");
        picture.save(&path).expect("write png");
        println!("[planet] {}", path.display());
    }

    // ---- the date line ----
    {
        let gen = planet(4242, PlanetSize::Small);
        let wrap = gen.wrap();
        let line = wrap.west() + wrap.circumference().expect("a planet");
        // A row near the world's own origin with land on both sides.
        let z = (-2_000..2_000)
            .step_by(37)
            .find(|&z| (line - 40..line + 40).step_by(8).all(|x| gen.height_at(wrap.wrap_block(x), z) > SEA_LEVEL + 2))
            .unwrap_or(0);
        let radius = 12;
        // Streamed round a chunk west of the line, at the unwrapped
        // positions a client walking east would ask for: the chunks past the
        // line are a lap on in their numbers, and the generator draws them
        // from the lap's first (`generate_chunk`).
        let centre = ChunkPos::from_world(line - 8, z);
        let world = stream(gen, centre, radius);
        let settings = settings(radius);
        let meshes = mesh_world(&world, &layers, &settings, centre, true).meshes;
        let ground = top(&world, line - 20, z);
        let eye = DVec3::new(f64::from(line - 20) + 0.5, f64::from(ground) + 3.0, f64::from(z) + 0.5);
        let at = eye + DVec3::new(60.0, -4.0, 0.0);
        let picture = photograph(device, queue, &textures, &settings, &sky, &meshes, eye, at, 0.0);
        let path = dir.join("date-line.png");
        picture.save(&path).expect("write png");
        println!("[planet] {} (the line at x = {line})", path.display());
        let above = DVec3::new(f64::from(line) - 30.0, f64::from(ground) + 45.0, f64::from(z) - 30.0);
        let picture = photograph(device, queue, &textures, &settings, &sky, &meshes, above, DVec3::new(f64::from(line), f64::from(ground), f64::from(z)), 0.0);
        let path = dir.join("date-line-above.png");
        picture.save(&path).expect("write png");
        println!("[planet] {}", path.display());
    }
}

/// The colour a biome is drawn in on the map from above.
fn colour(biome: Biome) -> [u8; 3] {
    match biome {
        Biome::Ocean => [38, 74, 130],
        Biome::River => [58, 104, 168],
        Biome::Beach => [222, 210, 160],
        Biome::Desert => [226, 196, 120],
        Biome::Savanna => [184, 170, 82],
        Biome::Plains => [128, 170, 86],
        Biome::Steppe => [170, 172, 96],
        Biome::Hills => [110, 154, 80],
        Biome::Forest => [54, 116, 50],
        Biome::BirchForest => [86, 140, 74],
        Biome::DeadForest => [140, 120, 92],
        Biome::Swamp => [70, 104, 70],
        Biome::Bog => [92, 96, 70],
        Biome::Taiga => [52, 92, 72],
        Biome::Tundra => [160, 164, 150],
        Biome::Mountains => [130, 124, 116],
        Biome::SnowyPeaks => [236, 240, 244],
        Biome::IceSheet => [214, 230, 246],
    }
}

/// **The whole planet from above, off `planet_overview` alone**: a degree a
/// cell, the biome's colour shaded by the height, the sea darker with depth;
/// then the temperature and the rainfall the same way. One map a size of
/// planet, longitude across and the north at the top, the date line at both
/// edges. No GPU: this is the coarse map the orbit view and the landing site
/// will be built on, drawn as it is handed over.
#[test]
#[ignore = "a tool: draws the overview of every size of planet"]
fn the_planet_from_above() {
    let dir = out_dir();
    for (size, seed) in [(PlanetSize::Small, 1337u32), (PlanetSize::Earth, 1337)] {
        let gen = planet(seed, size);
        let started = std::time::Instant::now();
        let map = gen.planet_overview(720, 360).expect("a planet");
        println!("[planet] {size:?} overview of 720 x 360 in {:.2?}", started.elapsed());
        let mut biomes = image::RgbImage::new(map.columns as u32, map.rows as u32);
        let mut climate = image::RgbImage::new(map.columns as u32 * 2, map.rows as u32);
        for row in 0..map.rows {
            for column in 0..map.columns {
                let cell = map.at(column, row);
                let [r, g, b] = colour(cell.biome);
                let light = if cell.land {
                    0.75 + 0.5 * ((cell.height - SEA_LEVEL) as f32 / 120.0).clamp(0.0, 1.0)
                } else {
                    0.5 + 0.5 * ((cell.height - (SEA_LEVEL - 40)) as f32 / 40.0).clamp(0.0, 1.0)
                };
                let shade = |c: u8| (f32::from(c) * light).clamp(0.0, 255.0) as u8;
                biomes.put_pixel(column as u32, row as u32, image::Rgb([shade(r), shade(g), shade(b)]));
                let t = (cell.temperature * 255.0) as u8;
                climate.put_pixel(column as u32, row as u32, image::Rgb([t, 60, 255 - t]));
                let w = (cell.rainfall * 255.0) as u8;
                climate.put_pixel((map.columns + column) as u32, row as u32, image::Rgb([255 - w, 200, w]));
            }
        }
        let name = format!("{size:?}").to_lowercase();
        for (picture, what) in [(&biomes, "biomes"), (&climate, "climate")] {
            let path = dir.join(format!("overview-{name}-{what}.png"));
            picture.save(&path).expect("write png");
            println!("[planet] {}", path.display());
        }
    }
}

/// **What the curve costs a frame**: the horizon scene drawn with the
/// terrain shader as it is and with the curve taken out of it (`curved`
/// replaced by the point it is given), at two sizes, interleaved, the least
/// of twenty-four rounds each -- `look_repro::what_the_surfaces_cost`'s
/// method, for its reasons.
#[test]
#[ignore = "a tool: needs a GPU; times the curve"]
fn what_the_curve_costs() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let radius = 16;
    let settings = ClientSettings { msaa: 1, ..settings(radius) };
    let textures = TextureManager::load(device, queue, assets, settings.anisotropy).expect("textures load");
    let layers = textures.face_layers();
    let gen = planet(1337, PlanetSize::Small);
    let (sx, sz) = gen.spawn_column();
    let world = stream(gen, ChunkPos::from_world(sx, sz), radius);
    let meshes = mesh_world(&world, &layers, &settings, ChunkPos::from_world(sx, sz), true).meshes;
    let triangles: usize = meshes.iter().map(|(_, m)| m.indices.len() / 3).sum();
    let sky = Sky::new(0.42, 900.0);
    let ground = top(&world, sx, sz);
    let eye = DVec3::new(f64::from(sx) + 0.5, f64::from(ground + 30), f64::from(sz) + 0.5);
    let flat = SHADER.replace("curved(world)", "world").replace("curved(in.position)", "in.position");
    assert_ne!(flat, SHADER, "the curve is not where this tool takes it out");
    let curve = Curvature::AsIs.drop_per_square_block(Some(PlanetSize::Small.radius()));
    let one = |size: (u32, u32), source: &str| {
        let mut camera = Camera::new(eye, size.0 as f32 / size.1 as f32);
        camera.pitch = -0.2;
        camera.fov_y_radians = settings.fov_degrees.to_radians();
        super::offscreen_repro::OFFSCREEN_CURVE.with(|c| c.set(curve));
        let started = std::time::Instant::now();
        let _ = super::offscreen_repro::draw_scene(
            device, queue, &textures, &settings, &camera, &sky, &meshes, size, source, None, None, false, 1,
        );
        device.poll(wgpu::Maintain::Wait);
        super::offscreen_repro::OFFSCREEN_CURVE.with(|c| c.set(0.0));
        started.elapsed().as_secs_f64() * 1000.0
    };
    let (small, big) = ((640u32, 360u32), (1920u32, 1080u32));
    let mut best = [f64::MAX; 4];
    for _ in 0..24 {
        for (i, (size, source)) in
            [(small, flat.as_str()), (big, flat.as_str()), (small, SHADER), (big, SHADER)].into_iter().enumerate()
        {
            best[i] = best[i].min(one(size, source));
        }
    }
    println!("{triangles} triangles in the scene");
    println!("   flat: {:6.2} ms at 640x360, {:6.2} at 1920x1080", best[0], best[1]);
    println!(" curved: {:6.2} ms at 640x360, {:6.2} at 1920x1080", best[2], best[3]);
    println!("the curve: {:+.2} ms at 640x360, {:+.2} at 1920x1080", best[2] - best[0], best[3] - best[1]);
}
