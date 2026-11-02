//! **The ground the generator lays, photographed**: the layers of sand on a
//! slope beside the whole sand, the beds of clay in a planet's riverbank and
//! in a face dug into it, and a planet's rocky coast from the sea, from the
//! land and beside a beach -- through the real mesher and the real terrain
//! shader.
//!
//! ```text
//! GPU_REPRO_DIR=C:/absolute/dir GEN_TAG=after \
//!     cargo test -p primitive_client --lib what_the_generated_ground_looks_like -- --ignored --nocapture
//! GPU_REPRO_DIR=C:/absolute/dir GEN_TAG=before PRIMITIVE_ALLUVIUM=0 PRIMITIVE_ROCKY_COAST=0 \
//!     cargo test -p primitive_client --lib what_the_generated_ground_looks_like -- --ignored --nocapture
//! ```
//!
//! **The "before" is this binary**: the two switches the generator reads
//! once a process put the planet's clay and coasts back as they were, to the
//! block (`worldgen::alluvium_on`, `worldgen::coasts::rocky_coasts`), and
//! `GEN_TAG=before` meshes the tops of the sand's layers as they were drawn
//! (`mesh::GROUND_LIPS_AS_BEFORE`).
//!
//! **The seats are pinned, not searched for**, so a before and an after are
//! the same ground from the same eye: the places were printed by
//! `worldgen::coasts_tests::probe_places_to_photograph` and are world
//! columns of the Earth-sized planet of seed 7; the eye's height is read off
//! the ground under it in whichever build is running.

use super::view_distance_repro::{in_parallel, mesh_world, World};
use super::*;
use crate::engine::sky::Sky;
use crate::logic::chunk_manager::ChunkManager;
use crate::settings::ClientSettings;
use glam::DVec3;
use primitive_shared::lighting::LightMap;
use primitive_shared::types::{is_collidable, is_liquid, Chunk, ChunkPos, BLOCK_AIR, BLOCK_SAND, BLOCK_STONE, CHUNK_SIZE_Y, CHUNK_VOLUME};
use primitive_shared::worldgen::{PlanetSize, Preset, Scale, WorldGen, Zone, SEA_LEVEL};

const SIZE: (u32, u32) = (1280, 720);
const SHADER: &str = include_str!("shader.wgsl");

/// A bank of a river with a bed of six or more beside the water, and which
/// way the water lies from it.
const BANK: (i32, i32, (i32, i32)) = (-1929, -178, (-1, 0));
/// A tall cliff of a rocky coast, and which way is inland from it.
const CLIFF: (i32, i32, (i32, i32)) = (-6205, -30000, (1, 0));
/// A rocky shore and a beach of the same coast, six hundred blocks apart,
/// and which way is inland: photographed from the same distance out at sea.
const ROCK_AND_BEACH: ((i32, i32), (i32, i32), (i32, i32)) = ((-6236, -19579), (-6277, -20192), (1, 0));

fn planet() -> WorldGen {
    WorldGen::with_planet(7, Preset::Normal, Zone::Temperate, Scale::Planet, PlanetSize::Earth)
}

fn out_dir() -> String {
    let dir = std::env::var("GPU_REPRO_DIR").expect("GPU_REPRO_DIR, an absolute directory for the pictures");
    std::fs::create_dir_all(&dir).expect("the picture directory");
    dir
}

