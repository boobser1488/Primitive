//! **The shine, photographed** (`engine::shine`): a frozen pond, a wall of
//! copper plate and one of iron, two anvils and a polished floor, each seen
//! along it and from above, at noon and at sunset, with the row off and on
//! side by side in one picture -- through `draw_scene`, which draws the
//! shine where `render` does.
//!
//! ```text
//! GPU_REPRO_DIR=C:/abs/shots cargo test -p primitive_client --lib \
//!     what_the_block_shine_looks_like -- --ignored --nocapture
//! ```
//!
//! **The walls and the floor wear pictures no block wears**: the game has no
//! block of metal (the plates are what the models are cut from) and no
//! polished stone, so a brick wall is dressed in the copper plate and a
//! cobble one in the iron (`FaceLayers::wearing_for_test`), and the marble
//! floor is given a polished stone's material here alone -- what the
//! shine would make of one, for when one is added. Ice and the anvils are
//! the game's own. What the shine costs is `frame_bench`'s to say, over a
//! frozen lake the generator made (`FRAME_BENCH_AT`), with
//! `PRIMITIVE_OPT_BLOCK_SHINE=0` and `=1`.

use super::offscreen_repro::{draw_scene, OFFSCREEN_LIT, OFFSCREEN_REFLECTIONS};
use super::water_repro::settings;
use super::*;
use crate::engine::mesh::{build_mesh, MeshBuffers, Neighbourhood};
use crate::engine::shine::Material;
use crate::engine::sky::Sky;
use crate::logic::chunk_manager::ChunkManager;
use glam::Vec3;
use primitive_shared::lighting::LightMap;
use primitive_shared::types::{
    Chunk, ChunkPos, BLOCK_AIR, BLOCK_ANVIL, BLOCK_BRICKS, BLOCK_COBBLESTONE, BLOCK_GRASS, BLOCK_ICE, BLOCK_LOG,
    BLOCK_MARBLE, BLOCK_PLANKS, BLOCK_SANDSTONE_BRICKS, BLOCK_STONE, BLOCK_WATER, CHUNK_VOLUME,
};
use primitive_shared::worldgen::WorldGen;

/// Each picture of the pair; the sheet is two of them across.
const SIZE: (u32, u32) = (960, 540);

/// A polished stone, as the shine would have one: stone's F0, smooth,
/// faint. The tool's alone -- see the module note.
const POLISHED_STONE: Material = Material { f0: 0.04, roughness: 0.25, strength: 0.45, metal: false };

/// What stands where, in the 3 x 3 chunks from the origin. The ground's top
/// is y 20.
fn block_at(x: i32, y: i32, z: i32) -> primitive_shared::types::BlockId {
    let pond = (8..=30).contains(&x) && (20..=40).contains(&z);
    let floor = (36..=46).contains(&x) && (24..=40).contains(&z);
    match y {
        _ if y > 20 => {
            // Two pillars over the pond's far side and one over the floor's,
            // for the ice and the marble to show.
            let pillar = ((18..=20).contains(&x) && (14..=16).contains(&z)) || (x == 41 && z == 20);
            if pillar && y <= 28 {
                return if (x + z) % 2 == 0 { BLOCK_LOG } else { BLOCK_BRICKS };
            }
            // The red planks' hut beside the pond, with its door to the ice.
            if (6..=8).contains(&x) && (28..=32).contains(&z) && y <= 24 {
                return BLOCK_PLANKS;
            }
            // The copper wall, east of the pond, along z.
            if x == 34 && (6..=20).contains(&z) && y <= 25 {
                return BLOCK_SANDSTONE_BRICKS;
            }
            // The iron wall, north of the pond, along x.
            if z == 6 && (12..=26).contains(&x) && y <= 25 {
                return BLOCK_COBBLESTONE;
            }
            if y == 21 && z == 12 && (28..=29).contains(&x) {
                return BLOCK_ANVIL;
            }
            BLOCK_AIR
        }
        20 if pond => BLOCK_ICE,
        17..=19 if pond => BLOCK_WATER,
        20 if floor => BLOCK_MARBLE,
        20 => BLOCK_GRASS,
        _ => BLOCK_STONE,
    }
}

