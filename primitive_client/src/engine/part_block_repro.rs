//! **Part blocks beside whole ones, snow that lies in layers, stones taken
//! off a meadow, and the water a swimmer is in**, photographed through the
//! real mesher and terrain shader before and after the round that answered:
//!
//! * "когда рядом с полным стоит срезанный по горизонтали, у него ломается
//!   текстура и он становится прозрачным с той стороны, где другой блок" --
//!   `parts`: blocks lowered from the top, bitten from a side and from below,
//!   with whole blocks set over and against them, as the mesher culled them
//!   (left, `mesh::PARTS_CULLED_AS_BEFORE`) and now;
//! * "сделай так, чтобы снег шёл, и добавь ему слои" -- `snow_layers`: the
//!   cover and the three layers a snowfall builds, on a field and beside
//!   whole blocks;
//! * "под камнями появляется трава, когда их ломаю" -- `stones_taken`: the
//!   cells a boulder and three pebbles lay in, taken off a meadow, the turf
//!   as it was left (left) and mown as it is now;
//! * "под водой рендер слишком синий, сделай реалистичнее" -- `underwater_*`:
//!   a clear lake and a peat pool at a few cells down, and the clear lake
//!   at twenty-five, in the murk as it was (left, `water::MURK_AS_BEFORE`)
//!   and now.
//!
//! ```text
//! GPU_REPRO_DIR=C:/abs/dir cargo test -p primitive_client --lib what_part_blocks_snow_and_water_look_like -- --ignored --nocapture
//! ```

use super::*;
use crate::engine::meadow::Density;
use crate::engine::mesh::{build_mesh, MeshBuffers, Neighbourhood};
use crate::engine::sky::Sky;
use crate::engine::water::WaterTint;
use crate::logic::chunk_manager::ChunkManager;
use crate::settings::ClientSettings;
use glam::Vec3;
use primitive_shared::dig::{self, next_bite, Side};
use primitive_shared::lighting::LightMap;
use primitive_shared::types::{self as t, BlockId, Chunk, BLOCK_AIR, CHUNK_VOLUME};
use primitive_shared::worldgen::WorldGen;

const SIZE: (u32, u32) = (960, 600);

fn out_dir() -> String {
    let dir = std::env::var("GPU_REPRO_DIR").expect("GPU_REPRO_DIR, an absolute directory for the pictures");
    std::fs::create_dir_all(&dir).expect("the picture directory");
    dir
}

/// Nine chunks of `top` over stone at `floor`, with `edit` done in world cells.
fn ground(top: BlockId, floor: usize, edit: impl Fn(&mut dyn FnMut(i32, i32, i32, BlockId))) -> Vec<Chunk> {
    let mut chunks = Vec::new();
    for cz in -1..=1 {
        for cx in -1..=1 {
            let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
            for z in 0..16 {
                for x in 0..16 {
                    for y in 0..floor {
                        blocks[Chunk::index(x, y, z)] = t::BLOCK_STONE;
                    }
                    blocks[Chunk::index(x, floor, z)] = top;
                }
            }
            chunks.push(Chunk { pos: ChunkPos::new(cx, cz), blocks });
        }
    }
    let mut set = |x: i32, y: i32, z: i32, id: BlockId| {
        let pos = ChunkPos::from_world(x, z);
        if let Some(chunk) = chunks.iter_mut().find(|c| c.pos == pos) {
            chunk.blocks[Chunk::index(x.rem_euclid(16) as usize, y as usize, z.rem_euclid(16) as usize)] = id;
        }
    };
    edit(&mut set);
    chunks
}

fn meshes(textures: &TextureManager, chunks: &[Chunk], density: Density) -> Vec<(ChunkPos, MeshBuffers)> {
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
            cache.grow_blades(density);
            let mut out = MeshBuffers::default();
            build_mesh(chunk.pos, &cache, &layers, &generator, &mut out);
            (chunk.pos, out)
        })
        .collect()
}

