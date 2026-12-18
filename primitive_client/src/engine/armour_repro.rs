//! **Everything a player can wear, in every posture, through the real
//! pipeline.**
//!
//! ```text
//! GPU_REPRO_DIR=C:/Users/Admin/Documents/primitive-armour ARMOUR_TAG=after \
//!     cargo test -p primitive_client --lib every_garment_on_every_posture -- --ignored --nocapture
//! ```
//!
//! Written for "я мало проверял броню и одежду на игроках": one row a set of
//! clothes -- bare, leather, wool, cloth, fur with snowshoes, bronze, iron
//! with a rucksack, the tarred coat with a rucksack -- and one picture a
//! posture in it: standing from in front and from behind, walking, running,
//! crouched, seated (a stool, or the stern of a raft), astride, swimming,
//! asleep, crawling and fallen, and the wearer's own legs looked down at
//! from inside the body. `ARMOUR_TAG` names the run, so a before and an
//! after from two builds sit side by side in one directory.
//!
//! The figure is built by `player_model::append_rigged` from a `Pose` and
//! the rig `player_pose::rig` makes of it -- what `RemotePlayers` hands it --
//! and the first-person picture by an `OwnBody` stepped the way the frame
//! steps it. A child of `model_light_repro`, whose rig, world and grass it
//! borrows.

use super::*;
use crate::logic::own_body::{Moment, OwnBody};
use crate::logic::player_pose::Pose;
use crate::logic::posture::Resting;
use primitive_shared::equipment::slot_of;
use primitive_shared::protocol::{Outfit, PlayerState, Posture};
use primitive_shared::types::*;

/// Where the figure stands: open grass in the sun, facing +X.
const STAND: Vec3 = Vec3::new(8.5, GROUND, 9.5);

/// Every set of clothes, by name.
fn outfits() -> Vec<(&'static str, Outfit)> {
    let set = |blocks: &[BlockId]| {
        let mut outfit = Outfit::BARE;
        for &block in blocks {
            outfit.worn[slot_of(block).expect("wearable").index()] = block;
        }
        outfit
    };
    vec![
        ("bare", Outfit::BARE),
        ("leather", set(&[BLOCK_LEATHER_CAP, BLOCK_LEATHER_TUNIC, BLOCK_LEATHER_LEGGINGS, BLOCK_LEATHER_BOOTS])),
        ("wool", set(&[BLOCK_WOOL_CAP, BLOCK_WOOL_TUNIC, BLOCK_WOOL_LEGGINGS, BLOCK_WOOL_BOOTS])),
        ("cloth", set(&[BLOCK_CLOTH_CAP, BLOCK_CLOTH_TUNIC, BLOCK_CLOTH_TROUSERS, BLOCK_CLOTH_WRAPS])),
        ("fur", set(&[BLOCK_FUR_HOOD, BLOCK_FUR_CLOAK, BLOCK_WOOL_LEGGINGS, BLOCK_SNOWSHOES])),
        ("bronze", set(&[BLOCK_BRONZE_HELM, BLOCK_BRONZE_CUIRASS, BLOCK_BRONZE_GREAVES, BLOCK_BRONZE_BOOTS])),
        ("iron", set(&[BLOCK_IRON_HELM, BLOCK_IRON_CUIRASS, BLOCK_IRON_GREAVES, BLOCK_IRON_BOOTS, BLOCK_RUCKSACK])),
        ("tarred", set(&[BLOCK_TARRED_TUNIC, BLOCK_CLOTH_TROUSERS, BLOCK_LEATHER_BOOTS, BLOCK_RUCKSACK])),
    ]
}

/// One posture: how the pose is set, and where the camera is from the
/// middle of the figure.
type Setup = fn(&mut Pose);

