//! **A bine of hop and a block of earth dug into**, photographed before and
//! after through the real mesher and terrain shader, from one binary.
//!
//! ```text
//! GPU_REPRO_DIR=C:/abs/dir cargo test -p primitive_client --lib what_a_bine_of_hop_looks_like -- --ignored --nocapture
//! GPU_REPRO_DIR=C:/abs/dir cargo test -p primitive_client --lib what_earth_dug_into_looks_like -- --ignored --nocapture
//! ```
//!
//! Written for two lines of the owner's list:
//!
//! * "лианы на деревьях растянуты (а точнее их текстура) длину не уменьшая
//!   просто исправь это" -- `bine_*`: hop hanging four cells under a bough,
//!   its picture once down each cell as it was (`plant_model::BINE_AS_BEFORE`,
//!   left) and repeated down the strand at its own width (right);
//! * "в тестовом мире я взял блок земли, и почему-то на нём появились
//!   трещины ... трещины на блоке мерцают и зависят от света" -- `dug_*`: earth
//!   and stone, each dug into a slice, two and three from the side facing the
//!   eye, at noon and at dusk. Left as it was: the pick's chip marks on the
//!   earth too (`mesh::SOFT_CHIPS_AS_BEFORE`) and multiplied in under the
//!   light's clamp, the shader patched back to that; right as it is.
//!
//! The lens is the owner's: ninety-five degrees and sixteen times anisotropy.
//! **Give `GPU_REPRO_DIR` an absolute directory**: a test runs in the crate's
//! own directory.

use super::offscreen_repro::draw_scene;
use super::*;
use crate::engine::mesh::{build_mesh, MeshBuffers, Neighbourhood};
use crate::engine::sky::Sky;
use crate::logic::chunk_manager::ChunkManager;
use crate::settings::ClientSettings;
use glam::Vec3;
use primitive_shared::lighting::LightMap;
use primitive_shared::types::{
    BlockId, Chunk, BLOCK_AIR, BLOCK_DIRT, BLOCK_GRASS, BLOCK_HOP, BLOCK_LEAVES, BLOCK_STONE, CHUNK_SIZE_X, CHUNK_SIZE_Z,
    CHUNK_VOLUME,
};
use primitive_shared::worldgen::WorldGen;

const SIZE: (u32, u32) = (960, 720);
/// The top of the turf.
const GROUND: usize = 3;

fn settings() -> ClientSettings {
    let mut settings = ClientSettings { fov_degrees: 95.0, anisotropy: 16, ..ClientSettings::default() };
    settings.sanitize();
    settings
}

/// A lawn three chunks by three, with `cells` set in the middle chunk.
fn lawn(cells: &[((usize, usize, usize), BlockId)]) -> Vec<Chunk> {
    let mut chunks = Vec::new();
    for cz in -1..=1 {
        for cx in -1..=1 {
            let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
            for z in 0..CHUNK_SIZE_Z {
                for x in 0..CHUNK_SIZE_X {
                    blocks[Chunk::index(x, 0, z)] = BLOCK_STONE;
                    blocks[Chunk::index(x, 1, z)] = BLOCK_DIRT;
                    blocks[Chunk::index(x, 2, z)] = BLOCK_DIRT;
                    blocks[Chunk::index(x, GROUND, z)] = BLOCK_GRASS;
                }
            }
            if (cx, cz) == (0, 0) {
                for &((x, y, z), block) in cells {
                    blocks[Chunk::index(x, y, z)] = block;
                }
            }
            chunks.push(Chunk { pos: ChunkPos::new(cx, cz), blocks });
        }
    }
    chunks
}

fn meshes(textures: &TextureManager, chunks: &[Chunk]) -> Vec<(ChunkPos, MeshBuffers)> {
    let generator = WorldGen::new(1337);
    let mut blocks = ChunkManager::new(8);
    for chunk in chunks {
        blocks.insert(Chunk { pos: chunk.pos, blocks: chunk.blocks.clone() });
    }
    let mut light = LightMap::new();
    for chunk in chunks {
        light.load_chunk(&blocks, chunk.pos);
    }
    let layers = textures.face_layers();
    chunks
        .iter()
        .map(|chunk| {
            let mut cache = Box::<Neighbourhood>::default();
            cache.fill(chunk.pos, &blocks, &light);
            let mut out = MeshBuffers::default();
            build_mesh(chunk.pos, &cache, &layers, &generator, &mut out);
            (chunk.pos, out)
        })
        .collect()
}

fn side_by_side(left: &image::RgbaImage, right: &image::RgbaImage) -> image::RgbaImage {
    let mut sheet = image::RgbaImage::new(left.width() + right.width() + 8, left.height().max(right.height()));
    image::imageops::overlay(&mut sheet, left, 0, 0);
    image::imageops::overlay(&mut sheet, right, i64::from(left.width()) + 8, 0);
    sheet
}

fn camera_at(eye: Vec3, at: Vec3, settings: &ClientSettings) -> Camera {
    let dir = (at - eye).normalize();
    let mut camera = Camera::new(eye.as_dvec3(), SIZE.0 as f32 / SIZE.1 as f32);
    camera.yaw = dir.z.atan2(dir.x);
    camera.pitch = dir.y.asin();
    camera.fov_y_radians = settings.fov_degrees.to_radians();
    camera
}

