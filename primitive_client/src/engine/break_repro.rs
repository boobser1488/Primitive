//! **A lawn dug into, a fern in a gale, a prickly pear tree, and a planet's
//! plains and borders**, photographed through the real mesher and terrain
//! shader for the round that answered:
//!
//! * "когда ломаю что-то, трава появляется в виде бестелесной текстуры" --
//!   `dig_steppe*`: dry turf with quarters dug off its sides, the blades as
//!   they stood over the hole (left, `meadow::BITES_AS_BEFORE`) and now;
//! * "у папоротника не анимируется верхняя часть" -- `fern_gale`: ferns and
//!   bracken in a gale, standing still as they were (left) and bending (right);
//! * the prickly pear -- `opuntia`: a grown tree and an old giant, and the
//!   tower of cuttings a hand could stack before (`opuntia::refuses_planting_on`);
//! * "на равнинах слишком много камней", "переход между биомами слишком
//!   резкий" -- `planet_*`: the Earth-sized planet of seed 1337 from the air.
//!
//! ```text
//! GPU_REPRO_DIR=C:/abs/dir cargo test -p primitive_client --lib what_this_round_looks_like -- --ignored --nocapture
//! GPU_REPRO_DIR=C:/abs/dir GEN_TAG=before PRIMITIVE_PLANET_STONES=0 PRIMITIVE_BIOME_BLEND=0 \
//!     cargo test -p primitive_client --lib what_a_planets_plains_look_like -- --ignored --nocapture
//! GPU_REPRO_DIR=C:/abs/dir GEN_TAG=after \
//!     cargo test -p primitive_client --lib what_a_planets_plains_look_like -- --ignored --nocapture
//! ```
//!
//! **The "before" is this binary**: the blades through
//! `meadow::BITES_AS_BEFORE`, the ferns through `mesh::FERNS_STIFF`,
//! the planet through the two switches its generator reads once a process.

use super::view_distance_repro::{in_parallel, mesh_world, World};
use super::*;
use crate::engine::meadow::Density;
use crate::engine::mesh::{build_mesh, MeshBuffers, Neighbourhood};
use crate::engine::sky::Sky;
use crate::logic::chunk_manager::ChunkManager;
use crate::settings::ClientSettings;
use glam::Vec3;
use primitive_shared::lighting::LightMap;
use primitive_shared::types::{self as t, BlockId, Chunk, BLOCK_AIR, CHUNK_SIZE_Y, CHUNK_VOLUME};
use primitive_shared::worldgen::{PlanetSize, Preset, Scale, WorldGen, Zone};

const SIZE: (u32, u32) = (1280, 720);

fn out_dir() -> String {
    let dir = std::env::var("GPU_REPRO_DIR").expect("GPU_REPRO_DIR, an absolute directory for the pictures");
    std::fs::create_dir_all(&dir).expect("the picture directory");
    dir
}

fn settings(density: Density) -> ClientSettings {
    let mut settings = ClientSettings { fov_degrees: 75.0, anisotropy: 16, ..ClientSettings::default() };
    settings.grass_reach = crate::engine::meadow::Reach::as_drawn_before(density);
    settings.sanitize();
    settings
}

