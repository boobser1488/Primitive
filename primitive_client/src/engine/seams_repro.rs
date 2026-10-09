//! **The seams of a meadow and the lip at the brow of a cut**, photographed
//! through the real terrain pipeline from where a player stands.
//!
//! ```text
//! GPU_REPRO_DIR=C:/absolute/dir SEAMS_TAG=before|after \
//!     cargo test -p primitive_client --lib what_the_seams_and_the_brows_look_like -- --ignored --nocapture
//! ```
//!
//! Written for "стыки между блоками остаются без травы" and "на ребре
//! (обрыве) земляного блока есть бортик -- у него проблема с текстурой
//! сверху". Two kinds of ground: one built by hand, where every case stands
//! in one place -- a flat meadow, a whole step up onto a mound (four outer
//! corners), a pit two deep (four inner corners), a bank three high and a
//! ramp of lips -- and two the generator made, the default world and a
//! small planet, round their spawns, which is where a player first looks.
//!
//! The owner's own settings (`view_distance_repro::players_settings`) with
//! the field of view and the anisotropy of the report: 95 and 16.
//!
//! **Give `GPU_REPRO_DIR` an absolute directory** to keep the pictures.

use super::*;
use crate::engine::meadow::Density;
use crate::engine::mesh::{build_mesh, MeshBuffers, Neighbourhood};
use crate::engine::sky::Sky;
use crate::logic::chunk_manager::ChunkManager;
use crate::settings::ClientSettings;
use primitive_shared::lighting::LightMap;
use primitive_shared::types::{
    is_branch, is_cross, is_flat, is_leafy, is_liquid, BlockId, Chunk, ChunkPos, BLOCK_AIR, BLOCK_DIRT, BLOCK_GRASS, BLOCK_STONE,
    CHUNK_SIZE_Y, CHUNK_VOLUME,
};
use primitive_shared::worldgen::{PlanetSize, Preset, Scale, WorldGen, Zone};

const SIZE: (u32, u32) = (1280, 720);

fn owners_settings() -> ClientSettings {
    let mut settings = super::view_distance_repro::players_settings();
    settings.fov_degrees = 95.0;
    settings.anisotropy = 16;
    settings.grass_reach = crate::engine::meadow::Reach::default();
    settings.sanitize();
    settings
}

fn meshes(textures: &TextureManager, generator: &WorldGen, chunks: &[Chunk], density: Density) -> Vec<(ChunkPos, MeshBuffers)> {
    let mut blocks = ChunkManager::new(128);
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
            build_mesh(chunk.pos, &cache, &layers, generator, &mut out);
            (chunk.pos, out)
        })
        .collect()
}

/// The ground built by hand, chunks -1..=1 each way: turf at y = 8 on three
/// of soil; a mound one block up at x 2..=8, z -12..=-6; a pit two deep at
/// x 2..=8, z 4..=9; a ramp of lips climbing +x at x 12..=14, z -12..=-4,
/// onto a tread at y = 9; and a bank from x = 20 on, three blocks up.
fn handmade() -> Vec<Chunk> {
    let height = |x: i32, z: i32| -> (i32, u8) {
        if x >= 20 {
            (11, 4)
        } else if (2..=8).contains(&x) && (-12..=-6).contains(&z) {
            (9, 4)
        } else if (2..=8).contains(&x) && (4..=9).contains(&z) {
            (6, 4)
        } else if (12..=19).contains(&x) && (-12..=-4).contains(&z) {
            // The lips: a quarter, a half, three quarters, then whole.
            (9, (x - 11).clamp(1, 4) as u8)
        } else {
            (8, 4)
        }
    };
    let mut chunks = Vec::new();
    for cz in -1..=1 {
        for cx in -1..=1 {
            let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
            for z in 0..16 {
                for x in 0..16 {
                    let (wx, wz) = (cx * 16 + x as i32, cz * 16 + z as i32);
                    let (top, quarters) = height(wx, wz);
                    for y in 0..=top {
                        blocks[Chunk::index(x, y as usize, z)] = if y == top {
                            primitive_shared::dig::lowered(BLOCK_GRASS, quarters)
                        } else if y >= top - 3 {
                            BLOCK_DIRT
                        } else {
                            BLOCK_STONE
                        };
                    }
                }
            }
            chunks.push(Chunk { pos: ChunkPos::new(cx, cz), blocks });
        }
    }
    chunks
}

