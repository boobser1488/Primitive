//! **One fern, from where a player stands**, photographed through the real
//! terrain shader: two blocks off and eight, out in the open and under a
//! roof of leaves, from four sides, and a forest floor of them.
//!
//! ```text
//! GPU_REPRO_DIR=C:/absolute/dir FERN_REPRO_TAG=before \
//!     cargo test -p primitive_client --lib what_a_fern_looks_like -- --ignored --nocapture
//! ```
//!
//! Written for "переделай папоротник, чтобы он был как на фото, только не
//! так детально" -- a reference photograph of one frond: a thin rachis, and
//! narrow pinnae standing out from it in pairs, longest at the foot and
//! shorter to the tip. What the old fern looked like is only in the old
//! binary, so the names carry `FERN_REPRO_TAG` (`plants_repro`'s reason) and
//! each line printed says how many cut-out triangles the fern cost.
//!
//! The settings are the owner's own -- a field of view of 95 and sixteen
//! times anisotropy -- because a frond is a thin thing and how thin it reads
//! depends on both.
//!
//! **Give `GPU_REPRO_DIR` an absolute directory**: a test runs in the crate's
//! own directory, and a relative one lands there.

use super::*;
use crate::engine::mesh::{build_mesh, MeshBuffers, Neighbourhood};
use crate::engine::sky::Sky;
use crate::logic::chunk_manager::ChunkManager;
use crate::settings::ClientSettings;
use glam::Vec3;
use primitive_shared::lighting::LightMap;
use primitive_shared::types::{
    plant_partner, BlockId, Chunk, BLOCK_AIR, BLOCK_BRACKEN, BLOCK_DIRT, BLOCK_FERN, BLOCK_GRASS, BLOCK_LEAVES,
    BLOCK_STONE, CHUNK_SIZE_X, CHUNK_SIZE_Z, CHUNK_VOLUME,
};
use primitive_shared::types::{block_kind, is_cross, is_flat};
use primitive_shared::worldgen::{Biome, WorldGen};

const SIZE: (u32, u32) = (1280, 720);
/// The top of the lawn's turf: the plants stand in this row.
const GROUND: usize = 3;
/// Where the fern photographed alone stands, in the middle chunk.
const FERN: (usize, usize) = (8, 8);

fn settings() -> ClientSettings {
    let mut settings = ClientSettings { fov_degrees: 95.0, anisotropy: 16, ..ClientSettings::default() };
    settings.sanitize();
    settings
}

/// A lawn three chunks by three, with `plants` stood on it and, when
/// `roofed`, a roof of leaves six cells over the middle chunk and a chunk
/// round it -- the light of a wood's floor, which is what a fern is seen in.
fn lawn(plants: &[((usize, usize), BlockId)], roofed: bool) -> Vec<Chunk> {
    let mut chunks = Vec::new();
    for cz in -1..=1 {
        for cx in -1..=1 {
            let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
            for z in 0..CHUNK_SIZE_Z {
                for x in 0..CHUNK_SIZE_X {
                    blocks[Chunk::index(x, 0, z)] = BLOCK_STONE;
                    blocks[Chunk::index(x, 1, z)] = BLOCK_DIRT;
                    blocks[Chunk::index(x, 2, z)] = BLOCK_GRASS;
                    if roofed {
                        blocks[Chunk::index(x, GROUND + 6, z)] = BLOCK_LEAVES;
                    }
                }
            }
            if (cx, cz) == (0, 0) {
                for &((x, z), plant) in plants {
                    blocks[Chunk::index(x, GROUND, z)] = plant;
                    if let Some((above, top)) = plant_partner((0, 0, 0), plant) {
                        blocks[Chunk::index(x, GROUND + above.1 as usize, z)] = top;
                    }
                }
            }
            chunks.push(Chunk { pos: ChunkPos::new(cx, cz), blocks });
        }
    }
    chunks
}

fn meshes(textures: &TextureManager, generator: &WorldGen, chunks: &[Chunk]) -> Vec<(ChunkPos, MeshBuffers)> {
    let positions: Vec<ChunkPos> = chunks.iter().map(|chunk| chunk.pos).collect();
    let mut blocks = ChunkManager::new(128);
    for chunk in chunks {
        blocks.insert(Chunk { pos: chunk.pos, blocks: chunk.blocks.clone() });
    }
    let mut light = LightMap::new();
    for &pos in &positions {
        light.load_chunk(&blocks, pos);
    }
    let layers = textures.face_layers();
    positions
        .iter()
        .map(|&pos| {
            let mut cache = Box::<Neighbourhood>::default();
            cache.fill(pos, &blocks, &light);
            let mut out = MeshBuffers::default();
            build_mesh(pos, &cache, &layers, generator, &mut out);
            (pos, out)
        })
        .collect()
}

