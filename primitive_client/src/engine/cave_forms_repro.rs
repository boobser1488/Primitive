//! **What the water builds out of limestone, photographed**: a wet
//! limestone chamber, a granite one, a tufa spring, a sea grotto and a
//! field of bare karst off the generator, and icicles under a snowy eave --
//! through the real mesher and the real terrain shader.
//!
//! ```text
//! GPU_REPRO_DIR=C:/absolute/dir GEN_TAG=after \
//!     cargo test -p primitive_client --lib what_the_water_builds_out_of_limestone -- --ignored --nocapture
//! GPU_REPRO_DIR=C:/absolute/dir GEN_TAG=before PRIMITIVE_CAVE_FORMS=0 \
//!     cargo test -p primitive_client --lib what_the_water_builds_out_of_limestone -- --ignored --nocapture
//! ```
//!
//! **The "before" is this binary**: `PRIMITIVE_CAVE_FORMS=0` puts the planet
//! back as it was, to the block (`worldgen::cave_forms`), and `GEN_TAG=before`
//! leaves the icicles off the eave, which the game before them never grew.
//!
//! **The seats are pinned, not searched for**, so a before and an after are
//! the same ground from the same eye: printed by
//! `worldgen::cave_forms_tests::probe_places_to_photograph` on the planet of
//! seed 2024. A cave is lit by a shaft of daylight opened over the seat --
//! the same shaft in both pictures -- because a cave under the sun is
//! black.

use super::view_distance_repro::{in_parallel, mesh_world, World};
use super::*;
use crate::engine::mesh::{build_mesh, MeshBuffers, Neighbourhood};
use crate::engine::sky::Sky;
use crate::logic::chunk_manager::ChunkManager;
use crate::settings::ClientSettings;
use glam::DVec3;
use primitive_shared::dripstone::{formed, sized, Form};
use primitive_shared::lighting::LightMap;
use primitive_shared::types::{
    is_collidable, BlockId, Chunk, ChunkPos, BLOCK_AIR, BLOCK_GRASS, BLOCK_ICICLE, BLOCK_LIMESTONE, BLOCK_SNOW_COVER, BLOCK_STALACTITE, BLOCK_STALAGMITE,
    BLOCK_STONE, CHUNK_SIZE_X, CHUNK_SIZE_Z, CHUNK_VOLUME,
};
use primitive_shared::worldgen::{Preset, Scale, WorldGen, Zone, SEA_LEVEL};

const SIZE: (u32, u32) = (1280, 720);
const SHADER: &str = include_str!("shader.wgsl");

/// The densest cluster of the cave's forms in the tests' block of chunks,
/// and a chamber under a granite roof in the same block.
const CAVE: (i32, i32, i32) = (24, 44, -42);
const GRANITE: (i32, i32, i32) = (4, 6, 12);
/// The first tufa spring and sea grotto near the origin, and a column of
/// bare karst.
const SPRING: (i32, i32, i32) = (-23_049_297, 89, -1986);
const GROTTO: Option<(i32, i32, i32)> = None;
const KARST: (i32, i32) = (-23_050_088, 176);

fn planet() -> WorldGen {
    WorldGen::with_scale(2024, Preset::Normal, Zone::default(), Scale::Planet)
}

fn out_dir() -> String {
    let dir = std::env::var("GPU_REPRO_DIR").expect("GPU_REPRO_DIR, an absolute directory for the pictures");
    std::fs::create_dir_all(&dir).expect("the picture directory");
    dir
}