#[test]
#[ignore = "a tool: needs a GPU; photographs hop hanging under a bough, before and after"]
fn what_a_bine_of_hop_looks_like() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").expect("GPU_REPRO_DIR, an absolute directory");
    std::fs::create_dir_all(&out).expect("output directory");
    let settings = settings();
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let textures = TextureManager::load(device, queue, assets, settings.anisotropy).expect("textures load");
    let shader = include_str!("shader.wgsl").replace("\r\n", "\n");
    // A bough of leaves seven cells up, five long, and hop hanging four cells
    // from each of three of its leaves -- the edge of a wood, which is where
    // the generator hangs it (`flora`).
    let bough = GROUND + 6;
    let mut cells = Vec::new();
    for x in 6..=10 {
        for z in 7..=9 {
            cells.push(((x, bough, z), BLOCK_LEAVES));
        }
    }
    for x in [6, 8, 10] {
        for y in bough - 4..bough {
            cells.push(((x, y, 9), BLOCK_HOP));
        }
    }
    let scene = lawn(&cells);
    let bine = Vec3::new(8.5, (bough - 2) as f32, 9.5);
    for (name, eye) in [("bine_near", Vec3::new(8.5, GROUND as f32 + 2.62, 12.0)), ("bine_far", Vec3::new(9.5, GROUND as f32 + 2.62, 15.5))] {
        let camera = camera_at(eye, bine, &settings);
        let sky = Sky::new(0.42, 900.0);
        let mut shots = Vec::new();
        for before in [true, false] {
            crate::engine::plant_model::BINE_AS_BEFORE.with(|on| on.set(before));
            let meshes = meshes(&textures, &scene);
            shots.push(draw_scene(device, queue, &textures, &settings, &camera, &sky, &meshes, SIZE, &shader, None, None, false, settings.msaa));
        }
        crate::engine::plant_model::BINE_AS_BEFORE.with(|on| on.set(false));
        let path = format!("{out}/{name}.png");
        side_by_side(&shots[0], &shots[1]).save(&path).expect("write png");
        println!("wrote {path} (left: as it was, right: as it is)");
    }
}

#[test]
#[ignore = "a tool: needs a GPU; photographs earth and stone dug into, before and after"]
fn what_earth_dug_into_looks_like() {
    use primitive_shared::dig::{next_bite, Side};
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").expect("GPU_REPRO_DIR, an absolute directory");
    std::fs::create_dir_all(&out).expect("output directory");
    let settings = settings();
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let textures = TextureManager::load(device, queue, assets, settings.anisotropy).expect("textures load");
    let now = include_str!("shader.wgsl").replace("\r\n", "\n");
    // The shader as it was: the chip marks one more factor of the variation,
    // under the light's clamp.
    let after_clamp = "    if ((in.mottled & CHIPPED_BIT) != 0u) {\n        light = light * chip_shade(in.uv);\n    }";
    let clamp = "    light = clamp(light * ao_factor * variation";
    assert!(now.contains(after_clamp) && now.contains(clamp), "the shader's chip marks moved; patch the before again");
    let was = now.replace(after_clamp, "").replacen(
        clamp,
        &format!("    if ((in.mottled & CHIPPED_BIT) != 0u) {{\n        variation = variation * chip_shade(in.uv);\n    }}\n{clamp}"),
        1,
    );
    // A wall two high along x, facing +z (south, toward the eye): earth on
    // the left, stone on the right, each cell dug from its south face by one,
    // two and three slices, and one whole.
    let mut cells = Vec::new();
    for (column, material) in [(4usize, BLOCK_DIRT), (9, BLOCK_STONE)] {
        for (k, slices) in [0u8, 1, 2, 3].into_iter().enumerate() {
            let mut block = material;
            for _ in 0..slices {
                block = next_bite(block, Side::PosZ).unwrap_or(block);
            }
            for y in [GROUND + 1, GROUND + 2] {
                cells.push(((column + k, y, 8), block));
            }
        }
    }
    let scene = lawn(&cells);
    let eye = Vec3::new(8.5, GROUND as f32 + 2.62, 12.5);
    let camera = camera_at(eye, Vec3::new(8.5, GROUND as f32 + 2.0, 8.5), &settings);
    for (name, hour) in [("dug_noon", 0.5), ("dug_afternoon", 0.68)] {
        let sky = Sky::new(hour, 900.0);
        let mut shots = Vec::new();
        for before in [true, false] {
            crate::engine::mesh::SOFT_CHIPS_AS_BEFORE.with(|on| on.set(before));
            let meshes = meshes(&textures, &scene);
            let shader = if before { &was } else { &now };
            shots.push(draw_scene(device, queue, &textures, &settings, &camera, &sky, &meshes, SIZE, shader, None, None, false, settings.msaa));
        }
        crate::engine::mesh::SOFT_CHIPS_AS_BEFORE.with(|on| on.set(false));
        let path = format!("{out}/{name}.png");
        side_by_side(&shots[0], &shots[1]).save(&path).expect("write png");
        println!("wrote {path} (left: as it was, right: as it is)");
    }
}
