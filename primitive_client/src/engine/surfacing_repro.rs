//! **A swimmer's eye at the waterline**, through the real passes, at the
//! owner's own pool: "через воду видно что под землей, особенно при
//! всплытии" (seed 424833833, the feet at -3.2 66.3 26.0, 18:58).
//!
//! ```text
//! GPU_REPRO_DIR=C:/abs/shots cargo test -p primitive_client --lib \
//!     a_swimmer_surfacing_at_the_owners_pool -- --ignored --nocapture
//! ```
//!
//! Each seat is drawn twice from one camera in one binary: `before`, the eye
//! where the frame used to draw it, and `after`, kept off the lid as the
//! frame keeps it now (`posture::clear_of_the_lid`). `SURFACING_EYES` is a
//! list of offsets from the owner's eye, in blocks.
//!
//! **The world is the owner's, not the seed's.** `WorldGen::new(seed)` at
//! those coordinates is a meadow with the eye two blocks under its turf; the
//! save says `preset = "test"` on the Earth-sized planet, cut where its
//! `origin.txt` says, and there the feet are in the test field's pool
//! (`showcase::water`), whose lid is at 67.88.
//!
//! **Give `GPU_REPRO_DIR` an absolute directory**: a test runs in the
//! crate's own directory.

use super::offscreen_repro::draw_scene;
use super::water_repro::{patch, settings};
use super::*;
use crate::engine::sky::Sky;
use crate::logic::posture::{clear_of_the_lid, lid_near};
use glam::Vec3;
use primitive_shared::types::{block_name, ChunkPos, CHUNK_SIZE_Y};
use primitive_shared::worldgen::{Edition, PlanetSize, Preset, Scale, WorldGen, WorldOrigin, Zone};

const SIZE: (u32, u32) = (1280, 720);
const SEED: u32 = 424833833;
const FEET: (f32, f32, f32) = (-3.2, 66.3, 26.0);

/// The owner's world as its `world.toml` and `origin.txt` say: the test
/// field cut from the Earth-sized planet where it was laid.
fn owners_world() -> WorldGen {
    let origin = WorldOrigin { planet_origin: (20037632, 0), origin_degrees: 45, landed: None, edition: Edition::Waves, seam: None };
    WorldGen::with_origin(SEED, Preset::Test, Zone::Temperate, Scale::Planet, PlanetSize::Earth, origin)
}

#[test]
#[ignore = "a tool: needs a GPU; photographs the owner's pool from a swimmer's eye at the waterline"]
fn a_swimmer_surfacing_at_the_owners_pool() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let world = owners_world();
    let (fx, fz) = (FEET.0.floor() as i32, FEET.2.floor() as i32);
    let centre = ChunkPos::from_global(fx, fz).0;
    let chunk = world.generate_chunk(centre);
    let (_, lx, lz) = ChunkPos::from_global(fx, fz);
    for y in (62..70).rev() {
        println!("  y {y}: {}", block_name(chunk.get(lx, y, lz)));
    }
    let block = |x: i32, y: i32, z: i32| -> Option<primitive_shared::types::BlockId> {
        let (at, lx, lz) = ChunkPos::from_global(x, z);
        (at == centre && (0..CHUNK_SIZE_Y as i32).contains(&y)).then(|| chunk.get(lx, y as usize, lz))
    };
    let settings = settings();
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let textures = TextureManager::load(device, queue, assets, settings.anisotropy).expect("textures load");
    let layers = textures.face_layers();
    // 18:58 as the sky's fraction of a day.
    let sky = Sky::new((18.0 + 58.0 / 60.0) / 24.0, 900.0);
    let meshes = patch(&world, centre, 2, &layers);
    // Offsets from the owner's eye: the float itself (0), a few hundredths
    // under the lid as a swimmer coming up passes it, and well clear of it
    // either way for comparison.
    let offsets: Vec<f32> = std::env::var("SURFACING_EYES")
        .ok()
        .map(|s| s.split(',').filter_map(|v| v.trim().parse().ok()).collect())
        .unwrap_or_else(|| vec![-0.3, -0.07, 0.0, 0.3]);
    let owners_eye = FEET.1 + primitive_shared::geometry::EYE_HEIGHT;
    for dy in offsets {
        let eye = glam::DVec3::new(f64::from(FEET.0), f64::from(owners_eye + dy), f64::from(FEET.2));
        for yaw in [0.0f32, 90.0, 180.0, 270.0] {
            for pitch in [0.0f32, -25.0] {
                let mut camera = Camera::new(eye, SIZE.0 as f32 / SIZE.1 as f32);
                camera.yaw = yaw.to_radians();
                camera.pitch = pitch.to_radians();
                camera.fov_y_radians = settings.fov_degrees.to_radians();
                // What physics says, as the fog reads it: the head is under
                // when the eye is under the lid (`Player::submerged`).
                let reach = f64::from(camera.near_reach());
                let lid = lid_near(eye, reach, block);
                let under = lid.is_some_and(|lid| eye.y < lid);
                for (when, shake) in [
                    ("before", Vec3::ZERO),
                    ("after", (clear_of_the_lid(eye, under, reach, block) - eye).as_vec3()),
                ] {
                    camera.shake = shake;
                    let png = draw_scene(
                        device, queue, &textures, &settings, &camera, &sky, &meshes, SIZE,
                        include_str!("shader.wgsl"), None, None, under, settings.msaa.max(1),
                    );
                    let path = format!("{out}/surf_{when}_dy{dy:+.2}_y{yaw:.0}_p{pitch:.0}.png");
                    png.save(&path).expect("write png");
                    println!(
                        "  eye {:.3} lid {lid:.3?} under {under} drawn at {:.3} -> {path}",
                        eye.y,
                        eye.y + f64::from(shake.y)
                    );
                }
            }
        }
    }
}