/// Nine chunks of flat ground, `top` over dirt over stone, with `edit` done
/// to the middle one's neighbourhood in world cells.
fn flat(top: BlockId, edit: impl Fn(&mut dyn FnMut(i32, i32, i32, BlockId))) -> Vec<Chunk> {
    let mut chunks = Vec::new();
    for cz in -1..=1 {
        for cx in -1..=1 {
            let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
            for z in 0..16 {
                for x in 0..16 {
                    blocks[Chunk::index(x, 0, z)] = t::BLOCK_STONE;
                    blocks[Chunk::index(x, 1, z)] = t::BLOCK_DIRT;
                    blocks[Chunk::index(x, 2, z)] = t::BLOCK_DIRT;
                    blocks[Chunk::index(x, 3, z)] = top;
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

fn gale() -> crate::engine::sway::Breeze {
    crate::engine::sway::Breeze::at(
        primitive_shared::raft::Wind { toward: 0.0, strength: 1.0 },
        crate::engine::sway::Sway::Full,
        [0.0; 3],
        3.0,
    )
}

#[test]
#[ignore = "a tool: needs a GPU; photographs dug dry turf, ferns in a gale and a prickly pear tree"]
fn what_this_round_looks_like() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = out_dir();
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let textures = TextureManager::load(device, queue, assets, 16).expect("textures load");
    let shader = include_str!("shader.wgsl").replace("\r\n", "\n");
    let draw = |meshes: &[(ChunkPos, MeshBuffers)], eye: Vec3, yaw: f32, pitch: f32, density: Density| {
        let settings = settings(density);
        let mut camera = Camera::new(eye.as_dvec3(), SIZE.0 as f32 / SIZE.1 as f32);
        camera.yaw = yaw.to_radians();
        camera.pitch = pitch.to_radians();
        camera.fov_y_radians = settings.fov_degrees.to_radians();
        let sky = Sky::new(0.42, 900.0);
        super::offscreen_repro::draw_scene(device, queue, &textures, &settings, &camera, &sky, meshes, SIZE, &shader, None, None, false, 4)
    };
    let save = |image: &image::RgbaImage, name: &str| {
        let path = format!("{out}/{name}.png");
        image.save(&path).expect("write png");
        println!("[repro] {path}");
    };

    // Dry turf dug into from the side, a quarter, a half and three quarters
    // at a time, in a row and across a chunk's seam -- what a spade leaves
    // between two swings -- with the blades laid as they were (left) and as
    // they are (right).
    let dug = flat(t::BLOCK_DRY_TURF, |set| {
        use primitive_shared::dig::{next_bite, Side};
        for (k, (x, z)) in [(6, 8), (8, 8), (10, 8), (-1, 6), (0, 6), (7, 11), (9, 11)].into_iter().enumerate() {
            let side = [Side::PosX, Side::NegZ, Side::PosZ, Side::NegX][k % 4];
            let mut block = t::BLOCK_DRY_TURF;
            for _ in 0..=(k % 3) {
                block = next_bite(block, side).unwrap_or(block);
            }
            set(x, 3, z, block);
        }
    });
    for (name, eye, yaw, pitch) in
        [("dig_steppe", Vec3::new(8.0, 6.8, 13.5), -90.0, -42.0), ("dig_steppe_seam", Vec3::new(0.5, 5.6, 9.0), -90.0, -35.0)]
    {
        crate::engine::meadow::BITES_AS_BEFORE.with(|b| b.set(true));
        let before = draw(&meshes(&textures, &dug, Density::Thick), eye, yaw, pitch, Density::Thick);
        crate::engine::meadow::BITES_AS_BEFORE.with(|b| b.set(false));
        let after = draw(&meshes(&textures, &dug, Density::Thick), eye, yaw, pitch, Density::Thick);
        save(&side_by_side(&[&before, &after]), name);
    }

    // Ferns and bracken in a gale: stiff as they were, and bending.
    let ferns = flat(t::BLOCK_GRASS, |set| {
        for i in 0..6 {
            set(2 + i * 2, 4, 8, t::BLOCK_FERN);
            set(3 + i * 2, 4, 11, t::BLOCK_BRACKEN);
            set(3 + i * 2, 5, 11, t::BLOCK_BRACKEN | t::PLANT_TOP);
        }
    });
    let eye = Vec3::new(7.5, 5.6, 14.0);
    let fern_meshes = meshes(&textures, &ferns, Density::Off);
    crate::engine::mesh::FERNS_STIFF.with(|s| s.set(true));
    let stiff_meshes = meshes(&textures, &ferns, Density::Off);
    crate::engine::mesh::FERNS_STIFF.with(|s| s.set(false));
    let still = draw(&fern_meshes, eye, -90.0, -16.0, Density::Off);
    super::offscreen_repro::OFFSCREEN_BREEZE.with(|b| b.set(Some(gale())));
    let before = draw(&stiff_meshes, eye, -90.0, -16.0, Density::Off);
    let after = draw(&fern_meshes, eye, -90.0, -16.0, Density::Off);
    super::offscreen_repro::OFFSCREEN_BREEZE.with(|b| b.set(None));
    save(&side_by_side(&[&still, &before, &after]), "fern_gale");

    // A prickly pear tree and an old giant on the sand, and the tower of
    // cuttings a hand could stack before it was refused.
    let pears = flat(t::BLOCK_SAND, |set| {
        for (root, stage) in [((4, 8), 3u8), ((13, 6), primitive_shared::opuntia::GIANT)] {
            for ((dx, dy, dz), id) in primitive_shared::opuntia::tree_cells(stage, 0, |_, _| 0).unwrap() {
                set(root.0 + dx, 3 + dy, root.1 + dz, id);
            }
        }
        for dy in 1..=4 {
            set(9, 3 + dy, 13, primitive_shared::opuntia::CUTTING);
        }
    });
    let pear_meshes = meshes(&textures, &pears, Density::Off);
    save(&draw(&pear_meshes, Vec3::new(8.5, 6.5, 22.0), -90.0, -6.0, Density::Off), "opuntia");
    save(&draw(&pear_meshes, Vec3::new(4.5, 5.2, 11.0), -90.0, 32.0, Density::Off), "opuntia_under_the_crown");
}

/// The disc round `centre`, generated and lit.
fn stream(generator: WorldGen, centre: ChunkPos, radius: i32) -> World {
    let mut positions = Vec::new();
    for dz in -radius..=radius {
        for dx in -radius..=radius {
            if dx * dx + dz * dz <= radius * radius {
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

#[test]
#[ignore = "a tool: needs a GPU; photographs a planet's plains and a border between two countries from the air"]
fn what_a_planets_plains_look_like() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = out_dir();
    let tag = std::env::var("GEN_TAG").unwrap_or_else(|_| "now".to_string());
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let textures = TextureManager::load(device, queue, assets, 16).expect("textures load");
    let shader = include_str!("shader.wgsl").replace("\r\n", "\n");
    let generator = WorldGen::laid_new(1337, Preset::Normal, Zone::default(), Scale::Planet, PlanetSize::Earth, None);
    let (sx, sz) = generator.spawn_column();
    // The border between the meadow round the spawn and the birch wood east
    // of it, pinned rather than searched for: the blend moves the border a
    // few blocks, and a search would photograph two different places. Printed
    // by the first run of this (spawn 504,504; the wood begins at 552).
    let border = sx + 48;
    println!("spawn {sx},{sz}; border at {border},{sz}: {:?} into {:?}", generator.biome_at(border, sz), generator.biome_at(border + 8, sz));
    let mut settings = settings(Density::Off);
    settings.render_distance_chunks = 8;
    for (name, (x, z)) in [("planet_plains", (sx, sz)), ("planet_border", (border, sz))] {
        let world = stream(generator.clone(), ChunkPos::from_world(x, z), 7);
        let layers = textures.face_layers();
        let meshed = mesh_world(&world, &layers, &settings, ChunkPos::from_world(x, z), false);
        let ground = (1..CHUNK_SIZE_Y as i32).rev().find(|&y| world.chunks.block_at(x, y, z).is_some_and(t::is_collidable)).unwrap_or(70);
        let eye = glam::DVec3::new(f64::from(x) - 40.0, f64::from(ground) + 46.0, f64::from(z) + 0.5);
        let mut camera = Camera::new(eye, SIZE.0 as f32 / SIZE.1 as f32);
        camera.yaw = 0.0;
        camera.pitch = (-32.0f32).to_radians();
        camera.fov_y_radians = settings.fov_degrees.to_radians();
        let mut picture = super::offscreen_repro::draw_scene(
            device,
            queue,
            &textures,
            &settings,
            &camera,
            &Sky::new(0.38, 900.0),
            &meshed.meshes,
            SIZE,
            &shader,
            Some(ChunkManager::reach_blocks(settings.render_distance_chunks)),
            None,
            false,
            4,
        );
        for pixel in picture.pixels_mut() {
            pixel.0[3] = 255;
        }
        let path = format!("{out}/{name}_{tag}.png");
        picture.save(&path).expect("write png");
        println!("[repro] {path}");
    }
}
