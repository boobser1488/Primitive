//! Every animal from the same angles, and the lean into a turn, through the
//! real shader.
//!
//! ```text
//! GPU_REPRO_DIR=C:/abs/shots/animals ANIMAL_TAG=before cargo test -p primitive_client --lib \
//!     animal_repro -- --ignored --nocapture
//! ```
//!
//! Written for "животные слишком сильно наклоняются при повороте", "у овцы
//! какая-то чёрная хрень на ногах" and "переделай модели животных": three
//! complaints that can only be argued over with pictures taken the same way
//! before and after. Every picture is named `<tag>_<species>_<view>.png`, so
//! two runs with two tags lay side by side file for file.
//!
//! On a patch of the real turf, meshed by the real mesher, through
//! `fs_cutout` -- the entry point the game draws animals with -- at the
//! reporting player's lens (95 degrees) and filtering (anisotropy 16).
//!
//! **Give `GPU_REPRO_DIR` an absolute directory**: a test runs in the
//! crate's own directory.

use super::offscreen_repro::draw_terrain_as;
use super::*;
use crate::logic::animal_model::{build, Motion};
use crate::logic::chunk_manager::ChunkManager;
use glam::Vec3;
use primitive_shared::animals::Species;
use primitive_shared::lighting::LightMap;
use primitive_shared::types::{
    Chunk, ChunkPos, BLOCK_AIR, BLOCK_GRASS, BLOCK_STONE, CHUNK_SIZE_X, CHUNK_SIZE_Z, CHUNK_VOLUME,
};

const SKY: wgpu::Color = wgpu::Color { r: 0.62, g: 0.72, b: 0.86, a: 1.0 };

/// One patch of turf, meshed once, so every picture stands on the same
/// ground and two pictures differ only by the animal in them.
fn turf(textures: &TextureManager) -> (Vec<crate::engine::mesh::Vertex>, Vec<u32>) {
    let pos = ChunkPos::new(0, 0);
    let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
    for z in 0..CHUNK_SIZE_Z {
        for x in 0..CHUNK_SIZE_X {
            blocks[Chunk::index(x, 0, z)] = BLOCK_STONE;
            blocks[Chunk::index(x, 1, z)] = BLOCK_GRASS;
        }
    }
    let mut chunks = ChunkManager::new(4);
    chunks.insert(Chunk { pos, blocks });
    let mut light = LightMap::new();
    light.load_chunk(&chunks, pos);
    let mut cache = crate::engine::mesh::Neighbourhood::default();
    cache.fill(pos, &chunks, &light);
    let mut mesh = crate::engine::mesh::MeshBuffers::default();
    crate::engine::mesh::build_mesh(
        pos,
        &cache,
        &textures.face_layers(),
        &primitive_shared::worldgen::WorldGen::new(0),
        &mut mesh,
    );
    (mesh.vertices.clone(), mesh.indices[..mesh.sprite_end as usize].to_vec())
}

/// The turf with one animal on it, facing +X, its centre where the server
/// would put it: feet on the grass plus half its height.
fn scene(
    ground: &(Vec<crate::engine::mesh::Vertex>, Vec<u32>),
    textures: &TextureManager,
    species: Species,
    motion: Motion,
) -> (Vec<crate::engine::mesh::Vertex>, Vec<u32>, Vec3) {
    let centre = Vec3::new(8.5, 2.0 + species.height() * 0.5, 8.5);
    let (mut vertices, mut indices) = ground.clone();
    let (mut v, mut idx) = (Vec::new(), Vec::new());
    build(species, centre, 0.0, motion, &textures.face_layers(), (15, 0), &mut v, &mut idx);
    let base = vertices.len() as u32;
    vertices.extend(v);
    indices.extend(idx.iter().map(|i| i + base));
    (vertices, indices, centre)
}

fn setup() -> Option<(&'static (wgpu::Device, wgpu::Queue), String, String, TextureManager)> {
    let Some(gpu) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return None;
    };
    let Ok(dir) = std::env::var("GPU_REPRO_DIR") else {
        println!("set GPU_REPRO_DIR to keep the pictures");
        return None;
    };
    let _ = std::fs::create_dir_all(&dir);
    let tag = std::env::var("ANIMAL_TAG").unwrap_or_else(|_| "now".to_string());
    // **The models and the pictures are read from a folder at run time**, as
    // the game reads them (`models::load`): a model or a sheet edited between
    // two runs is photographed without a rebuild, and `ANIMAL_ASSETS` naming
    // a copy of the old folder photographs the "before" from the same binary.
    let assets = std::env::var("ANIMAL_ASSETS")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|_| std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets")));
    crate::logic::models::load(&assets);
    let textures = TextureManager::load(&gpu.0, &gpu.1, &assets, 16).expect("textures load");
    Some((gpu, dir, tag, textures))
}