fn ground_at(chunks: &[Chunk], gx: i32, gz: i32) -> Option<usize> {
    let (cx, cz) = (gx.div_euclid(16), gz.div_euclid(16));
    let chunk = chunks.iter().find(|c| c.pos.x == cx && c.pos.z == cz)?;
    let (x, z) = (gx.rem_euclid(16) as usize, gz.rem_euclid(16) as usize);
    (1..CHUNK_SIZE_Y).rev().find(|&y| {
        let b: BlockId = chunk.blocks[Chunk::index(x, y, z)];
        b != BLOCK_AIR && !is_cross(b) && !is_flat(b) && !is_leafy(b) && !is_branch(b) && !is_liquid(b)
    })
}

#[allow(clippy::too_many_arguments)]
fn shoot(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    textures: &TextureManager,
    settings: &ClientSettings,
    meshes: &[(ChunkPos, MeshBuffers)],
    eye: glam::DVec3,
    at: glam::DVec3,
    name: &str,
) {
    let sky = Sky::new(0.42, 900.0);
    let mut camera = Camera::new(eye, SIZE.0 as f32 / SIZE.1 as f32);
    let d = (at - eye).as_vec3();
    camera.yaw = d.z.atan2(d.x);
    camera.pitch = d.y.atan2(d.x.hypot(d.z));
    camera.fov_y_radians = settings.fov_degrees.to_radians();
    let picture = super::offscreen_repro::draw_scene(
        device,
        queue,
        textures,
        settings,
        &camera,
        &sky,
        meshes,
        SIZE,
        include_str!("shader.wgsl"),
        None,
        None,
        false,
        settings.msaa.max(1),
    );
    picture.save(name).expect("write png");
    println!("{name}");
}