/// The cut-out triangles of a scene: what a plant's shape costs.
fn cut_out(meshes: &[(ChunkPos, MeshBuffers)]) -> usize {
    meshes.iter().map(|(_, m)| (m.sprite_end as usize).saturating_sub(m.solid_index_count as usize) / 3).sum()
}

/// A fern on the floor of a generated oak wood within three kilometres of
/// the world's zero, and an eye three cells south of it with nothing but air
/// and plants between: `(chunks, eye, crown)`. The wood's own light, trees
/// and litter, which a lawn under a roof only stands in for.
fn wood(generator: &WorldGen) -> Option<(Vec<Chunk>, Vec3, Vec3)> {
    let at = (-3000..3000).step_by(96).flat_map(|z| (-3000..3000).step_by(96).map(move |x| (x, z))).find(|&(x, z)| {
        generator.biome_at(x, z) == Biome::Forest && (-24..=24).step_by(8).all(|d| generator.biome_at(x + d, z + d) == Biome::Forest)
    })?;
    let (cx, cz) = (at.0.div_euclid(16), at.1.div_euclid(16));
    let chunks: Vec<Chunk> =
        (-2..=2).flat_map(|dz| (-2..=2).map(move |dx| ChunkPos::new(cx + dx, cz + dz))).map(|pos| generator.generate_chunk(pos)).collect();
    let middle = &chunks[chunks.len() / 2];
    let clear = |b: BlockId| b == BLOCK_AIR || is_cross(b) || is_flat(b);
    for z in 2..12usize {
        for x in 2..14usize {
            let Some(y) = (1..250usize).rev().find(|&y| block_kind(middle.blocks[Chunk::index(x, y, z)]) == BLOCK_FERN) else {
                continue;
            };
            let open = (1..=3).all(|k| (0..=2).all(|dy| clear(middle.blocks[Chunk::index(x, y + dy, z + k)])));
            if open {
                let (gx, gz) = ((middle.pos.x * 16) as f32 + x as f32, (middle.pos.z * 16) as f32 + z as f32);
                let crown = Vec3::new(gx + 0.5, y as f32, gz + 0.5);
                return Some((chunks, crown + Vec3::new(0.0, 1.62, 3.0), crown));
            }
        }
    }
    None
}

/// A fern's forest floor: ferns and a few bracken over most of the middle
/// chunk, the way a wood's floor is, stood at hashed cells.
fn floor() -> Vec<((usize, usize), BlockId)> {
    let mut plants = Vec::new();
    for z in 1..15usize {
        for x in 1..15usize {
            let roll = (x as u32).wrapping_mul(7349) ^ (z as u32).wrapping_mul(1931);
            match roll % 5 {
                0 | 1 => plants.push(((x, z), BLOCK_FERN)),
                2 if roll.is_multiple_of(3) => plants.push(((x, z), BLOCK_BRACKEN)),
                _ => {}
            }
        }
    }
    plants
}

