//! **Every lode in every rock it lies in, and the signs over a lode on a
//! planet**, photographed through the real terrain shader.
//!
//! ```text
//! GPU_REPRO_DIR=C:/absolute/dir cargo test -p primitive_client --lib \
//!     what_a_prospector_sees -- --ignored --nocapture
//! ```
//!
//! Written for "замени текстуры руд и адаптируй их к генерации, добавь
//! разные рудные породы, кусочки руд на земле". The pictures:
//!
//! * `wall` / `wall_close_left` / `wall_close_right` -- a built wall: one
//!   column of two-by-two squares per rock family (stone, granite,
//!   limestone, sandstone, shale, andesite, left to right), one row per ore
//!   (coal, copper, tin, iron, bottom up). Each square is its rock with the
//!   lode in its lower left -- or plain rock, where `lode::fits` says that
//!   rock never holds that ore.
//! * `gossan` -- a gossan on a generated planet's hill, from a few blocks off.
//! * `float` -- a piece of float lying over a lode on a planet.
//! * `placer` -- float on a riverbank: malachite below copper hills, or
//!   stream tin in tin country.
//!
//! **Give `GPU_REPRO_DIR` an absolute directory**: a test runs in the crate's
//! own directory, and a relative one lands there.

use super::*;
use crate::engine::mesh::{build_mesh, MeshBuffers, Neighbourhood};
use crate::engine::sky::Sky;
use crate::engine::texture::FaceLayers;
use crate::logic::chunk_manager::ChunkManager;
use crate::settings::ClientSettings;
use glam::Vec3;
use primitive_shared::lighting::LightMap;
use primitive_shared::lode::{lode_in, Host, ORES};
use primitive_shared::types::{
    block_kind, is_liquid, BlockId, Chunk, BLOCK_AIR, BLOCK_ANDESITE, BLOCK_GOSSAN, BLOCK_GRANITE, BLOCK_LIMESTONE,
    BLOCK_MALACHITE, BLOCK_SANDSTONE, BLOCK_SHALE, BLOCK_STONE, BLOCK_STREAM_TIN, CHUNK_SIZE_X, CHUNK_SIZE_Y,
    CHUNK_SIZE_Z, CHUNK_VOLUME,
};
use primitive_shared::worldgen::{PlanetSize, Preset, Scale, WorldGen, Zone};

const SIZE: (u32, u32) = (1280, 720);

/// The rock each family is shown in, in `Host::ALL` order.
const ROCKS: [BlockId; 6] = [BLOCK_STONE, BLOCK_GRANITE, BLOCK_LIMESTONE, BLOCK_SANDSTONE, BLOCK_SHALE, BLOCK_ANDESITE];

/// The wall stands in the plane z = `WALL_Z`, its face to the south.
const WALL_Z: usize = 6;

fn wall() -> Vec<Chunk> {
    let mut chunks = Vec::new();
    for cz in -1..=1 {
        for cx in -1..=1 {
            let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
            for z in 0..CHUNK_SIZE_Z {
                for x in 0..CHUNK_SIZE_X {
                    for y in 0..3 {
                        blocks[Chunk::index(x, y, z)] = BLOCK_STONE;
                    }
                }
            }
            if (cx, cz) == (0, 0) {
                assert_eq!(ROCKS.len(), Host::ALL.len());
                for (i, &rock) in ROCKS.iter().enumerate() {
                    for (j, &ore) in ORES.iter().enumerate() {
                        for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                            let (x, y) = (2 + 2 * i + dx, 3 + 2 * j + dy);
                            let id = if (dx, dy) == (0, 0) { lode_in(ore, rock).unwrap_or(rock) } else { rock };
                            blocks[Chunk::index(x, y, WALL_Z)] = id;
                        }
                    }
                }
            }
            chunks.push(Chunk { pos: ChunkPos::new(cx, cz), blocks });
        }
    }
    chunks
}