fn postures() -> Vec<(&'static str, Setup, Vec3)> {
    let front = Vec3::new(2.2, 0.6, 2.0);
    let back = Vec3::new(-2.2, 0.6, -2.0);
    let side = Vec3::new(0.3, 0.3, 3.0);
    let above = Vec3::new(1.4, 2.4, 1.8);
    vec![
        ("stand", |_| {}, front),
        ("stand-back", |_| {}, back),
        ("walk", |p| {
            p.speed = crate::logic::player_model::WALKING;
            p.phase = 0.25;
        }, front),
        ("run", |p| {
            p.speed = crate::logic::player_model::WALKING * 1.5;
            p.phase = 0.25;
        }, side),
        ("crouch", |p| p.crouch = 1.0, front),
        ("sit", |p| p.posture = Posture::Sitting, front),
        ("ride", |p| p.posture = Posture::Mounted, side),
        ("swim", |p| {
            p.posture = Posture::Swimming;
            p.phase = 0.2;
        }, above),
        ("sleep", |p| p.posture = Posture::Lying, above),
        ("crawl", |p| p.posture = Posture::Crawling, above),
        ("fallen", |p| p.posture = Posture::Fallen, above),
    ]
}

/// The player, as their own line of a snapshot says them.
fn me(outfit: Outfit) -> PlayerState {
    PlayerState {
        id: 1,
        x: f64::from(STAND.x),
        y: f64::from(STAND.y),
        z: f64::from(STAND.z),
        yaw: 0.0,
        pitch: 0.0,
        on_ground: true,
        outfit,
        posture: Posture::Standing,
        gesture: Default::default(),
        limp: 0,
        limp_left: false,
        arms: 0,
        moved_at: 0,
        skin: 3,
        free_look: false,
    }
}

/// A row of pictures, left to right, with a dark line between them.
fn row(shots: &[image::RgbaImage]) -> image::RgbaImage {
    let (w, h) = (shots[0].width(), shots[0].height());
    let mut out = image::RgbaImage::from_pixel((w + 2) * shots.len() as u32, h, image::Rgba([30, 30, 30, 255]));
    for (i, shot) in shots.iter().enumerate() {
        image::imageops::replace(&mut out, shot, i64::from(i as u32 * (w + 2)), 0);
    }
    out
}

#[test]
#[ignore = "a tool: needs a GPU; photographs every set of clothes in every posture to GPU_REPRO_DIR"]
fn every_garment_on_every_posture() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    let tag = std::env::var("ARMOUR_TAG").unwrap_or_else(|_| "now".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let textures = TextureManager::load(device, queue, assets(), 16).expect("textures load");
    let world = world(device, queue, &textures);
    let rig = Rig::new(device, queue, &textures, assets(), (300, 400), 4);
    let layers = textures.face_layers();
    let noon = 0.45f32;
    let mut rows = Vec::new();
    for (name, outfit) in outfits() {
        let mut shots = Vec::new();
        rig.fov.set(48.0);
        for (_, setup, camera) in postures() {
            let mut pose = Pose { outfit, skin: 3, ..Pose::default() };
            setup(&mut pose);
            let rig_now = crate::logic::player_pose::rig(&pose);
            let mut g = Geometry::default();
            crate::logic::player_model::append_rigged(&pose, &rig_now, STAND - ORIGIN, [1.0; 3], &mut g.actor.0, &mut g.actor.1);
            crate::logic::player_model::append_rigged(&pose, &rig_now, STAND - ORIGIN, [1.0; 3], &mut g.figures.0, &mut g.figures.1);
            // Looked at where the figure is, whatever the posture made of it.
            let middle = g.actor.0.iter().map(|v| Vec3::from(v.position)).sum::<Vec3>() / g.actor.0.len() as f32 + ORIGIN;
            let models = models(device, &g);
            rig.frame(Look::After, Quality::Balanced, true, &world, &models, (middle + camera, middle), noon);
            shots.push(rig.read());
        }
        // **The wearer's own legs**, looked down at sixty degrees from inside
        // the body, a step into a walk.
        rig.fov.set(crate::settings::ClientSettings::default().fov_degrees);
        let own = me(outfit);
        let mut body = OwnBody::new();
        let pitch = -60f32.to_radians();
        let mut eye = Vec3::ZERO;
        for frame in 0..=90 {
            let feet = (STAND - Vec3::X * (90 - frame) as f32 / 60.0 * 2.0).as_dvec3();
            eye = Resting::Standing.eye(feet).as_vec3();
            body.step(
                1.0 / 60.0,
                &Moment {
                    feet,
                    look_yaw: 0.0,
                    pitch,
                    on_ground: true,
                    own: Some(&own),
                    horse_yaw: None,
                    oars_yaw: None,
                    free_look: None,
                    fov_y: rig.fov.get().to_radians(),
                },
            );
        }
        let mut g = Geometry::default();
        body.build_into(ORIGIN, &world.light, &mut g.actor.0, &mut g.actor.1);
        body.build_arms_into(ORIGIN, &world.light, &mut g.actor.0, &mut g.actor.1);
        // `ARMOUR_HELD=none` photographs the empty hand, which is most of a
        // player's early game and the case a first look at this sheet saw
        // magenta in.
        let held = match std::env::var("ARMOUR_HELD").as_deref() {
            Ok("none") => None,
            _ => Some(BLOCK_STONE_AXE),
        };
        crate::logic::hand::Hand::new().build_into(
            true,
            held,
            &layers,
            Some(&textures),
            crate::logic::entities::sampled_light(eye.as_dvec3(), &world.light),
            None,
            &mut g.hand.0,
            &mut g.hand.1,
        );
        let models = models(device, &g);
        let look = Vec3::new(pitch.cos(), pitch.sin(), 0.0);
        rig.frame(Look::After, Quality::Balanced, true, &world, &models, (eye, eye + look), noon);
        shots.push(rig.read());
        let line = row(&shots);
        let path = format!("{out}/{name}_{tag}.png");
        line.save(&path).expect("write png");
        println!("{path}");
        rows.push(line);
    }
    let (w, h) = (rows[0].width(), rows[0].height());
    let mut sheet = image::RgbaImage::from_pixel(w, (h + 2) * rows.len() as u32, image::Rgba([30, 30, 30, 255]));
    for (i, line) in rows.iter().enumerate() {
        image::imageops::replace(&mut sheet, line, 0, i64::from(i as u32 * (h + 2)));
    }
    let path = format!("{out}/sheet_{tag}.png");
    sheet.save(&path).expect("write sheet");
    println!("{path}");
    // Named, so a reader of the sheet knows its columns.
    let names: Vec<&str> = postures().iter().map(|(n, ..)| *n).chain(["first-person"]).collect();
    println!("columns: {}", names.join(", "));
}