#[test]
#[ignore = "a tool: needs a GPU; photographs a fern from two blocks and eight, open and under leaves"]
fn what_a_fern_looks_like() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    let tag = std::env::var("FERN_REPRO_TAG").unwrap_or_else(|_| "now".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let settings = settings();
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let textures = TextureManager::load(device, queue, assets, settings.anisotropy).expect("textures load");
    let shader = include_str!("shader.wgsl").replace("\r\n", "\n");
    let generator = WorldGen::new(1337);
    let draw = |meshes: &[(ChunkPos, MeshBuffers)], eye: Vec3, yaw: f32, pitch: f32| {
        let mut camera = Camera::new(eye.as_dvec3(), SIZE.0 as f32 / SIZE.1 as f32);
        camera.yaw = yaw.to_radians();
        camera.pitch = pitch.to_radians();
        camera.fov_y_radians = settings.fov_degrees.to_radians();
        let sky = Sky::new(0.45, 900.0);
        super::offscreen_repro::draw_scene(device, queue, &textures, &settings, &camera, &sky, meshes, SIZE, &shader, None, None, false, settings.msaa)
    };
    let save = |image: &image::RgbaImage, name: &str| {
        image.save(format!("{out}/{name}_{tag}.png")).expect("write png");
        println!("wrote {name}_{tag}.png");
    };

    // The fern's crown, and a standing player's eye over the turf.
    let crown = Vec3::new(FERN.0 as f32 + 0.5, GROUND as f32, FERN.1 as f32 + 0.5);
    let eye_height = 1.62;
    // A camera `distance` off the crown on the side `yaw` looks from, aimed
    // at the fern's middle a third of a block up.
    let aim = |distance: f32, yaw: f32| -> (Vec3, f32) {
        let (sin, cos) = yaw.to_radians().sin_cos();
        let eye = crown + Vec3::new(-cos * distance, eye_height, -sin * distance);
        let pitch = -((eye_height - 0.3) / distance).atan().to_degrees();
        (eye, pitch)
    };

    let empty = meshes(&textures, &generator, &lawn(&[], false));
    let base = cut_out(&empty);
    for (light, roofed) in [("open", false), ("forest", true)] {
        let scene = meshes(&textures, &generator, &lawn(&[(FERN, BLOCK_FERN)], roofed));
        if !roofed {
            println!("[{tag}] one fern: {} cut-out triangles", cut_out(&scene) - base);
        }
        for distance in [2.0f32, 8.0] {
            let (eye, pitch) = aim(distance, -90.0);
            save(&draw(&scene, eye, -90.0, pitch), &format!("fern_{light}_{distance}"));
        }
        if !roofed {
            // Walked round at two blocks: a shape that is right from one side
            // only is a shape the player sees the wrong side of.
            for yaw in [0.0f32, 90.0, 180.0] {
                let (eye, pitch) = aim(2.0, yaw);
                save(&draw(&scene, eye, yaw, pitch), &format!("fern_open_2_yaw{yaw}"));
            }
            // And from over it, the way a fern on the floor is mostly seen.
            let eye = crown + Vec3::new(0.0, 2.3, 1.1);
            save(&draw(&scene, eye, -90.0, -62.0), "fern_open_above");
            // A close look, a block off and down at it, crouched: what the
            // picture is doing at all, at a size the eye can check.
            let eye = crown + Vec3::new(0.0, 1.0, 1.0);
            save(&draw(&scene, eye, -90.0, -42.0), "fern_open_close");
        }
    }

    let bracken = meshes(&textures, &generator, &lawn(&[(FERN, BLOCK_BRACKEN), ((10, 8), BLOCK_FERN)], false));
    let (eye, pitch) = aim(2.6, -90.0);
    save(&draw(&bracken, eye + Vec3::new(0.8, 0.3, 0.0), -90.0, pitch + 8.0), "bracken_open_2");

    for (light, roofed) in [("open", false), ("forest", true)] {
        let scene = meshes(&textures, &generator, &lawn(&floor(), roofed));
        save(&draw(&scene, Vec3::new(8.5, GROUND as f32 + eye_height, 17.5), -90.0, -18.0), &format!("floor_{light}"));
    }
    if let Some((chunks, eye, crown)) = wood(&generator) {
        let scene = meshes(&textures, &generator, &chunks);
        let pitch = -((eye.y - crown.y - 0.3) / (eye.z - crown.z)).atan().to_degrees();
        println!("an oak wood's fern at {crown:?}");
        save(&draw(&scene, eye, -90.0, pitch), "wood_fern_3");
        save(&draw(&scene, eye + Vec3::new(0.0, 0.0, 5.0), -90.0, -12.0), "wood_floor_8");
    } else {
        println!("no fern in an open spot of an oak wood near the world's zero");
    }
    println!("pictures in {out}");
}

/// The plants a fern grows among, by name, for `the_fern_among_its_neighbours`.
const NEIGHBOURS: [(&str, BlockId); 10] = [
    ("fern", BLOCK_FERN),
    ("bracken", BLOCK_BRACKEN),
    ("tall_grass", primitive_shared::types::BLOCK_TALL_GRASS),
    ("high_grass", primitive_shared::types::BLOCK_HIGH_GRASS),
    ("nettle", primitive_shared::types::BLOCK_NETTLE),
    ("plantain", primitive_shared::types::BLOCK_PLANTAIN),
    ("bilberry", primitive_shared::types::BLOCK_BILBERRY),
    ("strawberry", primitive_shared::types::BLOCK_STRAWBERRY),
    ("timothy", primitive_shared::types::BLOCK_TIMOTHY),
    ("flower", primitive_shared::types::BLOCK_FLOWER),
];

/// A bed round one fern: tufts, high grass, flowers, a nettle and a plantain
/// on every side of it, the way a fern is met at a wood's edge.
fn bed() -> Vec<((usize, usize), BlockId)> {
    use primitive_shared::types::{BLOCK_BUTTERCUP, BLOCK_FLOWER, BLOCK_HIGH_GRASS, BLOCK_NETTLE, BLOCK_PLANTAIN, BLOCK_TALL_GRASS};
    let mut plants = vec![(FERN, BLOCK_FERN), ((10, 9), BLOCK_FERN), ((5, 7), BLOCK_BRACKEN)];
    let ring = [
        ((7, 8), BLOCK_TALL_GRASS),
        ((9, 8), BLOCK_TALL_GRASS),
        ((8, 9), BLOCK_FLOWER),
        ((7, 9), BLOCK_TALL_GRASS),
        ((9, 9), BLOCK_BUTTERCUP),
        ((6, 8), BLOCK_HIGH_GRASS),
        ((11, 8), BLOCK_HIGH_GRASS),
        ((6, 9), BLOCK_PLANTAIN),
        ((8, 10), BLOCK_TALL_GRASS),
        ((7, 10), BLOCK_FLOWER),
        ((9, 10), BLOCK_TALL_GRASS),
        ((11, 10), BLOCK_NETTLE),
        ((6, 10), BLOCK_TALL_GRASS),
        ((8, 7), BLOCK_TALL_GRASS),
        ((10, 7), BLOCK_HIGH_GRASS),
        ((10, 10), BLOCK_TALL_GRASS),
        ((12, 9), BLOCK_TALL_GRASS),
        ((5, 9), BLOCK_TALL_GRASS),
    ];
    plants.extend(ring);
    plants
}

