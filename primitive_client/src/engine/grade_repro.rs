//! **The grade, photographed**: five seats a player stands in, each drawn
//! without the grade and the new fog and then with them, through the real
//! passes.
//!
//! ```text
//! GPU_REPRO_DIR=C:/Users/Admin/Downloads/flatcraft/shots/grade \
//!     cargo test -p primitive_client --release --lib \
//!     what_the_grade_does -- --ignored --nocapture
//! ```
//!
//! `GRADE_ONLY=meadow|forest|coast|mountain|cave` takes one seat: each
//! streams and meshes a world of its own.
//!
//! **"Before" is this build with `engine::opt::grade` off**, which compiles
//! the grade out of every shader and puts the fog back to its old colour --
//! the same switch `PRIMITIVE_OPT_GRADE=0` is in the game, so the pair
//! differs in exactly what the change touched and nothing else.
//!
//! A child of `renderer` for the reason `look_repro` is, whose streamer,
//! mesher and seats it borrows. Give `GPU_REPRO_DIR` an absolute directory.

use super::view_distance_repro::{mesh_world, players_settings, stream};
use super::*;
use crate::engine::sky::Sky;
use crate::logic::chunk_manager::ChunkManager;
use crate::settings::ClientSettings;
use glam::Vec3;
use primitive_shared::types::ChunkPos;
use primitive_shared::worldgen::{Biome, WorldGen, SEA_LEVEL};

const SEED: u32 = 32;
const SIZE: (u32, u32) = (1280, 720);

/// One seat: where the eye is, where it looks, at what hour, over which
/// meshes.
struct Seat<'a> {
    name: &'a str,
    eye: Vec3,
    yaw: f32,
    pitch: f32,
    sky: Sky,
    meshes: &'a [(ChunkPos, crate::engine::mesh::MeshBuffers)],
}

/// The seat drawn twice, without the grade and with it, and saved.
fn photograph(device: &wgpu::Device, queue: &wgpu::Queue, textures: &TextureManager, settings: &ClientSettings, seat: &Seat, out: &str) {
    let shoot = |on: bool| {
        crate::engine::opt::set_grade(on);
        let mut camera = Camera::new(seat.eye.as_dvec3(), SIZE.0 as f32 / SIZE.1 as f32);
        camera.yaw = seat.yaw.to_radians();
        camera.pitch = seat.pitch.to_radians();
        camera.fov_y_radians = settings.fov_degrees.to_radians();
        let source = crate::engine::opt::graded(include_str!("shader.wgsl").into()).into_owned();
        super::offscreen_repro::draw_scene(
            device,
            queue,
            textures,
            settings,
            &camera,
            &seat.sky,
            seat.meshes,
            SIZE,
            &source,
            Some(ChunkManager::reach_blocks(settings.render_distance_chunks)),
            None,
            false,
            settings.msaa,
        )
    };
    let before = shoot(false);
    let after = shoot(true);
    crate::engine::opt::set_grade(true);
    let stats = |p: &image::RgbaImage| {
        let (mut lo, mut hi, mut sat, mut n) = (0u32, 0u32, 0.0f64, 0u32);
        for px in p.pixels() {
            let (r, g, b) = (px[0] as f32, px[1] as f32, px[2] as f32);
            let top = r.max(g).max(b);
            if top < 12.0 {
                lo += 1;
            }
            if top > 250.0 {
                hi += 1;
            }
            if top > 1.0 {
                sat += ((top - r.min(g).min(b)) / top) as f64;
            }
            n += 1;
        }
        (lo as f32 * 100.0 / n as f32, hi as f32 * 100.0 / n as f32, sat / n as f64)
    };
    let (b_lo, b_hi, b_sat) = stats(&before);
    let (a_lo, a_hi, a_sat) = stats(&after);
    println!(
        "  {}: ink {b_lo:.1}% -> {a_lo:.1}%, paper {b_hi:.1}% -> {a_hi:.1}%, mean saturation {b_sat:.3} -> {a_sat:.3}",
        seat.name
    );
    before.save(format!("{out}/{}_before.png", seat.name)).expect("write png");
    after.save(format!("{out}/{}_after.png", seat.name)).expect("write png");
}

