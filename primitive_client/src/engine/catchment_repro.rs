//! **The drainage networks photographed from the ground** (`worldgen::
//! catchments`): a confluence, and a river's lower reach at its full width,
//! in a small planet of the `Catchments` edition and the same ground in the
//! first edition -- through the real mesher and the real terrain shader.
//!
//! ```text
//! GPU_REPRO_DIR=C:/absolute/dir CATCHMENT_SHOTS="x,z,ax,az;..." \
//!     cargo test -p primitive_client --lib the_networks_from_the_ground -- --ignored --nocapture
//! ```
//!
//! Each shot is a world column of `WorldGen::planet_only(1337, .., Small)` and
//! the way the water runs there (`ax, az`, any length), as
//! `catchments_tests::probe_catchments` prints them; the eye stands up the
//! bank downstream of the place and a little to one side, looking back up
//! the river at it, so a confluence shows both arms coming in.

use super::gen_repro::{photograph, stream, top};
use super::*;
use glam::DVec3;
use primitive_shared::types::ChunkPos;
use primitive_shared::worldgen::{Edition, PlanetSize, Preset, WorldGen, Zone, SEA_LEVEL};

fn planet(edition: Edition) -> WorldGen {
    WorldGen::planet_only(1337, Preset::Normal, Zone::Temperate, PlanetSize::Small).in_edition(edition)
}

#[test]
#[ignore = "a tool: needs a GPU; photographs a confluence and a wide reach in both editions"]
fn the_networks_from_the_ground() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let shots = std::env::var("CATCHMENT_SHOTS").expect("CATCHMENT_SHOTS=\"x,z,ax,az;...\"");
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let settings = crate::settings::ClientSettings { render_distance_chunks: 8, fov_degrees: 75.0, msaa: 4, ..Default::default() };
    let textures = TextureManager::load(device, queue, assets, settings.anisotropy).expect("textures load");
    let layers = textures.face_layers();
    for (n, shot) in shots.split(';').filter(|s| !s.trim().is_empty()).enumerate() {
        let v: Vec<f64> = shot.split(',').map(|p| p.trim().parse().expect("a number")).collect();
        let [x, z, ax, az] = v[..] else { panic!("x,z,ax,az") };
        let length = ax.hypot(az);
        let (ax, az) = (ax / length, az / length);
        let centre = ChunkPos::from_world(x as i32, z as i32);
        for (tag, edition) in [("waves", Edition::Waves), ("catchments", Edition::Catchments)] {
            let world = stream(planet(edition), centre, 7, |_| {});
            let meshes = super::view_distance_repro::mesh_world(&world, &layers, &settings, centre, false).meshes;
            // Downstream sixty blocks and twenty to the side, up on the bank,
            // looking back up the water at the place.
            let (ex, ez) = (x + ax * 60.0 - az * 20.0, z + az * 60.0 + ax * 20.0);
            let ground = top(&world, ex as i32, ez as i32).max(SEA_LEVEL);
            let eye = DVec3::new(ex, f64::from(ground) + 14.0, ez);
            let at = DVec3::new(x - ax * 20.0, f64::from(SEA_LEVEL), z - az * 20.0);
            photograph(device, queue, &textures, &settings, &meshes, eye, at, &format!("shot{n}_{tag}"));
        }
    }
}