fn meshes(chunks: &[Chunk], layers: &FaceLayers, generator: &WorldGen) -> Vec<(ChunkPos, MeshBuffers)> {
    let mut manager = ChunkManager::new(128);
    for chunk in chunks {
        manager.insert(Chunk { pos: chunk.pos, blocks: chunk.blocks.clone() });
    }
    let mut light = LightMap::new();
    for chunk in chunks {
        light.load_chunk(&manager, chunk.pos);
    }
    chunks
        .iter()
        .map(|chunk| {
            let mut cache = Box::<Neighbourhood>::default();
            cache.fill(chunk.pos, &manager, &light);
            cache.lay_stones(crate::engine::lod::StoneDetail::Full);
            let mut out = MeshBuffers::default();
            build_mesh(chunk.pos, &cache, layers, generator, &mut out);
            (chunk.pos, out)
        })
        .collect()
}

/// What a scene of the planet is looking for.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Find {
    /// A gossan with sky over it.
    Gossan,
    /// Float with a lode under it.
    Float,
    /// Float with water within three columns.
    Placer,
}

/// The top cell of a column that is not air: (y, id).
fn top(chunk: &Chunk, x: usize, z: usize) -> Option<(usize, BlockId)> {
    (1..CHUNK_SIZE_Y).rev().map(|y| (y, chunk.get(x, y, z))).find(|&(_, id)| id != BLOCK_AIR)
}

fn finds_in(chunk: &Chunk) -> Vec<(Find, usize, usize, usize)> {
    let mut found = Vec::new();
    for z in 3..CHUNK_SIZE_Z - 3 {
        for x in 3..CHUNK_SIZE_X - 3 {
            let Some((y, id)) = top(chunk, x, z) else { continue };
            match block_kind(id) {
                BLOCK_GOSSAN => found.push((Find::Gossan, x, y, z)),
                BLOCK_MALACHITE | BLOCK_STREAM_TIN => {
                    let water = (-3i32..=3).any(|dz| {
                        (-3i32..=3).any(|dx| {
                            let (xx, zz) = ((x as i32 + dx) as usize, (z as i32 + dz) as usize);
                            top(chunk, xx, zz).is_some_and(|(_, b)| is_liquid(b))
                        })
                    });
                    let lode = (1..=16).any(|down| y > down && primitive_shared::lode::shows_at_surface(chunk.get(x, y - down, z)));
                    if water {
                        found.push((Find::Placer, x, y, z));
                    } else if lode {
                        found.push((Find::Float, x, y, z));
                    }
                }
                _ => {}
            }
        }
    }
    found
}

/// An eye a few blocks off `target`, in open air, and the yaw and pitch that
/// look at it.
fn eye_on(chunks: &[Chunk], target: Vec3, back: f32, up: f32) -> (Vec3, f32, f32) {
    let solid = |p: Vec3| {
        let (cx, cz) = ((p.x / 16.0).floor() as i32, (p.z / 16.0).floor() as i32);
        chunks.iter().find(|c| c.pos == ChunkPos::new(cx, cz)).is_none_or(|c| {
            let (x, z) = ((p.x - cx as f32 * 16.0) as usize, (p.z - cz as f32 * 16.0) as usize);
            let y = p.y.max(0.0) as usize;
            y >= CHUNK_SIZE_Y || c.get(x, y, z) != BLOCK_AIR
        })
    };
    let mut best = None;
    for step in 0..8 {
        let a = step as f32 * std::f32::consts::FRAC_PI_4;
        let eye = target + Vec3::new(a.cos() * back, up, a.sin() * back);
        let clear = (0..=10).all(|k| !solid(target.lerp(eye, 0.15 + 0.085 * k as f32)));
        if clear {
            best = Some(eye);
            break;
        }
    }
    let eye = best.unwrap_or(target + Vec3::new(0.0, up + back, 0.01));
    let d = target - eye;
    let yaw = d.z.atan2(d.x).to_degrees();
    let pitch = d.y.atan2((d.x * d.x + d.z * d.z).sqrt()).to_degrees();
    (eye, yaw, pitch)
}