/// **Every animal from the same three places**: a quarter in front at a
/// standing player's eye, side on a quarter of a stride into a walk, and low
/// at its legs -- where the sheep's "black stuff" was. Framed off the
/// animal's own size, so a hare and a horse both fill the picture.
#[test]
#[ignore = "a tool: needs a GPU; writes every animal from three angles to GPU_REPRO_DIR"]
fn what_every_animal_looks_like() {
    let Some(((device, queue), dir, tag, textures)) = setup() else {
        return;
    };
    let ground = turf(&textures);
    let quarter_stride = std::f32::consts::FRAC_PI_4 / 2.0;
    for &species in Species::ALL {
        let reach = species.length().max(species.height()).max(0.5);
        let walking = Motion { speed: species.walk_speed(), walked: quarter_stride, ..Default::default() };
        let views: [(&str, Motion, Vec3, Vec3); 3] = [
            // In front and to its left, a little above its back: the angle
            // a player walking up to it sees first.
            ("quarter", Motion::default(), Vec3::new(reach * 1.3, reach * 0.55, -reach * 1.0), Vec3::new(0.0, -reach * 0.05, 0.0)),
            ("side", walking, Vec3::new(0.0, reach * 0.2, -reach * 1.5), Vec3::new(0.0, -reach * 0.05, 0.0)),
            ("legs", Motion::default(), Vec3::new(reach * 0.5, -species.height() * 0.25, -reach * 0.9), Vec3::new(0.0, -species.height() * 0.3, 0.0)),
        ];
        for (view, motion, eye, look) in views {
            let (vertices, indices, centre) = scene(&ground, &textures, species, motion);
            let picture = draw_terrain_as(
                device, queue, &textures, &vertices, &indices, &[], &[],
                centre + eye, centre + look, SKY, "fs_cutout", 1,
            );
            let _ = picture.save(format!("{dir}/{tag}_{}_{view}.png", species.name()));
        }
    }
    println!("animal pictures in {dir}");
}

/// **The lean into a turn, head on**, at the server's own turn rate
/// (`animals::TURN_RATE`, 3.5 radians a second): a sheep walking, a deer
/// and a horse at a canter, and a horse at a full gallop. Head on because a
/// bank is a roll about the animal's length -- from beside it is a handful
/// of pixels, from in front it is the whole picture. Each turning picture
/// has a straight-running twin, so what the lean added is the difference.
#[test]
#[ignore = "a tool: needs a GPU; writes animals turning, head on, to GPU_REPRO_DIR"]
fn how_far_an_animal_leans_into_a_turn() {
    let Some(((device, queue), dir, tag, textures)) = setup() else {
        return;
    };
    let ground = turf(&textures);
    let canter = |species: Species| (species.walk_speed() + species.run_speed()) * 0.5;
    let cases = [
        ("sheep_walking", Species::Sheep, Species::Sheep.walk_speed()),
        ("deer_canter", Species::Deer, canter(Species::Deer)),
        ("horse_canter", Species::Horse, canter(Species::Horse)),
        ("horse_gallop", Species::Horse, Species::Horse.run_speed()),
    ];
    for (name, species, speed) in cases {
        for (turn_name, turning) in [("straight", 0.0), ("turning", 3.5)] {
            let motion = Motion { speed, walked: 0.4, turning, ..Default::default() };
            let (vertices, indices, centre) = scene(&ground, &textures, species, motion);
            let reach = species.length().max(species.height());
            // In front of its nose (it faces +X), at its own middle height.
            let eye = centre + Vec3::new(reach * 1.6, reach * 0.05, 0.0);
            let picture = draw_terrain_as(
                device, queue, &textures, &vertices, &indices, &[], &[],
                eye, centre, SKY, "fs_cutout", 1,
            );
            let _ = picture.save(format!("{dir}/{tag}_lean_{name}_{turn_name}.png"));
        }
    }
    println!("lean pictures in {dir}");
}