/// **Clothing under armour**, for "сделай игроков голыми как в расте ... одежду
/// и возможность надеть ее под броню": one row a set -- naked, clothing only,
/// armour only, a shirt under bronze with a wool cloak and mittens, a quilted
/// jacket under iron with a grass cape and a rucksack, and a fur cloak and
/// mittens over clothing -- and in each row the figure from in
/// front and behind in four skins, and the first again with "Цензура наготы" off.
///
/// ```text
/// GPU_REPRO_DIR=C:/Users/Admin/Downloads/flatcraft/target/clothing \
///     cargo test -p primitive_client --lib clothing_under_armour -- --ignored --nocapture
/// ```
#[test]
#[ignore = "a tool: needs a GPU; photographs the clothing layer under armour to GPU_REPRO_DIR"]
fn clothing_under_armour() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let textures = TextureManager::load(device, queue, assets(), 16).expect("textures load");
    let world = world(device, queue, &textures);
    let rig = Rig::new(device, queue, &textures, assets(), (300, 400), 4);
    let noon = 0.45f32;
    let dress = |under: &[BlockId], over: &[BlockId]| {
        let mut outfit = Outfit::BARE;
        for &block in under.iter().chain(over) {
            outfit.put_on(block);
        }
        outfit
    };
    let clothes = [BLOCK_WOOL_CAP, BLOCK_CLOTH_TUNIC, BLOCK_WOOL_LEGGINGS, BLOCK_CLOTH_WRAPS];
    let bronze = [BLOCK_BRONZE_HELM, BLOCK_BRONZE_CUIRASS, BLOCK_BRONZE_GREAVES, BLOCK_BRONZE_BOOTS];
    let iron = [BLOCK_IRON_HELM, BLOCK_IRON_CUIRASS, BLOCK_IRON_GREAVES, BLOCK_IRON_BOOTS, BLOCK_RUCKSACK];
    let sets: Vec<(&str, Outfit)> = vec![
        ("naked", Outfit::BARE),
        ("clothing", dress(&clothes, &[BLOCK_LEATHER_SHOES])),
        ("armour", dress(&[], &bronze)),
        ("shirt-under-bronze-cloak-mittens", dress(&clothes, &[&bronze[..], &[BLOCK_WOOL_CLOAK, BLOCK_FUR_MITTENS]].concat())),
        (
            "jacket-under-iron-grass-cape",
            dress(&[BLOCK_LEATHER_CAP, BLOCK_QUILTED_JACKET, BLOCK_CLOTH_TROUSERS, BLOCK_WOOL_BOOTS], &[&iron[..], &[BLOCK_GRASS_CAPE]].concat()),
        ),
        (
            "fur-cloak-over-clothing",
            dress(
                &[BLOCK_CLOTH_CAP, BLOCK_WOOL_TUNIC, BLOCK_CLOTH_TROUSERS, BLOCK_CLOTH_WRAPS],
                &[BLOCK_FUR_HOOD, BLOCK_FUR_CLOAK, BLOCK_LEATHER_BOOTS, BLOCK_FUR_MITTENS],
            ),
        ),
    ];
    let front = Vec3::new(2.2, 0.6, 2.0);
    let back = Vec3::new(-2.2, 0.6, -2.0);
    let columns: [(u8, Vec3); 5] = [(3, front), (3, back), (1, front), (4, front), (7, front)];
    let mut rows = Vec::new();
    for (name, outfit) in &sets {
        let mut shots = Vec::new();
        rig.fov.set(48.0);
        for &(skin, camera) in &columns {
            let pose = Pose { outfit: *outfit, skin, ..Pose::default() };
            let rig_now = crate::logic::player_pose::rig(&pose);
            let mut g = Geometry::default();
            crate::logic::player_model::append_rigged(&pose, &rig_now, STAND - ORIGIN, [1.0; 3], &mut g.actor.0, &mut g.actor.1);
            crate::logic::player_model::append_rigged(&pose, &rig_now, STAND - ORIGIN, [1.0; 3], &mut g.figures.0, &mut g.figures.1);
            let middle = g.actor.0.iter().map(|v| Vec3::from(v.position)).sum::<Vec3>() / g.actor.0.len() as f32 + ORIGIN;
            let models = models(device, &g);
            rig.frame(Look::After, Quality::Balanced, true, &world, &models, (middle + camera, middle), noon);
            shots.push(rig.read());
        }
        // ...and the first skin again from in front with "Цензура наготы"
        // off (`player_model::set_censor_nudity`): the bare body under
        // whatever is worn.
        crate::logic::player_model::set_censor_nudity(false);
        let pose = Pose { outfit: *outfit, skin: 3, ..Pose::default() };
        let rig_now = crate::logic::player_pose::rig(&pose);
        let mut g = Geometry::default();
        crate::logic::player_model::append_rigged(&pose, &rig_now, STAND - ORIGIN, [1.0; 3], &mut g.actor.0, &mut g.actor.1);
        crate::logic::player_model::append_rigged(&pose, &rig_now, STAND - ORIGIN, [1.0; 3], &mut g.figures.0, &mut g.figures.1);
        crate::logic::player_model::set_censor_nudity(true);
        let middle = g.actor.0.iter().map(|v| Vec3::from(v.position)).sum::<Vec3>() / g.actor.0.len() as f32 + ORIGIN;
        let models = models(device, &g);
        rig.frame(Look::After, Quality::Balanced, true, &world, &models, (middle + front, middle), noon);
        shots.push(rig.read());
        let line = row(&shots);
        let path = format!("{out}/{name}.png");
        line.save(&path).expect("write png");
        println!("{path}");
        rows.push(line);
    }
    let (w, h) = (rows[0].width(), rows[0].height());
    let mut sheet = image::RgbaImage::from_pixel(w, (h + 2) * rows.len() as u32, image::Rgba([30, 30, 30, 255]));
    for (i, line) in rows.iter().enumerate() {
        image::imageops::replace(&mut sheet, line, 0, i64::from(i as u32 * (h + 2)));
    }
    let path = format!("{out}/figures_sheet.png");
    sheet.save(&path).expect("write sheet");
    println!("{path}");
}