/// The mean luminance (Rec. 709 over the picture's own sRGB bytes) of the
/// pixels where `with` differs from `without`, and how many there are: the
/// plant on its own, in the light and the frame it stands in.
fn plant_luminance(with: &image::RgbaImage, without: &image::RgbaImage) -> (f64, usize) {
    let (mut sum, mut count) = (0.0f64, 0usize);
    for (a, b) in with.pixels().zip(without.pixels()) {
        let moved: i32 = (0..3).map(|c| (a.0[c] as i32 - b.0[c] as i32).abs()).sum();
        if moved > 12 {
            sum += 0.2126 * a.0[0] as f64 + 0.7152 * a.0[1] as f64 + 0.0722 * a.0[2] as f64;
            count += 1;
        }
    }
    (if count > 0 { sum / count as f64 } else { 0.0 }, count)
}

/// **"Папоротник выглядит светлее других растений"**: each plant a fern
/// grows among, alone on the same cell of the same lawn in the same light,
/// photographed from the same eye, and the mean luminance of the pixels it
/// covers printed beside the others' -- open and under leaves, at noon and
/// at dusk. Then a bed of them round a fern, the before-and-after picture.
///
/// ```text
/// GPU_REPRO_DIR=C:/absolute/dir FERN_REPRO_TAG=before \
///     cargo test -p primitive_client --lib the_fern_among_its_neighbours -- --ignored --nocapture
/// ```
#[test]
#[ignore = "a tool: needs a GPU; measures a fern's brightness against the plants round it"]
fn the_fern_among_its_neighbours() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    let tag = std::env::var("FERN_REPRO_TAG").unwrap_or_else(|_| "now".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let settings = settings();
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let textures = TextureManager::load(device, queue, assets, settings.anisotropy).expect("textures load");
    let shader = include_str!("shader.wgsl").replace("\r\n", "\n");
    let generator = WorldGen::new(1337);
    let draw = |meshes: &[(ChunkPos, MeshBuffers)], eye: Vec3, yaw: f32, pitch: f32, hour: f32| {
        let mut camera = Camera::new(eye.as_dvec3(), SIZE.0 as f32 / SIZE.1 as f32);
        camera.yaw = yaw.to_radians();
        camera.pitch = pitch.to_radians();
        camera.fov_y_radians = settings.fov_degrees.to_radians();
        let sky = Sky::new(hour, 900.0);
        super::offscreen_repro::draw_scene(device, queue, &textures, &settings, &camera, &sky, meshes, SIZE, &shader, None, None, false, settings.msaa)
    };
    let crown = Vec3::new(FERN.0 as f32 + 0.5, GROUND as f32, FERN.1 as f32 + 0.5);
    // Two and a half blocks south of the cell, a standing eye, looking at
    // the plant's middle.
    let eye = crown + Vec3::new(0.0, 1.62, 2.5);
    let pitch = -((1.62f32 - 0.4) / 2.5).atan().to_degrees();
    for (light, roofed) in [("meadow", false), ("forest", true)] {
        let empty = meshes(&textures, &generator, &lawn(&[], roofed));
        for (hour_name, hour) in [("noon", 0.5f32), ("dusk", 0.72)] {
            let ground = draw(&empty, eye, -90.0, pitch, hour);
            let mut line = format!("[{tag}] {light} {hour_name}:");
            for (name, plant) in NEIGHBOURS {
                let scene = meshes(&textures, &generator, &lawn(&[(FERN, plant)], roofed));
                let (luminance, pixels) = plant_luminance(&draw(&scene, eye, -90.0, pitch, hour), &ground);
                line += &format!(" {name}={luminance:.1}({pixels})");
            }
            println!("{line}");
            let scene = meshes(&textures, &generator, &lawn(&bed(), roofed));
            let picture = draw(&scene, crown + Vec3::new(0.0, 1.62, 3.4), -90.0, -22.0, hour);
            let name = format!("{out}/bed_{light}_{hour_name}_{tag}.png");
            picture.save(&name).expect("write png");
            println!("wrote {name}");
        }
    }
}
