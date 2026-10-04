//! **The player's own body, from inside it, through the real pipeline.**
//!
//! ```text
//! GPU_REPRO_DIR=C:/Users/Admin/Downloads/flatcraft/shots/first-person-body \
//!     cargo test -p primitive_client --lib what_the_eye_sees_of_its_own_body -- --ignored --nocapture
//! ```
//!
//! Written for "сделай так, чтобы было видно тело от первого лица". Every
//! picture is the game's own path: an `OwnBody` stepped frame by frame by
//! `step` from a snapshot line and a moving pair of feet, built into the
//! actor mesh by `build_into`, and drawn by the actor pipeline beside the
//! hand the frame draws in view space -- looking down standing, mid-stride,
//! crouched at a dig, astride a horse, swimming, in bed; and looking ahead
//! standing and riding, where nothing of the body may be in the picture.
//! `standing-down-without` is the same look with the switch off: the
//! "before"; `standing-down-bare` is it with nothing worn.
//!
//! The rig draws no water (`model_light_repro` draws the solid and the
//! cut-out passes only), so the swimmer is over the floor of an empty pool
//! at the depth the water would float them.
//!
//! A child of `model_light_repro`, whose rig, world and grass it borrows.

use super::*;
use crate::logic::own_body::{Moment, OwnBody};
use crate::logic::posture::Resting;
use primitive_shared::equipment::Slot;
use primitive_shared::protocol::{Outfit, PlayerState, Posture};
use primitive_shared::types::{
    BLOCK_LEATHER_BOOTS, BLOCK_LEATHER_TUNIC, BLOCK_RUCKSACK, BLOCK_STONE_AXE, BLOCK_STONE_PICKAXE, BLOCK_WATER,
    BLOCK_WOOL_LEGGINGS,
};

const FPS: f32 = 60.0;

/// Where the player stands: on open grass in the sun, facing +X.
const STAND: Vec3 = Vec3::new(8.5, GROUND, 9.5);

/// The pool the swimmer is in: three deep under the grass, emptied of
/// everything but water the rig does not draw.
fn pool() -> Vec<(usize, usize, usize, BlockId)> {
    let mut out = Vec::new();
    for x in 3..=9 {
        for z in 1..=4 {
            for y in 1..=3 {
                out.push((x, y, z, BLOCK_WATER));
            }
        }
    }
    out
}

fn dressed(holding: BlockId) -> Outfit {
    let mut outfit = Outfit::BARE;
    outfit.worn[Slot::Chest.index()] = BLOCK_LEATHER_TUNIC;
    outfit.worn[Slot::Legs.index()] = BLOCK_WOOL_LEGGINGS;
    outfit.worn[Slot::Feet.index()] = BLOCK_LEATHER_BOOTS;
    outfit.worn[Slot::Back.index()] = BLOCK_RUCKSACK;
    outfit.holding = holding;
    outfit
}

/// The player, as their own line of a snapshot says them.
fn me(posture: Posture, outfit: Outfit, feet: Vec3, yaw: f32, digging: bool) -> PlayerState {
    let mut state = PlayerState {
        id: 1,
        x: f64::from(feet.x),
        y: f64::from(feet.y),
        z: f64::from(feet.z),
        yaw,
        pitch: 0.0,
        on_ground: true,
        outfit,
        posture,
        gesture: Default::default(),
        limp: 0,
        limp_left: false,
        arms: 0,
        moved_at: 0,
        skin: 3,
    };
    state.gesture.digging = digging;
    state
}

/// One shot: what is set up, and where the eye looks.
struct Shot {
    name: &'static str,
    posture: Posture,
    feet: Vec3,
    /// Blocks a second along +X, for a walk.
    speed: f32,
    yaw: f32,
    pitch: f32,
    digging: bool,
    horse: bool,
    body: bool,
    /// Nothing worn: the skin's own legs and feet, told apart from the
    /// torso, where a tunic, leggings and boots of one leather run together.
    bare: bool,
}

const fn shot(name: &'static str, posture: Posture, feet: Vec3, pitch: f32) -> Shot {
    Shot { name, posture, feet, speed: 0.0, yaw: 0.0, pitch, digging: false, horse: false, body: true, bare: false }
}