#[test]
#[ignore = "a tool: needs a GPU; photographs ice, metal and a polished floor with the shine off and on"]
fn what_the_block_shine_looks_like() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let mut settings = settings();
    // ULTRA's light, which is where the row is on.
    settings.lighting = crate::engine::lighting::Quality::High;
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let textures = TextureManager::load(device, queue, assets, settings.anisotropy).expect("textures load");
    let plate = |file: &str| {
        let index = crate::engine::texture::EXTRA_TEXTURES.iter().position(|f| *f == file).expect("a plate in the extras");
        textures.face_layers().extra(index)
    };
    let (copper, iron) = (plate("metal/copper_metal.png"), plate("metal/iron_metal.png"));
    let marble = textures.face_layers().layer_for_face(BLOCK_MARBLE, 0);
    let mut table = textures.shiny_layers().to_vec();
    table.push((marble, POLISHED_STONE));
    let shiny: Vec<u32> = table.iter().map(|(layer, _)| *layer).collect();
    let layers = textures
        .face_layers()
        .wearing_for_test(BLOCK_SANDSTONE_BRICKS, copper)
        .wearing_for_test(BLOCK_COBBLESTONE, iron)
        .shining_for_test(&shiny);
    println!("shiny layers: {table:?}");

    const SPAN: i32 = 3;
    let mut chunks = ChunkManager::new(SPAN + 2);
    for cz in 0..SPAN {
        for cx in 0..SPAN {
            let mut data = vec![BLOCK_AIR; CHUNK_VOLUME];
            for x in 0..16 {
                for z in 0..16 {
                    for y in 0..=30 {
                        data[Chunk::index(x, y, z)] = block_at(cx * 16 + x as i32, y as i32, cz * 16 + z as i32);
                    }
                }
            }
            chunks.insert(Chunk { pos: ChunkPos::new(cx, cz), blocks: data });
        }
    }
    let mut light = LightMap::new();
    for cz in 0..SPAN {
        for cx in 0..SPAN {
            light.load_chunk(&chunks, ChunkPos::new(cx, cz));
        }
    }
    let mut cache = Box::<Neighbourhood>::default();
    let generator = WorldGen::new(0);
    let meshes: Vec<(ChunkPos, MeshBuffers)> = (0..SPAN * SPAN)
        .map(|i| {
            let pos = ChunkPos::new(i % SPAN, i / SPAN);
            cache.fill(pos, &chunks, &light);
            let mut buffers = MeshBuffers::default();
            build_mesh(pos, &cache, &layers, &generator, &mut buffers);
            (pos, buffers)
        })
        .collect();
    println!("chunks marked to shine: {}", meshes.iter().filter(|(_, m)| m.shines).count());

    let lit = settings.lighting.specialise(include_str!("shader.wgsl")).into_owned();
    let step = crate::engine::water::Reflections::Screen;
    let off = crate::engine::opt::water_step(lit.as_str().into(), step).into_owned();
    let on = crate::engine::shine::specialise(off.as_str().into(), true, &table).into_owned();
    assert_eq!(crate::engine::shine::specialise(off.as_str().into(), false, &table), off.as_str(), "off is not the stock text");

    // (seat, eye, yaw, pitch): yaw 0 looks +x, -90 looks -z.
    let seats: [(&str, Vec3, f32, f32); 6] = [
        ("ice_along", Vec3::new(19.5, 22.62, 46.0), -90.0, -7.0),
        ("ice_from_above", Vec3::new(19.5, 31.0, 44.0), -90.0, -50.0),
        ("copper_wall_along", Vec3::new(31.5, 22.62, 25.0), -72.0, -2.0),
        ("iron_wall_along", Vec3::new(9.0, 22.62, 9.5), -14.0, -2.0),
        ("anvils", Vec3::new(25.0, 22.4, 14.5), -25.0, -22.0),
        ("polished_floor", Vec3::new(41.5, 22.62, 46.0), -90.0, -9.0),
    ];
    let wanted = std::env::var("SHINE_ONLY").ok();
    OFFSCREEN_LIT.with(|cell| cell.set(true));
    OFFSCREEN_REFLECTIONS.with(|cell| cell.set(Some(step)));
    for (hour, time) in [("noon", 0.46f32), ("sunset", 0.735)] {
        let sky = Sky::new(time, 900.0);
        for (seat, eye, yaw, pitch) in seats {
            if wanted.as_deref().is_some_and(|w| !w.split(',').any(|s| s == seat)) {
                continue;
            }
            let mut camera = Camera::new(eye.as_dvec3(), SIZE.0 as f32 / SIZE.1 as f32);
            camera.yaw = yaw.to_radians();
            camera.pitch = pitch.to_radians();
            camera.fov_y_radians = settings.fov_degrees.to_radians();
            let draw = |source: &str| {
                let mut png = draw_scene(device, queue, &textures, &settings, &camera, &sky, &meshes, SIZE, source, None, None, false, settings.msaa.max(1));
                for pixel in png.pixels_mut() {
                    pixel.0[3] = 255;
                }
                png
            };
            let (before, after) = (draw(&off), draw(&on));
            let changed = before.pixels().zip(after.pixels()).filter(|(a, b)| a != b).count();
            let mut sheet = image::RgbaImage::new(SIZE.0 * 2, SIZE.1);
            image::imageops::overlay(&mut sheet, &before, 0, 0);
            image::imageops::overlay(&mut sheet, &after, i64::from(SIZE.0), 0);
            let path = format!("{out}/shine_{seat}_{hour}.png");
            sheet.save(&path).expect("write png");
            println!("  {seat:>18} {hour:>6}: {changed} pixels moved by the shine -> {path} (left off, right on)");
        }
    }
    OFFSCREEN_REFLECTIONS.with(|cell| cell.set(None));
    OFFSCREEN_LIT.with(|cell| cell.set(false));
}
