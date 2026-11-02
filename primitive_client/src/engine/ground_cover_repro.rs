//! **The ground's say over the cover photographed from the ground**
//! (`worldgen::lie`): a river's gallery through steppe, a bog in a closed
//! hollow -- in a small planet of the `Catchments` edition, through the real
//! mesher and the real terrain shader.
//!
//! ```text
//! GPU_REPRO_DIR=C:/absolute/dir GEN_TAG=after COVER_SEED=1337 \
//!     COVER_SHOTS="x,z,ex,ez,rise;..." \
//!     cargo test -p primitive_client --lib the_ground_cover_from_the_ground -- --ignored --nocapture
//! ```
//!
//! Each shot looks at the world column `x, z` of `WorldGen::planet_only(seed,
//! .., Small)` from the eye over `ex, ez`, `rise` blocks over the ground
//! there. Run again with `PRIMITIVE_GROUND_COVER=0 GEN_TAG=before` for the
//! same places with the biomes the climate alone chose: the switch is read
//! once a process, so the two are two runs of one binary.

use super::gen_repro::{photograph, stream, top};
use super::*;
use glam::DVec3;
use primitive_shared::types::ChunkPos;
use primitive_shared::worldgen::{Edition, PlanetSize, Preset, WorldGen, Zone, SEA_LEVEL};

#[test]
#[ignore = "a tool: needs a GPU; photographs the galleries and the bogs of the newest edition"]
fn the_ground_cover_from_the_ground() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let seed = std::env::var("COVER_SEED").ok().and_then(|v| v.parse().ok()).unwrap_or(1337);
    let shots = std::env::var("COVER_SHOTS").expect("COVER_SHOTS=\"x,z,ex,ez,rise;...\"");
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let settings = crate::settings::ClientSettings { render_distance_chunks: 8, fov_degrees: 75.0, msaa: 4, ..Default::default() };
    let textures = TextureManager::load(device, queue, assets, settings.anisotropy).expect("textures load");
    let layers = textures.face_layers();
    for (n, shot) in shots.split(';').filter(|s| !s.trim().is_empty()).enumerate() {
        let v: Vec<f64> = shot.split(',').map(|p| p.trim().parse().expect("a number")).collect();
        let [x, z, ex, ez, rise] = v[..] else { panic!("x,z,ex,ez,rise") };
        let generator = WorldGen::planet_only(seed, Preset::Normal, Zone::Temperate, PlanetSize::Small).in_edition(Edition::Catchments);
        let centre = ChunkPos::from_world(((x + ex) * 0.5) as i32, ((z + ez) * 0.5) as i32);
        let world = stream(generator, centre, 8, |_| {});
        let meshes = super::view_distance_repro::mesh_world(&world, &layers, &settings, centre, false).meshes;
        let ground = top(&world, ex as i32, ez as i32).max(SEA_LEVEL);
        let eye = DVec3::new(ex, f64::from(ground) + rise, ez);
        let at = DVec3::new(x, f64::from(top(&world, x as i32, z as i32).max(SEA_LEVEL)), z);
        photograph(device, queue, &textures, &settings, &meshes, eye, at, &format!("cover{n}"));
    }
}