#[test]
#[ignore = "a tool: needs a GPU; photographs the first-person body to GPU_REPRO_DIR"]
fn what_the_eye_sees_of_its_own_body() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let textures = TextureManager::load(device, queue, assets(), 16).expect("textures load");
    let world = world_with(device, queue, &textures, &pool());
    let rig = Rig::new(device, queue, &textures, assets(), (960, 540), 4);
    let layers = textures.face_layers();
    let noon = 0.5f32;
    let down = -1.25f32;
    let rider = STAND + Vec3::Y * primitive_shared::horse::RIDER_LIFT;
    // Feet a block and a third under the water line, where a swimmer floats.
    let swimmer = Vec3::new(6.5, GROUND - 1.3, 2.5);
    // The middle of the bed by the reference row, its head to the north.
    let bed = Vec3::new(14.5, GROUND + 0.5625, 5.0);
    let shots = [
        shot("standing-down", Posture::Standing, STAND, down),
        Shot { body: false, ..shot("standing-down-without", Posture::Standing, STAND, down) },
        Shot { bare: true, ..shot("standing-down-bare", Posture::Standing, STAND, down) },
        Shot { speed: crate::logic::player_model::WALKING, ..shot("walking-down", Posture::Standing, STAND, down) },
        Shot { digging: true, pitch: -1.35, ..shot("crouching-down", Posture::Standing, STAND, -1.35) },
        Shot { horse: true, ..shot("riding-down", Posture::Mounted, rider, down) },
        shot("swimming-down", Posture::Swimming, swimmer, down),
        Shot { yaw: -std::f32::consts::FRAC_PI_2, ..shot("lying-in-bed", Posture::Lying, bed, crate::logic::posture::LYING_PITCH) },
        shot("standing-ahead", Posture::Standing, STAND, 0.0),
        Shot { speed: crate::logic::player_model::WALKING, ..shot("walking-ahead", Posture::Standing, STAND, 0.0) },
        Shot { horse: true, ..shot("riding-ahead", Posture::Mounted, rider, 0.0) },
    ];
    let mut taken = Vec::new();
    for s in &shots {
        let held = if s.digging { BLOCK_STONE_PICKAXE } else { BLOCK_STONE_AXE };
        let outfit = if s.bare { Outfit { holding: held, ..Outfit::BARE } } else { dressed(held) };
        // A sleeper's snapshot yaw is the way their head lies; the eye looks
        // the other way, down the bed (`Resting::look_on_lying_down`).
        let own = me(s.posture, outfit, s.feet, s.yaw, s.digging);
        let resting = match s.posture {
            Posture::Mounted => Resting::Astride,
            Posture::Lying => Resting::Lying { head_yaw: s.yaw },
            _ => Resting::Standing,
        };
        let look_yaw = if s.posture == Posture::Lying { s.yaw + std::f32::consts::PI } else { 0.0 };
        // A second and a half of frames, walking if it walks, ending where
        // the shot stands: the stride is caught mid-step, the crouch is
        // down, the body has come round to the look.
        let mut body = OwnBody::new();
        let frames = (1.5 * FPS) as usize;
        let mut eye = Vec3::ZERO;
        for frame in 0..=frames {
            let behind = (frames - frame) as f32 / FPS * s.speed;
            let feet = (s.feet - Vec3::X * behind).as_dvec3();
            eye = resting.eye(feet).as_vec3();
            body.step(
                1.0 / FPS,
                &Moment {
                    feet,
                    eye: eye.as_dvec3(),
                    look_yaw,
                    pitch: s.pitch,
                    on_ground: true,
                    own: Some(&own),
                    horse_yaw: s.horse.then_some(0.0),
                },
            );
        }
        let mut g = Geometry::default();
        if s.horse {
            // A saddled horse under the rider, as the network would leave
            // it, facing +X the way the rider does.
            let mut entities = Entities::default();
            entities.set_tick_rate(20.0);
            let state = EntityState {
                id: 40,
                x: f64::from(STAND.x),
                y: f64::from(GROUND + Species::Horse.height() * 0.5),
                z: f64::from(STAND.z),
                kind: EntityKind::Animal {
                    species: Species::Horse,
                    yaw: 0.0,
                    hurt: 0.0,
                    attitude: primitive_shared::protocol::Attitude::Easy,
                    growth: u8::MAX,
                    tack: primitive_shared::horse::TACK_SADDLE | primitive_shared::horse::TACK_RIDDEN,
                    glance: 0,
                },
            };
            entities.apply_snapshot(1, std::slice::from_ref(&state));
            entities.apply_snapshot(2, std::slice::from_ref(&state));
            entities.build_meshes_into(
                ORIGIN,
                &layers,
                &world.light,
                Some(&textures),
                &mut g.entity.0,
                &mut g.entity.1,
                &mut g.item.0,
                &mut g.item.1,
            );
        }
        if s.body {
            body.build_into(ORIGIN, &world.light, &mut g.actor.0, &mut g.actor.1);
        }
        // The hand, as the frame draws it over everything: the body under
        // it must not be a second pair of arms.
        crate::logic::hand::Hand::new().build_into(
            true,
            Some(outfit.holding),
            &layers,
            Some(&textures),
            crate::logic::entities::sampled_light(eye.as_dvec3(), &world.light),
            None,
            &mut g.hand.0,
            &mut g.hand.1,
        );
        let models = models(device, &g);
        let look = Vec3::new(look_yaw.cos() * s.pitch.cos(), s.pitch.sin(), look_yaw.sin() * s.pitch.cos());
        rig.frame(Look::After, Quality::Balanced, true, &world, &models, (eye, eye + look), noon);
        let picture = rig.read();
        let path = format!("{out}/{}.png", s.name);
        picture.save(&path).expect("write png");
        println!("{path}");
        taken.push(picture);
    }
    let all: Vec<&image::RgbaImage> = taken.iter().collect();
    let path = format!("{out}/sheet.png");
    sheet(&all).save(&path).expect("write sheet");
    println!("{path}");
}