/// The nearest column of `biome` to `(x, z)` with the same biome eight
/// blocks round it, on an eight-block grid.
fn nearest(generator: &WorldGen, biome: Biome, x: i32, z: i32) -> Option<(i32, i32)> {
    let mut best: Option<(i32, (i32, i32))> = None;
    for dz in (-600..=600).step_by(8) {
        for dx in (-600..=600).step_by(8) {
            let (cx, cz) = (x + dx, z + dz);
            let inside = [(0, 0), (8, 0), (-8, 0), (0, 8), (0, -8)]
                .iter()
                .all(|(ox, oz)| generator.biome_at(cx + ox, cz + oz) == biome);
            if !inside || generator.height_at(cx, cz) <= SEA_LEVEL {
                continue;
            }
            let away = dx * dx + dz * dz;
            if best.is_none_or(|(near, _)| away < near) {
                best = Some((away, (cx, cz)));
            }
        }
    }
    best.map(|(_, at)| at)
}

/// The yaw, in degrees, that faces the sun's bearing.
fn facing_the_sun(sky: &Sky) -> f32 {
    let to_sun = -sky.sun_direction();
    to_sun.z.atan2(to_sun.x).to_degrees()
}

/// A stone hill with a room cut in it and a lit torch on its floor, as
/// nine chunks: the cave, with nothing but the torch to see by.
fn torch_cave(textures: &TextureManager) -> Vec<(ChunkPos, crate::engine::mesh::MeshBuffers)> {
    use crate::engine::mesh::{build_mesh, MeshBuffers, Neighbourhood};
    use primitive_shared::types::{
        Chunk, BLOCK_AIR, BLOCK_DIRT, BLOCK_GRASS, BLOCK_STONE, BLOCK_TORCH_LIT, CHUNK_SIZE_X, CHUNK_SIZE_Z,
        CHUNK_VOLUME,
    };
    let mut chunks = ChunkManager::new(16);
    for cz in -1..=1 {
        for cx in -1..=1 {
            let pos = ChunkPos::new(cx, cz);
            let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
            for z in 0..CHUNK_SIZE_Z {
                for x in 0..CHUNK_SIZE_X {
                    for y in 0..=12 {
                        blocks[Chunk::index(x, y, z)] = BLOCK_STONE;
                    }
                    blocks[Chunk::index(x, 13, z)] = BLOCK_DIRT;
                    blocks[Chunk::index(x, 14, z)] = BLOCK_GRASS;
                }
            }
            if (cx, cz) == (0, 0) {
                // A room twelve long, seven wide and four high, sealed.
                for z in 2..14 {
                    for x in 4..11 {
                        for y in 4..8 {
                            blocks[Chunk::index(x, y, z)] = BLOCK_AIR;
                        }
                    }
                }
                // ...a step of dirt along one wall so the light has a
                // second material to fall on...
                for z in 2..14 {
                    blocks[Chunk::index(10, 4, z)] = BLOCK_DIRT;
                }
                blocks[Chunk::index(7, 4, 10)] = BLOCK_TORCH_LIT;
            }
            chunks.insert(Chunk { pos, blocks });
        }
    }
    let mut light = primitive_shared::lighting::LightMap::new();
    for cz in -1..=1 {
        for cx in -1..=1 {
            light.load_chunk(&chunks, ChunkPos::new(cx, cz));
        }
    }
    let generator = WorldGen::new(0);
    let layers = textures.face_layers();
    let mut out = Vec::new();
    for cz in -1..=1 {
        for cx in -1..=1 {
            let pos = ChunkPos::new(cx, cz);
            let mut cache = Box::<Neighbourhood>::default();
            cache.fill(pos, &chunks, &light);
            let mut buffers = MeshBuffers::default();
            build_mesh(pos, &cache, &layers, &generator, &mut buffers);
            out.push((pos, buffers));
        }
    }
    out
}