fn side_by_side(images: &[&image::RgbaImage]) -> image::RgbaImage {
    let width = images.iter().map(|i| i.width()).sum();
    let height = images.iter().map(|i| i.height()).max().unwrap_or(0);
    let mut sheet = image::RgbaImage::new(width, height);
    let mut x = 0i64;
    for image in images {
        image::imageops::overlay(&mut sheet, *image, x, 0);
        x += i64::from(image.width());
    }
    sheet
}

#[test]
#[ignore = "a tool: needs a GPU; photographs part blocks, snow layers, a mown meadow and two waters from inside"]
fn what_part_blocks_snow_and_water_look_like() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = out_dir();
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let textures = TextureManager::load(device, queue, assets, 16).expect("textures load");
    let shader = include_str!("shader.wgsl").replace("\r\n", "\n");
    let mut settings = ClientSettings { fov_degrees: 70.0, anisotropy: 16, ..ClientSettings::default() };
    settings.grass_reach = crate::engine::meadow::Reach::Middle;
    settings.sanitize();
    let draw = |meshes: &[(ChunkPos, MeshBuffers)], eye: Vec3, yaw: f32, pitch: f32, water: Option<WaterTint>| {
        let mut camera = Camera::new(eye.as_dvec3(), SIZE.0 as f32 / SIZE.1 as f32);
        camera.yaw = yaw.to_radians();
        camera.pitch = pitch.to_radians();
        camera.fov_y_radians = settings.fov_degrees.to_radians();
        let sky = Sky::new(0.42, 900.0);
        let mut picture = super::offscreen_repro::draw_scene_in_water(
            device,
            queue,
            &textures,
            &settings,
            &camera,
            &sky,
            meshes,
            SIZE,
            &shader,
            None,
            None,
            water.is_some(),
            4,
            water.unwrap_or(WaterTint::PLAIN),
        );
        for pixel in picture.pixels_mut() {
            pixel.0[3] = 255;
        }
        picture
    };
    let save = |image: &image::RgbaImage, name: &str| {
        let path = format!("{out}/{name}.png");
        image.save(&path).expect("write png");
        println!("[repro] {path}");
    };

    // **A slot over a dug floor**: stone lowered a half, a quarter and three
    // quarters, a roof of whole stone laid over each and a stone beside it;
    // and **a cut with a stone set against it**: stone bitten from +X a
    // quarter, a half and three quarters, a whole stone put back in the
    // hole. Both on a floor of earth, so a hole shows what is behind it.
    let parts = ground(t::BLOCK_DIRT, 3, |set| {
        let stone = t::BLOCK_STONE;
        for (i, quarters) in (1..dig::SLICES).enumerate() {
            let x = 3 + i as i32 * 3;
            set(x, 4, 6, dig::lowered(stone, quarters));
            for dx in -1..=1 {
                set(x + dx, 5, 6, stone);
            }
            set(x, 4, 5, stone);
            let mut cut = stone;
            for _ in 0..quarters {
                cut = next_bite(cut, Side::PosX).unwrap_or(cut);
            }
            set(x, 4, 11, cut);
            set(x + 1, 4, 11, stone);
            set(x, 4, 10, stone);
        }
    });
    for (name, eye, yaw, pitch) in [
        ("parts_slot", Vec3::new(6.5, 5.0, 9.6), -90.0, -6.0),
        ("parts_cut", Vec3::new(6.8, 7.4, 14.6), -90.0, -42.0),
        ("parts_cut_low", Vec3::new(6.8, 4.9, 14.6), -90.0, -8.0),
    ] {
        crate::engine::mesh::PARTS_CULLED_AS_BEFORE.with(|b| b.set(true));
        let before = draw(&meshes(&textures, &parts, Density::Off), eye, yaw, pitch, None);
        crate::engine::mesh::PARTS_CULLED_AS_BEFORE.with(|b| b.set(false));
        let after = draw(&meshes(&textures, &parts, Density::Off), eye, yaw, pitch, None);
        save(&side_by_side(&[&before, &after]), name);
    }

    // A field of turf under a snowfall: the cover, a quarter, a half and
    // three quarters, in bands, with a wall of stone and a stump in it.
    let snow = ground(t::BLOCK_GRASS, 3, |set| {
        for x in -8i32..24 {
            for z in -8i32..24 {
                let band = (x + 8).div_euclid(4).rem_euclid(4) as u8;
                let id = if band == 0 { t::BLOCK_SNOW_COVER } else { dig::lowered(t::BLOCK_SNOW, band) };
                set(x, 4, z, id);
            }
        }
        for z in 4..10 {
            set(9, 4, z, t::BLOCK_STONE);
            set(9, 5, z, t::BLOCK_STONE);
        }
        set(4, 4, 12, t::BLOCK_SNOW);
    });
    let snow_meshes = meshes(&textures, &snow, Density::Thick);
    save(&draw(&snow_meshes, Vec3::new(8.0, 7.5, 18.0), -90.0, -24.0, None), "snow_layers");
    save(&draw(&snow_meshes, Vec3::new(-6.0, 5.4, 14.5), 0.0, -12.0, None), "snow_layers_low");

    // A meadow with a boulder and three pebbles taken off it: the turf
    // under them as it was left, and mown.
    let taken = [(6, 8), (8, 9), (10, 7), (9, 11)];
    let meadow = |mown: bool| {
        ground(t::BLOCK_GRASS, 3, move |set| {
            for (x, z) in taken {
                let turf = if mown { primitive_shared::garden::mown(t::BLOCK_GRASS).unwrap() } else { t::BLOCK_GRASS };
                set(x, 3, z, turf);
            }
            set(12, 4, 8, t::BLOCK_GRANITE);
            set(5, 4, 11, t::BLOCK_PEBBLE);
        })
    };
    let eye = Vec3::new(8.5, 6.4, 15.0);
    let before = draw(&meshes(&textures, &meadow(false), Density::Thick), eye, -90.0, -30.0, None);
    let after = draw(&meshes(&textures, &meadow(true), Density::Thick), eye, -90.0, -30.0, None);
    save(&side_by_side(&[&before, &after]), "stones_taken");

    // A basin of water over sand, with stone pillars and a sandbank, at a
    // few cells deep and at thirty.
    for (name, depth, under, water) in [
        ("underwater_shallow_lake", 5usize, 2.0f32, WaterTint { chill: 0.4, silt: 0.5, depth: 5.0 }),
        ("underwater_shallow_peat", 5, 2.0, WaterTint { chill: 0.35, silt: 0.05, depth: 5.0 }),
        ("underwater_deep_lake", 30, 25.0, WaterTint { chill: 0.4, silt: 0.5, depth: 30.0 }),
    ] {
        let basin = ground(t::BLOCK_SAND, 3, |set| {
            for x in -16..32 {
                for z in -16..32 {
                    for y in 4..4 + depth as i32 {
                        set(x, y, z, t::BLOCK_WATER);
                    }
                }
            }
            for (px, pz, tall) in [(4, 2, 4), (12, 0, 7), (9, -6, 3), (2, -10, 9), (15, -12, 5)] {
                for y in 4..(4 + tall).min(4 + depth as i32 - 1) {
                    set(px, y, pz, t::BLOCK_STONE);
                }
            }
            for x in 5..11 {
                set(x, 4, -2, t::BLOCK_SAND);
                set(x, 4, -3, t::BLOCK_SAND);
            }
        });
        let basin_meshes = meshes(&textures, &basin, Density::Off);
        let eye = Vec3::new(8.5, 4.0 + depth as f32 - under, 9.5);
        let pitch = if depth > 10 { -28.0 } else { -12.0 };
        super::offscreen_repro::OFFSCREEN_OVERHEAD.with(|o| o.set(under));
        crate::engine::water::MURK_AS_BEFORE.with(|b| b.set(true));
        let before = draw(&basin_meshes, eye, -90.0, pitch, Some(water));
        crate::engine::water::MURK_AS_BEFORE.with(|b| b.set(false));
        let after = draw(&basin_meshes, eye, -90.0, pitch, Some(water));
        super::offscreen_repro::OFFSCREEN_OVERHEAD.with(|o| o.set(0.0));
        save(&side_by_side(&[&before, &after]), name);
    }
}
