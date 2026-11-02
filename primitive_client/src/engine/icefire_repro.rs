//! **The ice's country and the volcanoes photographed from the ground**
//! (`worldgen::glacial`, `worldgen::volcanoes`): a fjord, a stratovolcano
//! and its crater, in a small planet of the `Catchments` edition, through the
//! real mesher and the real terrain shader.
//!
//! ```text
//! GPU_REPRO_DIR=C:/absolute/dir ICEFIRE_SHOTS="x,z,ex,ez,up;..." \
//!     cargo test -p primitive_client --lib the_ice_and_the_fire_from_the_ground -- --ignored --nocapture
//! ```
//!
//! Each shot is a planet column to look at, a column to stand on and how far
//! over the ground there the eye is; the names carry `after`, or `before`
//! under `PRIMITIVE_ICE_FIRE=0`, which draws the same planet without them.

use super::gen_repro::{photograph, stream, top};
use super::*;
use glam::DVec3;
use primitive_shared::types::ChunkPos;
use primitive_shared::worldgen::{Edition, PlanetSize, Preset, WorldGen, Zone, SEA_LEVEL};

#[test]
#[ignore = "a tool: needs a GPU; photographs the shots it is given"]
fn the_ice_and_the_fire_from_the_ground() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let shots = std::env::var("ICEFIRE_SHOTS").expect("ICEFIRE_SHOTS=\"x,z,ex,ez,up;...\"");
    let tag = if std::env::var("PRIMITIVE_ICE_FIRE").is_ok_and(|v| v.trim() == "0") { "before" } else { "after" };
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let settings = crate::settings::ClientSettings { render_distance_chunks: 12, fov_degrees: 70.0, msaa: 4, ..Default::default() };
    let textures = TextureManager::load(device, queue, assets, settings.anisotropy).expect("textures load");
    let layers = textures.face_layers();
    for (n, shot) in shots.split(';').filter(|s| !s.trim().is_empty()).enumerate() {
        let v: Vec<f64> = shot.split(',').map(|p| p.trim().parse().expect("a number")).collect();
        let [x, z, ex, ez, up] = v[..] else { panic!("x,z,ex,ez,up") };
        let generator = WorldGen::planet_only(1337, Preset::Normal, Zone::Temperate, PlanetSize::Small).in_edition(Edition::Catchments);
        let centre = ChunkPos::from_world(((x + ex) / 2.0) as i32, ((z + ez) / 2.0) as i32);
        let world = stream(generator, centre, 11, |_| {});
        let meshes = super::view_distance_repro::mesh_world(&world, &layers, &settings, centre, false).meshes;
        let ground = top(&world, ex as i32, ez as i32).max(SEA_LEVEL);
        let eye = DVec3::new(ex, f64::from(ground) + up, ez);
        let aim = f64::from(top(&world, x as i32, z as i32).max(SEA_LEVEL));
        let at = DVec3::new(x, aim, z);
        photograph(device, queue, &textures, &settings, &meshes, eye, at, &format!("icefire{n}_{tag}"));
    }
}