/// The disc round `centre`, generated, edited by `dig` and lit.
pub(super) fn stream(generator: WorldGen, centre: ChunkPos, radius: i32, dig: impl Fn(&mut Chunk) + Sync) -> World {
    let mut positions = Vec::new();
    for dz in -radius..=radius {
        for dx in -radius..=radius {
            if dx * dx + dz * dz <= radius * radius {
                positions.push(ChunkPos::new(centre.x + dx, centre.z + dz));
            }
        }
    }
    let generated = in_parallel(&positions, |&pos| {
        let mut chunk = generator.generate_chunk(pos);
        dig(&mut chunk);
        chunk
    });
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

pub(super) fn top(world: &World, x: i32, z: i32) -> i32 {
    (1..CHUNK_SIZE_Y as i32)
        .rev()
        .find(|&y| world.chunks.block_at(x, y, z).is_some_and(|b| is_collidable(b) || is_liquid(b)))
        .unwrap_or(SEA_LEVEL)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn photograph(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    textures: &TextureManager,
    settings: &ClientSettings,
    meshes: &[(ChunkPos, crate::engine::mesh::MeshBuffers)],
    eye: DVec3,
    at: DVec3,
    name: &str,
) {
    let mut camera = Camera::new(eye, SIZE.0 as f32 / SIZE.1 as f32);
    let d = at - eye;
    camera.yaw = d.z.atan2(d.x) as f32;
    camera.pitch = d.y.atan2(d.x.hypot(d.z)) as f32;
    camera.fov_y_radians = settings.fov_degrees.to_radians();
    let mut picture = super::offscreen_repro::draw_scene(
        device,
        queue,
        textures,
        settings,
        &camera,
        &Sky::new(0.38, 900.0),
        meshes,
        SIZE,
        SHADER,
        Some(ChunkManager::reach_blocks(settings.render_distance_chunks)),
        None,
        false,
        settings.msaa.max(1),
    );
    for pixel in picture.pixels_mut() {
        pixel.0[3] = 255;
    }
    let tag = std::env::var("GEN_TAG").unwrap_or_else(|_| "now".to_string());
    let path = format!("{}/{name}_{tag}.png", out_dir());
    picture.save(&path).expect("write png");
    println!("[gen] {path}");
}

/// A slope of sand the way the generator lays one (`worldgen::lips`): a
/// block up every four columns, the three columns before each rise lowered
/// to a quarter, a half and three quarters -- and whole sand to either side.
fn sand_slope(textures: &crate::engine::texture::FaceLayers) -> Vec<(ChunkPos, crate::engine::mesh::MeshBuffers)> {
    let mut chunks = ChunkManager::new(4);
    for cz in -1..=1 {
        for cx in -1..=1 {
            let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
            for z in 0..16 {
                for x in 0..16 {
                    let wx = cx * 16 + x as i32;
                    let rise = wx.clamp(0, 31);
                    let whole = 8 + rise / 4;
                    for y in 0..whole {
                        blocks[Chunk::index(x, y as usize, z)] = if y < 4 { BLOCK_STONE } else { BLOCK_SAND };
                    }
                    let quarters = (rise % 4) as u8;
                    if quarters > 0 && (0..31).contains(&wx) {
                        blocks[Chunk::index(x, whole as usize, z)] = primitive_shared::dig::lowered(BLOCK_SAND, quarters);
                    }
                }
            }
            chunks.insert(Chunk { pos: ChunkPos::new(cx, cz), blocks });
        }
    }
    let mut light = LightMap::new();
    for cz in -1..=1 {
        for cx in -1..=1 {
            light.load_chunk(&chunks, ChunkPos::new(cx, cz));
        }
    }
    let mut meshes = Vec::new();
    for cz in -1..=1 {
        for cx in -1..=1 {
            let pos = ChunkPos::new(cx, cz);
            let mut cache = crate::engine::mesh::Neighbourhood::default();
            cache.fill(pos, &chunks, &light);
            let mut mesh = crate::engine::mesh::MeshBuffers::default();
            crate::engine::mesh::build_mesh(pos, &cache, textures, &WorldGen::new(0), &mut mesh);
            meshes.push((pos, mesh));
        }
    }
    meshes
}

#[test]
#[ignore = "a tool: needs a GPU; photographs the sand's layers, a bank's clay and a rocky coast"]
fn what_the_generated_ground_looks_like() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let tag = std::env::var("GEN_TAG").unwrap_or_else(|_| "now".to_string());
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let settings = ClientSettings { render_distance_chunks: 8, fov_degrees: 75.0, msaa: 4, ..ClientSettings::default() };
    let textures = TextureManager::load(device, queue, assets, settings.anisotropy).expect("textures load");
    let layers = textures.face_layers();

    // ---- the sand's layers beside the whole sand ----
    crate::engine::mesh::GROUND_LIPS_AS_BEFORE.with(|cell| cell.set(tag == "before"));
    let slope = sand_slope(&layers);
    crate::engine::mesh::GROUND_LIPS_AS_BEFORE.with(|cell| cell.set(false));
    photograph(device, queue, &textures, &settings, &slope, DVec3::new(-6.0, 15.0, 2.0), DVec3::new(12.0, 9.0, 8.0), "sand_layers");
    photograph(device, queue, &textures, &settings, &slope, DVec3::new(10.0, 22.0, -4.0), DVec3::new(14.0, 10.0, 8.0), "sand_layers_above");

    // ---- a bank of the alluvium, and a face dug into it ----
    {
        let (bx, bz, (wx, wz)) = BANK;
        let gen = planet();
        // The dig: a pit seven across and ten deep in the floodplain, from
        // four blocks back from the bank -- a wall of the bank left standing
        // between it and the water -- the way a potter would open the ground
        // to see what is in it.
        let ground = gen.height_at(bx, bz);
        let (ix, iz) = (-wx, -wz);
        let dig = move |chunk: &mut Chunk| {
            let (ox, oz) = (chunk.pos.x * 16, chunk.pos.z * 16);
            for k in 4..11 {
                for side in -3..=3 {
                    let (x, z) = (bx + ix * k + iz * side, bz + iz * k + ix * side);
                    let (lx, lz) = (x - ox, z - oz);
                    if !(0..16).contains(&lx) || !(0..16).contains(&lz) {
                        continue;
                    }
                    for y in ground - 10..=ground + 4 {
                        chunk.blocks[Chunk::index(lx as usize, y as usize, lz as usize)] = BLOCK_AIR;
                    }
                }
            }
        };
        let centre = ChunkPos::from_world(bx, bz);
        for (name, dug) in [("bank", false), ("bank_dug", true)] {
            let world = if dug { stream(planet(), centre, 6, dig) } else { stream(planet(), centre, 6, |_| {}) };
            let meshes = mesh_world(&world, &layers, &settings, centre, false).meshes;
            let (eye, at) = if dug {
                // From the rim on the water's side, down onto the far wall.
                (
                    DVec3::new(f64::from(bx + ix * 3) + 0.5, f64::from(ground) + 2.6, f64::from(bz + iz * 3) + 0.5),
                    DVec3::new(f64::from(bx + ix * 11) + 0.5, f64::from(ground) - 6.0, f64::from(bz + iz * 11) + 0.5),
                )
            } else {
                // From the water, at the bank's face.
                let water = top(&world, bx + wx * 6, bz + wz * 6);
                (
                    DVec3::new(f64::from(bx + wx * 7) + 0.5, f64::from(water) + 3.0, f64::from(bz + wz * 7) + 0.5)
                        + DVec3::new(f64::from(wz) * 2.0, 0.0, f64::from(wx) * 2.0),
                    DVec3::new(f64::from(bx - wx * 4) + 0.5, f64::from(ground) - 3.0, f64::from(bz - wz * 4) + 0.5),
                )
            };
            photograph(device, queue, &textures, &settings, &meshes, eye, at, name);
        }
    }

    // ---- the cliff, from the sea and from the land ----
    {
        let (cx, cz, (ix, iz)) = CLIFF;
        let centre = ChunkPos::from_world(cx, cz);
        let world = stream(planet(), centre, 8, |_| {});
        let meshes = mesh_world(&world, &layers, &settings, centre, false).meshes;
        let land = top(&world, cx + ix * 14, cz + iz * 14);
        let sea = DVec3::new(f64::from(cx - ix * 40) + 0.5, f64::from(SEA_LEVEL) + 4.0, f64::from(cz - iz * 40) + 0.5);
        let shore = DVec3::new(f64::from(cx + ix * 6) + 0.5, f64::from(land) - 4.0, f64::from(cz + iz * 6) + 0.5);
        photograph(device, queue, &textures, &settings, &meshes, sea + DVec3::new(f64::from(iz) * 12.0, 0.0, f64::from(ix) * 12.0), shore, "coast_from_sea");
        // Over the brink, above the wood that grows to it, looking along the
        // cliff and down at the platform and the sea.
        let cliff_top = DVec3::new(f64::from(cx + ix * 14) + 0.5, f64::from(land) + 16.0, f64::from(cz + iz * 14) + 0.5);
        let out = DVec3::new(f64::from(cx - ix * 12) + 0.5 + f64::from(iz) * 30.0, f64::from(SEA_LEVEL), f64::from(cz - iz * 12) + 0.5 + f64::from(ix) * 30.0);
        photograph(device, queue, &textures, &settings, &meshes, cliff_top, out, "coast_from_land");
    }

    // ---- a rocky shore and a beach on one coast, from the same seat ----
    {
        let (rock, beach, (ix, iz)) = ROCK_AND_BEACH;
        for (name, (x, z)) in [("coast_rock", rock), ("coast_beach", beach)] {
            let centre = ChunkPos::from_world(x, z);
            let world = stream(planet(), centre, 8, |_| {});
            let meshes = mesh_world(&world, &layers, &settings, centre, false).meshes;
            let eye = DVec3::new(f64::from(x - ix * 36) + 0.5, f64::from(SEA_LEVEL) + 14.0, f64::from(z - iz * 36) + 0.5);
            let at = DVec3::new(f64::from(x + ix * 10) + 0.5, f64::from(SEA_LEVEL) + 2.0, f64::from(z + iz * 10) + 0.5);
            photograph(device, queue, &textures, &settings, &meshes, eye, at, name);
        }
    }
}