#[test]
#[ignore = "a tool: needs a GPU; photographs a meadow's seams and the lips of its cuts"]
fn what_the_seams_and_the_brows_look_like() {
    use glam::DVec3;
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    let tag = std::env::var("SEAMS_TAG").unwrap_or_else(|_| "now".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    // The "before" is this binary meshing as the game did: the blades kept
    // off every seam and the lip's top squeezed (`mesh::SEAMS_AS_BEFORE`).
    crate::engine::mesh::SEAMS_AS_BEFORE.with(|cell| cell.set(tag == "before"));
    let settings = owners_settings();
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let textures = TextureManager::load(device, queue, assets, settings.anisotropy).expect("textures load");

    let chunks = handmade();
    let world = meshes(&textures, &WorldGen::new(0), &chunks, Density::default());
    let eye = |x: f64, ground: f64, z: f64| DVec3::new(x, ground + 1.0 + 1.62, z);
    for (seat, from, to) in [
        // The flat meadow, looking along its rows and across them.
        ("meadow", eye(-10.5, 8.0, 14.5), DVec3::new(-2.0, 8.0, 14.0)),
        ("meadow_down", eye(-10.5, 8.0, 14.5), DVec3::new(-8.0, 8.5, 12.0)),
        // The mound's brow from in front of each of its four faces, close.
        ("mound_south", eye(5.5, 8.0, -2.5), DVec3::new(5.5, 9.0, -6.0)),
        ("mound_north", eye(5.5, 8.0, -16.5), DVec3::new(5.5, 9.0, -12.0)),
        ("mound_west", eye(-1.5, 8.0, -9.5), DVec3::new(2.0, 9.0, -9.5)),
        ("mound_east", eye(11.5, 8.0, -9.0), DVec3::new(9.0, 9.0, -9.5)),
        // ...and standing on it, looking down over its brow and corner.
        ("mound_top", eye(4.5, 9.0, -8.5), DVec3::new(9.0, 8.8, -5.0)),
        // The pit from its edge: four inner corners.
        ("pit", eye(5.5, 8.0, 12.5), DVec3::new(5.0, 6.5, 6.5)),
        // The bank: from under it, and from its top over the brow.
        ("bank_below", eye(15.5, 8.0, 6.5), DVec3::new(20.0, 11.0, 6.0)),
        ("bank_top", eye(22.5, 11.0, 6.5), DVec3::new(18.5, 9.5, 6.0)),
        // The ramp of lips, up it and down it.
        ("ramp_up", eye(9.5, 8.0, -1.5), DVec3::new(15.0, 9.0, -8.0)),
        ("ramp_down", eye(18.5, 9.0, -8.5), DVec3::new(12.0, 8.5, -8.0)),
    ] {
        shoot(device, queue, &textures, &settings, &world, from, to, &format!("{out}/hand_{seat}_{tag}.png"));
    }
    // **The brows close, from above, as a player on the edge looks down at
    // them** -- with the blades and without, since a lawn standing over the
    // brow hides most of what its lip's top is wearing. Each of the four
    // facings of a lip, an outer corner and an inner one.
    let bare = meshes(&textures, &WorldGen::new(0), &chunks, Density::Off);
    for (seat, from, to) in [
        // The bank's -x face at x = 20, its top at y = 12.
        ("brow_bank_w", eye(21.6, 11.0, 6.5), DVec3::new(19.95, 11.9, 6.2)),
        // The mound (top at y = 10): its +x face at x = 9, its -x at x = 2,
        // its +z at z = -5, its -z at z = -12.
        ("brow_mound_e", eye(7.6, 9.0, -9.5), DVec3::new(9.0, 9.9, -9.2)),
        ("brow_mound_w", eye(3.4, 9.0, -9.5), DVec3::new(2.0, 9.9, -9.8)),
        ("brow_mound_s", eye(5.5, 9.0, -6.4), DVec3::new(5.2, 9.9, -5.0)),
        ("brow_mound_n", eye(5.5, 9.0, -10.6), DVec3::new(5.8, 9.9, -12.0)),
        // Its outer corner at (9, -5).
        ("brow_mound_corner", eye(7.4, 9.0, -6.6), DVec3::new(9.0, 9.9, -5.0)),
        // The pit's inner corner at (2, 4), from the turf outside it.
        ("brow_pit_corner", eye(0.6, 8.0, 2.6), DVec3::new(2.1, 8.6, 4.1)),
    ] {
        shoot(device, queue, &textures, &settings, &world, from, to, &format!("{out}/hand_{seat}_{tag}.png"));
        shoot(device, queue, &textures, &settings, &bare, from, to, &format!("{out}/hand_{seat}_bare_{tag}.png"));
    }

    for (name, generator) in [
        ("default", WorldGen::new(1337)),
        ("planet", WorldGen::with_planet(1337, Preset::Normal, Zone::Temperate, Scale::Planet, PlanetSize::Small)),
    ] {
        let (sx, sz) = generator.spawn_column();
        let (cx, cz) = (sx.div_euclid(16), sz.div_euclid(16));
        let chunks: Vec<Chunk> =
            (-3..=3).flat_map(|dz| (-3..=3).map(move |dx| ChunkPos::new(cx + dx, cz + dz))).map(|p| generator.generate_chunk(p)).collect();
        let world = meshes(&textures, &generator, &chunks, Density::default());
        let ground = ground_at(&chunks, sx, sz).unwrap_or(64) as f64;
        let from = eye(sx as f64 + 0.5, ground, sz as f64 + 0.5);
        for (look, (dx, dz)) in [("n", (0.0, -1.0)), ("e", (1.0, 0.0)), ("s", (0.0, 1.0)), ("w", (-1.0, 0.0))] {
            let to = from + DVec3::new(dx * 6.0, -2.4, dz * 6.0);
            shoot(device, queue, &textures, &settings, &world, from, to, &format!("{out}/{name}_{look}_{tag}.png"));
        }
    }
}