/// The disc round `centre`, generated, edited by `dig` and lit -- the
/// ground repro's `stream`.
fn stream(generator: WorldGen, centre: ChunkPos, radius: i32, dig: impl Fn(&mut Chunk) + Sync) -> World {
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

/// **A shaft of daylight down to a seat in a cave**: every cell over the
/// seat's own, `half` either side, opened to the sky -- the same shaft in
/// the before and the after, so the light is the one thing that does not
/// differ. Torches on the floor were tried first and lit a cave forty
/// blocks down to a grey nobody could read a straw in.
fn shaft_over(seat: (i32, i32, i32), half: i32) -> impl Fn(&mut Chunk) + Sync {
    move |chunk: &mut Chunk| {
        let (ox, oz) = (chunk.pos.x * CHUNK_SIZE_X as i32, chunk.pos.z * CHUNK_SIZE_Z as i32);
        for lz in 0..CHUNK_SIZE_Z as i32 {
            for lx in 0..CHUNK_SIZE_X as i32 {
                let (x, z) = (ox + lx, oz + lz);
                if (x - seat.0).abs() > half || (z - seat.2).abs() > half {
                    continue;
                }
                for y in seat.1 + 1..primitive_shared::types::CHUNK_SIZE_Y as i32 {
                    chunk.blocks[Chunk::index(lx as usize, y as usize, lz as usize)] = BLOCK_AIR;
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn photograph(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    textures: &TextureManager,
    settings: &ClientSettings,
    meshes: &[(ChunkPos, MeshBuffers)],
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
    println!("[caves] {path}");
}

/// The top solid cell of a world column, off the chunks that were streamed
/// -- the world's own columns, not the generator's planet ones, which are
/// the world's shifted by its origin (`WorldGen::generate_chunk`).
fn top(world: &World, x: i32, z: i32) -> i32 {
    (1..primitive_shared::types::CHUNK_SIZE_Y as i32)
        .rev()
        .find(|&y| world.chunks.block_at(x, y, z).is_some_and(is_collidable))
        .unwrap_or(SEA_LEVEL)
}

/// Which way the ground falls from a find's middle: the step whose column
/// seven out is lowest -- downhill for a spring, out to sea for a grotto.
fn seaward(world: &World, x: i32, z: i32) -> (i32, i32) {
    [(1, 0), (0, 1), (-1, 0), (0, -1)]
        .into_iter()
        .min_by_key(|&(fx, fz)| top(world, x + fx * 7, z + fz * 7))
        .expect("four steps")
}

/// A snowy limestone overhang on a lawn, hung with icicles of the three
/// sizes -- or bare, for the "before".
fn eave(textures: &crate::engine::texture::FaceLayers, icicles: bool, gallery: bool) -> Vec<(ChunkPos, MeshBuffers)> {
    const GROUND: usize = 3;
    const ROOF: usize = GROUND + 4;
    let mut chunks = ChunkManager::new(8);
    for cz in -1..=1 {
        for cx in -1..=1 {
            let pos = ChunkPos::new(cx, cz);
            let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
            for z in 0..CHUNK_SIZE_Z {
                for x in 0..CHUNK_SIZE_X {
                    for y in 0..GROUND {
                        blocks[Chunk::index(x, y, z)] = BLOCK_STONE;
                    }
                    blocks[Chunk::index(x, GROUND, z)] = BLOCK_GRASS;
                    blocks[Chunk::index(x, GROUND + 1, z)] = BLOCK_SNOW_COVER;
                }
            }
            if pos == ChunkPos::new(0, 0) {
                let mut put = |x: usize, y: usize, z: usize, block: BlockId| blocks[Chunk::index(x, y, z)] = block;
                // A wall of limestone behind, and its roof out over the lawn.
                for z in 2..14 {
                    for x in 2..5 {
                        for y in GROUND + 1..=ROOF {
                            put(x, y, z, BLOCK_LIMESTONE);
                        }
                    }
                    for x in 5..10 {
                        put(x, ROOF, z, BLOCK_LIMESTONE);
                        put(x, ROOF + 1, z, BLOCK_SNOW_COVER);
                        put(x, GROUND + 1, z, BLOCK_AIR);
                    }
                    put(4, ROOF + 1, z, BLOCK_SNOW_COVER);
                    if icicles {
                        let size = [2u8, 1, 2, 0, 1, 2, 2, 0, 1, 2, 1, 0][z - 2];
                        put(9, ROOF - 1, z, sized(BLOCK_ICICLE, size));
                        if z % 3 == 0 {
                            put(8, ROOF - 1, z, sized(BLOCK_ICICLE, 0));
                        }
                    }
                }
                // **Every form of the cave, under the same roof**, for the
                // drawing alone: what the generated caves above show in the
                // dark, here in daylight. A hanging form over a standing one
                // a cell apart, and a massive column floor to roof at the end.
                if gallery {
                    let hanging = [Form::Spike(1), Form::Spike(2), Form::Straws, Form::Curtain(false), Form::Curtain(true)];
                    let standing = [Form::Spike(1), Form::Spike(2), Form::Flowstone, Form::Rimstone, Form::Pearls];
                    for (i, (h, s)) in hanging.into_iter().zip(standing).enumerate() {
                        let z = 2 + i * 2;
                        put(8, ROOF - 1, z, formed(BLOCK_STALACTITE, h));
                        put(7, GROUND + 1, z, formed(BLOCK_STALAGMITE, s));
                    }
                    put(8, ROOF - 1, 12, formed(BLOCK_STALACTITE, Form::Capital));
                    for y in GROUND + 1..ROOF - 1 {
                        put(8, y, 12, formed(BLOCK_STALAGMITE, Form::Massive));
                    }
                }
            }
            chunks.insert(Chunk { pos, blocks });
        }
    }
    let mut light = LightMap::new();
    for cz in -1..=1 {
        for cx in -1..=1 {
            light.load_chunk(&chunks, ChunkPos::new(cx, cz));
        }
    }
    let generator = WorldGen::new(0);
    let mut meshes = Vec::new();
    for cz in -1..=1 {
        for cx in -1..=1 {
            let pos = ChunkPos::new(cx, cz);
            let mut cache = Box::<Neighbourhood>::default();
            cache.fill(pos, &chunks, &light);
            let mut out = MeshBuffers::default();
            build_mesh(pos, &cache, textures, &generator, &mut out);
            meshes.push((pos, out));
        }
    }
    meshes
}

#[test]
#[ignore = "a tool: needs a GPU; photographs the cave's forms, a spring, a grotto, karst and icicles"]
fn what_the_water_builds_out_of_limestone() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let tag = std::env::var("GEN_TAG").unwrap_or_else(|_| "now".to_string());
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let settings = ClientSettings { render_distance_chunks: 6, fov_degrees: 75.0, msaa: 4, ..ClientSettings::default() };
    let textures = TextureManager::load(device, queue, assets, settings.anisotropy).expect("textures load");
    let layers = textures.face_layers();

    // ---- the two caves, lit by the same torches before and after ----
    for (name, seat) in [("cave_limestone", CAVE), ("cave_granite", GRANITE)] {
        let centre = ChunkPos::from_world(seat.0, seat.2);
        let world = stream(planet(), centre, 3, shaft_over(seat, 1));
        let meshes = mesh_world(&world, &layers, &settings, centre, false).meshes;
        let eye = DVec3::new(f64::from(seat.0) + 0.5, f64::from(seat.1) + 1.2, f64::from(seat.2) + 0.5);
        for (n, (dx, dy, dz)) in [(1.0, -1.5, 0.3), (-1.0, -1.5, -0.3), (0.3, 2.5, 1.0), (-0.3, 2.5, -1.0)].into_iter().enumerate() {
            let at = eye + DVec3::new(dx * 8.0, dy, dz * 8.0);
            photograph(device, queue, &textures, &settings, &meshes, eye, at, &format!("{name}_{n}"));
        }
    }

    // ---- the spring, from down its slope ----
    {
        let (x, ground, z) = SPRING;
        let centre = ChunkPos::from_world(x, z);
        let world = stream(planet(), centre, 4, |_| {});
        let meshes = mesh_world(&world, &layers, &settings, centre, false).meshes;
        let down = seaward(&world, x, z);
        let eye = DVec3::new(f64::from(x + down.0 * 16 + down.1 * 5) + 0.5, f64::from(ground) + 6.0, f64::from(z + down.1 * 16 + down.0 * 5) + 0.5);
        let at = DVec3::new(f64::from(x + down.0 * 3) + 0.5, f64::from(ground) - 2.0, f64::from(z + down.1 * 3) + 0.5);
        photograph(device, queue, &textures, &settings, &meshes, eye, at, "spring");
    }

    // ---- the grotto, from out at sea ----
    // Not on seed 2024 within the probe's reach: the probe found no rocky
    // cliff over the sea near its origin.
    if let Some((x, _, z)) = GROTTO {
        let centre = ChunkPos::from_world(x, z);
        let world = stream(planet(), centre, 4, |_| {});
        let meshes = mesh_world(&world, &layers, &settings, centre, false).meshes;
        let out = seaward(&world, x, z);
        let eye = DVec3::new(f64::from(x + out.0 * 16) + 0.5, f64::from(SEA_LEVEL) + 3.0, f64::from(z + out.1 * 16) + 0.5);
        let at = DVec3::new(f64::from(x - out.0) + 0.5, f64::from(SEA_LEVEL) + 1.0, f64::from(z - out.1) + 0.5);
        photograph(device, queue, &textures, &settings, &meshes, eye, at, "grotto");
    }

    // ---- the karst, from a little above it ----
    {
        let (x, z) = KARST;
        let centre = ChunkPos::from_world(x, z);
        let world = stream(planet(), centre, 4, |_| {});
        let meshes = mesh_world(&world, &layers, &settings, centre, false).meshes;
        let ground = top(&world, x, z);
        let eye = DVec3::new(f64::from(x) - 12.5, f64::from(ground) + 7.0, f64::from(z) - 9.5);
        let at = DVec3::new(f64::from(x) + 0.5, f64::from(ground) + 1.0, f64::from(z) + 0.5);
        photograph(device, queue, &textures, &settings, &meshes, eye, at, "karst");
    }

    // ---- icicles under a snowy eave ----
    let scene = eave(&layers, tag != "before", false);
    photograph(device, queue, &textures, &settings, &scene, DVec3::new(16.0, 7.5, 3.0), DVec3::new(8.0, 6.5, 8.0), "icicles");

    // ---- every form of the cave in daylight: the after has them, the
    // before is the overhang the game could already draw ----
    let scene = eave(&layers, false, tag != "before");
    photograph(device, queue, &textures, &settings, &scene, DVec3::new(13.5, 6.0, 1.0), DVec3::new(7.5, 4.8, 8.0), "forms");
    photograph(device, queue, &textures, &settings, &scene, DVec3::new(11.5, 5.0, 7.0), DVec3::new(7.5, 5.0, 7.0), "forms_close");
}
