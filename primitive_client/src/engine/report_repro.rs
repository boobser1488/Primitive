//! **A birch's trunk and the soils, from where a player stands**, through
//! the real terrain pipeline.
//!
//! ```text
//! GPU_REPRO_DIR=C:/absolute/dir REPORT_TAG=before|after \
//!     cargo test -p primitive_client --lib what_the_birch_and_the_soils_look_like -- --ignored --nocapture
//! ```
//!
//! Written for two lines of one report: "стык у берёзы" (a screenshot of a
//! birch's foot, a ring of brown between its two lowest pieces) and
//! "рендзина и другие почвы текстурированы горизонтальными слоями ... ряд
//! блоков даёт явный повтор". The birch is the generator's own, found in a
//! birch wood and looked at from two blocks off and a little above, as in
//! the screenshot, and one built by hand from the pieces the generator
//! uses; the soils are each a bank three high and six wide with its top
//! showing, lit at noon.
//!
//! The owner's lens and filtering: a field of view of a hundred and
//! anisotropy sixteen. Holes are drawn magenta (`draw_scene`'s backdrop),
//! so a gap in a surface cannot pass for a dark texture.
//!
//! **Give `GPU_REPRO_DIR` an absolute directory**: a test runs in the
//! crate's own directory, and a relative one lands there.

use super::*;
use crate::engine::mesh::{build_mesh, MeshBuffers, Neighbourhood};
use crate::engine::sky::Sky;
use crate::logic::chunk_manager::ChunkManager;
use crate::settings::ClientSettings;
use glam::Vec3;
use primitive_shared::lighting::LightMap;
use primitive_shared::types::{
    birch_branch, branch_width, is_birch_wood, BlockId, Chunk, ChunkPos, BLOCK_AIR, BLOCK_ANDOSOL, BLOCK_CHERNOZEM,
    BLOCK_DIRT, BLOCK_GLEY, BLOCK_GRASS, BLOCK_LATERITE, BLOCK_LOAM, BLOCK_LOESS, BLOCK_PODZOL, BLOCK_RENDZINA,
    BLOCK_SOLONCHAK, BLOCK_STONE, CHUNK_SIZE_X, CHUNK_SIZE_Y, CHUNK_SIZE_Z, CHUNK_VOLUME,
};
use primitive_shared::worldgen::{Biome, WorldGen};

const SIZE: (u32, u32) = (1280, 720);

fn settings() -> ClientSettings {
    let mut settings = ClientSettings { fov_degrees: 100.0, anisotropy: 16, msaa: 4, ..ClientSettings::default() };
    settings.sanitize();
    settings
}

fn mesh_all(textures: &TextureManager, generator: &WorldGen, chunks: &[Chunk]) -> Vec<(ChunkPos, MeshBuffers)> {
    let mut manager = ChunkManager::new(128);
    for chunk in chunks {
        manager.insert(Chunk { pos: chunk.pos, blocks: chunk.blocks.clone() });
    }
    let mut light = LightMap::new();
    for chunk in chunks {
        light.load_chunk(&manager, chunk.pos);
    }
    let layers = textures.face_layers();
    chunks
        .iter()
        .map(|chunk| {
            let mut cache = Box::<Neighbourhood>::default();
            cache.fill(chunk.pos, &manager, &light);
            let mut out = MeshBuffers::default();
            build_mesh(chunk.pos, &cache, &layers, generator, &mut out);
            (chunk.pos, out)
        })
        .collect()
}

/// Nine chunks round the world's zero, each cell what `at` says of it.
fn built(at: impl Fn(i32, i32, i32) -> BlockId) -> Vec<Chunk> {
    let mut chunks = Vec::new();
    for cz in -1..=1 {
        for cx in -1..=1 {
            let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
            for y in 0..24 {
                for z in 0..CHUNK_SIZE_Z {
                    for x in 0..CHUNK_SIZE_X {
                        blocks[Chunk::index(x, y, z)] = at(cx * 16 + x as i32, y as i32, cz * 16 + z as i32);
                    }
                }
            }
            chunks.push(Chunk { pos: ChunkPos::new(cx, cz), blocks });
        }
    }
    chunks
}

/// The camera at `eye`, turned to look at `target`.
fn looking(eye: Vec3, target: Vec3, settings: &ClientSettings) -> Camera {
    let mut camera = Camera::new(eye.as_dvec3(), SIZE.0 as f32 / SIZE.1 as f32);
    let d = (target - eye).normalize();
    camera.yaw = d.z.atan2(d.x);
    camera.pitch = d.y.asin();
    camera.fov_y_radians = settings.fov_degrees.to_radians();
    camera
}