#[test]
#[ignore = "a tool: needs a GPU; photographs five seats with the grade and without it"]
fn what_the_grade_does() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    // The player's own: a field of view of 95 and anisotropy at 16.
    let settings = ClientSettings { fov_degrees: 95.0, anisotropy: 16, ..players_settings() };
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let textures = TextureManager::load(device, queue, assets, settings.anisotropy).expect("textures load");
    let layers = textures.face_layers();
    let generator = WorldGen::new(SEED);
    let (sx, sz) = generator.spawn_column();
    let only = std::env::var("GRADE_ONLY").unwrap_or_default();
    let wanted = |part: &str| only.is_empty() || only == part;
    let open_ground = |(x, z): (i32, i32), part: &str, hour: f32, yaw: f32, pitch: f32, lift: f32| {
        let chunk = ChunkPos::from_global(x, z).0;
        let world = stream(chunk, settings.render_distance_chunks);
        let meshed = mesh_world(&world, &layers, &settings, chunk, true);
        let ground = generator.height_at(x, z).max(SEA_LEVEL) as f32;
        let eye = Vec3::new(x as f32 + 0.5, ground + 1.62 + lift, z as f32 + 0.5);
        println!("{part} at ({x}, {z}), eye {eye:?}");
        let sky = Sky::new(hour, 900.0);
        let yaw = if yaw.is_nan() { facing_the_sun(&sky) } else { yaw };
        photograph(device, queue, &textures, &settings, &Seat { name: part, eye, yaw, pitch, sky, meshes: &meshed.meshes }, &out);
    };

    if wanted("meadow") {
        let at = nearest(&generator, Biome::Plains, sx, sz).unwrap_or((sx, sz));
        open_ground(at, "meadow", 0.5, 30.0, -6.0, 1.0);
    }
    if wanted("forest") {
        if let Some(at) = nearest(&generator, Biome::Forest, sx, sz) {
            open_ground(at, "forest", 0.42, 60.0, -4.0, 0.0);
        } else {
            println!("no forest within reach; skipped");
        }
    }
    if wanted("coast") {
        if let Some(at) = super::look_repro::open_water(&generator, sx, sz) {
            // The sun three or four degrees over the sea, and the eye
            // looking into it: the hour the fog's sunset matters most.
            open_ground(at, "coast", 0.738, f32::NAN, -6.0, 2.0);
        } else {
            println!("no open water within reach; skipped");
        }
    }
    if wanted("mountain") {
        // The highest ground within a few hundred blocks, looking back over
        // the land below it: the far view, where the air and the fog are
        // the whole picture.
        let mut top = (sx, sz);
        for dz in (-320..=320).step_by(8) {
            for dx in (-320..=320).step_by(8) {
                if generator.height_at(sx + dx, sz + dz) > generator.height_at(top.0, top.1) {
                    top = (sx + dx, sz + dz);
                }
            }
        }
        // A hundred and sixty blocks off it, toward spawn and a dozen
        // blocks up, looking at it: the summit standing in the air rather
        // than the snow under the eye -- standing on it photographed the
        // cloud deck and a plateau.
        let (ax, az) = ((sx - top.0) as f32, (sz - top.1) as f32);
        let reach = (ax * ax + az * az).sqrt().max(1.0);
        let seat = (top.0 + (ax / reach * 160.0) as i32, top.1 + (az / reach * 160.0) as i32);
        let toward = ((top.1 - seat.1) as f32).atan2((top.0 - seat.0) as f32).to_degrees();
        open_ground(seat, "mountain", 0.45, toward, 1.0, 12.0);
    }
    if wanted("cave") {
        let meshes = torch_cave(&textures);
        // At midnight, so nothing but the torch lights the room.
        let sky = Sky::new(0.0, 900.0);
        let seat = Seat { name: "cave", eye: Vec3::new(5.5, 5.62, 3.5), yaw: 60.0, pitch: -14.0, sky, meshes: &meshes };
        photograph(device, queue, &textures, &settings, &seat, &out);
    }
    println!("pictures in {out}");
}
