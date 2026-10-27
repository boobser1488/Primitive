//! **Every player's face, close, from in front and from three quarters,
//! through the real pipeline.**
//!
//! ```text
//! GPU_REPRO_DIR=C:/Users/Admin/Documents/primitive-items-3d FACE_TAG=after \
//!     cargo test -p primitive_client --lib what_every_face_looks_like -- --ignored --nocapture
//! ```
//!
//! Written for "перерисуй лицо игрока": the face is seven texels by seven
//! (`tools/textures/skins.py`), and whether two eyes, a brow and a mouth read in that
//! is a question the net at 8x cannot answer -- the side shade, the light
//! from above and the grade all sit between the picture and the screen. So
//! the head is photographed the way another player sees it, a pace off, in
//! the noon sun: every skin side by side, a row from in front and a row
//! from three quarters. `FACE_TAG` names
//! the run, so a before and an after sit side by side in one directory.
//!
//! The figure is `player_model::append_rigged` from a standing `Pose`, as
//! `armour_repro` builds it; a child of `model_light_repro` for its rig and
//! its grass.

use super::*;
use crate::logic::player_pose::Pose;
use crate::logic::posture::Resting;

/// Where the figure stands, facing +X.
const STAND: Vec3 = Vec3::new(8.5, GROUND, 9.5);

#[test]
#[ignore = "a tool: needs a GPU; photographs every skin's face close to GPU_REPRO_DIR"]
fn what_every_face_looks_like() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    let tag = std::env::var("FACE_TAG").unwrap_or_else(|_| "now".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let textures = TextureManager::load(device, queue, assets(), 16).expect("textures load");
    let world = world(device, queue, &textures);
    let rig = Rig::new(device, queue, &textures, assets(), (240, 240), 4);
    rig.fov.set(28.0);
    let noon = 0.45f32;
    // The middle of the head: a tenth of a block under where the camera
    // of a standing player is, which is above the figure's painted eyes.
    let head = Resting::Standing.eye(STAND.as_dvec3()).as_vec3() - Vec3::Y * 0.1;
    let cameras = [Vec3::new(1.4, 0.05, 0.0), Vec3::new(1.0, 0.1, 0.98)];
    // One row a view, every skin side by side in it: a face that reads
    // on one skin and not on the next is only seen with the two adjacent
    // ("убедись, что лица одинаково читаются на всех тонах").
    let skins = crate::logic::player_model::SKINS as u32;
    let (w, h) = (240u32, 240u32);
    let mut sheet = image::RgbaImage::from_pixel((w + 4) * skins, (h + 4) * cameras.len() as u32, image::Rgba([30, 30, 30, 255]));
    for skin in 0..skins {
        for (row, camera) in cameras.iter().enumerate() {
            let pose = Pose { skin: skin as u8, ..Pose::default() };
            let rig_now = crate::logic::player_pose::rig(&pose);
            let mut g = Geometry::default();
            crate::logic::player_model::append_rigged(&pose, &rig_now, STAND - ORIGIN, [1.0; 3], &mut g.actor.0, &mut g.actor.1);
            let models = models(device, &g);
            rig.frame(Look::After, Quality::Balanced, true, &world, &models, (head + *camera, head), noon);
            image::imageops::replace(&mut sheet, &rig.read(), i64::from(skin * (w + 4)), i64::from(row as u32 * (h + 4)));
        }
    }
    let path = format!("{out}/faces_{tag}.png");
    sheet.save(&path).expect("write png");
    println!("{path}");
}