/// The ground under the first birch foot in the middle chunk of a birch
/// wood, and that foot's column.
fn birch_foot(chunks: &[Chunk]) -> Option<(i32, i32, i32)> {
    let middle = &chunks[chunks.len() / 2];
    for z in 2..CHUNK_SIZE_Z - 2 {
        for x in 2..CHUNK_SIZE_X - 2 {
            for y in 1..CHUNK_SIZE_Y - 2 {
                let here = middle.blocks[Chunk::index(x, y, z)];
                let under = middle.blocks[Chunk::index(x, y - 1, z)];
                if is_birch_wood(here) && !is_birch_wood(under) && under != BLOCK_AIR && branch_width(here) == Some(12) {
                    return Some((middle.pos.x * 16 + x as i32, y as i32, middle.pos.z * 16 + z as i32));
                }
            }
        }
    }
    None
}

#[test]
#[ignore = "a tool: needs a GPU; photographs a birch's foot and the soils"]
fn what_the_birch_and_the_soils_look_like() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    let tag = std::env::var("REPORT_TAG").unwrap_or_else(|_| "now".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let settings = settings();
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let textures = TextureManager::load(device, queue, assets, settings.anisotropy).expect("textures load");
    let shader = include_str!("shader.wgsl").replace("\r\n", "\n");
    let generator = WorldGen::new(1337);
    let magenta = wgpu::Color { r: 1.0, g: 0.0, b: 1.0, a: 1.0 };
    let draw = |meshes: &[(ChunkPos, MeshBuffers)], camera: &Camera, backdrop: Option<wgpu::Color>| {
        super::offscreen_repro::draw_scene(
            device, queue, &textures, &settings, camera, &Sky::new(0.5, 900.0), meshes, SIZE, &shader, None, backdrop, false,
            settings.msaa,
        )
    };
    let save = |image: &image::RgbaImage, name: &str| {
        image.save(format!("{out}/{name}_{tag}.png")).expect("write png");
        println!("{name}_{tag}.png");
    };

    // The birch the generator grows, from four sides.
    let mut found = None;
    'search: for gz in (-2000..2000).step_by(96) {
        for gx in (-2000..2000).step_by(96) {
            if generator.biome_at(gx, gz) != Biome::BirchForest {
                continue;
            }
            let (cx, cz) = (gx.div_euclid(16), gz.div_euclid(16));
            let chunks: Vec<Chunk> = (-1..=1)
                .flat_map(|dz| (-1..=1).map(move |dx| ChunkPos::new(cx + dx, cz + dz)))
                .map(|pos| generator.generate_chunk(pos))
                .collect();
            if let Some(foot) = birch_foot(&chunks) {
                found = Some((chunks, foot));
                break 'search;
            }
        }
    }
    if let Some((chunks, (fx, fy, fz))) = found {
        let column: Vec<String> = (fy - 1..fy + 5)
            .map(|y| {
                let chunk = chunks.iter().find(|c| c.pos == ChunkPos::from_world(fx, fz)).expect("chunk");
                let id = chunk.blocks[Chunk::index(fx.rem_euclid(16) as usize, y as usize, fz.rem_euclid(16) as usize)];
                format!("{}:{:?}", primitive_shared::types::block_name(id), branch_width(id))
            })
            .collect();
        println!("birch foot at ({fx}, {fy}, {fz}): {column:?}");
        let meshes = mesh_all(&textures, &generator, &chunks);
        let target = Vec3::new(fx as f32 + 0.5, fy as f32 + 1.0, fz as f32 + 0.5);
        for (side, (dx, dz)) in [("south", (0.0, 1.0)), ("east", (1.0, 0.0)), ("north", (0.0, -1.0)), ("west", (-1.0, 0.0))] {
            let eye = target + Vec3::new(dx * 1.8, 1.1, dz * 1.8);
            save(&draw(&meshes, &looking(eye, target, &settings), None), &format!("birch_wood_{side}"));
        }
    } else {
        println!("no birch within two kilometres");
    }

    // A birch foot built by hand, on grass, from the widths the generator
    // gives a trunk (`birch_trunk_width`): twelve, twelve, ten, ten, eight.
    let trunk = [12u8, 12, 10, 10, 8, 8, 6];
    let chunks = built(|x, y, z| match y {
        0..=2 => BLOCK_STONE,
        3 => BLOCK_DIRT,
        4 => BLOCK_GRASS,
        _ if (x, z) == (0, 0) && ((y - 5) as usize) < trunk.len() => birch_branch(trunk[(y - 5) as usize]),
        _ => BLOCK_AIR,
    });
    let meshes = mesh_all(&textures, &generator, &chunks);
    let target = Vec3::new(0.5, 6.0, 0.5);
    for (side, (dx, dz)) in [("south", (0.0, 1.0)), ("east", (1.0, 0.0)), ("north", (0.0, -1.0)), ("west", (-1.0, 0.0))] {
        let eye = target + Vec3::new(dx * 1.8, 1.0, dz * 1.8);
        save(&draw(&meshes, &looking(eye, target, &settings), Some(magenta)), &format!("birch_built_{side}"));
    }

    // The soils, each a bank three high and six wide, side by side along x.
    let soils = [
        BLOCK_RENDZINA, BLOCK_PODZOL, BLOCK_LOAM, BLOCK_CHERNOZEM, BLOCK_LATERITE, BLOCK_GLEY, BLOCK_LOESS,
        BLOCK_ANDOSOL, BLOCK_SOLONCHAK,
    ];
    let chunks = built(|x, y, z| {
        if y <= 3 {
            return BLOCK_STONE;
        }
        let i = (x + 24).div_euclid(6);
        if (0..soils.len() as i32).contains(&i) && (-6..=0).contains(&z) && y <= 6 {
            return soils[i as usize];
        }
        BLOCK_AIR
    });
    let meshes = mesh_all(&textures, &generator, &chunks);
    for (name, eye, target) in [
        ("soils_bank", Vec3::new(-10.0, 7.5, 9.0), Vec3::new(-10.0, 5.0, 0.0)),
        ("soils_bank_right", Vec3::new(8.0, 7.5, 9.0), Vec3::new(8.0, 5.0, 0.0)),
        ("soils_top", Vec3::new(-6.0, 12.0, 6.0), Vec3::new(-6.0, 6.0, -3.0)),
    ] {
        save(&draw(&meshes, &looking(eye, target, &settings), None), name);
    }

    // A swamp the generator made, a snag in its pool, and a block of dirt
    // laid in the water beside the snag's foot: "вода над блоком становится
    // прозрачной".
    let mut swamp = None;
    'swamp: for gz in (-3000..3000).step_by(64) {
        for gx in (-3000..3000).step_by(64) {
            if generator.biome_at(gx, gz) != Biome::Swamp {
                continue;
            }
            let (cx, cz) = (gx.div_euclid(16), gz.div_euclid(16));
            let chunks: Vec<Chunk> = (-1..=1)
                .flat_map(|dz| (-1..=1).map(move |dx| ChunkPos::new(cx + dx, cz + dz)))
                .map(|pos| generator.generate_chunk(pos))
                .collect();
            let middle = &chunks[4];
            for z in 2..CHUNK_SIZE_Z - 2 {
                for x in 2..CHUNK_SIZE_X - 3 {
                    for y in 2..CHUNK_SIZE_Y - 2 {
                        let here = middle.blocks[Chunk::index(x, y, z)];
                        let beside = middle.blocks[Chunk::index(x + 1, y, z)];
                        let under = middle.blocks[Chunk::index(x, y - 1, z)];
                        if primitive_shared::types::block_kind(here) == primitive_shared::types::BLOCK_DROWNED_BOUGH
                            && !primitive_shared::types::is_liquid(under)
                            && beside == primitive_shared::types::BLOCK_WATER
                        {
                            swamp = Some((chunks.clone(), (x, y, z)));
                            break 'swamp;
                        }
                    }
                }
            }
        }
    }
    if let Some((chunks, (x, y, z))) = swamp {
        let middle = chunks[4].pos;
        let column: Vec<String> = (y - 1..y + 4)
            .map(|yy| primitive_shared::types::block_name(chunks[4].blocks[Chunk::index(x + 1, yy, z)]).to_string())
            .collect();
        println!("swamp snag foot at chunk {middle:?} cell ({x}, {y}, {z}); the column beside it: {column:?}");
        let (wx, wz) = (middle.x * 16 + x as i32 + 1, middle.z * 16 + z as i32);
        let target = Vec3::new(wx as f32 + 0.5, y as f32 + 0.5, wz as f32 + 0.5);
        let eye = target + Vec3::new(0.3, 2.6, 2.4);
        let before = mesh_all(&textures, &generator, &chunks);
        save(&draw(&before, &looking(eye, target, &settings), Some(magenta)), "swamp_snag");
        let mut laid = chunks.clone();
        laid[4].blocks[Chunk::index(x + 1, y, z)] = BLOCK_DIRT;
        let after = mesh_all(&textures, &generator, &laid);
        save(&draw(&after, &looking(eye, target, &settings), Some(magenta)), "swamp_snag_dirt_laid");
    } else {
        println!("no snag in a swamp within three kilometres");
    }
    println!("pictures in {out}");
}