#[test]
#[ignore = "a tool: needs a GPU; photographs every lode in its rock and the signs over a lode on a planet"]
fn what_a_prospector_sees() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let mut settings = ClientSettings { fov_degrees: 70.0, anisotropy: 16, ..ClientSettings::default() };
    settings.sanitize();
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let textures = TextureManager::load(device, queue, assets, settings.anisotropy).expect("textures load");
    let layers = textures.face_layers();
    let shader = include_str!("shader.wgsl").replace("\r\n", "\n");
    let draw = |meshes: &[(ChunkPos, MeshBuffers)], eye: Vec3, yaw: f32, pitch: f32| {
        let mut camera = Camera::new(eye.as_dvec3(), SIZE.0 as f32 / SIZE.1 as f32);
        camera.yaw = yaw.to_radians();
        camera.pitch = pitch.to_radians();
        camera.fov_y_radians = settings.fov_degrees.to_radians();
        let sky = Sky::new(0.42, 900.0);
        super::offscreen_repro::draw_scene(
            device, queue, &textures, &settings, &camera, &sky, meshes, SIZE, &shader, None, None, false, settings.msaa,
        )
    };
    let save = |image: &image::RgbaImage, name: &str| {
        let path = format!("{out}/{name}.png");
        image.save(&path).expect("write png");
        println!("{path}");
    };

    // The built wall: rows y 3..11, columns x 2..14, face at z = 7.
    let generator = WorldGen::new(1337);
    let built = meshes(&wall(), &layers, &generator);
    let face = (WALL_Z + 1) as f32;
    save(&draw(&built, Vec3::new(8.0, 7.0, face + 9.0), -90.0, 0.0), "wall");
    save(&draw(&built, Vec3::new(5.0, 7.0, face + 4.2), -90.0, 0.0), "wall_close_left");
    save(&draw(&built, Vec3::new(11.0, 7.0, face + 4.2), -90.0, 0.0), "wall_close_right");

    // A small planet's hills, searched for each sign in turn.
    let planet = WorldGen::with_planet(4242, Preset::Normal, Zone::Temperate, Scale::Planet, PlanetSize::Small);
    let mut wanted = vec![Find::Gossan, Find::Float, Find::Placer];
    let mut looked = 0;
    'search: for cx in (40..400).step_by(3) {
        for cz in (-120..120).step_by(3) {
            if wanted.is_empty() || looked > 1500 {
                break 'search;
            }
            // The river's float is on a bank: once the hills' two are found,
            // only chunks with river in their middle are worth generating.
            let river = || planet.biome_at(cx * 16 + 8, cz * 16 + 8) == primitive_shared::worldgen::Biome::River;
            if wanted == [Find::Placer] && !river() {
                continue;
            }
            looked += 1;
            let chunk = planet.generate_chunk(ChunkPos::new(cx, cz));
            let finds = finds_in(&chunk);
            let Some(&(find, x, y, z)) = finds.iter().find(|(f, ..)| wanted.contains(f)) else { continue };
            wanted.retain(|&w| w != find);
            let around: Vec<Chunk> = (-1..=1)
                .flat_map(|dz| (-1..=1).map(move |dx| ChunkPos::new(cx + dx, cz + dz)))
                .map(|pos| if pos == chunk.pos { Chunk { pos, blocks: chunk.blocks.clone() } } else { planet.generate_chunk(pos) })
                .collect();
            let target = Vec3::new((cx * 16) as f32 + x as f32 + 0.5, y as f32 + 0.5, (cz * 16) as f32 + z as f32 + 0.5);
            let (back, up) = if find == Find::Gossan { (6.0, 3.5) } else { (2.6, 1.8) };
            let (eye, yaw, pitch) = eye_on(&around, target, back, up);
            let name = format!("{find:?}").to_lowercase();
            println!("{name}: chunk {cx},{cz} cell {x},{y},{z}, eye {eye:?} (after {looked} chunks)");
            save(&draw(&meshes(&around, &layers, &planet), eye, yaw, pitch), &name);
        }
    }
    for find in wanted {
        println!("{find:?}: none found in {looked} chunks");
    }
}
