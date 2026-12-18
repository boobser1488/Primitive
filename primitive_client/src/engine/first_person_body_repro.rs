//! **The player's own body, from inside it, through the real pipeline.**
//!
//! ```text
//! GPU_REPRO_DIR=C:/Users/Admin/Downloads/flatcraft/shots/first-person-body \
//!     cargo test -p primitive_client --lib what_the_eye_sees_of_its_own_body -- --ignored --nocapture
//! ```
//!
//! Written for "сделай так, чтобы было видно тело от первого лица", and
//! taken again for "у тебя сломана вся логика первого лица" -- the figure
//! everybody else sees, less its head, stood behind the eye until its
//! shoulders are under the frame (`own_body`,
//! `the_body_as_the_mod_draws_it`). Every
//! picture is the game's own path: an `OwnBody` stepped frame by frame by
//! `step` from a snapshot line and a moving pair of feet, built into the
//! actor mesh by `build_into`, and drawn by the actor pipeline beside the
//! hand the frame draws in view space, at the game's default field of view
//! -- sixty degrees down and straight down, standing, mid-stride, crouched
//! at a dig and astride a horse; and looking level, where nothing of the
//! body may be in the picture. `standing-90-without` is the same look with
//! the switch off: the "before". The `rider-*` pictures are the rider as
//! everybody else sees them, from the side, the front and the back, and
//! from the side at a trot at the top of a rise.
//!
//! A child of `model_light_repro`, whose rig, world and grass it borrows.

use super::*;
use crate::logic::own_body::{Moment, OwnBody};
use crate::logic::posture::Resting;
use primitive_shared::equipment::Slot;
use primitive_shared::protocol::{Outfit, PlayerState, Posture};
use primitive_shared::types::{
    BLOCK_LEATHER_BOOTS, BLOCK_LEATHER_TUNIC, BLOCK_RUCKSACK, BLOCK_STONE_AXE, BLOCK_STONE_PICKAXE,
    BLOCK_WOOL_LEGGINGS,
};

const FPS: f32 = 60.0;

/// Where the player stands: on open grass in the sun, facing +X.
const STAND: Vec3 = Vec3::new(8.5, GROUND, 9.5);

/// A wall three blocks high along x = 7, and where a player stands with
/// their back against it: the collider's back a hundredth off its face.
const WALLED: [(usize, usize, usize, BlockId); 18] = {
    let mut out = [(7, 4, 7, BLOCK_COBBLESTONE); 18];
    let mut i = 0;
    while i < 18 {
        out[i] = (7, 4 + i % 3, 7 + i / 3, BLOCK_COBBLESTONE);
        i += 1;
    }
    out
};
const AGAINST: Vec3 = Vec3::new(8.0 + primitive_shared::geometry::PLAYER_HALF_WIDTH + 0.01, GROUND, 9.5);

pub(super) fn dressed(holding: BlockId) -> Outfit {
    let mut outfit = Outfit::BARE;
    outfit.worn[Slot::Chest.index()] = BLOCK_LEATHER_TUNIC;
    outfit.worn[Slot::Legs.index()] = BLOCK_WOOL_LEGGINGS;
    outfit.worn[Slot::Feet.index()] = BLOCK_LEATHER_BOOTS;
    outfit.worn[Slot::Back.index()] = BLOCK_RUCKSACK;
    outfit.holding = holding;
    outfit
}

/// The player, as their own line of a snapshot says them.
pub(super) fn me(posture: Posture, outfit: Outfit, feet: Vec3, yaw: f32, digging: bool) -> PlayerState {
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
        free_look: false,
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
    /// Not the first person at all: the rider as somebody else sees them,
    /// from this far off the rider's feet -- the side, the front, the back.
    third: Option<Vec3>,
    /// The time of day: noon, or a low sun for a shadow long enough to see
    /// ("добавь тень от игрока").
    hour: f32,
    /// What the hand is doing: a blow caught at this phase, or a bow at
    /// full draw with an arrow on it.
    swing: Option<f32>,
    bow: bool,
    /// Standing with the back to a wall three blocks high (`WALLED`): the
    /// body the eye sees may not stand off the collider into it.
    wall: bool,
}

const fn shot(name: &'static str, posture: Posture, feet: Vec3, pitch: f32) -> Shot {
    Shot { name, posture, feet, speed: 0.0, yaw: 0.0, pitch, digging: false, horse: false, body: true, bare: false, third: None, hour: 0.5, swing: None, bow: false, wall: false }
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
    let world = world(device, queue, &textures);
    let walled = world_with(device, queue, &textures, &WALLED);
    let rig = Rig::new(device, queue, &textures, assets(), (960, 540), 4);
    // What a player sees: the game's own default field of view, not the
    // rig's wider one.
    // `FIRST_PERSON_FOV=<degrees>` for the field of a report's machine: the
    // owner plays at a hundred, where a look down takes in the chest a
    // seventy-degree frame leaves out.
    rig.fov.set(
        std::env::var("FIRST_PERSON_FOV")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(crate::settings::ClientSettings::default().fov_degrees),
    );
    // `FIGURE_SHADOWS=0`: the players' figures left out of the shadow pass,
    // as it was before "добавь тень от игрока" -- the "before" of the
    // shadow pictures from this one binary.
    let casting = std::env::var("FIGURE_SHADOWS").as_deref() != Ok("0");
    rig.cast_figures.set(casting);
    let layers = textures.face_layers();
    // Sixty degrees down, and straight down less a degree: `look_at` has no
    // up for a look along it.
    let (sixty, plumb) = (-60f32.to_radians(), -89f32.to_radians());
    let half = -45f32.to_radians();
    let walking = crate::logic::player_model::WALKING;
    let rider = STAND + Vec3::Y * primitive_shared::horse::RIDER_LIFT;
    let shots = [
        shot("standing-45", Posture::Standing, STAND, half),
        shot("standing-60", Posture::Standing, STAND, sixty),
        shot("standing-75", Posture::Standing, STAND, -75f32.to_radians()),
        Shot { wall: true, ..shot("wall-behind-60", Posture::Standing, AGAINST, sixty) },
        Shot { wall: true, ..shot("wall-behind-90", Posture::Standing, AGAINST, plumb) },
        shot("standing-90", Posture::Standing, STAND, plumb),
        Shot { body: false, ..shot("standing-90-without", Posture::Standing, STAND, plumb) },
        shot("standing-level", Posture::Standing, STAND, 0.0),
        shot("standing-20", Posture::Standing, STAND, -20f32.to_radians()),
        Shot { swing: Some(0.35), ..shot("swing-wind-20", Posture::Standing, STAND, -20f32.to_radians()) },
        Shot { swing: Some(0.7), ..shot("swing-land-20", Posture::Standing, STAND, -20f32.to_radians()) },
        Shot { swing: Some(0.7), ..shot("swing-land-60", Posture::Standing, STAND, sixty) },
        Shot { bow: true, ..shot("bow-drawn-level", Posture::Standing, STAND, 0.0) },
        Shot { bow: true, ..shot("bow-drawn-20", Posture::Standing, STAND, -20f32.to_radians()) },
        Shot { bow: true, ..shot("bow-drawn-60", Posture::Standing, STAND, sixty) },
        Shot { bow: true, ..shot("bow-drawn-level-half", Posture::Standing, STAND, 0.0) },
        Shot { bare: true, ..shot("bare-60", Posture::Standing, STAND, sixty) },
        Shot { speed: walking, ..shot("walking-45", Posture::Standing, STAND, half) },
        Shot { speed: walking, ..shot("walking-60", Posture::Standing, STAND, sixty) },
        Shot { speed: walking, ..shot("walking-90", Posture::Standing, STAND, plumb) },
        Shot { digging: true, ..shot("crouching-60", Posture::Standing, STAND, sixty) },
        Shot { digging: true, ..shot("crouching-90", Posture::Standing, STAND, plumb) },
        Shot { hour: 0.38, ..shot("shadow-morning-60", Posture::Standing, STAND, sixty) },
        Shot { hour: 0.62, ..shot("shadow-afternoon-60", Posture::Standing, STAND, sixty) },
        Shot { hour: 0.62, speed: walking, ..shot("shadow-afternoon-walking-45", Posture::Standing, STAND, half) },
        Shot { hour: 0.38, third: Some(Vec3::new(2.6, 1.8, 3.2)), ..shot("figure-outside-morning", Posture::Standing, STAND, 0.0) },
        Shot { hour: 0.62, third: Some(Vec3::new(2.6, 1.8, 3.2)), ..shot("figure-outside-afternoon", Posture::Standing, STAND, 0.0) },
        Shot { hour: 0.38, third: Some(Vec3::new(0.8, 5.5, 0.6)), ..shot("figure-above-morning", Posture::Standing, STAND, 0.0) },
        Shot { hour: 0.62, third: Some(Vec3::new(0.8, 5.5, 0.6)), ..shot("figure-above-afternoon", Posture::Standing, STAND, 0.0) },
        // The figure from in front, dressed and bare: the legs' gap and the
        // garments on them, which must move with the legs (88f9ab2).
        Shot { third: Some(Vec3::new(2.0, 0.6, 0.05)), ..shot("figure-front", Posture::Standing, STAND, 0.0) },
        Shot { bare: true, third: Some(Vec3::new(2.0, 0.6, 0.05)), ..shot("figure-front-bare", Posture::Standing, STAND, 0.0) },
        Shot { horse: true, ..shot("riding-60", Posture::Mounted, rider, sixty) },
        Shot { horse: true, ..shot("riding-90", Posture::Mounted, rider, plumb) },
        Shot { horse: true, ..shot("riding-level", Posture::Mounted, rider, 0.0) },
        Shot { horse: true, third: Some(Vec3::new(0.3, 0.2, 3.4)), ..shot("rider-side", Posture::Mounted, rider, 0.0) },
        Shot { horse: true, third: Some(Vec3::new(3.6, 0.3, 0.4)), ..shot("rider-front", Posture::Mounted, rider, 0.0) },
        Shot { horse: true, third: Some(Vec3::new(-3.6, 0.5, 0.4)), ..shot("rider-back", Posture::Mounted, rider, 0.0) },
        Shot {
            horse: true,
            speed: primitive_shared::horse::TROT,
            third: Some(Vec3::new(0.3, 0.2, 3.4)),
            ..shot("rider-side-trotting", Posture::Mounted, rider, 0.0)
        },
    ];
    let mut taken = Vec::new();
    for s in &shots {
        let held = if s.bow {
            primitive_shared::arms::BLOCK_BOW
        } else if s.digging {
            BLOCK_STONE_PICKAXE
        } else {
            BLOCK_STONE_AXE
        };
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
        let world = if s.wall { &walled } else { &world };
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
                    look_yaw,
                    pitch: s.pitch,
                    on_ground: true,
                    own: Some(&own),
                    horse_yaw: s.horse.then_some(0.0),
                    oars_yaw: None,
                    free_look: None,
                    fov_y: rig.fov.get().to_radians(),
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
        if let Some(off) = s.third {
            // The figure everybody else is drawn as, mid-stride if it is
            // going anywhere: a quarter of the way in is the top of a rise.
            let pose = crate::logic::player_pose::Pose {
                posture: s.posture,
                speed: s.speed,
                phase: 0.25,
                outfit,
                skin: 3,
                ..crate::logic::player_pose::Pose::default()
            };
            let rig_now = crate::logic::player_pose::rig(&pose);
            crate::logic::player_model::append_rigged(&pose, &rig_now, s.feet - ORIGIN, [1.0; 3], &mut g.actor.0, &mut g.actor.1);
            crate::logic::player_model::append_rigged(&pose, &rig_now, s.feet - ORIGIN, [1.0; 3], &mut g.figures.0, &mut g.figures.1);
            let models = models(device, &g);
            let at = s.feet + Vec3::Y * 0.3;
            rig.frame(Look::After, Quality::Balanced, true, world, &models, (s.feet + off, at), s.hour);
            let picture = rig.read();
            let path = format!("{out}/{}.png", s.name);
            picture.save(&path).expect("write png");
            println!("{path}");
            taken.push(picture);
            continue;
        }
        if s.body {
            body.build_into(ORIGIN, &world.light, &mut g.actor.0, &mut g.actor.1);
            body.build_into(ORIGIN, &world.light, &mut g.trunk.0, &mut g.trunk.1);
            body.build_arms_into(ORIGIN, &world.light, &mut g.actor.0, &mut g.actor.1);
            body.build_shadow_into(ORIGIN, &mut g.figures.0, &mut g.figures.1);
            g.own_figure = true;
        }
        // The hand, as the frame draws it over everything, and the arms of
        // the body holding what is held (`OwnBody::build_hands_into`) --
        // `FIRST_PERSON_ARMS=0` leaves them out and the view model holds
        // it, as it did: the "before" from this one binary.
        let mut hand = crate::logic::hand::Hand::new();
        if let Some(phase) = s.swing {
            hand.freeze(phase);
        }
        if s.bow {
            hand.nock(Some(primitive_shared::arms::BLOCK_FLINT_ARROW));
            // Half a second at full draw; `-half` shots hold the string
            // half way, which is where a drawing hand is in the frame.
            let draw = if s.name.ends_with("-half") { 0.4 } else { 1.0 };
            for _ in 0..30 {
                hand.set_arms(Some(draw), None, 1.0 / FPS);
            }
        }
        let arms = s.body && std::env::var("FIRST_PERSON_ARMS").as_deref() != Ok("0");
        hand.set_body_holds(arms);
        hand.build_into(
            true,
            Some(outfit.holding),
            &layers,
            Some(&textures),
            crate::logic::entities::sampled_light(eye.as_dvec3(), &world.light),
            None,
            &mut g.hand.0,
            &mut g.hand.1,
        );
        let look = Vec3::new(look_yaw.cos() * s.pitch.cos(), s.pitch.sin(), look_yaw.sin() * s.pitch.cos());
        if arms {
            let to_world = glam::Mat4::look_to_rh(eye - ORIGIN, look, Vec3::Y).inverse();
            let mut hands = crate::logic::own_body::FirstPersonHands::default();
            body.build_hands_into(
                ORIGIN,
                &world.light,
                to_world,
                rig.fov.get().to_radians(),
                hand.body_motion(Some(outfit.holding)),
                Some(outfit.holding),
                &layers,
                Some(&textures),
                &mut hands,
            );
            g.arms = hands.arms;
            g.held = hands.held;
            g.held_items = hands.items;
        }
        let models = models(device, &g);
        if s.name == "shadow-afternoon-60" {
            // **What the figure costs the shadow pass**: the pass alone, a
            // few hundred times, without the figure and with it, on this
            // scene -- one binary, so nothing else differs.
            rig.shadow_repeats.set(400);
            for cast in [false, true, false, true] {
                rig.cast_figures.set(cast);
                rig.frame(Look::After, Quality::Balanced, true, world, &models, (eye, eye + look), s.hour);
                println!("[shadow pass] figures {}: {:.4} ms", if cast { "cast" } else { "left out" }, rig.shadow_ms.get());
            }
            rig.shadow_repeats.set(0);
            rig.cast_figures.set(casting);
        }
        rig.frame(Look::After, Quality::Balanced, true, world, &models, (eye, eye + look), s.hour);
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

/// Where the size, the turn and the feet pictures stand: a pillar two
/// blocks high to measure a figure against, a step of a whole block beside
/// a slab, and a slab on the grass.
const PILLAR: (usize, usize) = (11, 10);
const STEP: (usize, usize) = (5, 2);
const SLAB: (usize, usize) = (5, 6);

fn size_world() -> Vec<(usize, usize, usize, BlockId)> {
    use primitive_shared::types::{BLOCK_COBBLESTONE, BLOCK_TILE_SLAB};
    vec![
        (PILLAR.0, 4, PILLAR.1, BLOCK_COBBLESTONE),
        (PILLAR.0, 5, PILLAR.1, BLOCK_COBBLESTONE),
        // The step: a whole block, and a slab beside it, so the step up from
        // the slab is half a block -- a stair's rise.
        (STEP.0, 4, STEP.1, BLOCK_COBBLESTONE),
        (STEP.0, 4, STEP.1 + 1, BLOCK_TILE_SLAB),
        (SLAB.0, 4, SLAB.1, BLOCK_TILE_SLAB),
    ]
}

/// **"игроки какие-то маленькие и узенькие", "ноги слиты в один
/// прямоугольник", "поворот какой-то казуальный".**
///
/// ```text
/// GPU_REPRO_DIR=C:/Users/Admin/Downloads/flatcraft/shots/body-size SIZE_TAG=after \
///     cargo test -p primitive_client --lib how_big_a_body_is_and_where_its_feet_stand -- --ignored --nocapture
/// ```
///
/// A figure beside a pillar two blocks high, from the front and the side;
/// the eye's own body looking down on flat grass, astride the edge of a
/// step and of a slab; a figure part of the way round after a look turned a
/// right angle. `SIZE_TAG` names the run, so a before and an after sit side
/// by side in one directory.
#[test]
#[ignore = "a tool: needs a GPU; photographs a figure's size, its feet and its turn to GPU_REPRO_DIR"]
fn how_big_a_body_is_and_where_its_feet_stand() {
    use crate::logic::player_pose::{Animator, Drive, Pose};
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    let tag = std::env::var("SIZE_TAG").unwrap_or_else(|_| "now".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let textures = TextureManager::load(device, queue, assets(), 16).expect("textures load");
    let world = world_with(device, queue, &textures, &size_world());
    let rig = Rig::new(device, queue, &textures, assets(), (960, 540), 4);
    let noon = 0.5f32;
    let mut taken = Vec::new();
    let mut save = |name: &str, picture: image::RgbaImage| {
        let path = format!("{out}/{tag}-{name}.png");
        picture.save(&path).expect("write png");
        println!("{path}");
        taken.push(picture);
    };

    // ---- the figure beside the pillar, front and side ----
    rig.fov.set(40.0);
    let feet = Vec3::new(PILLAR.0 as f32 - 0.7, GROUND, PILLAR.1 as f32 + 0.5);
    let camera = (Vec3::new(feet.x + 0.6, GROUND + 1.1, feet.z + 4.6), Vec3::new(feet.x + 0.6, GROUND + 0.95, feet.z));
    for (name, yaw, outfit) in [
        ("figure-front", std::f32::consts::FRAC_PI_2, Outfit::BARE),
        ("figure-side", 0.0, Outfit::BARE),
        ("figure-front-dressed", std::f32::consts::FRAC_PI_2, dressed(BLOCK_STONE_AXE)),
    ] {
        let pose = Pose { yaw, outfit, skin: 3, ..Pose::default() };
        let mut g = Geometry::default();
        let rig_now = crate::logic::player_pose::rig(&pose);
        crate::logic::player_model::append_rigged(&pose, &rig_now, feet - ORIGIN, [1.0; 3], &mut g.actor.0, &mut g.actor.1);
        let models = models(device, &g);
        rig.frame(Look::After, Quality::Balanced, true, &world, &models, camera, noon);
        save(name, rig.read());
    }

    // ---- a figure turning: a look a right angle round, at three moments ----
    for (name, seconds) in [("turn-0.15s", 0.15f32), ("turn-0.4s", 0.4), ("turn-1.2s", 1.2)] {
        let mut animator = Animator::new();
        let start = Drive { look_yaw: std::f32::consts::FRAC_PI_2, skin: 3, ..Drive::default() };
        animator.step(1.0 / FPS, &start);
        let turned = Drive { look_yaw: 0.0, ..start };
        let frames = (seconds * FPS) as usize;
        let mut shown = animator.shown(1.0 / FPS);
        for _ in 0..frames {
            animator.step(1.0 / FPS, &turned);
            shown = animator.shown(1.0 / FPS);
        }
        let pose = animator.pose();
        let mut g = Geometry::default();
        crate::logic::player_model::append_rigged(&pose, &shown, feet - ORIGIN, [1.0; 3], &mut g.actor.0, &mut g.actor.1);
        let models = models(device, &g);
        rig.frame(Look::After, Quality::Balanced, true, &world, &models, camera, noon);
        save(name, rig.read());
    }

    // ---- a free look, from outside: the head a right angle round, the body
    // held where the keys walk ----
    {
        let mut animator = Animator::new();
        let drive = Drive { look_yaw: std::f32::consts::FRAC_PI_2, skin: 3, ..Drive::default() };
        animator.step(1.0 / FPS, &drive);
        let looking = Drive { look_yaw: std::f32::consts::FRAC_PI_2 + 1.6, free_look: true, ..drive };
        let mut shown = animator.shown(1.0 / FPS);
        for _ in 0..(FPS as usize) {
            animator.step(1.0 / FPS, &looking);
            shown = animator.shown(1.0 / FPS);
        }
        let pose = animator.pose();
        let mut g = Geometry::default();
        crate::logic::player_model::append_rigged(&pose, &shown, feet - ORIGIN, [1.0; 3], &mut g.actor.0, &mut g.actor.1);
        let models = models(device, &g);
        rig.frame(Look::After, Quality::Balanced, true, &world, &models, camera, noon);
        save("free-look", rig.read());
    }

    // ---- the eye's own body, looking down, on flat ground, a step, a slab ----
    rig.fov.set(crate::settings::ClientSettings::default().fov_degrees);
    let down = -70f32.to_radians();
    for (name, feet) in [
        ("fp-flat", STAND),
        // Across the edge between the block and the slab: the left foot
        // over the block, the right over the slab half a block lower.
        ("fp-step", Vec3::new(STEP.0 as f32 + 0.5, GROUND + 1.0, STEP.1 as f32 + 1.0)),
        // Across the slab's edge: the left foot on it, the right on grass.
        ("fp-slab", Vec3::new(SLAB.0 as f32 + 0.5, GROUND + 0.5, SLAB.1 as f32 + 1.0)),
    ] {
        let own = me(Posture::Standing, Outfit { holding: BLOCK_STONE_AXE, ..Outfit::BARE }, feet, 0.0, false);
        let mut body = OwnBody::new();
        let mut eye = Vec3::ZERO;
        for _ in 0..=(FPS as usize) {
            eye = crate::logic::posture::Resting::Standing.eye(feet.as_dvec3()).as_vec3();
            body.step(
                1.0 / FPS,
                &Moment {
                    feet: feet.as_dvec3(),
                    look_yaw: 0.0,
                    pitch: down,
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
        body.build_into(ORIGIN, &world.light, &mut g.trunk.0, &mut g.trunk.1);
        body.build_arms_into(ORIGIN, &world.light, &mut g.actor.0, &mut g.actor.1);
        let models = models(device, &g);
        let look = Vec3::new(down.cos(), down.sin(), 0.0);
        rig.frame(Look::After, Quality::Balanced, true, &world, &models, (eye, eye + look), noon);
        save(name, rig.read());
    }
    let all: Vec<&image::RgbaImage> = taken.iter().collect();
    let path = format!("{out}/{tag}-sheet.png");
    sheet(&all).save(&path).expect("write sheet");
    println!("{path}");
}

/// One moment of the hands at work, for `the_eye_s_hands_at_work`.
struct Work {
    name: &'static str,
    held: BlockId,
    /// Blocks a second along +X for the second and a half before the shot.
    speed: f32,
    /// Frames past the settle: another phase of the same stride.
    extra: usize,
    /// In the air, this many seconds after leaving the ground.
    jump: Option<f32>,
    /// The look swept round this fast up to the shot, radians a second.
    turn: f32,
    /// A blow caught at this phase.
    blow: Option<f32>,
    /// A one-off this many seconds in.
    act: Option<(primitive_shared::protocol::Action, f32)>,
    /// The string drawn this far.
    draw: Option<f32>,
    /// Let go this many frames before the shot, from a full draw.
    loosed: Option<usize>,
    /// How far down the eye looks, in degrees.
    down: f32,
    /// Walked by the real collider up the run of steps (`LIPS`), the shot
    /// taken this many frames after it first rose onto one.
    lip: Option<usize>,
    /// A blow struck in time, caught this far through it, at what (`Hand::aim`).
    stroke: Option<(f32, Option<primitive_shared::blocks::Work>)>,
    /// The look flicked round at `turn` for a fifth of a second, stopped
    /// this many frames before the shot: the weight of what is held.
    flick: Option<usize>,
    /// Facing -x instead, at the trunk behind the stand (`lips`).
    back: bool,
    /// Turned this far further round at the shot, radians: a turn caught
    /// part of the way round rather than where it started.
    yaw: f32,
    /// The look taken round to `yaw` over the last half second with the
    /// free look held (left Alt): the body is to stay facing +x.
    free: bool,
    /// With `free`: how far down the look was when Alt went down, degrees,
    /// eased to `down` with the turn -- a look up or down with the body
    /// left where it was. Nothing: `down` all along.
    pressed: Option<f32>,
    /// Photographed from the side, a block and a quarter off the body's left,
    /// the arms left out: where the body stands, not what the eye sees of it.
    side: bool,
    /// Standing still in the lane of lips (`lips`) at this x, where the
    /// real collider settles: over a lip's edge, turning on the spot.
    at: Option<f32>,
    /// The shot flown into the real ground, and the server's copy of it a
    /// moment behind on its flight, still in the air, in the entity list as
    /// a snapshot brings it: the end of every shot, where the copy used to
    /// fly in beside the arrow already down ("из лука летит 2 стрелы").
    copy: bool,
}

const fn work(name: &'static str, held: BlockId) -> Work {
    Work { name, held, speed: 0.0, extra: 0, jump: None, turn: 0.0, blow: None, act: None, draw: None, loosed: None, down: 25.0, lip: None, stroke: None, flick: None, back: false, yaw: 0.0, free: false, pressed: None, side: false, at: None, copy: false }
}

/// **A run of half-block lips** along +x in the lane z = 10..12: a slab,
/// a whole block, a slab on a block -- each rise half a block, the step the
/// collider takes in one frame and the view eases over ("при ходьбе на
/// плавных переходах сильно подбрасывает модель ног").
fn lips() -> Vec<(usize, usize, usize, BlockId)> {
    use primitive_shared::types::BLOCK_TILE_SLAB;
    let mut out = Vec::new();
    for z in 10..=12 {
        for x in 10..=11 {
            out.push((x, 4, z, BLOCK_TILE_SLAB));
        }
        for x in 12..=15 {
            out.push((x, 4, z, BLOCK_COBBLESTONE));
        }
        for x in 14..=15 {
            out.push((x, 5, z, BLOCK_TILE_SLAB));
        }
    }
    // A trunk behind the stand, at arm's length, for the chop.
    for y in 4..=8 {
        out.push((6, y, 9, primitive_shared::types::BLOCK_LOG));
    }
    out
}

/// Where the lip walk starts: in the lane, a few blocks short of the first.
const LIP_START: Vec3 = Vec3::new(6.5, GROUND, 11.5);

/// **The eye's arms and what they hold, at work**, at the default field and
/// at the owner's wide one -- the sheet "руки статичные", "предметы тонут",
/// "лук странный" and "анимации сломаны" were answered against:
///
/// ```text
/// GPU_REPRO_DIR=C:/Users/Admin/Documents/primitive-first-person/after \
///     cargo test -p primitive_client --lib the_eye_s_hands_at_work -- --ignored --nocapture
/// ```
///
/// Every frame is the game's path: an `OwnBody` and a `Hand` stepped frame by
/// frame from a moving pair of feet and a look, the arms built by
/// `build_hands_into` from `Hand::body_motion`, and a loosed arrow flown by
/// `Arms` and drawn by `Entities` -- at rest, two phases of a walk, a run,
/// the top of a jump, a look swept round, an axe and a spear at the blow, a
/// block set down, a mouthful, and a bow carried, half drawn, drawn and
/// let go; two
/// phases of a sprint (the arms swung against each other); the walk up a
/// run of half-block lips by the real collider and the view's own trail
/// (`lips`), with the numbers printed under it -- how far under the view
/// the lowest sole and the top of the chest are, frame by frame round the
/// rise; a chop at a trunk from the wind-up to the rebound, and one into
/// air; a pick's wind-up; and an axe and a stick a few frames after the
/// look stopped turning, swinging on the wrist by their weight.
/// `FOVS=70,110` takes only those fields, `WORKS=lip-a,bow` only those rows.
#[test]
#[ignore = "a tool: needs a GPU; photographs the eye's hands at work to GPU_REPRO_DIR"]
fn the_eye_s_hands_at_work() {
    use primitive_shared::blocks::Work::Wood;
    use primitive_shared::protocol::Action;
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let textures = TextureManager::load(device, queue, assets(), 16).expect("textures load");
    let rig = Rig::new(device, queue, &textures, assets(), (960, 540), 4);
    let layers = textures.face_layers();
    let bow = primitive_shared::arms::BLOCK_BOW;
    let arrow = primitive_shared::arms::BLOCK_FLINT_ARROW;
    let walking = crate::logic::physics::DEFAULT_MOVE_SPEED;
    let running = walking * crate::logic::physics::SPRINT_MULTIPLIER;
    let works = [
        work("rest", BLOCK_STONE_AXE),
        work("clay", primitive_shared::types::BLOCK_CLAY),
        work("handful", primitive_shared::types::BLOCK_HANDFUL_CLAY),
        work("bloom", primitive_shared::types::BLOCK_IRON_BLOOM),
        Work { down: 68.0, ..work("clay-down", primitive_shared::types::BLOCK_CLAY) },
        Work { act: Some((Action::Place, 0.15)), ..work("clay-place", primitive_shared::types::BLOCK_CLAY) },
        Work { act: Some((Action::Drink, 0.7)), ..work("drink", primitive_shared::types::BLOCK_JUG_WATER) },
        Work { speed: walking, ..work("walk-a", BLOCK_STONE_AXE) },
        Work { speed: walking, extra: 26, ..work("walk-b", BLOCK_STONE_AXE) },
        Work { speed: running, ..work("run", BLOCK_STONE_AXE) },
        Work { jump: Some(0.3), ..work("jump", BLOCK_STONE_AXE) },
        Work { turn: 4.0, ..work("turn", BLOCK_STONE_AXE) },
        Work { blow: Some(0.3), ..work("axe-blow", BLOCK_STONE_AXE) },
        Work { blow: Some(crate::logic::hand::LUNGE_HIT), ..work("spear-blow", primitive_shared::types::BLOCK_FLINT_SPEAR) },
        Work { act: Some((Action::Place, 0.12)), ..work("place", BLOCK_COBBLESTONE) },
        Work { act: Some((Action::Eat, 0.6)), ..work("eat", primitive_shared::types::BLOCK_COOKED_MEAT) },
        work("bow", bow),
        Work { draw: Some(0.5), ..work("bow-half", bow) },
        Work { draw: Some(1.0), ..work("bow-drawn", bow) },
        Work { loosed: Some(2), ..work("bow-loosed", bow) },
        // A full draw held five seconds and a little, two frames apart: the
        // bow arm's tremble is the difference between the two pictures
        // (`Hand::bow_shiver`); a shot six frames gone, the stave's jump
        // out of it (`Hand::bow_kick`); and a shot come down with the
        // server's copy of it still in the air, seen from the side.
        Work { draw: Some(1.0), extra: (4.5 * FPS) as usize, ..work("bow-held-a", bow) },
        Work { draw: Some(1.0), extra: (4.5 * FPS) as usize + 2, ..work("bow-held-b", bow) },
        Work { loosed: Some(6), ..work("bow-loosed-6", bow) },
        Work { loosed: Some(10), copy: true, down: 30.0, ..work("bow-landed", bow) },
        // The legs under a look down, where "срез ног" was seen: a run, the
        // top of a jump and a look swept round.
        Work { speed: running, down: 55.0, ..work("legs-run", BLOCK_STONE_AXE) },
        Work { speed: running, extra: 9, down: 55.0, ..work("legs-run-b", BLOCK_STONE_AXE) },
        Work { jump: Some(0.3), down: 55.0, ..work("legs-jump", BLOCK_STONE_AXE) },
        Work { turn: 4.0, speed: walking, down: 55.0, ..work("legs-turn", BLOCK_STONE_AXE) },
        // A second phase of the run, and the walk up the lips: two frames
        // after the collider rose onto the first, looking down at the legs.
        Work { speed: running, extra: 17, ..work("run-b", BLOCK_STONE_AXE) },
        Work { speed: walking, lip: Some(3), down: 62.0, ..work("lip-a", BLOCK_STONE_AXE) },
        Work { speed: walking, lip: Some(9), down: 62.0, ..work("lip-b", BLOCK_STONE_AXE) },
        // A chop at a trunk, from the wind-up to the rebound, and one into
        // air; a pick's wind-up; and the weight of a heavy and a light thing
        // in a fist that stopped turning.
        Work { stroke: Some((0.5, Some(Wood))), back: true, down: 8.0, ..work("chop-wind", BLOCK_STONE_AXE) },
        Work { stroke: Some((1.0, Some(Wood))), back: true, down: 8.0, ..work("chop-hit", BLOCK_STONE_AXE) },
        Work { stroke: Some((1.15, Some(Wood))), back: true, down: 8.0, ..work("chop-rebound", BLOCK_STONE_AXE) },
        Work { stroke: Some((1.3, None)), back: true, down: 8.0, ..work("chop-miss", BLOCK_STONE_AXE) },
        Work { stroke: Some((0.5, Some(primitive_shared::blocks::Work::Stone))), back: true, down: 8.0, ..work("pick-wind", BLOCK_STONE_PICKAXE) },
        Work { turn: 3.0, flick: Some(4), ..work("nudge-axe", BLOCK_STONE_AXE) },
        Work { turn: 3.0, flick: Some(4), ..work("nudge-stick", primitive_shared::types::BLOCK_STICK) },
        // Sheet five: a turn on the spot over a lip's edge ("если крутиться
        // возле переходов плавных видно срез"), a look round with Alt held
        // ("тело крутится даже когда зажимаю alt"), the legs under a look
        // down standing and walking ("ноги и тело изгибаются"), and six
        // frames running up a lip ("на большом fov плавные переходы дают
        // тряску").
        Work { turn: 4.0, yaw: 1.4, at: Some(10.05), down: 60.0, ..work("turn-lip-a", BLOCK_STONE_AXE) },
        Work { turn: 4.0, yaw: 3.0, at: Some(10.05), down: 60.0, ..work("turn-lip-b", BLOCK_STONE_AXE) },
        Work { turn: 4.0, yaw: 0.5, at: Some(9.65), down: 60.0, ..work("turn-lip-c", BLOCK_STONE_AXE) },
        Work { free: true, yaw: 1.0, down: 50.0, ..work("alt-a", BLOCK_STONE_AXE) },
        Work { free: true, yaw: 1.7, down: 50.0, ..work("alt-b", BLOCK_STONE_AXE) },
        // "если зажать alt тело ломается, ещё руки двигаются с камерой, а
        // не остаются на месте": the head round 30, 60, 90 and as far as it
        // goes (`FREE_LOOK`, a hundred degrees; 150 stops there), up and
        // down from where Alt went down, walking, empty-handed and with a
        // bow carried and drawn. The body faces +x in every one of them.
        Work { free: true, yaw: 30f32.to_radians(), ..work("alt-30", BLOCK_STONE_AXE) },
        Work { free: true, yaw: 60f32.to_radians(), ..work("alt-60", BLOCK_STONE_AXE) },
        Work { free: true, yaw: 90f32.to_radians(), ..work("alt-90", BLOCK_STONE_AXE) },
        Work { free: true, yaw: 150f32.to_radians(), ..work("alt-150", BLOCK_STONE_AXE) },
        Work { free: true, yaw: -60f32.to_radians(), ..work("alt-60-left", BLOCK_STONE_AXE) },
        Work { free: true, down: -35.0, pressed: Some(25.0), ..work("alt-up", BLOCK_STONE_AXE) },
        Work { free: true, down: 75.0, pressed: Some(25.0), ..work("alt-down", BLOCK_STONE_AXE) },
        Work { free: true, yaw: 60f32.to_radians(), down: 70.0, pressed: Some(25.0), ..work("alt-60-down", BLOCK_STONE_AXE) },
        Work { free: true, yaw: 60f32.to_radians(), speed: walking, ..work("alt-60-walk", BLOCK_STONE_AXE) },
        Work { free: true, yaw: 60f32.to_radians(), ..work("alt-60-empty", primitive_shared::types::BLOCK_AIR) },
        Work { free: true, yaw: 60f32.to_radians(), ..work("alt-60-bow", bow) },
        Work { free: true, yaw: 30f32.to_radians(), draw: Some(1.0), ..work("alt-30-drawn", bow) },
        // "почему-то ноги и тело двигаются назад, когда смотрю вниз": the
        // body from the side at four looks down, and from the eye at three.
        Work { down: 0.0, side: true, ..work("side-0", BLOCK_STONE_AXE) },
        Work { down: 45.0, side: true, ..work("side-45", BLOCK_STONE_AXE) },
        Work { down: 75.0, side: true, ..work("side-75", BLOCK_STONE_AXE) },
        Work { down: 89.0, side: true, ..work("side-89", BLOCK_STONE_AXE) },
        Work { down: 45.0, ..work("down-45", BLOCK_STONE_AXE) },
        Work { down: 55.0, ..work("down-55", BLOCK_STONE_AXE) },
        Work { down: 75.0, ..work("down-75", BLOCK_STONE_AXE) },
        Work { down: 89.0, ..work("down-89", BLOCK_STONE_AXE) },
        Work { speed: walking, down: 55.0, ..work("walk-55", BLOCK_STONE_AXE) },
        Work { speed: walking, down: 75.0, ..work("walk-75", BLOCK_STONE_AXE) },
        Work { speed: walking, down: 89.0, ..work("walk-89", BLOCK_STONE_AXE) },
        Work { speed: walking, lip: Some(0), down: 62.0, ..work("lip-0", BLOCK_STONE_AXE) },
        Work { speed: walking, lip: Some(1), down: 62.0, ..work("lip-1", BLOCK_STONE_AXE) },
        Work { speed: walking, lip: Some(2), down: 62.0, ..work("lip-2", BLOCK_STONE_AXE) },
        Work { speed: walking, lip: Some(3), down: 62.0, ..work("lip-3", BLOCK_STONE_AXE) },
        Work { speed: walking, lip: Some(4), down: 62.0, ..work("lip-4", BLOCK_STONE_AXE) },
        Work { speed: walking, lip: Some(5), down: 62.0, ..work("lip-5", BLOCK_STONE_AXE) },
    ];
    let world = world_with(device, queue, &textures, &lips());
    // **The lip walk, by the real collider**: where the feet are, where the
    // view is (both less the step's trail, as `lib.rs` hands them to the
    // body) and whether they are on the ground, a frame at a time, and the
    // frame the collider first rose.
    let lip_walk = {
        let mut player = crate::logic::physics::Player::new(LIP_START.as_dvec3(), walking);
        let mut path = Vec::new();
        let mut rose = None;
        for frame in 0..(4.0 * FPS) as usize {
            let before = player.position.y;
            player.update(&world.chunks, &[], Vec3::X, Vec3::X, false, false, false, 1.0 / FPS);
            if rose.is_none() && player.position.y > before + 0.1 {
                rose = Some(frame);
            }
            let trail = glam::DVec3::Y * f64::from(player.view_step_lag());
            path.push((player.position - trail, player.eye_position() - trail, player.grounded));
        }
        (path, rose.expect("the collider walks up onto the first lip"))
    };
    let settle = (1.5 * FPS) as usize;
    let dt = 1.0 / FPS;
    let fovs: Vec<f32> = std::env::var("FOVS").map_or(vec![70.0, 110.0, 120.0], |v| v.split(',').filter_map(|f| f.parse().ok()).collect());
    for fov in fovs {
        rig.fov.set(fov);
        let mut taken = Vec::new();
        // `WORKS=lip-a,bow-drawn` takes only those rows.
        let only = std::env::var("WORKS").ok();
        for w in works.iter().filter(|w| only.as_ref().is_none_or(|only| only.split(',').any(|name| name == w.name))) {
            let pitch = -w.down.to_radians();
            let own = me(Posture::Standing, dressed(w.held), STAND, 0.0, false);
            let mut body = OwnBody::new();
            let mut hand = crate::logic::hand::Hand::new();
            let mut arms = crate::logic::arms::Arms::default();
            hand.nock(Some(arrow));
            let frames = w.lip.map_or(settle + w.extra, |after| lip_walk.1 + after);
            let (mut eye, mut look_yaw) = (Vec3::ZERO, 0.0);
            for frame in 0..=frames {
                let before = (frames - frame) as f32 / FPS;
                let mut feet = STAND - Vec3::X * (before * w.speed);
                // A jump from level ground: up at the jump's speed, down
                // under the physics' gravity.
                let mut grounded = true;
                if let Some(up_for) = w.jump {
                    let t = up_for - before;
                    if t >= 0.0 {
                        feet.y += 8.0 * t - 11.0 * t * t;
                        grounded = false;
                    }
                }
                look_yaw = w.yaw - w.turn * before;
                let mut pitch = pitch;
                if w.free {
                    // Held inside the body's reach, as `FreeLook::step` holds it.
                    let turned = w.yaw.clamp(-crate::logic::player_pose::FREE_LOOK, crate::logic::player_pose::FREE_LOOK);
                    let k = (1.0 - before / 0.5).clamp(0.0, 1.0);
                    look_yaw = turned * k;
                    let pressed = -w.pressed.unwrap_or(w.down).to_radians();
                    pitch = pressed + (pitch - pressed) * k;
                }
                if let Some(after) = w.flick {
                    look_yaw = -w.turn * (before - after as f32 / FPS).clamp(0.0, 0.2);
                }
                if w.back {
                    look_yaw = std::f32::consts::PI;
                }
                eye = crate::logic::posture::Resting::Standing.eye(feet.as_dvec3()).as_vec3();
                if w.lip.is_some() {
                    let (at, view, on) = lip_walk.0[frame];
                    (feet, eye, grounded) = (at.as_vec3(), view.as_vec3(), on);
                }
                if let Some(x) = w.at {
                    (feet, eye) = standing_in_the_lane(&world.chunks, x);
                }
                body.step(
                    dt,
                    &Moment {
                        feet: feet.as_dvec3(),
                        look_yaw,
                        pitch,
                        on_ground: grounded,
                        own: Some(&own),
                        horse_yaw: None,
                        oars_yaw: None,
                        // The body faces +x, and the look was `pressed`
                        // when Alt went down.
                        free_look: w.free.then_some(crate::logic::own_body::LookingAbout {
                            yaw: 0.0,
                            pitch: -w.pressed.unwrap_or(w.down).to_radians(),
                            held: true,
                        }),
                        fov_y: rig.fov.get().to_radians(),
                    },
                );
                // How far the body stands along the walk from the collider,
                // a frame at a time up the lip, at every field: a body that
                // jumps further at a wider field is the shake the owner saw.
                if w.name == "lip-5" && frame + 4 >= lip_walk.1 && frame <= lip_walk.1 + 8 {
                    let (mut v, mut i) = (Vec::new(), Vec::new());
                    body.build_into(ORIGIN, &world.light, &mut v, &mut i);
                    body.build_arms_into(ORIGIN, &world.light, &mut v, &mut i);
                    let x = v.iter().map(|v| v.position[0] + ORIGIN.x).sum::<f32>() / v.len().max(1) as f32;
                    println!("fov {fov} lip frame {:+3}: body's middle {:.3} ahead of the feet", frame as i64 - lip_walk.1 as i64, x - feet.x);
                }
                // The numbers under the lip pictures: how far under the view
                // the lowest corner of the body and the top of the chest are,
                // a frame at a time round the rise.
                if w.lip.is_some() && fov == 70.0 && frame + 6 >= lip_walk.1 && frame <= lip_walk.1 + 24 {
                    let (mut v, mut i) = (Vec::new(), Vec::new());
                    body.build_into(ORIGIN, &world.light, &mut v, &mut i);
                    body.build_arms_into(ORIGIN, &world.light, &mut v, &mut i);
                    let ys = v.iter().map(|v| v.position[1] + ORIGIN.y);
                    let (low, high) = ys.fold((f32::MAX, f32::MIN), |(a, b), y| (a.min(y), b.max(y)));
                    println!(
                        "lip frame {:+3}: feet {:.3} view {:.3} lowest {:.3} (under view {:.3}) top {:.3} (under view {:.3}) drop {:.2} on {grounded}",
                        frame as i64 - lip_walk.1 as i64,
                        feet.y,
                        eye.y,
                        low,
                        eye.y - low,
                        high,
                        eye.y - high,
                        body.pose().map_or(0.0, |p| crate::logic::player_pose::rig(p).drop),
                    );
                }
                // A blow struck in time to be `stroke` of the way through it at
                // the shot, in units of the run-up to the head's arrival.
                if let Some((into, target)) = w.stroke {
                    hand.aim(target);
                    let length = crate::logic::hand::blow_seconds(Some(w.held));
                    let impact = crate::logic::hand::impact_at(Some(w.held));
                    let phase = if into <= 1.0 { into * impact } else { impact + (into - 1.0) * (1.0 - impact) };
                    if frame + (phase * length * FPS).round() as usize == frames {
                        hand.strike(Some(w.held));
                    }
                }
                hand.update(dt, false, w.speed, grounded, Some(w.held));
                if let Some((action, into)) = w.act {
                    if frame == frames - (into * FPS) as usize {
                        hand.gesture(action);
                    }
                }
                let look = Vec3::new(look_yaw.cos() * pitch.cos(), pitch.sin(), look_yaw.sin() * pitch.cos());
                match (w.draw, w.loosed) {
                    (Some(draw), _) => hand.set_arms(Some(draw), None, dt),
                    (None, Some(after)) if frame + after < frames => hand.set_arms(Some(1.0), None, dt),
                    (None, Some(after)) => {
                        if frame + after == frames {
                            hand.loose();
                            loose(&mut arms, eye, look, fov, bow, arrow);
                        }
                        hand.set_arms(None, None, dt);
                        if w.copy {
                            arms.fly(dt, (0.0, 0.0), |x, y, z| world.chunks.block_at(x, y, z));
                        } else {
                            arms.fly(dt, (0.0, 0.0), |_, _, _| Some(primitive_shared::types::BLOCK_AIR));
                        }
                    }
                    _ => {}
                }
                body.step_hands(dt, Some(w.held), Some(&textures));
            }
            if let Some(phase) = w.blow {
                hand.strike(Some(w.held));
                hand.freeze(phase);
            }
            let mut g = Geometry::default();
            body.build_into(ORIGIN, &world.light, &mut g.actor.0, &mut g.actor.1);
            body.build_into(ORIGIN, &world.light, &mut g.trunk.0, &mut g.trunk.1);
            body.build_arms_into(ORIGIN, &world.light, &mut g.actor.0, &mut g.actor.1);
            body.build_shadow_into(ORIGIN, &mut g.figures.0, &mut g.figures.1);
            g.own_figure = true;
            if w.loosed.is_some() {
                let mut entities = Entities::default();
                if let Some(shot) = arms.flights.first().filter(|_| w.copy) {
                    // Two fifths of the way down from the eye: where a copy a
                    // round trip and a snapshot behind still is.
                    let (at, v) = (shot.flight.at, shot.flight.velocity);
                    let copy_at = eye.as_dvec3().lerp(glam::DVec3::new(at.0, at.1, at.2), 0.4);
                    let copy = primitive_shared::protocol::EntityState {
                        id: 90,
                        x: copy_at.x,
                        y: copy_at.y,
                        z: copy_at.z,
                        kind: primitive_shared::protocol::EntityKind::Arrow { block: arrow, velocity: [v.0, v.1, v.2], stuck: false, shooter: 1, lodged: None },
                    };
                    entities.apply_snapshot(1, &[copy]);
                    entities.tick(0.0);
                    println!("bow-landed: the shot is down: {}", shot.landed.is_some());
                }
                entities.set_own_arrows(&arms, 1);
                println!("{}: {} arrows drawn", w.name, entities.arrows_seen().len());
                entities.build_meshes_into(ORIGIN, &layers, &world.light, Some(&textures), &mut g.entity.0, &mut g.entity.1, &mut g.item.0, &mut g.item.1);
            }
            hand.set_body_holds(true);
            hand.build_into(
                true,
                Some(w.held),
                &layers,
                Some(&textures),
                crate::logic::entities::sampled_light(eye.as_dvec3(), &world.light),
                None,
                &mut g.hand.0,
                &mut g.hand.1,
            );
            let look = Vec3::new(look_yaw.cos() * pitch.cos(), pitch.sin(), look_yaw.sin() * pitch.cos());
            let to_world = glam::Mat4::look_to_rh(eye - ORIGIN, look, Vec3::Y).inverse();
            let mut hands = crate::logic::own_body::FirstPersonHands::default();
            body.build_hands_into(
                ORIGIN,
                &world.light,
                to_world,
                fov.to_radians(),
                hand.body_motion(Some(w.held)),
                Some(w.held),
                &layers,
                Some(&textures),
                &mut hands,
            );
            g.arms = hands.arms;
            g.held = hands.held;
            g.held_items = hands.items;
            // **The landed shot from the side**: from the eye both arrows lie
            // along the look, one behind the other, and two read as one. The
            // view-space hand would float in a picture from out here, so it
            // is left out of this one.
            let mut camera = (eye, eye + look);
            if w.side {
                camera = (eye + Vec3::new(0.0, -0.75, -1.25), eye + Vec3::new(0.0, -0.95, 0.0));
                g.hand = Default::default();
                g.arms = Default::default();
                g.held = Default::default();
                g.held_items = Default::default();
            }
            if let Some(shot) = arms.flights.first().filter(|_| w.copy) {
                let down = Vec3::new(shot.flight.at.0 as f32, shot.flight.at.1 as f32, shot.flight.at.2 as f32);
                let middle = eye.lerp(down, 0.7);
                camera = (middle + Vec3::new(0.3, 0.6, -2.6), middle);
                g.hand = Default::default();
                g.arms = Default::default();
                g.held = Default::default();
                g.held_items = Default::default();
            }
            let models = models(device, &g);
            rig.frame(Look::After, Quality::Balanced, true, &world, &models, camera, 0.5);
            let picture = rig.read();
            let path = format!("{out}/{fov}-{}.png", w.name);
            picture.save(&path).expect("write png");
            println!("{path}");
            taken.push(picture);
        }
        let all: Vec<&image::RgbaImage> = taken.iter().collect();
        let path = format!("{out}/{fov}-sheet.png");
        sheet(&all).save(&path).expect("write sheet");
        println!("{path}");
    }
}

/// Where the real collider comes to rest stood at `x` in the lane of lips,
/// and the eye over it: the feet and the view, each less the step's trail.
fn standing_in_the_lane(chunks: &crate::logic::chunk_manager::ChunkManager, x: f32) -> (Vec3, Vec3) {
    let mut player = crate::logic::physics::Player::new(Vec3::new(x, GROUND + 1.0, LIP_START.z).as_dvec3(), crate::logic::physics::DEFAULT_MOVE_SPEED);
    for _ in 0..60 {
        player.update(chunks, &[], Vec3::ZERO, Vec3::X, false, false, false, 1.0 / FPS);
    }
    let trail = glam::DVec3::Y * f64::from(player.view_step_lag());
    ((player.position - trail).as_vec3(), (player.eye_position() - trail).as_vec3())
}

/// An arrow let go from the eye along `look`, as `frame::arms` lets it go.
fn loose(arms: &mut crate::logic::arms::Arms, eye: Vec3, look: Vec3, fov: f32, bow: BlockId, arrow: BlockId) {
    let from = crate::logic::own_body::eye_arrow_tip(fov.to_radians()) + Vec3::Z * primitive_shared::archery::NOCK_AHEAD;
    arms.loosed(eye.as_dvec3(), look, bow, 1.0, arrow, from);
}

/// One picture of `the_body_as_the_mod_draws_it`.
#[derive(Clone, Copy)]
struct Mod {
    name: &'static str,
    posture: Posture,
    down: f32,
    speed: f32,
    digging: bool,
    held: BlockId,
    draw: bool,
    /// The head turned this far off the body with Alt held, in degrees.
    alt: Option<f32>,
    fov: f32,
    /// From the side, the eye marked in red, rather than from the eye.
    side: bool,
    /// A blow frozen this far through it (`Hand::freeze`).
    blow: Option<f32>,
    /// A chop at a trunk, this far through it in units of the run-up to
    /// the head's arrival (`Hand::strike` with `Hand::aim` on wood).
    chop: Option<f32>,
    /// A one-off begun this many seconds before the picture.
    act: Option<(primitive_shared::protocol::Action, f32)>,
    /// The bow let go this many frames before the picture.
    loosed: Option<usize>,
    /// The picture taken at this frame of the run rather than its end: one
    /// of a series of consecutive frames.
    stop: Option<usize>,
    /// The look swept round from one moment to another (seconds) at a rate
    /// (radians a second), as a mouse does, and let go.
    turn: Option<(f32, f32, f32)>,
    /// A blow at a trunk struck at this frame.
    strike_at: Option<usize>,
    /// From close beside the right fist, with the screen's arm kept.
    close: bool,
    /// The look brought down from level to `down` at this many degrees a
    /// second, from half a second in.
    tilt: Option<f32>,
    /// Where that look starts, degrees down: level unless a sweep comes
    /// back up from a look at the feet.
    tilt_from: f32,
    /// The time of day the picture is taken at, as `Rig::frame` takes it.
    hour: f32,
    /// The player's own figure cast into the sun's map from 64 blocks
    /// aside, where its shadow cannot reach the eye: the same pipelines and
    /// the same map, and nothing of the player near what the eye holds.
    figure_aside: bool,
    /// Every box of the figure in something solid until this frame, and
    /// nothing after (`OwnBody::leave_out_the_buried`): the arms going back
    /// to the figure from the screen as a wall is stepped away from.
    buried_until: Option<usize>,
}

const fn modded(name: &'static str, down: f32) -> Mod {
    Mod {
        name,
        posture: Posture::Standing,
        down,
        speed: 0.0,
        digging: false,
        held: BLOCK_STONE_AXE,
        draw: false,
        alt: None,
        fov: 90.0,
        side: false,
        blow: None,
        chop: None,
        act: None,
        loosed: None,
        stop: None,
        turn: None,
        strike_at: None,
        close: false,
        tilt: None,
        tilt_from: 0.0,
        hour: 0.5,
        figure_aside: false,
        buried_until: None,
    }
}

/// **"У тебя сломана вся логика первого лица"**: the body the eye sees,
/// against the Minecraft mod the owner pointed at
/// (tr7zw/FirstPersonModel) -- straight ahead and 30, 55, 75 and 89
/// degrees down; standing, walking, running and crouched at a dig; empty
/// handed, with an axe and with a bow drawn; Alt held with the head 60 and
/// 90 degrees off the body; astride, seated and in bed; at fields of 70, 90
/// and 120; and the body from the side with the eye marked.
///
/// ```text
/// GPU_REPRO_DIR=C:/Users/Admin/Documents/primitive-first-person/mod MOD_TAG=after \
///     cargo test -p primitive_client --lib the_body_as_the_mod_draws_it -- --ignored --nocapture
/// ```
///
/// Writes `<tag>-<name>.png`; `MOD_TAG` names the run, so a before and an
/// after built from two trees sit side by side in one directory.
#[test]
#[ignore = "a tool: needs a GPU; photographs the first-person body to GPU_REPRO_DIR"]
fn the_body_as_the_mod_draws_it() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    let tag = std::env::var("MOD_TAG").unwrap_or_else(|_| "after".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let textures = TextureManager::load(device, queue, assets(), 16).expect("textures load");
    let world = world(device, queue, &textures);
    let rig = Rig::new(device, queue, &textures, assets(), (960, 540), 4);
    let walking = crate::logic::physics::DEFAULT_MOVE_SPEED;
    let running = walking * crate::logic::physics::SPRINT_MULTIPLIER;
    let bow = primitive_shared::arms::BLOCK_BOW;
    let air = primitive_shared::types::BLOCK_AIR;
    let shots = [
        modded("level", 0.0),
        modded("t20", 20.0),
        modded("t25", 25.0),
        modded("down30", 30.0),
        modded("t32", 32.0),
        modded("t36", 36.0),
        modded("down55", 55.0),
        modded("down75", 75.0),
        modded("down89", 89.0),
        Mod { speed: walking, ..modded("walk55", 55.0) },
        Mod { speed: walking, ..modded("walk75", 75.0) },
        Mod { speed: running, ..modded("run55", 55.0) },
        Mod { speed: running, ..modded("run75", 75.0) },
        Mod { digging: true, held: BLOCK_STONE_PICKAXE, ..modded("crouch75", 75.0) },
        Mod { held: air, ..modded("empty55", 55.0) },
        Mod { held: air, ..modded("empty75", 75.0) },
        Mod { held: bow, draw: true, ..modded("bow-level", 0.0) },
        Mod { held: bow, draw: true, ..modded("bow55", 55.0) },
        Mod { alt: Some(60.0), ..modded("alt60", 45.0) },
        Mod { alt: Some(90.0), ..modded("alt90", 45.0) },
        Mod { posture: Posture::Mounted, ..modded("ride45", 45.0) },
        Mod { posture: Posture::Mounted, ..modded("ride75", 75.0) },
        Mod { posture: Posture::Sitting, ..modded("sit60", 60.0) },
        Mod { posture: Posture::Lying, ..modded("bed", 20.0) },
        Mod { fov: 70.0, ..modded("fov70-55", 55.0) },
        Mod { fov: 120.0, ..modded("fov120-55", 55.0) },
        Mod { fov: 70.0, ..modded("fov70-89", 89.0) },
        Mod { fov: 120.0, ..modded("fov120-89", 89.0) },
        Mod { side: true, ..modded("side0", 0.0) },
        Mod { side: true, ..modded("side75", 75.0) },
        Mod { side: true, speed: running, ..modded("side-run", 55.0) },
        Mod { side: true, digging: true, held: BLOCK_STONE_PICKAXE, ..modded("side-crouch", 75.0) },
        Mod { side: true, posture: Posture::Mounted, ..modded("side-ride", 75.0) },
        Mod { side: true, posture: Posture::Sitting, ..modded("side-sit", 60.0) },
        Mod { posture: Posture::Mounted, ..modded("ride89", 89.0) },
        // The states `looking_down_the_shoulders_are_under_the_frame_and_no_box_fills_it`
        // checks hardest: the narrow field, straight down and looking about.
        Mod { posture: Posture::Sitting, fov: 70.0, ..modded("sit89-fov70", 89.0) },
        Mod { speed: running, fov: 70.0, ..modded("run89-fov70", 89.0) },
        Mod { speed: walking, fov: 70.0, ..modded("walk89-fov70", 89.0) },
        Mod { digging: true, held: BLOCK_STONE_PICKAXE, fov: 70.0, ..modded("crouch89-fov70", 89.0) },
        Mod { alt: Some(90.0), fov: 70.0, ..modded("alt90-75-fov70", 75.0) },
        Mod { alt: Some(60.0), fov: 70.0, ..modded("alt60-89-fov70", 89.0) },
        Mod { fov: 120.0, ..modded("fov120-75", 75.0) },
        Mod { fov: 90.0, held: air, ..modded("empty89", 89.0) },
        Mod { posture: Posture::Mounted, ..modded("ride-level", 5.0) },
        // The hands, at work and at rest, from the eye a little under level.
        modded("h-rest", 10.0),
        Mod { held: air, ..modded("h-empty", 10.0) },
        Mod { speed: walking, ..modded("h-walk", 10.0) },
        Mod { speed: running, ..modded("h-run", 10.0) },
        Mod { blow: Some(0.3), ..modded("h-blow", 10.0) },
        Mod { chop: Some(0.5), ..modded("h-chop-wind", 10.0) },
        Mod { chop: Some(1.0), ..modded("h-chop-hit", 10.0) },
        Mod { digging: true, held: BLOCK_STONE_PICKAXE, ..modded("h-dig", 25.0) },
        Mod { held: bow, ..modded("h-bow", 10.0) },
        Mod { held: bow, draw: true, ..modded("h-bow-drawn", 10.0) },
        Mod { held: bow, loosed: Some(6), ..modded("h-bow-loosed", 10.0) },
        Mod { held: primitive_shared::types::BLOCK_COOKED_MEAT, act: Some((primitive_shared::protocol::Action::Eat, 0.6)), ..modded("h-eat", 10.0) },
        Mod { held: BLOCK_COBBLESTONE, act: Some((primitive_shared::protocol::Action::Place, 0.12)), ..modded("h-place", 10.0) },
        Mod { fov: 120.0, ..modded("h-rest-120", 10.0) },
        Mod { fov: 70.0, ..modded("h-rest-70", 10.0) },
    ];
    let only = std::env::var("SHOTS").ok();
    for s in shots.iter().filter(|s| only.as_ref().is_none_or(|only| only.split(',').any(|name| name == s.name))) {
        let picture = shoot_for_the_mod(s, device, &rig, &world, &textures);
        let path = format!("{out}/{tag}-{}.png", s.name);
        picture.save(&path).expect("write png");
        println!("{path}");
    }
}

/// **"Старая рука хороша и правильная, а новая неправильна. Топор в ней
/// держится не так, как в обычной"**: each thing held, in the screen's fist
/// and in the figure's -- the one the eye sees past forty degrees down, and
/// everybody else sees always.
///
/// ```text
/// GPU_REPRO_DIR=C:/Users/Admin/Documents/primitive-first-person/hold MOD_TAG=before \
///     cargo test -p primitive_client --lib the_hold_in_both_hands -- --ignored --nocapture
/// ```
///
/// A row a thing -- axe, pick, knife, spear, torch, bow -- and four pictures
/// in it: the screen's fist from the eye ten degrees down, the figure's from
/// the eye fifty-five down (both at the owner's field of ninety-five), then
/// the same two from close beside the right fist, a look level and a look
/// seventy-five down, through a seventy-degree field so the view model is
/// not widened. Written as `{tag}-hold-{thing}-{view}.png`; once a `before`
/// and an `after` set are both in the directory, `хват.png` beside them is
/// the two side by side, before on the left.
#[test]
#[ignore = "a tool: needs a GPU; photographs what each fist holds to GPU_REPRO_DIR"]
fn the_hold_in_both_hands() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    let tag = std::env::var("MOD_TAG").unwrap_or_else(|_| "after".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let textures = TextureManager::load(device, queue, assets(), 16).expect("textures load");
    let world = world(device, queue, &textures);
    let rig = Rig::new(device, queue, &textures, assets(), (960, 540), 4);
    for (thing, held) in HELD_THINGS {
        let views = [
            Mod { held, fov: 95.0, ..modded("eye", 10.0) },
            Mod { held, fov: 95.0, ..modded("figure", 55.0) },
            Mod { held, fov: 70.0, close: true, ..modded("eye-side", 0.0) },
            Mod { held, fov: 70.0, close: true, ..modded("figure-side", 75.0) },
        ];
        for s in &views {
            let picture = shoot_for_the_mod(s, device, &rig, &world, &textures);
            let path = format!("{out}/{tag}-hold-{thing}-{}.png", s.name);
            picture.save(&path).expect("write png");
            println!("{path}");
        }
    }
    let names: Vec<Vec<String>> =
        HELD_THINGS.iter().map(|(thing, _)| ["eye", "figure", "eye-side", "figure-side"].iter().map(|view| format!("hold-{thing}-{view}")).collect()).collect();
    if let Some(sheet) = compose_before_after(&out, &names, None) {
        let path = format!("{out}/хват.png");
        sheet.save(&path).expect("write the sheet");
        println!("{path}");
    }
}

/// **"Проблема с опущенной рукой есть"**: the look brought down from level
/// to sixty degrees at sixty degrees a second, frame after frame -- the
/// screen's arm let down at rest and carried to the figure's fist, the
/// figure's taking over (`own_body::HANDOFF`) -- with an axe at the owner's
/// field of ninety-five, at seventy and at a hundred and twenty, and with
/// nothing in the fist.
///
/// ```text
/// GPU_REPRO_DIR=C:/Users/Admin/Documents/primitive-first-person/hold MOD_TAG=before \
///     cargo test -p primitive_client --lib the_look_coming_down -- --ignored --nocapture
/// ```
///
/// `{tag}-tilt-{thing}-{degrees}.png`, and `опущенная.png` beside them once
/// `before` and `after` are both there: each before row over its after row.
#[test]
#[ignore = "a tool: needs a GPU; photographs the arms as the look comes down to GPU_REPRO_DIR"]
fn the_look_coming_down() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    let tag = std::env::var("MOD_TAG").unwrap_or_else(|_| "after".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let textures = TextureManager::load(device, queue, assets(), 16).expect("textures load");
    let world = world(device, queue, &textures);
    let rig = Rig::new(device, queue, &textures, assets(), (960, 540), 4);
    let mut rows = Vec::new();
    let air = primitive_shared::types::BLOCK_AIR;
    for (thing, held, fov) in [("axe", BLOCK_STONE_AXE, 95.0), ("empty", air, 95.0), ("axe-fov70", BLOCK_STONE_AXE, 70.0), ("axe-fov120", BLOCK_STONE_AXE, 120.0)] {
        let mut row = Vec::new();
        for degrees in TILT_FRAMES {
            let s = Mod { held, fov, tilt: Some(60.0), stop: Some(30 + degrees), ..modded("tilt", 60.0) };
            let picture = shoot_for_the_mod(&s, device, &rig, &world, &textures);
            let name = format!("tilt-{thing}-{degrees:02}");
            let path = format!("{out}/{tag}-{name}.png");
            picture.save(&path).expect("write png");
            println!("{path}");
            row.push(name);
        }
        rows.push(row);
    }
    if let Some(sheet) = compose_before_after(&out, &rows, None) {
        let path = format!("{out}/опущенная.png");
        sheet.save(&path).expect("write the sheet");
        println!("{path}");
    }
}

/// The degrees down of the look `the_look_coming_down` photographs as it
/// comes down, one a frame at sixty a second: every frame from level, round
/// the screen's arm sinking (15 to 35) and the figure's coming in (30).
const TILT_FRAMES: [usize; 12] = [0, 10, 15, 20, 25, 28, 30, 32, 35, 40, 45, 60];

/// What `the_hold_in_both_hands` and `the_held_thing_in_motion` put in a fist.
const HELD_THINGS: [(&str, BlockId); 6] = [
    ("axe", BLOCK_STONE_AXE),
    ("pick", BLOCK_STONE_PICKAXE),
    ("knife", primitive_shared::types::BLOCK_FLINT_KNIFE),
    ("spear", primitive_shared::types::BLOCK_FLINT_SPEAR),
    ("torch", primitive_shared::types::BLOCK_TORCH),
    ("bow", primitive_shared::arms::BLOCK_BOW),
];

/// **"Топор в обычной, как и другое, ведёт себя как сосиска"**: the
/// screen's fist and what it holds, frame after frame, through a mouse
/// swept round and let go, a run, and a chop.
///
/// ```text
/// GPU_REPRO_DIR=C:/Users/Admin/Documents/primitive-first-person/hold MOD_TAG=before \
///     cargo test -p primitive_client --lib the_held_thing_in_motion -- --ignored --nocapture
/// ```
///
/// Every third frame at sixty a second, from the eye ten degrees down at
/// the owner's field of ninety-five, the bottom right of the frame where the
/// fist is: a turn at four radians a second from half a second to nine
/// tenths, a sprint, and a chop at a trunk struck at the first frame. A row a
/// movement and a thing (`{tag}-motion-{movement}-{thing}-{frame}.png`), and
/// `сосиска.png` beside them once `before` and `after` are both there: each
/// before row over its after row.
#[test]
#[ignore = "a tool: needs a GPU; photographs a held thing frame by frame to GPU_REPRO_DIR"]
fn the_held_thing_in_motion() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    let tag = std::env::var("MOD_TAG").unwrap_or_else(|_| "after".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let textures = TextureManager::load(device, queue, assets(), 16).expect("textures load");
    let world = world(device, queue, &textures);
    let rig = Rig::new(device, queue, &textures, assets(), (960, 540), 4);
    let running = crate::logic::physics::DEFAULT_MOVE_SPEED * crate::logic::physics::SPRINT_MULTIPLIER;
    let frames: Vec<usize> = (30..=63).step_by(3).collect();
    let mut rows = Vec::new();
    for (thing, held) in [HELD_THINGS[0], HELD_THINGS[2]] {
        let movements = [
            ("turn", Mod { held, fov: 95.0, turn: Some((0.5, 0.9, 4.0)), ..modded("turn", 10.0) }),
            ("run", Mod { held, fov: 95.0, speed: running, ..modded("run", 10.0) }),
            ("chop", Mod { held, fov: 95.0, strike_at: Some(30), ..modded("chop", 10.0) }),
        ];
        for (movement, s) in movements {
            let mut row = Vec::new();
            for &frame in &frames {
                let picture = shoot_for_the_mod(&Mod { stop: Some(frame), ..s }, device, &rig, &world, &textures);
                let name = format!("motion-{movement}-{thing}-{frame:02}");
                let path = format!("{out}/{tag}-{name}.png");
                picture.save(&path).expect("write png");
                println!("{path}");
                row.push(name);
            }
            rows.push(row);
        }
    }
    if let Some(sheet) = compose_before_after(&out, &rows, Some((400, 40, 560, 500))) {
        let path = format!("{out}/сосиска.png");
        sheet.save(&path).expect("write the sheet");
        println!("{path}");
    }
}

/// One row of `the_animations_frame_by_frame`: what is held, what is done
/// with it and when, and which frames are photographed.
#[derive(Clone, Copy)]
struct Animation {
    name: &'static str,
    held: BlockId,
    /// Blocks a second the feet go at.
    speed: f32,
    /// A blow struck at this frame at what (`Hand::aim`).
    strike: Option<(usize, Option<primitive_shared::blocks::Work>)>,
    /// A one-off begun at this frame.
    act: Option<(usize, primitive_shared::protocol::Action)>,
    /// The bow drawn from the first frame over two thirds of a second, let
    /// go at the second.
    draw: Option<(usize, usize)>,
    /// The slot changed to this at this frame.
    swap: Option<(usize, BlockId)>,
    /// The look swept round at this many radians a second from frame 30 to
    /// frame 45, as a mouse does, and let go.
    turn: Option<f32>,
    /// The first frame photographed, and how many frames apart.
    from: usize,
    every: usize,
    /// From beside the fist (`Mod::close`) rather than from the eye.
    close: bool,
    /// How far down the eye looks, degrees.
    down: f32,
}

const fn animation(name: &'static str, held: BlockId) -> Animation {
    Animation { name, held, speed: 0.0, strike: None, act: None, draw: None, swap: None, turn: None, from: 30, every: 3, close: false, down: 10.0 }
}

/// **"Анимации предметов сломаны и выглядят странно"** and **"предметы в
/// руках просто болтаются внутри руки"**: every animation of the screen's
/// fist, twelve frames of each in a row, from the eye ten degrees down at
/// the owner's field of ninety-five -- an axe chopping a trunk, a pick at
/// stone, a knife, a spear's thrust, a block set down, a mouthful, a bow
/// drawn and let go, the slot changed from an axe to a knife, a walk, a run
/// and a look swept round; an axe and a pick struck twenty-five degrees
/// down; and the grip close up from beside the fist. `ANIMS=axe,swap` takes
/// only those rows.
///
/// ```text
/// GPU_REPRO_DIR=C:/Users/Admin/Documents/primitive-first-person/anim MOD_TAG=before \
///     cargo test -p primitive_client --lib the_animations_frame_by_frame -- --ignored --nocapture
/// ```
///
/// One run of the game's own clocks a row (`Hand`, `OwnBody`), photographed
/// as it goes: `{tag}-anim-{name}-{i}.png`, and `анимации.png` beside them
/// once `before` and `after` are both there -- each before row over its
/// after row.
#[test]
#[ignore = "a tool: needs a GPU; photographs every animation of the held thing to GPU_REPRO_DIR"]
fn the_animations_frame_by_frame() {
    use primitive_shared::blocks::Work as Meets;
    use primitive_shared::protocol::Action;
    use primitive_shared::types::{BLOCK_COOKED_MEAT, BLOCK_FLINT_KNIFE, BLOCK_FLINT_SPEAR};
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    let tag = std::env::var("MOD_TAG").unwrap_or_else(|_| "after".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let textures = TextureManager::load(device, queue, assets(), 16).expect("textures load");
    let world = world(device, queue, &textures);
    let rig = Rig::new(device, queue, &textures, assets(), (960, 540), 4);
    let layers = textures.face_layers();
    let walking = crate::logic::physics::DEFAULT_MOVE_SPEED;
    let running = walking * crate::logic::physics::SPRINT_MULTIPLIER;
    let bow = primitive_shared::arms::BLOCK_BOW;
    // Twelve frames across a blow, from the frame it is struck.
    let across = |held: BlockId| ((crate::logic::hand::blow_seconds(Some(held)) * FPS / 10.0).round() as usize).max(1);
    let act_every = |seconds: f32| ((seconds * FPS / 10.0).round() as usize).max(1);
    let animations = [
        Animation { strike: Some((30, Some(Meets::Wood))), every: across(BLOCK_STONE_AXE), ..animation("axe", BLOCK_STONE_AXE) },
        Animation { strike: Some((30, Some(Meets::Stone))), every: across(BLOCK_STONE_PICKAXE), ..animation("pick", BLOCK_STONE_PICKAXE) },
        Animation { strike: Some((30, None)), every: across(BLOCK_FLINT_KNIFE), ..animation("knife", BLOCK_FLINT_KNIFE) },
        Animation { strike: Some((30, None)), every: across(BLOCK_FLINT_SPEAR), ..animation("spear", BLOCK_FLINT_SPEAR) },
        Animation { act: Some((30, Action::Place)), every: act_every(crate::logic::player_model::PLACE_SECONDS), ..animation("place", BLOCK_COBBLESTONE) },
        Animation { act: Some((30, Action::Eat)), every: act_every(crate::logic::player_model::EAT_SECONDS), ..animation("eat", BLOCK_COOKED_MEAT) },
        Animation { draw: Some((30, 84)), every: 6, ..animation("bow", bow) },
        Animation { swap: Some((33, BLOCK_FLINT_KNIFE)), ..animation("swap", BLOCK_STONE_AXE) },
        Animation { speed: walking, every: 4, ..animation("walk", BLOCK_STONE_AXE) },
        Animation { speed: running, every: 3, ..animation("run", BLOCK_STONE_AXE) },
        Animation { turn: Some(4.0), ..animation("turn", BLOCK_STONE_AXE) },
        // Twenty-five degrees down, part of the way to the figure's fist
        // (`OwnBody::handed_over`), where a blow at the feet is struck.
        Animation { strike: Some((40, Some(Meets::Wood))), from: 40, every: across(BLOCK_STONE_AXE), down: 25.0, ..animation("axe-down", BLOCK_STONE_AXE) },
        Animation { strike: Some((40, Some(Meets::Stone))), from: 40, every: across(BLOCK_STONE_PICKAXE), down: 25.0, ..animation("pick-down", BLOCK_STONE_PICKAXE) },
        Animation { close: true, ..animation("grip-axe", BLOCK_STONE_AXE) },
        Animation { close: true, ..animation("grip-pick", BLOCK_STONE_PICKAXE) },
        Animation { close: true, ..animation("grip-knife", BLOCK_FLINT_KNIFE) },
        Animation { close: true, ..animation("grip-spear", BLOCK_FLINT_SPEAR) },
        Animation { close: true, strike: Some((30, Some(Meets::Wood))), from: 30 + 4 * across(BLOCK_STONE_AXE), ..animation("grip-axe-chop", BLOCK_STONE_AXE) },
    ];
    let only = std::env::var("ANIMS").ok();
    let fov = 95.0;
    rig.fov.set(fov);
    let dt = 1.0 / FPS;
    let mut rows = Vec::new();
    let mut grips = Vec::new();
    for a in animations.iter().filter(|a| only.as_ref().is_none_or(|only| only.split(',').any(|name| name == a.name))) {
        let pitch = -a.down.to_radians();
        let shots: Vec<usize> = if a.close { vec![a.from] } else { (0..12).map(|i| a.from + i * a.every).collect() };
        let last = *shots.last().expect("a frame");
        let mut body = OwnBody::new();
        let mut hand = crate::logic::hand::Hand::new();
        hand.nock(Some(primitive_shared::arms::BLOCK_FLINT_ARROW));
        let mut row = Vec::new();
        for frame in 0..=last {
            let held = match a.swap {
                Some((at, to)) if frame >= at => to,
                _ => a.held,
            };
            let own = me(Posture::Standing, dressed(held), STAND, 0.0, false);
            let t = frame as f32 / FPS;
            let feet = STAND + Vec3::X * (t * a.speed);
            let look_yaw = a.turn.map_or(0.0, |rate| rate * (t.clamp(0.5, 0.75) - 0.5));
            let eye = step_for_the_mod(&mut body, feet, Resting::Standing.eye(feet.as_dvec3()).as_vec3(), look_yaw, pitch, &own, false, None, fov);
            if let Some((at, target)) = a.strike {
                if frame == at {
                    hand.aim(target);
                    hand.strike(Some(held));
                }
            }
            hand.update(dt, false, a.speed, true, Some(held));
            if let Some((at, action)) = a.act {
                if frame == at {
                    hand.gesture(action);
                }
            }
            if let Some((from, loose)) = a.draw {
                if frame == loose {
                    hand.loose();
                }
                let draw = (frame >= from && frame < loose).then(|| ((frame - from) as f32 / 40.0).min(1.0));
                hand.set_arms(draw, None, dt);
            }
            body.step_hands(dt, Some(held), Some(&textures));
            let mut scratch = Geometry::default();
            body.build_held_into(ORIGIN, &layers, &world.light, Some(&textures), &mut scratch.entity.0, &mut scratch.entity.1, &mut scratch.item.0, &mut scratch.item.1);
            if !shots.contains(&frame) {
                continue;
            }
            let look = Vec3::new(look_yaw.cos() * pitch.cos(), pitch.sin(), look_yaw.sin() * pitch.cos());
            let to_world = glam::Mat4::look_to_rh(eye - ORIGIN, look, Vec3::Y).inverse();
            let mut g = Geometry::default();
            draw_for_the_mod(&body, &hand, &world, &textures, eye, to_world, fov, held, &mut g);
            let camera = if a.close {
                // Beside the fist, from its right and a little behind: the
                // haft into the fist and out of it, against the arm.
                let right = Vec3::new(-look_yaw.sin(), 0.0, look_yaw.cos());
                let fist = to_world.transform_point3(Vec3::new(0.28, -0.32, -0.62)) + ORIGIN;
                (fist + right * 0.75 + Vec3::Y * 0.12 - look * 0.15, fist)
            } else {
                (eye, eye + look)
            };
            let models = models(device, &g);
            rig.frame(Look::After, Quality::Balanced, true, &world, &models, camera, 0.5);
            let picture = rig.read();
            let name = format!("anim-{}-{:02}", a.name, row.len());
            let path = format!("{out}/{tag}-{name}.png");
            picture.save(&path).expect("write png");
            println!("{path}");
            row.push(name);
        }
        if a.close {
            grips.extend(row);
        } else {
            rows.push(row);
        }
    }
    if !grips.is_empty() {
        rows.push(grips);
    }
    if let Some(sheet) = compose_before_after(&out, &rows, Some((300, 40, 660, 500))) {
        let path = format!("{out}/анимации.png");
        sheet.save(&path).expect("write the sheet");
        println!("{path}");
    }
}

/// **A before-and-after sheet** of pictures `{before,after}-{name}.png` in
/// `dir`, or nothing unless both sets are there: with `rows` side by side when they are short, each before row over
/// its after row when they are long; each picture cut to `crop` (x, y, width,
/// height) if given and halved. The before half is edged in red, the after in green.
fn compose_before_after(dir: &str, rows: &[Vec<String>], crop: Option<(u32, u32, u32, u32)>) -> Option<image::RgbaImage> {
    let load = |tag: &str, name: &str| -> Option<image::RgbaImage> {
        let picture = image::open(format!("{dir}/{tag}-{name}.png")).ok()?.to_rgba8();
        let picture = match crop {
            Some((x, y, w, h)) => image::imageops::crop_imm(&picture, x, y, w, h).to_image(),
            None => picture,
        };
        let (w, h) = (picture.width() / 2, picture.height() / 2);
        Some(image::imageops::resize(&picture, w, h, image::imageops::FilterType::Triangle))
    };
    let mut tiles: Vec<Vec<(image::RgbaImage, image::RgbaImage)>> = Vec::new();
    for row in rows {
        let mut pairs = Vec::new();
        for name in row {
            match (load("before", name), load("after", name)) {
                (Some(before), Some(after)) => pairs.push((before, after)),
                _ => return None,
            }
        }
        tiles.push(pairs);
    }
    let (w, h) = tiles.first().and_then(|row| row.first()).map(|(tile, _)| (tile.width(), tile.height()))?;
    const GAP: u32 = 6;
    let across = rows.iter().map(Vec::len).max().unwrap_or(0) as u32;
    let stacked = across > 4;
    let (width, height) = if stacked {
        (across * (w + GAP), rows.len() as u32 * 2 * (h + GAP))
    } else {
        (2 * across * (w + GAP) + 4 * GAP, rows.len() as u32 * (h + GAP))
    };
    let mut sheet = image::RgbaImage::from_pixel(width, height, image::Rgba([40, 40, 40, 255]));
    let red = image::Rgba([200, 40, 40, 255]);
    let green = image::Rgba([40, 170, 60, 255]);
    let mut put = |tile: &image::RgbaImage, x: u32, y: u32, edge: image::Rgba<u8>| {
        for dy in 0..h + GAP / 2 {
            for dx in 0..w + GAP / 2 {
                if x + dx < width && y + dy < height {
                    sheet.put_pixel(x + dx, y + dy, edge);
                }
            }
        }
        image::imageops::overlay(&mut sheet, tile, i64::from(x), i64::from(y));
    };
    for (r, row) in tiles.iter().enumerate() {
        for (c, (before, after)) in row.iter().enumerate() {
            let (r, c) = (r as u32, c as u32);
            if stacked {
                put(before, c * (w + GAP), 2 * r * (h + GAP), red);
                put(after, c * (w + GAP), (2 * r + 1) * (h + GAP), green);
            } else {
                put(before, c * (w + GAP), r * (h + GAP), red);
                put(after, (across + c) * (w + GAP) + 4 * GAP, r * (h + GAP), green);
            }
        }
    }
    Some(sheet)
}

/// One picture of `the_body_as_the_mod_draws_it`: the body stepped through
/// `s` as the frame steps it, and drawn through the real pipeline.
fn shoot_for_the_mod(s: &Mod, device: &wgpu::Device, rig: &Rig, world: &World, textures: &TextureManager) -> image::RgbaImage {
    let bow = primitive_shared::arms::BLOCK_BOW;
    let air = primitive_shared::types::BLOCK_AIR;
    let layers = textures.face_layers();
    rig.fov.set(s.fov);
    let mut pitch = -s.down.to_radians();
    let mut outfit = dressed(s.held);
    outfit.worn[Slot::Back.index()] = air;
    let rider = s.posture == Posture::Mounted;
    let stand = if rider { STAND + Vec3::Y * primitive_shared::horse::RIDER_LIFT } else { STAND };
    // In bed the snapshot's yaw is the way the head lies, and the eye
    // looks the other way, down the bed.
    let head_yaw = std::f32::consts::PI;
    let mut own = me(s.posture, outfit, stand, if s.posture == Posture::Lying { head_yaw } else { 0.0 }, s.digging);
    if s.draw {
        own.arms = primitive_shared::protocol::Arms { guard: false, shield_index: 0, draw: 1.0 }.to_wire();
    }
    let resting = match s.posture {
        Posture::Mounted => Resting::Astride,
        Posture::Sitting => Resting::Sitting { facing: Some(0.0) },
        Posture::Lying => Resting::Lying { head_yaw },
        _ => Resting::Standing,
    };
    let mut body = OwnBody::new();
    let mut hand = crate::logic::hand::Hand::new();
    if s.held == bow {
        hand.nock(Some(primitive_shared::arms::BLOCK_FLINT_ARROW));
    }
    let frames = (1.5 * FPS) as usize;
    let dt = 1.0 / FPS;
    let (mut eye, mut look_yaw) = (Vec3::ZERO, 0.0);
    for frame in 0..=s.stop.unwrap_or(frames) {
        if let Some(rate) = s.tilt {
            // Down from level at `rate` degrees a second from half a
            // second in, as a mouse brings the look down, to `down`.
            // A negative rate brings it up, to a negative `down`.
            let gone = s.tilt_from + (frame as f32 / FPS - 0.5).max(0.0) * rate;
            pitch = -(if rate >= 0.0 { gone.min(s.down) } else { gone.max(s.down) }).to_radians();
        }
        let before = frames.saturating_sub(frame) as f32 / FPS;
        let feet = stand - Vec3::X * (before * s.speed);
        look_yaw = if s.posture == Posture::Lying { head_yaw + std::f32::consts::PI } else { 0.0 };
        if let Some((from, to, rate)) = s.turn {
            // A mouse swept round at `rate` between two moments and let go.
            let t = frame as f32 / FPS;
            look_yaw = rate * (t.clamp(from, to) - from);
        }
        let mut free = None;
        if let Some(alt) = s.alt {
            // Turned over the last half second, as a mouse turns it.
            let k = (1.0 - before / 0.5).clamp(0.0, 1.0);
            look_yaw = alt.to_radians() * k;
            free = Some(crate::logic::own_body::LookingAbout { yaw: 0.0, pitch, held: true });
        }
        eye = step_for_the_mod(&mut body, feet, resting.eye(feet.as_dvec3()).as_vec3(), look_yaw, pitch, &own, rider, free, s.fov);
        if let Some(until) = s.buried_until {
            body.leave_out_the_buried(1.0 / FPS, |_| frame < until);
        }
        if let Some(into) = s.chop {
            hand.aim(Some(primitive_shared::blocks::Work::Wood));
            let length = crate::logic::hand::blow_seconds(Some(s.held));
            let impact = crate::logic::hand::impact_at(Some(s.held));
            if frame + (into * impact * length * FPS).round() as usize == frames {
                hand.strike(Some(s.held));
            }
        }
        if s.strike_at == Some(frame) {
            hand.aim(Some(primitive_shared::blocks::Work::Wood));
            hand.strike(Some(s.held));
        }
        hand.update(dt, s.digging, s.speed, true, Some(s.held));
        if let Some((action, into)) = s.act {
            if frame == frames - (into * FPS) as usize {
                hand.gesture(action);
            }
        }
        match s.loosed {
            Some(after) if frame + after < frames => hand.set_arms(Some(1.0), None, dt),
            Some(after) => {
                if frame + after == frames {
                    hand.loose();
                }
                hand.set_arms(None, None, dt);
            }
            None if s.draw => hand.set_arms(Some(1.0), None, dt),
            None => {}
        }
        body.step_hands(dt, Some(s.held), Some(textures));
        // ...and what the figure's fist holds built on every frame, drawn or
        // not, as `frame::scene` builds it: the hand-over is decided by
        // where it was last measured (`OwnBody::figure_shows_it`).
        let mut scratch = Geometry::default();
        body.build_held_into(ORIGIN, &layers, &world.light, Some(textures), &mut scratch.entity.0, &mut scratch.entity.1, &mut scratch.item.0, &mut scratch.item.1);
    }
    if let Some(phase) = s.blow {
        hand.strike(Some(s.held));
        hand.freeze(phase);
    }
    let mut g = Geometry::default();
    if rider {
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
        entities.build_meshes_into(ORIGIN, &layers, &world.light, Some(textures), &mut g.entity.0, &mut g.entity.1, &mut g.item.0, &mut g.item.1);
    }
    let look = Vec3::new(look_yaw.cos() * pitch.cos(), pitch.sin(), look_yaw.sin() * pitch.cos());
    let to_world = glam::Mat4::look_to_rh(eye - ORIGIN, look, Vec3::Y).inverse();
    draw_for_the_mod(&body, &hand, world, textures, eye, to_world, s.fov, s.held, &mut g);
    if s.figure_aside {
        for vertex in &mut g.figures.0 {
            vertex.position = (Vec3::from(vertex.position) + Vec3::new(64.0, 0.0, 64.0)).to_array();
        }
    }
    let mut camera = (eye, eye + look);
    if s.close {
        // Close beside the right fist, from the right and a little ahead:
        // what is held, against the arm holding it. The view model is kept
        // -- it is in the world beside the eye like everything else -- so
        // a look level shows how the screen's fist holds a thing, and a look
        // down how the figure's does, from the same place.
        camera = (eye + Vec3::new(0.45, -0.25, 2.1), eye + Vec3::new(0.35, -0.40, 0.2));
    } else if s.side {
        // From the right of the body, level with the chest: the view
        // model has no place out here, so it is left out.
        camera = (eye + Vec3::new(0.15, -0.45, 1.7), eye + Vec3::new(0.0, -0.6, 0.0));
        g.hand = Default::default();
        g.arms = Default::default();
        g.held = Default::default();
        g.held_items = Default::default();
    }
    let models = models(device, &g);
    rig.frame(Look::After, Quality::Balanced, true, world, &models, camera, s.hour);
    let mut picture = rig.read();
    if s.side || s.close {
        // The eye, a red square, and where it looks, a red line.
        let project = |p: Vec3| {
            let clip = rig.view_proj(camera) * (p - rig.origin.get()).extend(1.0);
            ((clip.x / clip.w * 0.5 + 0.5) * rig.width as f32, (0.5 - clip.y / clip.w * 0.5) * rig.height as f32)
        };
        let mut dot = |(x, y): (f32, f32), r: i32| {
            for dy in -r..=r {
                for dx in -r..=r {
                    let (px, py) = (x as i32 + dx, y as i32 + dy);
                    if px >= 0 && py >= 0 && (px as u32) < picture.width() && (py as u32) < picture.height() {
                        picture.put_pixel(px as u32, py as u32, image::Rgba([255, 0, 0, 255]));
                    }
                }
            }
        };
        for i in 0..=40 {
            dot(project(eye + look * (i as f32 * 0.02)), 1);
        }
        dot(project(eye), 4);
    }
    picture
}

/// One frame of the body for `the_body_as_the_mod_draws_it`, as the
/// game's frame steps it; the eye the picture is taken from.
#[allow(clippy::too_many_arguments)]
fn step_for_the_mod(
    body: &mut OwnBody,
    feet: Vec3,
    eye: Vec3,
    look_yaw: f32,
    pitch: f32,
    own: &PlayerState,
    rider: bool,
    free_look: Option<crate::logic::own_body::LookingAbout>,
    fov: f32,
) -> Vec3 {
    body.step(
        1.0 / FPS,
        &Moment {
            feet: feet.as_dvec3(),
            look_yaw,
            pitch,
            on_ground: true,
            own: Some(own),
            horse_yaw: rider.then_some(0.0),
            oars_yaw: None,
            free_look,
            fov_y: fov.to_radians(),
        },
    );
    eye
}

/// The body, the hands and what they hold for `the_body_as_the_mod_draws_it`,
/// as `frame::scene` builds them.
#[allow(clippy::too_many_arguments)]
fn draw_for_the_mod(
    body: &OwnBody,
    hand: &crate::logic::hand::Hand,
    world: &World,
    textures: &TextureManager,
    eye: Vec3,
    to_world: glam::Mat4,
    fov: f32,
    held: BlockId,
    g: &mut Geometry,
) {
    let layers = textures.face_layers();
    body.build_into(ORIGIN, &world.light, &mut g.actor.0, &mut g.actor.1);
    body.build_into(ORIGIN, &world.light, &mut g.trunk.0, &mut g.trunk.1);
    body.build_arms_into(ORIGIN, &world.light, &mut g.actor.0, &mut g.actor.1);
    body.build_shadow_into(ORIGIN, &mut g.figures.0, &mut g.figures.1);
    g.own_figure = true;
    body.build_held_into(ORIGIN, &layers, &world.light, Some(textures), &mut g.entity.0, &mut g.entity.1, &mut g.item.0, &mut g.item.1);
    // One pair of arms (`OwnBody::screen_hands`), as `frame::scene` draws it.
    let screen = body.screen_hands();
    hand.set_body_holds(true);
    hand.build_into(
        !body.figure_arms(),
        Some(held),
        &layers,
        Some(textures),
        crate::logic::entities::sampled_light(eye.as_dvec3(), &world.light),
        None,
        &mut g.hand.0,
        &mut g.hand.1,
    );
    let mut hands = crate::logic::own_body::FirstPersonHands::default();
    if screen {
        body.build_hands_into(ORIGIN, &world.light, to_world, fov.to_radians(), hand.body_motion(Some(held)), Some(held), &layers, Some(textures), &mut hands);
    }
    g.arms = hands.arms;
    g.held = hands.held;
    g.held_items = hands.items;
}

/// **"Анимация бега с опущенным предметом странная -- предмет дёргается и
/// пропадает"** and **"опускание предмета слишком резкое"**: an axe at a
/// sprint 30, 45 and 60 degrees down, sixteen frames running at sixty a
/// second; the look nodded from level to sixty in three tenths of a
/// second, twenty frames running; and the looks `where_the_held_thing_goes`
/// found with nothing held in the frame. The owner's field of ninety-five.
///
/// ```text
/// GPU_REPRO_DIR=C:/Users/Admin/Documents/primitive-first-person/run MOD_TAG=before \
///     cargo test -p primitive_client --lib the_run_with_the_thing_lowered -- --ignored --nocapture
/// ```
///
/// `{tag}-{row}-{frame}.png`, and `бег-с-предметом.png` beside them once
/// `before` and `after` are both there: each before row over its after row.
#[test]
#[ignore = "a tool: needs a GPU; photographs a sprint and a nod with an axe lowered to GPU_REPRO_DIR"]
fn the_run_with_the_thing_lowered() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    let tag = std::env::var("MOD_TAG").unwrap_or_else(|_| "after".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let textures = TextureManager::load(device, queue, assets(), 16).expect("textures load");
    let world = world(device, queue, &textures);
    let rig = Rig::new(device, queue, &textures, assets(), (960, 540), 4);
    let running = crate::logic::physics::DEFAULT_MOVE_SPEED * crate::logic::physics::SPRINT_MULTIPLIER;
    let walking = crate::logic::physics::DEFAULT_MOVE_SPEED;
    let mut rows: Vec<Vec<(String, Mod)>> = Vec::new();
    for down in [30.0, 45.0, 60.0] {
        let s = Mod { fov: 95.0, speed: running, ..modded("run", down) };
        rows.push((60..76).map(|frame| (format!("run{down:.0}-{frame:02}"), Mod { stop: Some(frame), ..s })).collect());
    }
    // From half a second in at two hundred degrees a second: level to
    // sixty in eighteen frames.
    let s = Mod { fov: 95.0, tilt: Some(200.0), ..modded("nod", 60.0) };
    rows.push((28..48).map(|frame| (format!("nod-{frame:02}"), Mod { stop: Some(frame), ..s })).collect());
    // The looks `where_the_held_thing_goes` found with nothing in the frame.
    use primitive_shared::types::{BLOCK_BREAD, BLOCK_COBBLESTONE, BLOCK_FLINT_KNIFE, BLOCK_TORCH};
    let empty = |name: &str, held: BlockId, speed: f32, down: f32| (format!("empty-{name}"), Mod { fov: 95.0, held, speed, stop: Some(75), ..modded("empty", down) });
    rows.push(vec![
        empty("axe-run-50", BLOCK_STONE_AXE, running, 50.0),
        empty("knife-walk-45", BLOCK_FLINT_KNIFE, walking, 45.0),
        empty("pick-walk-37", BLOCK_STONE_PICKAXE, walking, 37.0),
        empty("torch-run-40", BLOCK_TORCH, running, 40.0),
        empty("bread-35", BLOCK_BREAD, 0.0, 35.0),
        empty("bread-run-05", BLOCK_BREAD, running, 5.0),
        empty("block-walk-35", BLOCK_COBBLESTONE, walking, 35.0),
        empty("bow-32", primitive_shared::arms::BLOCK_BOW, 0.0, 32.0),
    ]);
    let mut names = Vec::new();
    for row in &rows {
        let mut line = Vec::new();
        for (name, s) in row {
            let picture = shoot_for_the_mod(s, device, &rig, &world, &textures);
            let path = format!("{out}/{tag}-{name}.png");
            picture.save(&path).expect("write png");
            println!("{path}");
            line.push(name.clone());
        }
        names.push(line);
    }
    if let Some(sheet) = compose_before_after(&out, &names, Some((300, 140, 660, 400))) {
        let path = format!("{out}/бег-с-предметом.png");
        sheet.save(&path).expect("write the sheet");
        println!("{path}");
    }
}

// ---- where the held thing is, counted rather than looked at ----

/// How one source of the held thing is seen in a frame: the share of its
/// corners inside the frame and the middle of them on the screen (-1..1).
#[derive(Clone, Copy, Debug, Default)]
struct HeldSeen {
    share: f32,
    middle: glam::Vec2,
    /// The middle of its corners from the eye, in the world.
    from_eye: Vec3,
}

/// One frame of `held_frames`: the look's degrees down, and what the
/// screen's fist and the figure's draw of the thing held.
#[derive(Clone, Copy, Debug)]
struct HeldFrame {
    down: f32,
    screen: Option<HeldSeen>,
    figure: Option<HeldSeen>,
}

impl HeldFrame {
    /// How many times the thing is in the frame.
    fn seen(&self) -> usize {
        // A corner in the frame, or the middle: a knife at the top of a dig
        // is near enough the eye to cross the whole frame with every corner
        // outside it.
        let inside = |s: HeldSeen| s.share > 0.0 || (s.from_eye.length() > 0.05 && s.middle.x.abs() <= 1.0 && s.middle.y.abs() <= 1.0);
        [self.screen, self.figure].iter().filter(|s| s.is_some_and(inside)).count()
    }
    fn middle(&self) -> Option<glam::Vec2> {
        self.screen.or(self.figure).map(|s| s.middle)
    }
}

/// What `held_frames` does with the feet and the hand.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Gait {
    Still,
    Walk,
    Run,
    Dig,
}

/// The corners of a held thing as the frame would draw them: the share in
/// a sixteen-by-nine frame `fov` high from the eye `to_world` stands for.
fn held_seen(points: &[Vec3], to_world: glam::Mat4, fov: f32) -> Option<HeldSeen> {
    if points.is_empty() {
        return None;
    }
    let view = to_world.inverse();
    let (t, aspect) = ((fov.to_radians() * 0.5).tan(), 16.0 / 9.0);
    let mut inside = 0;
    let eye = to_world.transform_point3(Vec3::ZERO);
    let from_eye = points.iter().copied().sum::<Vec3>() / points.len() as f32 - eye;
    for &p in points {
        let v = view.transform_point3(p);
        let s = glam::Vec2::new(v.x / (-v.z * t * aspect), v.y / (-v.z * t));
        if v.z < -0.05 && s.x.abs() <= 1.0 && s.y.abs() <= 1.0 {
            inside += 1;
        }
    }
    // The middle is the middle of the thing, put on the screen: a mean of
    // the corners' own places on it is thrown anywhere by one corner near
    // the plane of the eye.
    let middle = view.transform_point3(eye + from_eye);
    // Behind the eye it is nowhere on the screen.
    let middle = if middle.z < -0.05 { glam::Vec2::new(middle.x / (-middle.z * t * aspect), middle.y / (-middle.z * t)) } else { glam::Vec2::splat(9.0) };
    Some(HeldSeen { share: inside as f32 / points.len() as f32, middle, from_eye })
}

/// **The thing held, frame by frame, counted**: a body and a hand stepped
/// as the game steps them, the look `down(frame)` degrees under the level,
/// and on every frame what the screen's fist and the figure's draw of it.
#[allow(clippy::too_many_arguments)]
fn held_frames(textures: &TextureManager, held: BlockId, gait: Gait, fov: f32, alt: Option<f32>, frames: usize, down: impl Fn(usize) -> f32) -> Vec<HeldFrame> {
    let layers = textures.face_layers();
    let light = primitive_shared::lighting::LightMap::new();
    let own = me(Posture::Standing, dressed(held), STAND, 0.0, gait == Gait::Dig);
    let speed = match gait {
        Gait::Walk => crate::logic::physics::DEFAULT_MOVE_SPEED,
        Gait::Run => crate::logic::physics::DEFAULT_MOVE_SPEED * crate::logic::physics::SPRINT_MULTIPLIER,
        _ => 0.0,
    };
    let mut body = OwnBody::new();
    let mut hand = crate::logic::hand::Hand::new();
    let dt = 1.0 / FPS;
    let mut out = Vec::new();
    for frame in 0..frames {
        let degrees = down(frame);
        let pitch = -degrees.to_radians();
        let feet = STAND + Vec3::X * (frame as f32 * dt * speed);
        let eye = Resting::Standing.eye(feet.as_dvec3()).as_vec3();
        let look_yaw = alt.unwrap_or(0.0).to_radians();
        let free = alt.map(|_| crate::logic::own_body::LookingAbout { yaw: 0.0, pitch, held: true });
        step_for_the_mod(&mut body, feet, eye, look_yaw, pitch, &own, false, free, fov);
        hand.update(dt, gait == Gait::Dig, speed, true, Some(held));
        body.step_hands(dt, Some(held), Some(textures));
        let motion = hand.body_motion(body.visual_slot(Some(held)));
        body.follow_hand(motion.stroke);
        let look = Vec3::new(look_yaw.cos() * pitch.cos(), pitch.sin(), look_yaw.sin() * pitch.cos());
        let to_world = glam::Mat4::look_to_rh(eye, look, Vec3::Y).inverse();
        let mut hands = crate::logic::own_body::FirstPersonHands::default();
        // As in frame::scene, measure the figure before using its grip for
        // this frame's screen hand, not the previous frame's.
        let (mut fv, mut fi, mut iv, mut ii) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        body.build_held_into(Vec3::ZERO, &layers, &light, Some(textures), &mut fv, &mut fi, &mut iv, &mut ii);
        if body.screen_hands() {
            body.build_hands_into(Vec3::ZERO, &light, to_world, fov.to_radians(), motion, Some(held), &layers, Some(textures), &mut hands);
        }
        let screen: Vec<Vec3> = hands.held.0.iter().map(|v| Vec3::from(v.position)).chain(hands.items.0.iter().map(|v| Vec3::from(v.position))).collect();
        let figure: Vec<Vec3> = fv.iter().map(|v| Vec3::from(v.position)).chain(iv.iter().map(|v| Vec3::from(v.position))).collect();
        out.push(HeldFrame { down: degrees, screen: held_seen(&screen, to_world, fov), figure: held_seen(&figure, to_world, fov) });
    }
    out
}

/// What `where_the_held_thing_goes` puts in the fist: the six of
/// `HELD_THINGS`, a block and a mouthful.
const COUNTED_THINGS: [(&str, BlockId); 8] = [
    HELD_THINGS[0],
    HELD_THINGS[1],
    HELD_THINGS[2],
    HELD_THINGS[3],
    HELD_THINGS[4],
    HELD_THINGS[5],
    ("block", primitive_shared::types::BLOCK_COBBLESTONE),
    ("bread", primitive_shared::types::BLOCK_BREAD),
];

#[test]
#[ignore = "needs a GPU for the real item atlas"]
fn one_item_through_rod_switches_and_narrow_views() {
    use primitive_shared::types::{BLOCK_APPLE, BLOCK_FISHING_ROD};
    let (device, queue) = crate::engine::test_gpu().expect("GPU for item atlas");
    let textures = TextureManager::load(device, queue, assets(), 16).expect("textures load");
    let layers = textures.face_layers();
    let light = primitive_shared::lighting::LightMap::new();
    let eye = Resting::Standing.eye(STAND.as_dvec3()).as_vec3();
    let to_world = glam::Mat4::look_to_rh(eye, Vec3::X, Vec3::Y).inverse();
    let mut body = OwnBody::new();
    let mut hand = crate::logic::hand::Hand::new();
    hand.set_body_holds(true);
    for id in [BLOCK_APPLE, BLOCK_FISHING_ROD, BLOCK_APPLE] {
        let own = me(Posture::Standing, dressed(id), STAND, 0.0, false);
        for frame in 0..40 {
            let moment = Moment { feet: STAND.as_dvec3(), look_yaw: 0.0, pitch: 0.0, on_ground: true, own: Some(&own), horse_yaw: None, oars_yaw: None, free_look: None, fov_y: 100f32.to_radians() };
            body.step_local(1.0 / FPS, &moment, Some(id), Some(&textures));
            hand.update(1.0 / FPS, false, 0.0, true, Some(id));
            let shown = body.visual_slot(Some(id));
            let (mut v, mut i) = (Vec::new(), Vec::new());
            hand.build_into(true, shown, &layers, Some(&textures), (15, 0), None, &mut v, &mut i);
            let mut hands = crate::logic::own_body::FirstPersonHands::default();
            body.build_hands_into(Vec3::ZERO, &light, to_world, 100f32.to_radians(), hand.body_motion(shown), shown, &layers, Some(&textures), &mut hands);
            let in_body = !hands.held.1.is_empty() || !hands.items.1.is_empty();
            assert_eq!(i.is_empty(), in_body, "slot {id:?} frame {frame}");
        }
        assert_eq!(body.visual_slot(Some(id)), Some(id));
    }
    for (id, gait, fov) in [
        (primitive_shared::arms::BLOCK_BOW, Gait::Still, 30.0),
        (primitive_shared::types::BLOCK_BRONZE_SAW, Gait::Dig, 45.0),
        (primitive_shared::types::BLOCK_FLINT_SPEAR, Gait::Still, 70.0),
    ] {
        let frames = held_frames(&textures, id, gait, fov, None, 160, |f| (15 + f.saturating_sub(40) / 4 * 3).min(89) as f32);
        for (i, frame) in frames.iter().enumerate().skip(40) {
            assert_eq!(frame.seen(), 1, "item {id:?} frame {i}: {frame:?}");
        }
    }
}

/// **"Можно найти угол, при котором предмет в руках исчезает"**: every
/// look from level to 89 degrees down, a degree at a time and a third of a
/// second at each -- a whole stride of a run -- standing, walking, running
/// and crouched at a dig, with Alt held level and turned, at fields of 70,
/// 95 and 120, for each thing in `COUNTED_THINGS`: how many times the
/// thing held is in the frame (0, 1 or 2), by geometry rather than by eye,
/// and the most it moves on the screen between two frames at one look.
///
/// ```text
/// cargo test -p primitive_client --lib where_the_held_thing_goes -- --ignored --nocapture
/// ```
#[test]
#[ignore = "a tool: needs a GPU for the atlas's models; prints where the held thing is not drawn once"]
fn where_the_held_thing_goes() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let textures = TextureManager::load(device, queue, assets(), 16).expect("textures load");
    const AT_EACH: usize = 20;
    for (thing, held) in COUNTED_THINGS {
        for gait in [Gait::Still, Gait::Walk, Gait::Run, Gait::Dig] {
            for (fov, alt) in [(70.0, None), (95.0, None), (120.0, None), (95.0, Some(0.0)), (95.0, Some(60.0))] {
                let frames = held_frames(&textures, held, gait, fov, alt, 30 + 90 * AT_EACH, |f| (f.saturating_sub(30) / AT_EACH) as f32);
                let mut wrong: Vec<String> = Vec::new();
                let mut jump = (0.0f32, 0.0f32);
                for pair in frames[30..].windows(2) {
                    let n = pair[1].seen();
                    if n != 1 {
                        wrong.push(format!("{}:{n}", pair[1].down));
                    }
                    if let (Some(a), Some(b)) = (pair[0].middle(), pair[1].middle()) {
                        if pair[0].down == pair[1].down && a.distance(b) > jump.0 {
                            jump = (a.distance(b), pair[1].down);
                        }
                    }
                }
                wrong.dedup();
                // Free look intentionally leaves the item with the body.
                if alt.is_none() {
                    assert!(wrong.is_empty(), "{thing} {gait:?} fov{fov}: {wrong:?}");
                }
                let alt = alt.map_or(String::new(), |a| format!(" alt{a}"));
                println!(
                    "{thing:6} {gait:?} fov{fov}{alt}: worst step {:.3} at {}; not once: {}",
                    jump.0,
                    jump.1,
                    if wrong.is_empty() { "none".to_string() } else { wrong.join(" ") }
                );
            }
        }
    }
}

/// **"Анимация бега с опущенным предметом странная -- предмет дёргается и
/// пропадает"**: a run, 30, 45 and 60 degrees down, and the look nodded
/// from level to sixty in three tenths of a second -- frame by frame,
/// where the thing held is on the screen and how many times it is drawn.
///
/// ```text
/// cargo test -p primitive_client --lib the_held_thing_frame_by_frame -- --ignored --nocapture
/// ```
///
/// `HELD_PROBE=<thing>,<still|walk|run|dig>,<field>,<from>,<to>` instead
/// prints a look swept from one degree down to another a third of a
/// second at each -- a line `where_the_held_thing_goes` printed, opened up.
#[test]
#[ignore = "a tool: needs a GPU for the atlas's models; prints the held thing frame by frame"]
fn the_held_thing_frame_by_frame() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let textures = TextureManager::load(device, queue, assets(), 16).expect("textures load");
    if let Ok(probe) = std::env::var("HELD_PROBE") {
        let parts: Vec<&str> = probe.split(',').collect();
        let held = COUNTED_THINGS.iter().find(|(name, _)| *name == parts[0]).expect("a thing of COUNTED_THINGS").1;
        let gait = match parts[1] {
            "walk" => Gait::Walk,
            "run" => Gait::Run,
            "dig" => Gait::Dig,
            _ => Gait::Still,
        };
        let number = |i: usize| parts[i].parse::<f32>().expect("a number");
        let (fov, from, to) = (number(2), number(3) as usize, number(4) as usize);
        let frames = held_frames(&textures, held, gait, fov, None, 30 + (to - from + 1) * 20, |f| (from + f.saturating_sub(30) / 20) as f32);
        for (i, f) in frames.iter().enumerate().skip(30) {
            let s = |h: Option<HeldSeen>| h.map_or("-".to_string(), |h| format!("{:.2}@({:+.2},{:+.2}) eye+({:+.2},{:+.2},{:+.2})", h.share, h.middle.x, h.middle.y, h.from_eye.x, h.from_eye.y, h.from_eye.z));
            println!("  {i:4} {:5.1}  n={} screen {} figure {}", f.down, f.seen(), s(f.screen), s(f.figure));
        }
        return;
    }
    let print = |name: &str, frames: &[HeldFrame]| {
        println!("{name}");
        for (i, f) in frames.iter().enumerate() {
            let s = |h: Option<HeldSeen>| h.map_or("-".to_string(), |h| format!("{:.2}@({:+.2},{:+.2}) eye+({:+.2},{:+.2},{:+.2})", h.share, h.middle.x, h.middle.y, h.from_eye.x, h.from_eye.y, h.from_eye.z));
            println!("  {i:3} {:5.1}  n={} screen {} figure {}", f.down, f.seen(), s(f.screen), s(f.figure));
        }
    };
    for degrees in [30.0, 45.0, 60.0] {
        let frames = held_frames(&textures, BLOCK_STONE_AXE, Gait::Run, 95.0, None, 90, |_| degrees);
        print(&format!("run {degrees}"), &frames[60..]);
    }
    let frames = held_frames(&textures, BLOCK_STONE_AXE, Gait::Still, 95.0, None, 60, |f| (f.saturating_sub(10) as f32 * 60.0 / 18.0).min(60.0));
    print("nod 0-60 in 0.3 s", &frames[5..]);
}

/// **"При взгляде вниз рука трясётся и мерцает"**: the look brought down
/// slowly from level to eighty degrees, one continuous run of the game's
/// clocks (`OwnBody`, `Hand`), and every frame of it photographed -- at
/// sixty frames a second, and at the uneven ten to twenty-five a debug
/// build draws (`TILT_PACE=slow`), which is where the owner saw it.
///
/// ```text
/// GPU_REPRO_DIR=C:/Users/Admin/Downloads/flatcraft-nightcheck/hand MOD_TAG=before TILT_HELD=pebble,empty \
///     cargo test -p primitive_client --lib the_look_tilting_down_frame_by_frame -- --ignored --nocapture
/// ```
///
/// `TILT_HELD` names things of `TILT_THINGS`, `TILT_RATE` the degrees a
/// second (20), `TILT_EVERY` photographs every n-th frame (1; 0 prints
/// without photographing), `TILT_PACE` is `60`, `slow` or both. Writes
/// `{tag}-tilt-{thing}-{pace}-{frame}.png` and prints a line a frame: the
/// look, which fist draws, and where on the screen the arm's middle and the
/// thing's middle are.
#[test]
#[ignore = "a tool: needs a GPU; photographs a slow look down frame by frame to GPU_REPRO_DIR"]
fn the_look_tilting_down_frame_by_frame() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    let tag = std::env::var("MOD_TAG").unwrap_or_else(|_| "after".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let textures = TextureManager::load(device, queue, assets(), 16).expect("textures load");
    let world = world(device, queue, &textures);
    let rig = Rig::new(device, queue, &textures, assets(), (960, 540), 4);
    let wanted = std::env::var("TILT_HELD").unwrap_or_else(|_| "empty,pebble".to_string());
    let rate: f32 = std::env::var("TILT_RATE").ok().and_then(|v| v.parse().ok()).unwrap_or(20.0);
    let every: usize = std::env::var("TILT_EVERY").ok().and_then(|v| v.parse().ok()).unwrap_or(1);
    let paces: Vec<String> = std::env::var("TILT_PACE").unwrap_or_else(|_| "60,slow".to_string()).split(',').map(str::to_string).collect();
    for name in wanted.split(',') {
        let held = TILT_THINGS.iter().find(|(n, _)| *n == name).unwrap_or_else(|| panic!("{name} is not in TILT_THINGS")).1;
        for pace in &paces {
            let frames = tilt_run(&textures, &world, &rig, device, held, rate, pace, every, |frame, picture| {
                let path = format!("{out}/{tag}-tilt-{name}-{pace}-{frame:03}.png");
                picture.save(&path).expect("write png");
            });
            println!("{name} at {pace}: {frames} frames");
        }
    }
}

/// **"Камень в руке крутится как попало, частично внутри руки, при повороте
/// выходит из неё"**: what the fist holds, every other frame at sixty a
/// second, through a walk, a turn swept and let go, a look up, a look down
/// and a blow -- the things of `TILT_HELD` (`pebble,stick,pick,log,bow` by
/// default), at the owner's field of ninety-five.
///
/// ```text
/// GPU_REPRO_DIR=C:/Users/Admin/Downloads/flatcraft-nightcheck/hand MOD_TAG=before \
///     cargo test -p primitive_client --lib the_held_thing_moved_about -- --ignored --nocapture
/// ```
///
/// Writes `{tag}-moved-{thing}-{movement}-{frame}.png`.
#[test]
#[ignore = "a tool: needs a GPU; photographs what the fist holds through every movement to GPU_REPRO_DIR"]
fn the_held_thing_moved_about() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    let tag = std::env::var("MOD_TAG").unwrap_or_else(|_| "after".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let textures = TextureManager::load(device, queue, assets(), 16).expect("textures load");
    let world = world(device, queue, &textures);
    let rig = Rig::new(device, queue, &textures, assets(), (960, 540), 4);
    let wanted = std::env::var("TILT_HELD").unwrap_or_else(|_| "pebble,stick,pick,log,bow".to_string());
    let walking = crate::logic::physics::DEFAULT_MOVE_SPEED;
    // The settings' own 70 by `TILT_FOV=70`: at 95 the figure's fist holds
    // more of these, and at the default the screen's does.
    let fov: f32 = std::env::var("TILT_FOV").ok().and_then(|f| f.parse().ok()).unwrap_or(95.0);
    for name in wanted.split(',') {
        let held = TILT_THINGS.iter().find(|(n, _)| *n == name).unwrap_or_else(|| panic!("{name} is not in TILT_THINGS")).1;
        let movements = [
            ("walk", Mod { held, fov, speed: walking, ..modded("walk", 10.0) }, 60..84),
            ("turn", Mod { held, fov, turn: Some((0.5, 0.9, 4.0)), ..modded("turn", 10.0) }, 28..64),
            ("up", Mod { held, fov, tilt: Some(-60.0), ..modded("up", -35.0) }, 28..64),
            ("down", Mod { held, fov, tilt: Some(60.0), ..modded("down", 60.0) }, 28..90),
            ("blow", Mod { held, fov, strike_at: Some(12), ..modded("blow", 10.0) }, 10..90),
            ("dig", Mod { held, fov, digging: true, ..modded("dig", 25.0) }, 10..90),
        ];
        let moves = std::env::var("TILT_MOVES").unwrap_or_default();
        for (movement, s, frames) in movements.into_iter().filter(|(m, _, _)| moves.is_empty() || moves.split(',').any(|w| w == *m)) {
            for frame in frames.step_by(2) {
                let picture = shoot_for_the_mod(&Mod { stop: Some(frame), ..s }, device, &rig, &world, &textures);
                let path = format!("{out}/{tag}-moved-{name}-{movement}-{frame:03}.png");
                picture.save(&path).expect("write png");
            }
            println!("{name} {movement}");
        }
    }
}

/// What `the_look_tilting_down_frame_by_frame` can put in the fist.
const TILT_THINGS: [(&str, BlockId); 10] = [
    ("empty", primitive_shared::types::BLOCK_AIR),
    ("pebble", primitive_shared::types::BLOCK_PEBBLE),
    ("stick", primitive_shared::types::BLOCK_STICK),
    ("pick", BLOCK_STONE_PICKAXE),
    ("axe", BLOCK_STONE_AXE),
    ("log", primitive_shared::types::BLOCK_LOG),
    ("bow", primitive_shared::arms::BLOCK_BOW),
    ("block", primitive_shared::types::BLOCK_COBBLESTONE),
    ("flint", primitive_shared::types::BLOCK_FLINT),
    ("torch", primitive_shared::types::BLOCK_TORCH),
];

/// The frame times of `TILT_PACE=slow`: a debug build's, uneven, ten to
/// twenty-five a second.
const SLOW_FRAMES: [f32; 8] = [0.055, 0.09, 0.048, 0.1, 0.062, 0.04, 0.085, 0.07];

/// One run of `the_look_tilting_down_frame_by_frame`; how many frames.
#[allow(clippy::too_many_arguments)]
fn tilt_run(
    textures: &TextureManager,
    world: &World,
    rig: &Rig,
    device: &wgpu::Device,
    held: BlockId,
    rate: f32,
    pace: &str,
    every: usize,
    mut save: impl FnMut(usize, image::RgbaImage),
) -> usize {
    let fov = 95.0f32;
    rig.fov.set(fov);
    let layers = textures.face_layers();
    let own = me(Posture::Standing, dressed(held), STAND, 0.0, false);
    let mut body = OwnBody::new();
    let mut hand = crate::logic::hand::Hand::new();
    let (mut t, mut frame) = (0.0f32, 0usize);
    let to = 80.0f32;
    let end = 0.5 + to / rate + 0.5;
    while t < end {
        let dt = if pace == "slow" { SLOW_FRAMES[frame % SLOW_FRAMES.len()] } else { 1.0 / FPS };
        t += dt;
        let down = ((t - 0.5).max(0.0) * rate).min(to);
        let pitch = -down.to_radians();
        let eye = Resting::Standing.eye(STAND.as_dvec3()).as_vec3();
        body.step(
            dt,
            &Moment { feet: STAND.as_dvec3(), look_yaw: 0.0, pitch, on_ground: true, own: Some(&own), horse_yaw: None, oars_yaw: None, free_look: None, fov_y: fov.to_radians() },
        );
        hand.update(dt, false, 0.0, true, Some(held));
        body.step_hands(dt, Some(held), Some(textures));
        let mut scratch = Geometry::default();
        body.build_held_into(ORIGIN, &layers, &world.light, Some(textures), &mut scratch.entity.0, &mut scratch.entity.1, &mut scratch.item.0, &mut scratch.item.1);
        let look = Vec3::new(pitch.cos(), pitch.sin(), 0.0);
        let to_world = glam::Mat4::look_to_rh(eye - ORIGIN, look, Vec3::Y).inverse();
        let mut g = Geometry::default();
        draw_for_the_mod(&body, &hand, world, textures, eye, to_world, fov, held, &mut g);
        let seen = |points: Vec<Vec3>| held_seen(&points, to_world, fov).map_or("-".to_string(), |h| format!("({:+.3},{:+.3})", h.middle.x, h.middle.y));
        let arm = seen(g.arms.0.iter().map(|v| Vec3::from(v.position)).collect());
        let screen_held = seen(g.held.0.iter().map(|v| Vec3::from(v.position)).chain(g.held_items.0.iter().map(|v| Vec3::from(v.position))).collect());
        let figure_held = seen(g.entity.0.iter().map(|v| Vec3::from(v.position)).chain(g.item.0.iter().map(|v| Vec3::from(v.position))).collect());
        println!("  {frame:3} t={t:.3} dt={dt:.3} down={down:5.1} screen={} arm={arm} held={screen_held} figure={figure_held}", u8::from(body.screen_hands()));
        if every > 0 && frame % every == 0 {
            let models = models(device, &g);
            rig.frame(Look::After, Quality::Balanced, true, world, &models, (eye, eye + look), 0.5);
            save(frame, rig.read());
        }
        frame += 1;
    }
    frame
}

/// **"Тут будто на последних кадрах проблема с рукавом"**: the right elbow
/// close up, folded 0, 45, 90, 120 and 150 degrees, bare, in a wool tunic,
/// and in an iron cuirass under a rucksack -- from the side, as everybody
/// else sees it, and from over the shoulder, where the eye looking down at
/// its own wind-up sees it (`player_model::Figure::place_corner`).
///
/// ```text
/// GPU_REPRO_DIR=C:/Users/Admin/Downloads/flatcraft-report/elbow/repro MOD_TAG=before \
///     cargo test -p primitive_client --lib the_elbow_at_every_fold -- --ignored --nocapture
/// ```
///
/// `{tag}-elbow-{outfit}-{view}-{fold}.png`, and `локоть.png` beside them
/// once `before` and `after` are both there: each before row over its after.
#[test]
#[ignore = "a tool: needs a GPU; photographs the elbow at every fold to GPU_REPRO_DIR"]
fn the_elbow_at_every_fold() {
    use crate::logic::player_model::{append_rigged, rig as rest_rig, Figure, Pose, ARM_RIGHT, PARTS};
    use primitive_shared::types::{BLOCK_IRON_CUIRASS, BLOCK_WOOL_TUNIC};
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    let tag = std::env::var("MOD_TAG").unwrap_or_else(|_| "after".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let textures = TextureManager::load(device, queue, assets(), 16).expect("textures load");
    let world = world(device, queue, &textures);
    let rig = Rig::new(device, queue, &textures, assets(), (480, 480), 4);
    rig.fov.set(50.0);
    let mut tunic = Outfit::BARE;
    tunic.worn[Slot::Chest.index()] = BLOCK_WOOL_TUNIC;
    let mut cuirass = Outfit::BARE;
    cuirass.worn[Slot::Chest.index()] = BLOCK_IRON_CUIRASS;
    cuirass.worn[Slot::Back.index()] = BLOCK_RUCKSACK;
    let mut rows = Vec::new();
    for (outfit_name, outfit) in [("bare", Outfit::BARE), ("tunic", tunic), ("cuirass", cuirass)] {
        for view in ["side", "front", "eye"] {
            let mut row = Vec::new();
            for fold in [0u32, 45, 90, 120, 150] {
                let pose = Pose { outfit, ..Pose::default() };
                let mut bent = rest_rig(&pose);
                // The upper arm forward as at the top of a wind-up, the
                // forearm folded up from it.
                bent.shoulder[0] = [0.6, 0.1, 0.15];
                bent.elbow[0] = (fold as f32).to_radians();
                let figure = Figure::new(&pose, &bent, STAND - ORIGIN);
                let arm = &PARTS[ARM_RIGHT];
                let elbow = figure.place(ARM_RIGHT, Vec3::new(arm.at[0], arm.at[1] - arm.size[1] * 0.5, arm.at[2])) + ORIGIN;
                // From the figure's right, and from over its right
                // shoulder and behind it, as a look down from the eye
                // meets the arm.
                // The chest's own right, which no swing of the arm moves.
                let torso = |x: f32| figure.place(crate::logic::player_model::TORSO, Vec3::new(x, 16.0, 0.0));
                let right = ((torso(1.0) - torso(0.0)) * Vec3::new(1.0, 0.0, 1.0)).normalize();
                let ahead = Vec3::Y.cross(right);
                let camera = match view {
                    "side" => (elbow + right * 1.1 + Vec3::Y * 0.1, elbow),
                    "front" => (elbow + ahead * 1.1 + right * 0.35 + Vec3::Y * 0.1, elbow),
                    _ => (elbow - ahead * 0.45 + Vec3::Y * 0.8 + right * 0.2, elbow),
                };
                let mut g = Geometry::default();
                append_rigged(&pose, &bent, STAND - ORIGIN, [1.0; 3], &mut g.actor.0, &mut g.actor.1);
                append_rigged(&pose, &bent, STAND - ORIGIN, [1.0; 3], &mut g.figures.0, &mut g.figures.1);
                let (sky, block) = crate::logic::entities::sampled_light((STAND + Vec3::Y).as_dvec3(), &world.light);
                let word = crate::engine::mesh::pack_light(sky, block, 3, 0);
                for vertex in &mut g.actor.0 {
                    vertex.light = word | (vertex.light & crate::net::remote_players::SKIN_BITS);
                }
                let models = models(device, &g);
                rig.frame(Look::After, Quality::Balanced, true, &world, &models, camera, 0.5);
                let name = format!("elbow-{outfit_name}-{view}-{fold:03}");
                let path = format!("{out}/{tag}-{name}.png");
                rig.read().save(&path).expect("write png");
                println!("{path}");
                row.push(name);
            }
            rows.push(row);
        }
    }
    if let Some(sheet) = compose_before_after(&out, &rows, None) {
        let path = format!("{out}/локоть.png");
        sheet.save(&path).expect("write the sheet");
        println!("{path}");
    }
}

/// One row of `the_axe_swung_frame_by_frame`: what is held (air for a bare
/// fist), how far down the eye looks and how fast it is swept round, and what
/// the crosshair is on a frame -- given whether a blow's head has come down
/// yet -- as `frame::hands` tells the hand.
struct Swung {
    name: &'static str,
    held: BlockId,
    down: f32,
    turn: f32,
    aimed: fn(bool) -> Option<BlockId>,
    frames: usize,
    /// The slot changed to this, so many frames into the row: a switch
    /// between things at a look down.
    swap: Option<(usize, BlockId)>,
}

/// **"Топор при взмахе иногда резко отбрасывает влево. При ударе по дереву
/// такого нет"** -- at grass and at air, in the first person, on a PC -- and
/// **"левая рука исчезает при повороте камеры с предметом в руке"**; and
/// then the figure's own blow, which past forty degrees down is the blow the
/// eye sees, sweeping the axe head through the camera. Every frame of an
/// axe's blows at a trunk, at the turf at the feet twenty, thirty-five, fifty
/// and eighty degrees down, and at a tuft cut by the first blow with nothing
/// behind it; a pick at stone, a hoe, a knife and a bare fist at the turf
/// fifty degrees down; and a slow turn of the look forty-five and sixty
/// degrees down with the axe idle; at the owner's field of ninety-five. The
/// hand is driven the way `frame::hands` drives it (`aim`, `set_dig_pace`,
/// `update` with the dig flag) and its blow handed to the figure
/// (`OwnBody::follow_hand`); the figure is told it digs a tenth of a second
/// after the hand starts and stops, as the server's echo of
/// `ClientMessage::Digging` tells it; the body is stepped by
/// `step_for_the_mod` and the picture drawn the way `draw_for_the_mod` draws
/// it.
///
/// ```text
/// GPU_REPRO_DIR=D:/primitive-night/axe/frames MOD_TAG=before \
///     cargo test -p primitive_client --lib the_axe_swung_frame_by_frame -- --ignored --nocapture
/// ```
///
/// `{tag}-swing-{row}-{frame:03}.png`, every frame; and on stdout, a frame a
/// line, which fists hold the thing (`screen`, or the figure's with its left
/// arm), where the middle of it is on the screen, in half-heights of the
/// frame, how near the eye its nearest corner comes and how much of the
/// frame it covers (`own_body::seen_in_view`). `ANIMS=turf-35,trunk` takes only those rows.
#[test]
#[ignore = "a tool: needs a GPU; photographs every frame of an axe's blows to GPU_REPRO_DIR"]
fn the_axe_swung_frame_by_frame() {
    use primitive_shared::types::{
        BLOCK_FLINT_KNIFE, BLOCK_GRASS, BLOCK_HOE, BLOCK_LOG, BLOCK_STONE, BLOCK_TALL_GRASS, BLOCK_WEDGED_AXE as AXE,
    };
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    let tag = std::env::var("MOD_TAG").unwrap_or_else(|_| "after".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let textures = TextureManager::load(device, queue, assets(), 16).expect("textures load");
    // A trunk two blocks ahead of the eye, for the chop.
    let trunk: Vec<(usize, usize, usize, BlockId)> = (4..9).map(|y| (10, y, 9, BLOCK_LOG)).collect();
    let world = world_with(device, queue, &textures, &trunk);
    let rig = Rig::new(device, queue, &textures, assets(), (960, 540), 4);
    let fov = 95.0;
    rig.fov.set(fov);
    let dt = 1.0 / FPS;
    let row = |name, held, down, aimed, frames| Swung { name, held, down, turn: 0.0, aimed, frames, swap: None };
    let rows = [
        row("trunk", AXE, 6.0, |_| Some(BLOCK_LOG), 150),
        row("turf-20", AXE, 20.0, |_| Some(BLOCK_GRASS), 150),
        row("turf-35", AXE, 35.0, |_| Some(BLOCK_GRASS), 150),
        row("turf-50", AXE, 50.0, |_| Some(BLOCK_GRASS), 150),
        row("turf-80", AXE, 80.0, |_| Some(BLOCK_GRASS), 150),
        // A tuft goes at the first blow's head, and then there is nothing
        // under the crosshair: the blow carries on into air.
        row("tuft-then-air", AXE, 25.0, |struck| if struck { None } else { Some(BLOCK_TALL_GRASS) }, 90),
        row("pick-50", primitive_shared::types::BLOCK_STONE_PICKAXE, 50.0, |_| Some(BLOCK_STONE), 150),
        row("hoe-50", BLOCK_HOE, 50.0, |_| Some(BLOCK_GRASS), 150),
        row("knife-50", BLOCK_FLINT_KNIFE, 50.0, |_| Some(BLOCK_GRASS), 150),
        row("fist-50", BLOCK_AIR, 50.0, |_| Some(BLOCK_GRASS), 150),
        Swung { turn: 0.6, ..row("turn-45", AXE, 45.0, |_| None, 180) },
        Swung { turn: 0.6, ..row("turn-60", AXE, 60.0, |_| None, 180) },
        // "Левая рука пропадает при переключении предметов под каким-то
        // углом": the axe put away for an empty hand and taken out again.
        Swung { swap: Some((20, BLOCK_AIR)), ..row("swap-45", AXE, 45.0, |_| None, 60) },
        Swung { swap: Some((20, BLOCK_AIR)), ..row("swap-60", AXE, 60.0, |_| None, 60) },
        Swung { swap: Some((20, AXE)), ..row("unswap-45", BLOCK_AIR, 45.0, |_| None, 60) },
        Swung { swap: Some((20, AXE)), ..row("unswap-60", BLOCK_AIR, 60.0, |_| None, 60) },
    ];
    let only = std::env::var("ANIMS").ok();
    let layers = textures.face_layers();
    for row in rows.iter().filter(|r| only.as_ref().is_none_or(|only| only.split(',').any(|name| name == r.name))) {
        let pitch = -row.down.to_radians();
        let mut body = OwnBody::new();
        let mut hand = crate::logic::hand::Hand::new();
        let mut struck = false;
        // The body settles into its stance first; the figure hears of the
        // dig a round trip after the hand.
        let (settle, echo) = (40, 6);
        let mut dug: Vec<bool> = Vec::new();
        let mut last: Option<glam::Vec2> = None;
        for frame in 0..settle + row.frames {
            let working = frame >= settle;
            let in_slot = match row.swap {
                Some((at, to)) if frame >= settle + at => to,
                _ => row.held,
            };
            let held = (in_slot != BLOCK_AIR).then_some(in_slot);
            let aimed = if working { (row.aimed)(struck) } else { None };
            dug.push(aimed.is_some());
            let look_yaw = if working { row.turn * (frame - settle) as f32 * dt } else { 0.0 };
            let own = me(Posture::Standing, dressed(in_slot), STAND, 0.0, frame >= echo && dug[frame - echo]);
            let eye = step_for_the_mod(&mut body, STAND, Resting::Standing.eye(STAND.as_dvec3()).as_vec3(), look_yaw, pitch, &own, false, None, fov);
            let work = aimed.map(|block| primitive_shared::blocks::definition(primitive_shared::types::block_kind(block)).work);
            hand.aim(work);
            hand.set_dig_pace(aimed.and_then(|block| primitive_shared::dig::swing_seconds(block, held)));
            hand.update(dt, aimed.is_some(), 0.0, true, held);
            struck |= hand.struck_now();
            body.step_hands(dt, held, Some(&textures));
            body.follow_hand(hand.body_motion(held).stroke);
            if !working {
                continue;
            }
            let look = Vec3::new(look_yaw.cos() * pitch.cos(), pitch.sin(), look_yaw.sin() * pitch.cos());
            let to_world = glam::Mat4::look_to_rh(eye - ORIGIN, look, Vec3::Y).inverse();
            // As `draw_for_the_mod` draws it, an empty hand and all.
            let mut g = Geometry::default();
            body.build_into(ORIGIN, &world.light, &mut g.actor.0, &mut g.actor.1);
            body.build_into(ORIGIN, &world.light, &mut g.trunk.0, &mut g.trunk.1);
            body.build_arms_into(ORIGIN, &world.light, &mut g.actor.0, &mut g.actor.1);
            body.build_shadow_into(ORIGIN, &mut g.figures.0, &mut g.figures.1);
            g.own_figure = true;
            body.build_held_into(ORIGIN, &layers, &world.light, Some(&textures), &mut g.entity.0, &mut g.entity.1, &mut g.item.0, &mut g.item.1);
            let screen = body.screen_hands();
            hand.set_body_holds(true);
            hand.build_into(
                !body.figure_arms(),
                held,
                &layers,
                Some(&textures),
                crate::logic::entities::sampled_light(eye.as_dvec3(), &world.light),
                None,
                &mut g.hand.0,
                &mut g.hand.1,
            );
            let mut hands = crate::logic::own_body::FirstPersonHands::default();
            if screen {
                body.build_hands_into(ORIGIN, &world.light, to_world, fov.to_radians(), hand.body_motion(held), held, &layers, Some(&textures), &mut hands);
            }
            g.arms = hands.arms;
            g.held = hands.held;
            g.held_items = hands.items;
            // Where the thing is on the screen, in the frame's half-heights,
            // in whichever fist holds it, and how near and how big it is: the
            // numbers a jump and a blade through the eye show up in.
            let view = to_world.inverse();
            let points: Vec<Vec3> = if screen {
                g.held.0.iter().map(|v| Vec3::from(v.position)).chain(g.held_items.0.iter().map(|v| Vec3::from(v.position))).collect()
            } else {
                g.entity.0.iter().map(|v| Vec3::from(v.position)).chain(g.item.0.iter().map(|v| Vec3::from(v.position))).collect()
            };
            let seen: Vec<Vec3> = points.iter().map(|p| view.transform_point3(*p)).collect();
            let middle = (!seen.is_empty()).then(|| {
                let m = seen.iter().fold(Vec3::ZERO, |s, p| s + *p) / seen.len() as f32;
                glam::Vec2::new(m.x, m.y) / (-m.z * (fov.to_radians() * 0.5).tan())
            });
            let (nearest, cover) = crate::logic::own_body::seen_in_view(&seen, fov.to_radians());
            let stroke = hand.body_motion(held).stroke;
            println!(
                "[swing] {} {:03} {} stroke={:?} middle={:?} nearest={:.3} cover={:.3} jump={:?}",
                row.name,
                frame - settle,
                if screen { "screen" } else { "figure+left-arm" },
                stroke.map(|s| (s.phase, s.target)),
                middle,
                nearest,
                cover,
                middle.zip(last).map(|(m, l)| m - l)
            );
            last = middle;
            let models = models(device, &g);
            rig.frame(Look::After, Quality::Balanced, true, &world, &models, (eye, eye + look), 0.5);
            let path = format!("{out}/{tag}-swing-{}-{:03}.png", row.name, frame - settle);
            rig.read().save(&path).expect("write png");
        }
    }
}

/// What one frame of a change of slot showed of the arms (`a_change_of_slot`).
#[derive(Debug, Clone, Copy)]
pub(super) struct SlotFrame {
    /// Seconds since the slot changed.
    pub t: f32,
    /// The screen's arms are the ones drawn (`OwnBody::screen_hands`).
    pub screen: bool,
    /// The figure's left arm is drawn at all.
    pub left_drawn: bool,
    /// How much of the figure's left arm is in the frame, 0..1 of its
    /// sampled points; nought when it is not drawn.
    pub left: f32,
    /// ...and of the right arm, the figure's; one where the screen's is
    /// drawn.
    pub right: f32,
}

/// The share of `corners`' box, sampled five a side, in a frame `fov` high
/// and sixteen ninths wide seen through `view`.
fn box_in_frame(corners: &[Vec3; 8], view: glam::Mat4, fov: f32) -> f32 {
    let (tan, wide) = ((fov * 0.5).tan(), 16.0 / 9.0);
    let mut seen = 0;
    let n = 5;
    for i in 0..n {
        for j in 0..n {
            for k in 0..n {
                let (a, b, c) = (i as f32 / (n - 1) as f32, j as f32 / (n - 1) as f32, k as f32 / (n - 1) as f32);
                let lerp = |lo: usize, hi: usize, s: f32| corners[lo].lerp(corners[hi], s);
                // bit 0 across, bit 1 up, bit 2 along (`first_person_boxes`).
                let bottom = lerp(0, 1, a).lerp(lerp(2, 3, a), b);
                let top = lerp(4, 5, a).lerp(lerp(6, 7, a), b);
                let p = view.transform_point3(bottom.lerp(top, c));
                if -p.z > 0.05 && (p.y / -p.z).abs() <= tan && (p.x / -p.z).abs() <= tan * wide {
                    seen += 1;
                }
            }
        }
    }
    seen as f32 / (n * n * n) as f32
}

/// One change of slot for `a_change_of_slot`: from what, to what, how far
/// down and how far round from the body the look is, how late the figure's
/// line is told of it, and a frame's length -- all in seconds and degrees.
#[derive(Debug, Clone, Copy)]
pub(super) struct SlotChange {
    pub from: BlockId,
    pub to: BlockId,
    pub down: f32,
    pub turn: f32,
    pub echo: f32,
    pub dt: f32,
    pub bare: bool,
}

/// **A change of slot, frame by frame, as the game's frame steps it**: the
/// body stood looking `down` for half a second, the look turned `turn`
/// degrees off the body (less than a body follows standing, `TURN_FROM`) for
/// half a second more, the slot changed from `from` to `to`, and the
/// figure's line (`ServerMessage::YourFigure`) told of it `echo` seconds
/// later, as the server's round trip tells it. What each frame showed of
/// the two arms; `shoot` is handed every frame from a quarter of a second
/// before the change.
pub(super) fn a_change_of_slot(
    textures: &TextureManager,
    world: &World,
    fov: f32,
    c: SlotChange,
    mut shoot: impl FnMut(usize, &OwnBody, &crate::logic::hand::Hand, Vec3, glam::Mat4, Option<BlockId>),
) -> Vec<SlotFrame> {
    use crate::logic::player_model as model;
    let layers = textures.face_layers();
    let outfit = if c.bare { Outfit::BARE } else { dressed(BLOCK_AIR) };
    let pitch = -c.down.to_radians();
    let eye = Resting::Standing.eye(STAND.as_dvec3()).as_vec3();
    let mut body = OwnBody::new();
    let mut hand = crate::logic::hand::Hand::new();
    let dt = c.dt;
    let settle = (1.0 / dt) as usize;
    let after = (1.0 / dt) as usize;
    let mut frames = Vec::new();
    for frame in 0..settle + after {
        let t = (frame as f32 - settle as f32) * dt;
        let look_yaw = if t >= -0.5 { c.turn.to_radians() } else { 0.0 };
        let look = Vec3::new(look_yaw.cos() * pitch.cos(), pitch.sin(), look_yaw.sin() * pitch.cos());
        let to_world = glam::Mat4::look_to_rh(eye - ORIGIN, look, Vec3::Y).inverse();
        let view = to_world.inverse();
        let in_slot = if t >= 0.0 { c.to } else { c.from };
        let figure_holds = if t >= c.echo { c.to } else { c.from };
        let held = (in_slot != BLOCK_AIR).then_some(in_slot);
        let own = me(Posture::Standing, Outfit { holding: figure_holds, ..outfit }, STAND, 0.0, false);
        body.step_local(
            dt,
            &Moment { feet: STAND.as_dvec3(), look_yaw, pitch, on_ground: true, own: Some(&own), horse_yaw: None, oars_yaw: None, free_look: None, fov_y: fov.to_radians() },
            held,
            Some(textures),
        );
        body.leave_out_the_buried(dt, |corners| crate::logic::physics::box_in_solid(&world.chunks, STAND.as_dvec3(), f64::from(STAND.y), corners));
        hand.update(dt, false, 0.0, true, held);
        body.follow_hand(hand.body_motion(body.visual_slot(held)).stroke);
        // As `frame::scene` builds it: what the figure's fist holds is
        // measured there (`OwnBody::figure_shows_it`).
        let mut g = Geometry::default();
        body.build_held_into(ORIGIN, &layers, &world.light, Some(textures), &mut g.entity.0, &mut g.entity.1, &mut g.item.0, &mut g.item.1);
        let screen = body.screen_hands();
        let drawn = body.drawn_boxes(ORIGIN);
        let share = |parts: [usize; 2]| drawn.iter().filter(|(part, _)| parts.contains(part)).map(|(_, corners)| box_in_frame(corners, view, fov.to_radians())).fold(0.0f32, f32::max);
        let left_drawn = drawn.iter().any(|(part, _)| *part == model::ARM_LEFT);
        let left = share([model::ARM_LEFT, model::FOREARM_LEFT]);
        let right = if screen { 1.0 } else { share([model::ARM_RIGHT, model::FOREARM_RIGHT]) };
        if t >= -0.25 {
            shoot(frames.len(), &body, &hand, eye, to_world, held);
            frames.push(SlotFrame { t, screen, left_drawn, left, right });
        }
    }
    frames
}

/// **"Левая рука пропадает при переключении предметов под каким-то
/// углом"**, at the owner's field of ninety-five: every change of slot
/// between nothing, a knife, a hoe, an axe, fibre, bread and a spear, at
/// every look from thirty degrees down to seventy in fives, square to the
/// body and turned forty degrees off it either way, dressed (a sleeve) and
/// bare, with the figure's line told of it at once, a tenth and a quarter
/// of a second late, at sixty frames a second -- and a tenth late at the
/// owner's two hundred and twenty. A change is wrong where the figure's
/// left arm, drawn held still with the thing before, is not drawn on some
/// frame of the change or after it (`GONE`) -- and seen to go where it was
/// in the frame before (`SEEN-GONE`).
///
/// ```text
/// SLOT_TAG=before cargo test -p primitive_client --lib the_left_arm_through_every_change_of_slot -- --ignored --nocapture
/// ```
///
/// A line for each case that went wrong, and a count of them;
/// `SLOT_SHOOT=from,to,down,turn,echo,fps,bare` (`SLOT_SHOOT=0,44,50,40,0.1,60,0`)
/// photographs that case's frames to `GPU_REPRO_DIR` instead.
#[test]
#[ignore = "a tool: needs a GPU for the atlas's models; sweeps every change of slot at every look"]
fn the_left_arm_through_every_change_of_slot() {
    use primitive_shared::types::{BLOCK_BREAD, BLOCK_COPPER_HOE, BLOCK_FIBER, BLOCK_FLINT_KNIFE, BLOCK_FLINT_SPEAR, BLOCK_WEDGED_AXE};
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    let tag = std::env::var("SLOT_TAG").unwrap_or_else(|_| "before".to_string());
    let textures = TextureManager::load(device, queue, assets(), 16).expect("textures load");
    let world = world_with(device, queue, &textures, &[]);
    let fov = 95.0;
    if let Ok(case) = std::env::var("SLOT_SHOOT") {
        std::fs::create_dir_all(&out).expect("output directory");
        let v: Vec<f32> = case.split(',').map(|v| v.trim().parse().expect("SLOT_SHOOT numbers")).collect();
        let c = SlotChange { from: v[0] as BlockId, to: v[1] as BlockId, down: v[2], turn: v[3], echo: v[4], dt: 1.0 / v[5], bare: v[6] != 0.0 };
        let rig = Rig::new(device, queue, &textures, assets(), (960, 540), 4);
        rig.fov.set(fov);
        let layers = textures.face_layers();
        let frames = a_change_of_slot(&textures, &world, fov, c, |i, body, hand, eye, to_world, held| {
            let mut g = Geometry::default();
            body.build_into(ORIGIN, &world.light, &mut g.actor.0, &mut g.actor.1);
            body.build_into(ORIGIN, &world.light, &mut g.trunk.0, &mut g.trunk.1);
            body.build_arms_into(ORIGIN, &world.light, &mut g.actor.0, &mut g.actor.1);
            g.own_figure = true;
            body.build_held_into(ORIGIN, &layers, &world.light, Some(&textures), &mut g.entity.0, &mut g.entity.1, &mut g.item.0, &mut g.item.1);
            let mut hands = crate::logic::own_body::FirstPersonHands::default();
            if body.screen_hands() {
                body.build_hands_into(ORIGIN, &world.light, to_world, fov.to_radians(), hand.body_motion(held), held, &layers, Some(&textures), &mut hands);
            }
            g.arms = hands.arms;
            g.held = hands.held;
            g.held_items = hands.items;
            let models = models(device, &g);
            let look = to_world.transform_vector3(-Vec3::Z);
            rig.frame(Look::After, Quality::Balanced, true, &world, &models, (eye, eye + look), 0.5);
            rig.read().save(format!("{out}/{tag}-slot-{}-{}-{}-{}-{i:03}.png", c.from, c.to, c.down, c.turn)).expect("write png");
        });
        for (i, f) in frames.iter().enumerate() {
            println!("[slot] {i:03} t={:+.3} screen={} left_drawn={} left={:.2} right={:.2}", f.t, u8::from(f.screen), u8::from(f.left_drawn), f.left, f.right);
        }
        return;
    }
    let things = [BLOCK_AIR, BLOCK_FLINT_KNIFE, BLOCK_COPPER_HOE, BLOCK_WEDGED_AXE, BLOCK_FIBER, BLOCK_BREAD, BLOCK_FLINT_SPEAR];
    let mut cases = Vec::new();
    for bare in [false, true] {
        for (echo, fps) in [(0.0f32, 60.0f32), (0.1, 60.0), (0.25, 60.0), (0.1, 220.0)] {
            for turn in [0.0f32, 40.0, -40.0] {
                for down in (30..=70).step_by(5) {
                    for &from in &things {
                        for &to in &things {
                            if from != to {
                                cases.push(SlotChange { from, to, down: down as f32, turn, echo, dt: 1.0 / fps, bare });
                            }
                        }
                    }
                }
            }
        }
    }
    let total = cases.len();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let wrong = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| loop {
                let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let Some(&c) = cases.get(i) else { break };
                let frames = a_change_of_slot(&textures, &world, fov, c, |_, _, _, _, _, _| {});
                let first = frames.first().expect("frames");
                let gone: Vec<&SlotFrame> = frames.iter().filter(|f| !f.left_drawn).collect();
                let line = if gone.is_empty() || !first.left_drawn {
                    None
                } else if first.left > 0.0 {
                    Some(("SEEN-GONE", &gone))
                } else {
                    Some(("GONE", &gone))
                };
                if let Some((what, at)) = line {
                    let text = format!(
                        "[slot] {what} {c:?}: {} frames t={:+.3}..{:+.3}, screen on {} of them",
                        at.len(),
                        at.first().unwrap().t,
                        at.last().unwrap().t,
                        at.iter().filter(|f| f.screen).count()
                    );
                    println!("{text}");
                    wrong.lock().unwrap().push(text);
                }
            });
        }
    });
    let wrong = wrong.into_inner().unwrap();
    println!("[slot] {tag}: {} of {total} changes of slot lost the left arm on the way", wrong.len());
}

/// What `the_back_to_things_and_a_dig_as_the_eye_sees_them` stands the
/// player against, in world cells on the grass (y = 4): a wall three high,
/// a corner of two, a chest, and a stair with a wall behind it.
fn backed_world() -> Vec<((i32, i32, i32), BlockId)> {
    let mut placed = Vec::new();
    for y in 4..=6 {
        for z in 0..=4 {
            placed.push(((7, y, z), BLOCK_COBBLESTONE));
        }
        for z in 8..=12 {
            placed.push(((7, y, z), BLOCK_COBBLESTONE));
        }
        for x in 8..=11 {
            placed.push(((x, y, 8), BLOCK_COBBLESTONE));
        }
        for z in 19..=21 {
            placed.push(((6, y, z), BLOCK_COBBLESTONE));
        }
    }
    placed.push(((7, 4, 16), primitive_shared::types::BLOCK_CHEST));
    placed.push(((7, 4, 20), primitive_shared::types::BLOCK_COBBLESTONE_STAIRS));
    placed
}

/// Where the player stands in `backed_world`, and which way they face: the
/// collider's back a hundredth off what is behind it; in the open, nothing.
const BACKED: [(&str, Vec3, f32); 5] = [
    ("open", Vec3::new(20.5, GROUND, 2.5), 0.0),
    ("wall", Vec3::new(8.31, GROUND, 2.5), 0.0),
    ("corner", Vec3::new(8.31, GROUND, 9.31), std::f32::consts::FRAC_PI_4),
    ("chest", Vec3::new(8.31, GROUND, 16.5), 0.0),
    ("stair", Vec3::new(8.31, GROUND, 20.5), 0.0),
];

/// Keeps the body out of what is behind it, once a frame after `step`, as
/// the frame does.
fn keep_out_of_the_blocks(body: &mut OwnBody, world: &World, feet: Vec3) {
    body.leave_out_the_buried(1.0 / FPS, |corners| crate::logic::physics::box_in_solid(&world.chunks, feet.as_dvec3(), f64::from(feet.y), corners));
}

/// **The back to a wall, a corner, a chest and a stair, and a dig at a wall
/// and in the open, frame by frame** -- "если стоять рядом со стеной, то можно
/// увидеть то, что на картинке" (the shoulders across the bottom of the
/// frame), and "иногда при ломании тело будто вперёд отодвигается".
///
/// ```text
/// GPU_REPRO_DIR=C:/absolute/dir BACKED_TAG=after \
///     cargo test -p primitive_client --lib the_back_to_things_and_a_dig_as_the_eye_sees_them -- --ignored --nocapture
/// ```
///
/// Each place looked at straight ahead, 45 degrees down and 89; then the
/// digging rhythm with a pick at a wall and in the open, 60 and 89 degrees
/// down, every fourth frame for four fifths of a second. `BACKED_TAG`
/// names the run (`before`, `after`), and with both in the directory the
/// sheets `спиной.png` and `ломание.png` put them side by side.
#[test]
#[ignore = "a tool: needs a GPU; photographs the eye's body with its back to things, and through a dig"]
fn the_back_to_things_and_a_dig_as_the_eye_sees_them() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    let tag = std::env::var("BACKED_TAG").unwrap_or_else(|_| "now".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let textures = TextureManager::load(device, queue, assets(), 16).expect("textures load");
    let world = world_of(device, queue, &textures, &backed_world(), &[]);
    let rig = Rig::new(device, queue, &textures, assets(), (960, 540), 4);
    rig.fov.set(std::env::var("FIRST_PERSON_FOV").ok().and_then(|v| v.parse().ok()).unwrap_or(95.0));
    let layers = textures.face_layers();
    // `BACKED_HELD` puts something else in the hand, by its row in the
    // block table (`air` for an empty one): the owner looked at his feet
    // with his back to a block and nothing in his hand.
    let pick = std::env::var("BACKED_HELD").ok().and_then(|row| if row == "air" { Some(primitive_shared::types::BLOCK_AIR) } else { primitive_shared::types::ALL_BLOCK_IDS.iter().find(|(_, name)| *name == row).map(|&(id, _)| id) }).unwrap_or(BLOCK_STONE_PICKAXE);
    let outfit = dressed(pick);
    let picture = |body: &OwnBody, hand: &crate::logic::hand::Hand, eye: Vec3, look_yaw: f32, pitch: f32| {
        let mut g = Geometry::default();
        body.build_into(ORIGIN, &world.light, &mut g.actor.0, &mut g.actor.1);
        body.build_into(ORIGIN, &world.light, &mut g.trunk.0, &mut g.trunk.1);
        body.build_arms_into(ORIGIN, &world.light, &mut g.actor.0, &mut g.actor.1);
        body.build_shadow_into(ORIGIN, &mut g.figures.0, &mut g.figures.1);
        g.own_figure = true;
        hand.set_body_holds(true);
        hand.build_into(
            true,
            Some(pick),
            &layers,
            Some(&textures),
            crate::logic::entities::sampled_light(eye.as_dvec3(), &world.light),
            None,
            &mut g.hand.0,
            &mut g.hand.1,
        );
        let look = Vec3::new(look_yaw.cos() * pitch.cos(), pitch.sin(), look_yaw.sin() * pitch.cos());
        let to_world = glam::Mat4::look_to_rh(eye - ORIGIN, look, Vec3::Y).inverse();
        // One pair of arms, as `frame::scene` draws them: the screen's, or
        // the figure's holding the pick in its own fist.
        if body.screen_hands() {
            let mut hands = crate::logic::own_body::FirstPersonHands::default();
            body.build_hands_into(
                ORIGIN,
                &world.light,
                to_world,
                rig.fov.get().to_radians(),
                hand.body_motion(Some(pick)),
                Some(pick),
                &layers,
                Some(&textures),
                &mut hands,
            );
            g.arms = hands.arms;
            g.held = hands.held;
            g.held_items = hands.items;
        }
        body.build_held_into(ORIGIN, &layers, &world.light, Some(&textures), &mut g.entity.0, &mut g.entity.1, &mut g.item.0, &mut g.item.1);
        let models = models(device, &g);
        rig.frame(Look::After, Quality::Balanced, true, &world, &models, (eye, eye + look), 0.5);
        rig.read()
    };
    let save = |name: &str, shot: image::RgbaImage| {
        let path = format!("{out}/{tag}-{name}.png");
        shot.save(&path).expect("write png");
        println!("{path}");
    };
    let dt = 1.0 / FPS;
    let mut still_rows = Vec::new();
    let mut dig_rows = Vec::new();
    for (place, feet, yaw) in BACKED {
        let eye = Resting::Standing.eye(feet.as_dvec3()).as_vec3();
        let mut row = Vec::new();
        for down in [0.0f32, 45.0, 65.0, 75.0, 89.0] {
            let pitch = -down.to_radians();
            let own = me(Posture::Standing, outfit, feet, yaw, false);
            let mut body = OwnBody::new();
            let mut hand = crate::logic::hand::Hand::new();
            for _ in 0..90 {
                body.step(dt, &Moment { feet: feet.as_dvec3(), look_yaw: yaw, pitch, on_ground: true, own: Some(&own), horse_yaw: None, oars_yaw: None, free_look: None, fov_y: rig.fov.get().to_radians() });
                keep_out_of_the_blocks(&mut body, &world, feet);
                hand.update(dt, false, 0.0, true, Some(pick));
                body.step_hands(dt, Some(pick), Some(&textures));
            }
            let name = format!("{place}-{down:.0}");
            save(&name, picture(&body, &hand, eye, yaw, pitch));
            row.push(name);
        }
        still_rows.push(row);
        if place != "open" && place != "wall" {
            continue;
        }
        // **The dig, frame by frame**: the rhythm at a block, as the
        // server's line and the hand's own clock say it.
        for down in [60.0f32, 89.0] {
            let pitch = -down.to_radians();
            let mut own = me(Posture::Standing, outfit, feet, yaw, false);
            let mut body = OwnBody::new();
            let mut hand = crate::logic::hand::Hand::new();
            let mut row = Vec::new();
            for frame in 0..(90 + 48) {
                let digging = frame >= 90;
                own.gesture.digging = digging;
                body.step(dt, &Moment { feet: feet.as_dvec3(), look_yaw: yaw, pitch, on_ground: true, own: Some(&own), horse_yaw: None, oars_yaw: None, free_look: None, fov_y: rig.fov.get().to_radians() });
                keep_out_of_the_blocks(&mut body, &world, feet);
                hand.update(dt, digging, 0.0, true, Some(pick));
                body.step_hands(dt, Some(pick), Some(&textures));
                if frame >= 90 && (frame - 90) % 4 == 0 {
                    let name = format!("dig-{place}-{down:.0}-f{:02}", frame - 90);
                    save(&name, picture(&body, &hand, eye, yaw, pitch));
                    row.push(name);
                }
            }
            dig_rows.push(row);
        }
    }
    for (sheet_name, rows) in [("спиной", &still_rows), ("ломание", &dig_rows)] {
        if let Some(sheet) = compose_before_after(&out, rows, None) {
            let path = format!("{out}/{sheet_name}.png");
            sheet.save(&path).expect("write the sheet");
            println!("{path}");
        }
    }
}

/// **"Модель удочки видна только при взгляде вниз, иначе плоская
/// текстура"**, **"на удочке мерцает свет"** and **"растения, выкопанные с
/// корнем, при взгляде вниз лежат в локте"**: the rod and every kind of
/// plant dug up with its root, from the eye at the owner's field of
/// ninety-five, level, thirty and sixty degrees down.
///
/// ```text
/// GPU_REPRO_DIR=D:/primitive-night/rod MOD_TAG=before \
///     cargo test -p primitive_client --lib the_rod_and_the_dug_plants_at_every_look -- --ignored --nocapture
/// ```
///
/// `{tag}-held-{thing}-{degrees}.png`, and `{tag}-side-{thing}-{degrees}.png`
/// from beside the fist; a jug and a cobblestone, an empty fist and a pebble
/// to hold the plants against. Then the rod held level at a morning and an
/// afternoon sun over a walk of eight frames, and at the afternoon sun
/// through a slow turn of the look (`{tag}-turn-{frame}.png`), the mean
/// brightness of the pixels it covers printed a frame: a light that
/// flickers is a row of numbers that jumps -- before `hand_reads_the_sun`,
/// 75 to 100 between frames 78 and 80 of the turn. `ROD_HOUR=<0..1>` takes
/// the held pictures at another hour; `ROD_ONLY=<thing>,...` or
/// `ROD_ONLY=flicker` takes those parts alone.
#[test]
#[ignore = "a tool: needs a GPU; photographs the rod and the dug plants to GPU_REPRO_DIR"]
fn the_rod_and_the_dug_plants_at_every_look() {
    use primitive_shared::types as t;
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    let tag = std::env::var("MOD_TAG").unwrap_or_else(|_| "after".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let textures = TextureManager::load(device, queue, assets(), 16).expect("textures load");
    let world = world(device, queue, &textures);
    let rig = Rig::new(device, queue, &textures, assets(), (960, 540), 4);
    let rooted = |plant| primitive_shared::garden::rooted(plant).expect("a plant that comes up with its root");
    let things = [
        ("rod", t::BLOCK_FISHING_ROD),
        ("grass", rooted(t::BLOCK_TALL_GRASS)),
        ("poppy", rooted(t::BLOCK_POPPY)),
        ("fern", rooted(t::BLOCK_FERN)),
        ("strawberry", rooted(t::BLOCK_STRAWBERRY)),
        ("bush", rooted(t::BLOCK_BERRY_BUSH)),
        // What a carried model and a block are held like, to hold the
        // plants against.
        ("jug", t::BLOCK_JUG),
        ("cobble", BLOCK_COBBLESTONE),
        ("empty", t::BLOCK_AIR),
        ("pebble", t::BLOCK_PEBBLE),
    ];
    let only = std::env::var("ROD_ONLY").ok();
    let hour = std::env::var("ROD_HOUR").ok().and_then(|h| h.parse().ok()).unwrap_or(0.5);
    for (thing, held) in things {
        if only.as_deref().is_some_and(|only| !only.split(',').any(|o| o == thing)) {
            continue;
        }
        for degrees in [0.0f32, 30.0, 60.0] {
            let s = Mod { held, fov: 95.0, hour, ..modded("held", degrees) };
            let picture = shoot_for_the_mod(&s, device, &rig, &world, &textures);
            let path = format!("{out}/{tag}-held-{thing}-{:02}.png", degrees as u32);
            picture.save(&path).expect("write png");
            println!("{path}");
        }
        // ...and from close beside the right fist, the look level (the
        // screen's fist) and sixty down (the figure's), as
        // `the_hold_in_both_hands` takes them: where in the fist it is.
        for degrees in [0.0f32, 60.0] {
            let s = Mod { held, fov: 70.0, close: true, ..modded("side", degrees) };
            let picture = shoot_for_the_mod(&s, device, &rig, &world, &textures);
            let path = format!("{out}/{tag}-side-{thing}-{:02}.png", degrees as u32);
            picture.save(&path).expect("write png");
            println!("{path}");
        }
    }
    if only.as_deref().is_some_and(|only| !only.split(',').any(|o| o == "flicker")) {
        return;
    }
    // The right half of the frame under its top third, where the rod is
    // held: the mean brightness of every pixel that differs from the same
    // frame with nothing held.
    for hour in [0.3f32, 0.62] {
        let mut line = Vec::new();
        for frame in 0..8usize {
            let s = Mod { held: t::BLOCK_FISHING_ROD, fov: 95.0, speed: 1.2, hour, stop: Some(60 + frame), ..modded("flicker", 0.0) };
            let picture = shoot_for_the_mod(&s, device, &rig, &world, &textures);
            let empty = shoot_for_the_mod(&Mod { held: t::BLOCK_AIR, ..s }, device, &rig, &world, &textures);
            let (mut sum, mut count) = (0.0f64, 0usize);
            for y in picture.height() / 3..picture.height() {
                for x in picture.width() / 2..picture.width() {
                    let (a, b) = (picture.get_pixel(x, y), empty.get_pixel(x, y));
                    if a != b {
                        sum += f64::from(a[0]) + f64::from(a[1]) + f64::from(a[2]);
                        count += 1;
                    }
                }
            }
            line.push(format!("{:5.1}", sum / (3.0 * count.max(1) as f64)));
            if frame < 6 {
                let path = format!("{out}/{tag}-flicker-{:02}-{frame:02}.png", (hour * 100.0) as u32);
                picture.save(&path).expect("write png");
            }
        }
        println!("hour {hour}: {}", line.join(" "));
    }
    // ...and the look turned slowly round, standing, the sun low behind:
    // what the light on the rod does as the eye's own figure comes round
    // after the look.
    let mut line = Vec::new();
    for frame in (30..=90usize).step_by(2) {
        let s = Mod { held: t::BLOCK_FISHING_ROD, fov: 95.0, hour: 0.62, turn: Some((0.5, 1.5, 1.2)), stop: Some(frame), ..modded("flicker", 0.0) };
        let picture = shoot_for_the_mod(&s, device, &rig, &world, &textures);
        let empty = shoot_for_the_mod(&Mod { held: t::BLOCK_AIR, ..s }, device, &rig, &world, &textures);
        let (mut sum, mut count) = (0.0f64, 0usize);
        for y in picture.height() / 3..picture.height() {
            for x in picture.width() / 2..picture.width() {
                let (a, b) = (picture.get_pixel(x, y), empty.get_pixel(x, y));
                if a != b {
                    sum += f64::from(a[0]) + f64::from(a[1]) + f64::from(a[2]);
                    count += 1;
                }
            }
        }
        line.push(format!("{:5.1}", sum / (3.0 * count.max(1) as f64)));
        let path = format!("{out}/{tag}-turn-{frame:02}.png");
        picture.save(&path).expect("write png");
    }
    println!("turning: {}", line.join(" "));
}

/// **The eye's own figure throws no shadow on the rod in its hand.** "На
/// удочке мерцает свет": the hand looked its shadow up at one point under
/// the eye, inside the shadow of the figure stood back under it, and with an
/// afternoon sun behind the player the whole rod went dark and light again
/// as the figure came round after a turn of the look (`hand_reads_the_sun`).
///
/// The rod, held level, at a morning sun ahead and an afternoon sun behind,
/// photographed with the eye's figure casting into the map as the frame
/// casts it and with the same figure cast from 64 blocks aside: the pixels
/// of the rod -- those that differ from the same frame with nothing held --
/// must be the same in both. The ground is left out because the figure's
/// shadow is meant to be on it.
#[test]
fn the_eye_s_own_figure_throws_no_shadow_on_the_rod_in_its_hand() {
    use primitive_shared::types as t;
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let textures = TextureManager::load(device, queue, assets(), 16).expect("textures load");
    let world = world(device, queue, &textures);
    let rig = Rig::new(device, queue, &textures, assets(), (480, 270), 1);
    for hour in [0.3f32, 0.62] {
        let rod = Mod { held: t::BLOCK_FISHING_ROD, fov: 95.0, hour, ..modded("rod", 0.0) };
        let shoot = |figure_aside: bool, held: BlockId| shoot_for_the_mod(&Mod { figure_aside, held, ..rod }, device, &rig, &world, &textures);
        let (cast, cast_empty) = (shoot(false, t::BLOCK_FISHING_ROD), shoot(false, t::BLOCK_AIR));
        let (bare, bare_empty) = (shoot(true, t::BLOCK_FISHING_ROD), shoot(true, t::BLOCK_AIR));
        let (mut rod_pixels, mut apart) = (0usize, 0usize);
        for (x, y, p) in cast.enumerate_pixels() {
            if *p == *cast_empty.get_pixel(x, y) || *bare.get_pixel(x, y) == *bare_empty.get_pixel(x, y) {
                continue;
            }
            rod_pixels += 1;
            let q = bare.get_pixel(x, y);
            if (0..3).any(|c| p.0[c].abs_diff(q.0[c]) > 4) {
                apart += 1;
            }
        }
        assert!(rod_pixels > 500, "at {hour} of the day the rod covers {rod_pixels} pixels: it was not drawn");
        assert!(
            apart * 50 < rod_pixels,
            "at {hour} of the day {apart} of the rod's {rod_pixels} pixels change with the eye's own figure in the sun's map: \
             the hand is reading the shadow of the body under the eye"
        );
    }
}

/// **"Предметы и анимации не адаптированы к взгляду на свои ноги"**: the
/// owner looked straight down at his feet with an empty hand at a field of
/// ninety-five and found a tall box of skin standing up the middle of the
/// frame and a block of sleeve in its bottom right corner -- the figure's
/// arms seen end on from above, read as pillars.
///
/// ```text
/// GPU_REPRO_DIR=D:/primitive-night/feet FEET_TAG=before \
///     cargo test -p primitive_client --lib looking_at_one_s_own_feet -- --ignored --nocapture
/// ```
///
/// One sheet a field and a thing held -- nothing, a knife, an axe, a block,
/// a flower -- `{tag}-fov{fov}-{thing}.png`: standing, a look 0, 30, 50, 65,
/// 75, 85 and 89 degrees down along the top row, and walking at the same
/// looks along the bottom. `{tag}-swing-{thing}-{fov}.png` is a blow
/// caught at five moments, 85 degrees down; `{tag}-sweep-{fov}.png` a slow
/// look from level to 89 degrees and back up, an empty hand, every fourth
/// frame. Half size; the single frames beside them are whole.
#[test]
#[ignore = "a tool: needs a GPU; photographs looks down at the feet to GPU_REPRO_DIR"]
fn looking_at_one_s_own_feet() {
    use primitive_shared::types::{BLOCK_FLINT_KNIFE, BLOCK_FLOWER};
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    let tag = std::env::var("FEET_TAG").unwrap_or_else(|_| "after".to_string());
    let only = std::env::var("FEET_ONLY").ok();
    let wanted = |what: &str| only.as_ref().is_none_or(|only| only.split(',').any(|o| o == what));
    std::fs::create_dir_all(&out).expect("output directory");
    let textures = TextureManager::load(device, queue, assets(), 16).expect("textures load");
    let world = world(device, queue, &textures);
    let rig = Rig::new(device, queue, &textures, assets(), (960, 540), 4);
    let walking = crate::logic::physics::DEFAULT_MOVE_SPEED;
    let air = primitive_shared::types::BLOCK_AIR;
    let things = [("empty", air), ("knife", BLOCK_FLINT_KNIFE), ("axe", BLOCK_STONE_AXE), ("block", BLOCK_COBBLESTONE), ("flower", BLOCK_FLOWER)];
    let downs = [0.0, 30.0, 50.0, 65.0, 75.0, 85.0, 89.0];
    let sheet = |rows: &[Vec<image::RgbaImage>]| -> image::RgbaImage {
        const GAP: u32 = 4;
        let (w, h) = (480, 270);
        let across = rows.iter().map(Vec::len).max().unwrap_or(0) as u32;
        let mut sheet = image::RgbaImage::from_pixel(across * (w + GAP), rows.len() as u32 * (h + GAP), image::Rgba([40, 40, 40, 255]));
        for (r, row) in rows.iter().enumerate() {
            for (c, picture) in row.iter().enumerate() {
                let small = image::imageops::resize(picture, w, h, image::imageops::FilterType::Triangle);
                image::imageops::overlay(&mut sheet, &small, i64::from(c as u32 * (w + GAP)), i64::from(r as u32 * (h + GAP)));
            }
        }
        sheet
    };
    for fov in [95.0f32, 70.0] {
        for (name, held) in things {
            if !wanted(name) {
                continue;
            }
            let mut rows = Vec::new();
            for speed in [0.0, walking] {
                let mut row = Vec::new();
                for down in downs {
                    let s = Mod { held, fov, speed, ..modded("feet", down) };
                    let picture = shoot_for_the_mod(&s, device, &rig, &world, &textures);
                    if speed == 0.0 && down >= 85.0 {
                        let path = format!("{out}/{tag}-fov{fov}-{name}-{down}.png");
                        picture.save(&path).expect("write png");
                    }
                    row.push(picture);
                }
                rows.push(row);
            }
            let path = format!("{out}/{tag}-fov{fov}-{name}.png");
            sheet(&rows).save(&path).expect("write sheet");
            println!("{path}");
        }
        if wanted("swing") {
            for (name, held) in [("axe", BLOCK_STONE_AXE), ("knife", BLOCK_FLINT_KNIFE), ("empty", air)] {
                let row: Vec<_> = [0.1, 0.3, 0.5, 0.7, 0.9].iter().map(|&phase| shoot_for_the_mod(&Mod { held, fov, blow: Some(phase), ..modded("swing", 85.0) }, device, &rig, &world, &textures)).collect();
                let path = format!("{out}/{tag}-swing-{name}-{fov}.png");
                sheet(&[row]).save(&path).expect("write sheet");
                println!("{path}");
            }
        }
        if wanted("aside") {
            // The figure's arms in a wall for a second, then out of it: the
            // screen's arm carried back to the figure's fist over a fifth of a
            // second (`OwnBody::arms_aside`), every third frame of it.
            let mut rows = Vec::new();
            for down in [75.0f32, 89.0] {
                let row: Vec<_> = (0..12)
                    .map(|k| {
                        let s = Mod { held: air, fov, buried_until: Some(60), stop: Some(60 + 3 * k), ..modded("aside", down) };
                        shoot_for_the_mod(&s, device, &rig, &world, &textures)
                    })
                    .collect();
                rows.push(row);
            }
            let path = format!("{out}/{tag}-aside-{fov}.png");
            sheet(&rows).save(&path).expect("write sheet");
            println!("{path}");
        }
        if wanted("sweep") {
            // Down at thirty degrees a second from half a second in, to 89,
            // then a second look the other way from 89: every fourth frame.
            let mut rows = Vec::new();
            for (from, rate) in [(0.0f32, 30.0f32), (89.0, -30.0)] {
                let mut row = Vec::new();
                for frame in (30..30 + 3 * 60).step_by(12) {
                    let s = Mod { held: air, fov, tilt: Some(rate), tilt_from: from, stop: Some(frame), ..modded("sweep", if rate > 0.0 { 89.0 } else { 0.0 }) };
                    row.push(shoot_for_the_mod(&s, device, &rig, &world, &textures));
                }
                rows.push(row);
            }
            let path = format!("{out}/{tag}-sweep-{fov}.png");
            sheet(&rows).save(&path).expect("write sheet");
            println!("{path}");
        }
    }
}

/// What `the_walls_round_the_eye` stands the player in, in world cells on
/// the grass (y = 4): a wall in front, a wall on the right, a wall behind,
/// a corner behind and to the right, a roof two blocks up, and a shaft a
/// block square.
fn walls_round_world() -> Vec<((i32, i32, i32), BlockId)> {
    let mut placed = Vec::new();
    for y in 4..=6 {
        for z in 0..=5 {
            placed.push(((12, y, z), BLOCK_COBBLESTONE));
        }
        for x in 4..=12 {
            placed.push(((x, y, 9), BLOCK_COBBLESTONE));
        }
        for z in 12..=17 {
            placed.push(((7, y, z), BLOCK_COBBLESTONE));
        }
        for z in 19..=24 {
            placed.push(((7, y, z), BLOCK_COBBLESTONE));
        }
        for x in 7..=12 {
            placed.push(((x, y, 25), BLOCK_COBBLESTONE));
        }
        for (x, z) in [(29, 29), (30, 29), (31, 29), (29, 30), (31, 30), (29, 31), (30, 31), (31, 31)] {
            placed.push(((x, y, z), BLOCK_COBBLESTONE));
        }
    }
    for x in 18..=26 {
        for z in -2..=6 {
            placed.push(((x, 6, z), BLOCK_COBBLESTONE));
        }
    }
    placed
}

/// Where the player stands in `walls_round_world`, all facing +X: the eye
/// three tenths, a half and eight tenths of a block off the wall in front,
/// the collider a hundredth off the wall on the right and the one behind,
/// in the corner, under the roof, and in the middle of the shaft.
const WALLS_ROUND: [(&str, Vec3); 8] = [
    ("front-0.3", Vec3::new(12.0 - 0.31, GROUND, 2.5)),
    ("front-0.5", Vec3::new(11.5, GROUND, 2.5)),
    ("front-0.8", Vec3::new(11.2, GROUND, 2.5)),
    ("side", Vec3::new(9.5, GROUND, 9.0 - 0.31)),
    ("back", Vec3::new(8.31, GROUND, 14.5)),
    ("corner", Vec3::new(8.31, GROUND, 25.0 - 0.31)),
    ("ceiling", Vec3::new(21.5, GROUND, 2.5)),
    ("pit", Vec3::new(30.5, GROUND, 30.5)),
];

/// **The walls round the eye** -- "почему камера отходит от тела рядом со
/// стеной? Почему нельзя сделать как в Майнкрафте?" The player facing a
/// wall at three tenths, a half and eight tenths of a block, beside one,
/// with the back to one, in a corner, under a roof two blocks up and in a
/// shaft a block square; looking level, 45 and 89 degrees down and 45 up;
/// empty handed, with an axe, a knife, a torch and a block; at the owner's
/// field of ninety-five and at seventy. The figure's arms and what its
/// fists hold are drawn where the frame draws them, in the view model's
/// slice of the depth range with the screen's (`frame::scene`).
///
/// ```text
/// GPU_REPRO_DIR=D:/primitive-night/wall3 \
///     cargo test -p primitive_client --lib the_walls_round_the_eye -- --ignored --nocapture
/// ```
///
/// `after-{fov}-{thing}-{place}-{look}.png`; where `before-` pictures of
/// the same names are already in the directory (taken by an older binary),
/// one sheet a field and a thing, `стены-{fov}-{thing}.png`, and the five
/// cases the owner's complaint is about, `пять-случаев-{fov}-{thing}.png`.
/// `WALLS_ONLY=axe,torch` takes only those things, `WALLS_FOV=95` only that
/// field. Then a walk up to the wall in front and away with the axe, every
/// third frame, `walk-{fov}-{down}-{frame}.png` (`WALLS_WALK=0` leaves it
/// out).
///
/// `WALLS_RARE=1` measures instead **how often leaving out what of the
/// torso and legs is in a wall is seen at all** (`OwnBody::leave_out_the_
/// buried`): with the back to a wall, in a corner and in the shaft, the look
/// turned all the way round by fifteen degrees and down from level to 89,
/// at seventy and ninety-five -- every look with a box left out drawn twice,
/// left out and drawn, and the pixels that differ counted.
#[test]
#[ignore = "a tool: needs a GPU; photographs the eye's body and arms against walls to GPU_REPRO_DIR"]
fn the_walls_round_the_eye() {
    use primitive_shared::types::{BLOCK_AIR, BLOCK_FLINT_KNIFE, BLOCK_TORCH};
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let textures = TextureManager::load(device, queue, assets(), 16).expect("textures load");
    let world = world_of(device, queue, &textures, &walls_round_world(), &[]);
    let rig = Rig::new(device, queue, &textures, assets(), (960, 540), 4);
    let layers = textures.face_layers();
    let dt = 1.0 / FPS;
    let things = [("empty", BLOCK_AIR), ("axe", BLOCK_STONE_AXE), ("knife", BLOCK_FLINT_KNIFE), ("torch", BLOCK_TORCH), ("block", BLOCK_COBBLESTONE)];
    let looks = [0.0f32, 45.0, 89.0, -45.0];
    // One frame of the body as `run` steps it, what of it is in a wall asked
    // as the frame asks it.
    let frame_of = |body: &mut OwnBody, hand: &mut crate::logic::hand::Hand, own: &PlayerState, feet: Vec3, yaw: f32, pitch: f32, fov: f32, held: BlockId| {
        let shown = (held != BLOCK_AIR).then_some(held);
        body.step(dt, &Moment { feet: feet.as_dvec3(), look_yaw: yaw, pitch, on_ground: true, own: Some(own), horse_yaw: None, oars_yaw: None, free_look: None, fov_y: fov.to_radians() });
        body.leave_out_the_buried(dt, |corners| crate::logic::physics::box_in_solid(&world.chunks, feet.as_dvec3(), f64::from(feet.y), corners));
        hand.update(dt, false, 0.0, true, shown);
        body.step_hands(dt, shown, Some(&textures));
        body.follow_hand(hand.body_motion(shown).stroke);
    };
    // The frame as `frame::scene` builds it: the torso and legs in the
    // world, the figure's arms and what they hold with the screen's.
    let picture = |body: &OwnBody, hand: &crate::logic::hand::Hand, eye: Vec3, yaw: f32, pitch: f32, fov: f32, held: BlockId| {
        let shown = (held != BLOCK_AIR).then_some(held);
        rig.fov.set(fov);
        let mut g = Geometry::default();
        body.build_into(ORIGIN, &world.light, &mut g.actor.0, &mut g.actor.1);
        body.build_into(ORIGIN, &world.light, &mut g.trunk.0, &mut g.trunk.1);
        body.build_shadow_into(ORIGIN, &mut g.figures.0, &mut g.figures.1);
        g.own_figure = true;
        hand.set_body_holds(true);
        hand.build_into(!body.figure_arms(), shown, &layers, Some(&textures), crate::logic::entities::sampled_light(eye.as_dvec3(), &world.light), None, &mut g.hand.0, &mut g.hand.1);
        let look = Vec3::new(yaw.cos() * pitch.cos(), pitch.sin(), yaw.sin() * pitch.cos());
        let to_world = glam::Mat4::look_to_rh(eye - ORIGIN, look, Vec3::Y).inverse();
        let mut hands = crate::logic::own_body::FirstPersonHands::default();
        if body.screen_hands() {
            body.build_hands_into(ORIGIN, &world.light, to_world, fov.to_radians(), hand.body_motion(shown), shown, &layers, Some(&textures), &mut hands);
        }
        body.build_arms_into(ORIGIN, &world.light, &mut hands.arms.0, &mut hands.arms.1);
        body.build_buried_into(ORIGIN, &world.light, &mut hands.arms.0, &mut hands.arms.1);
        body.build_held_into(ORIGIN, &layers, &world.light, Some(&textures), &mut hands.held.0, &mut hands.held.1, &mut hands.items.0, &mut hands.items.1);
        g.arms = hands.arms;
        g.held = hands.held;
        g.held_items = hands.items;
        let models = models(device, &g);
        rig.frame(Look::After, Quality::Balanced, true, &world, &models, (eye, eye + look), 0.5);
        rig.read()
    };
    let save = |name: &str, shot: image::RgbaImage| {
        let path = format!("{out}/{name}.png");
        shot.save(&path).expect("write png");
    };
    let settled = |feet: Vec3, yaw: f32, pitch: f32, fov: f32, held: BlockId| {
        let own = me(Posture::Standing, dressed(held), feet, yaw, false);
        let mut body = OwnBody::new();
        let mut hand = crate::logic::hand::Hand::new();
        for _ in 0..60 {
            frame_of(&mut body, &mut hand, &own, feet, yaw, pitch, fov, held);
        }
        (body, hand)
    };
    let fovs: Vec<f32> = std::env::var("WALLS_FOV").ok().and_then(|v| v.parse().ok()).map_or(vec![95.0, 70.0], |f| vec![f]);
    if std::env::var_os("WALLS_RARE").is_some() {
        let mut lines = Vec::new();
        let (mut looks_all, mut looks_left, mut looks_seen, mut worst) = (0usize, 0usize, 0usize, (0.0f32, String::new()));
        for &fov in &fovs {
            for (place, feet) in WALLS_ROUND.iter().copied().filter(|(place, _)| ["back", "corner", "pit"].contains(place)) {
                let eye = Resting::Standing.eye(feet.as_dvec3()).as_vec3();
                for turn in 0..24 {
                    let yaw = (turn as f32 * 15.0).to_radians();
                    for down in (0..=17).map(|k| k as f32 * 5.0).chain([89.0]) {
                        let pitch = -down.to_radians();
                        let (mut body, hand) = settled(feet, yaw, pitch, fov, BLOCK_STONE_AXE);
                        looks_all += 1;
                        if body.left_out_for_test() == 0 {
                            continue;
                        }
                        looks_left += 1;
                        let left = picture(&body, &hand, eye, yaw, pitch, fov, BLOCK_STONE_AXE);
                        body.draw_the_buried = true;
                        let drawn = picture(&body, &hand, eye, yaw, pitch, fov, BLOCK_STONE_AXE);
                        let differ = left.pixels().zip(drawn.pixels()).filter(|(a, b)| a.0.iter().zip(b.0.iter()).any(|(x, y)| x.abs_diff(*y) > 8)).count();
                        if differ > 0 {
                            looks_seen += 1;
                            let share = differ as f32 / (left.width() * left.height()) as f32;
                            let name = format!("{fov:.0}-{place}-{:.0}-{down:.0}", yaw.to_degrees());
                            lines.push(format!("{name}: {:.2}% of the frame", share * 100.0));
                            if share > worst.0 {
                                worst = (share, name.clone());
                                save(&format!("rare-left-{name}"), left);
                                save(&format!("rare-drawn-{name}"), drawn);
                            }
                        }
                    }
                }
            }
        }
        println!("{}", lines.join("\n"));
        println!(
            "looks {looks_all}; with a box of the torso or legs in a wall {looks_left}; where leaving it out changes a pixel {looks_seen} ({:.1}% of all, {:.1}% of those with one in a wall); worst {:.2}% of the frame at {}",
            100.0 * looks_seen as f32 / looks_all as f32,
            100.0 * looks_seen as f32 / looks_left.max(1) as f32,
            worst.0 * 100.0,
            worst.1
        );
        return;
    }
    let only = std::env::var("WALLS_ONLY").ok();
    for &fov in &fovs {
        for (thing, held) in things {
            if only.as_deref().is_some_and(|only| !only.split(',').any(|o| o == thing)) {
                continue;
            }
            let mut rows = Vec::new();
            for (place, feet) in WALLS_ROUND {
                let eye = Resting::Standing.eye(feet.as_dvec3()).as_vec3();
                let mut row = Vec::new();
                for down in looks {
                    let pitch = -down.to_radians();
                    let (body, hand) = settled(feet, 0.0, pitch, fov, held);
                    save(&format!("after-{fov:.0}-{thing}-{place}-{down:.0}"), picture(&body, &hand, eye, 0.0, pitch, fov, held));
                    row.push(format!("{fov:.0}-{thing}-{place}-{down:.0}"));
                }
                rows.push(row);
            }
            if let Some(sheet) = compose_before_after(&out, &rows, None) {
                let path = format!("{out}/стены-{fov:.0}-{thing}.png");
                sheet.save(&path).expect("write the sheet");
                println!("{path}");
            }
            // The four cases of the owner's sheet and the wall at three
            // tenths: before over after.
            let five: Vec<String> = [("front-0.5", 0), ("side", 0), ("back", 45), ("ceiling", 0), ("front-0.3", 0)].iter().map(|(place, down)| format!("{fov:.0}-{thing}-{place}-{down}")).collect();
            if let Some(sheet) = compose_before_after(&out, &[five], None) {
                let path = format!("{out}/пять-случаев-{fov:.0}-{thing}.png");
                sheet.save(&path).expect("write the sheet");
                println!("{path}");
            }
        }
        if std::env::var("WALLS_WALK").is_ok_and(|v| v == "0") {
            continue;
        }
        // **A slow walk up to the wall in front and away**: from a block and
        // a half off it at half a walk, a second against it, and back.
        for down in [0.0f32, 45.0] {
            let pitch = -down.to_radians();
            let held = BLOCK_STONE_AXE;
            let face = 12.0 - primitive_shared::geometry::PLAYER_HALF_WIDTH - 0.01;
            let start = Vec3::new(face - 1.5, GROUND, 2.5);
            let own = me(Posture::Standing, dressed(held), start, 0.0, false);
            let mut body = OwnBody::new();
            let mut hand = crate::logic::hand::Hand::new();
            let pace = crate::logic::player_pose::WALKING * 0.5 * dt;
            let mut x = start.x;
            for frame in 0..330 {
                let going = if frame < 30 { 0.0 } else if frame < 150 { 1.0 } else if frame < 210 { 0.0 } else { -1.0 };
                x = (x + going * pace).min(face);
                let feet = Vec3::new(x, GROUND, start.z);
                frame_of(&mut body, &mut hand, &own, feet, 0.0, pitch, fov, held);
                if frame % 3 == 0 {
                    let eye = Resting::Standing.eye(feet.as_dvec3()).as_vec3();
                    save(&format!("walk-{fov:.0}-{down:.0}-{:03}", frame / 3), picture(&body, &hand, eye, 0.0, pitch, fov, held));
                }
            }
            println!("{out}/walk-{fov:.0}-{down:.0}-*.png");
        }
    }
}

/// **The hands are drawn over a wall three tenths of a block from the eye,
/// whole** -- Minecraft's view model: the screen's arm with an axe looking
/// level into the wall in front at three tenths, and the figure's own arms
/// with the axe looking sixty degrees down beside a wall on the right,
/// through the real pipeline at ninety-five degrees. Every pixel the hands
/// cover in an empty field they cover in front of the wall too: the
/// pixels a frame changes by drawing them are the same set either way, but
/// for a few where a hand happens to match the stone.
///
/// The figure's arms and what its fist holds were the world's until this,
/// and a wall beside the player cut the right forearm and the axe at its
/// face; the screen's were already in the hand's slice
/// (`renderer::HAND_DEPTH_SLICE`), which was then drawn back from walls
/// instead (`keep_out_of_the_walls`, gone).
#[test]
fn a_hand_three_tenths_from_a_wall_is_drawn_whole_over_it() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let textures = TextureManager::load(device, queue, assets(), 16).expect("textures load");
    let walled = world_of(device, queue, &textures, &walls_round_world(), &[]);
    let open = world_of(device, queue, &textures, &[], &[]);
    let rig = Rig::new(device, queue, &textures, assets(), (480, 270), 1);
    let layers = textures.face_layers();
    let (dt, fov, held) = (1.0 / FPS, 95.0f32, BLOCK_STONE_AXE);
    rig.fov.set(fov);
    let mut wrong = Vec::new();
    for (place, down) in [("front-0.3", 0.0f32), ("side", 60.0)] {
        let feet = WALLS_ROUND.iter().find(|(name, _)| *name == place).expect("a place").1;
        let pitch = -down.to_radians();
        let eye = Resting::Standing.eye(feet.as_dvec3()).as_vec3();
        let own = me(Posture::Standing, dressed(held), feet, 0.0, false);
        let mut body = OwnBody::new();
        let mut hand = crate::logic::hand::Hand::new();
        for _ in 0..60 {
            body.step(dt, &Moment { feet: feet.as_dvec3(), look_yaw: 0.0, pitch, on_ground: true, own: Some(&own), horse_yaw: None, oars_yaw: None, free_look: None, fov_y: fov.to_radians() });
            body.leave_out_the_buried(dt, |corners| crate::logic::physics::box_in_solid(&walled.chunks, feet.as_dvec3(), f64::from(feet.y), corners));
            hand.update(dt, false, 0.0, true, Some(held));
            body.step_hands(dt, Some(held), Some(&textures));
            let mut scratch = crate::logic::own_body::FirstPersonHands::default();
            body.build_held_into(ORIGIN, &layers, &walled.light, Some(&textures), &mut scratch.held.0, &mut scratch.held.1, &mut scratch.items.0, &mut scratch.items.1);
        }
        let look = Vec3::new(pitch.cos(), pitch.sin(), 0.0);
        let to_world = glam::Mat4::look_to_rh(eye - ORIGIN, look, Vec3::Y).inverse();
        let mut hands = crate::logic::own_body::FirstPersonHands::default();
        if body.screen_hands() {
            body.build_hands_into(ORIGIN, &walled.light, to_world, fov.to_radians(), hand.body_motion(Some(held)), Some(held), &layers, Some(&textures), &mut hands);
        }
        body.build_arms_into(ORIGIN, &walled.light, &mut hands.arms.0, &mut hands.arms.1);
        body.build_held_into(ORIGIN, &layers, &walled.light, Some(&textures), &mut hands.held.0, &mut hands.held.1, &mut hands.items.0, &mut hands.items.1);
        let shot = |world: &World, with_hands: bool| {
            let mut g = Geometry::default();
            let mut local = crate::logic::own_body::FirstPersonHands::default();
            body.build_view_body_into(ORIGIN, &world.light, &mut g.actor.0, &mut g.actor.1, &mut local);
            g.trunk = local.trunk;
            g.arms = local.arms;
            if with_hands {
                let base = g.arms.0.len() as u32;
                g.arms.0.extend_from_slice(&hands.arms.0);
                g.arms.1.extend(hands.arms.1.iter().map(|i| base + i));
                g.held = hands.held.clone();
                g.held_items = hands.items.clone();
            }
            let models = models(device, &g);
            rig.frame(Look::After, Quality::Balanced, false, world, &models, (eye, eye + look), 0.5);
            rig.read()
        };
        let changed = |without: &image::RgbaImage, with: &image::RgbaImage| -> Vec<bool> {
            without.pixels().zip(with.pixels()).map(|(a, b)| a.0.iter().zip(b.0.iter()).any(|(x, y)| x.abs_diff(*y) > 12)).collect()
        };
        // The hands' pixels: what drawing them changes in the open. At the
        // wall each of them is the hand's own colour -- the same as in the
        // open, the hands lit the same -- or the wall is in front of it.
        let hands_in_the_open = shot(&open, true);
        let in_the_open = changed(&shot(&open, false), &hands_in_the_open);
        let at_the_wall = changed(&hands_in_the_open, &shot(&walled, true));
        let covered = in_the_open.iter().filter(|&&c| c).count();
        let lost = in_the_open.iter().zip(&at_the_wall).filter(|(&hand, &differs)| hand && differs).count();
        println!("{place}, {down} down: the hands cover {covered} pixels in the open, {lost} of them another colour at the wall");
        if covered < 500 {
            wrong.push(format!("{place}: the hands cover only {covered} pixels -- not in the frame"));
        } else if lost as f32 > 0.02 * covered as f32 {
            wrong.push(format!("{place}, {down} down: {lost} of the {covered} pixels the hands cover in the open are the wall's at the wall"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The spear held, thrown, flying, stuck and lying. See `spear_repro`.
#[path = "spear_repro.rs"]
mod spear_repro;

/// **In the open, the figure's arms are behind its chest wherever the chest
/// is in front of them** -- drawn over the world in the hand's slice
/// (`OwnBody::build_arms_into`), they come out exactly as they would drawn in
/// the world with the chest, because the chest's depth is laid in the slice
/// first (`renderer::own_trunk_depth_pipeline`).
///
/// "Руки выпирают или тело вжато ... выпирает если смотреть вниз": without
/// it a look straight down at the owner's field of a hundred saw the arms
/// laid over both edges of the tunic -- two broad arms either side of a
/// chest a third narrower than it is.
#[test]
fn looking_down_in_the_open_the_arms_are_behind_the_chest_where_it_is_in_front_of_them() {
    use primitive_shared::types::BLOCK_AIR;
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let textures = TextureManager::load(device, queue, assets(), 16).expect("textures load");
    let world = world_of(device, queue, &textures, &[], &[]);
    let rig = Rig::new(device, queue, &textures, assets(), (480, 270), 1);
    let (dt, fov) = (1.0 / FPS, 100.0f32);
    rig.fov.set(fov);
    let feet = STAND;
    let eye = Resting::Standing.eye(feet.as_dvec3()).as_vec3();
    let mut wrong = Vec::new();
    for held in [BLOCK_AIR, BLOCK_STONE_AXE] {
        let shown = (held != BLOCK_AIR).then_some(held);
        for down in [70.0f32, 89.5] {
            let pitch = -down.to_radians();
            let own = me(Posture::Standing, dressed(held), feet, 0.0, false);
            let mut body = OwnBody::new();
            for _ in 0..60 {
                body.step(dt, &Moment { feet: feet.as_dvec3(), look_yaw: 0.0, pitch, on_ground: true, own: Some(&own), horse_yaw: None, oars_yaw: None, free_look: None, fov_y: fov.to_radians() });
                body.step_hands(dt, shown, Some(&textures));
            }
            assert!(body.figure_arms(), "{down} down: the figure's arms are not the ones drawn");
            let look = Vec3::new(pitch.cos(), pitch.sin(), 0.0);
            let shot = |arms_in_the_world: bool| {
                let mut g = Geometry::default();
                body.build_into(ORIGIN, &world.light, &mut g.actor.0, &mut g.actor.1);
                body.build_into(ORIGIN, &world.light, &mut g.trunk.0, &mut g.trunk.1);
                let mut arms = (Vec::new(), Vec::new());
                body.build_arms_into(ORIGIN, &world.light, &mut arms.0, &mut arms.1);
                if arms_in_the_world {
                    let base = g.actor.0.len() as u32;
                    g.actor.0.extend(arms.0);
                    g.actor.1.extend(arms.1.iter().map(|i| i + base));
                } else {
                    g.arms = arms;
                }
                let models = models(device, &g);
                rig.frame(Look::After, Quality::Balanced, false, &world, &models, (eye, eye + look), 0.5);
                rig.read()
            };
            let (slice, in_the_world) = (shot(false), shot(true));
            let differ = slice.pixels().zip(in_the_world.pixels()).filter(|(a, b)| a.0.iter().zip(b.0.iter()).any(|(x, y)| x.abs_diff(*y) > 12)).count();
            let share = differ as f32 / (slice.width() * slice.height()) as f32;
            println!("{down} down holding {held}: {:.2}% of the frame differs", share * 100.0);
            if share > 0.002 {
                wrong.push(format!("{down} down holding {held}: the arms drawn over the world differ from the arms in it over {:.2}% of the frame", share * 100.0));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Where `the_body_looking_down_in_the_open_and_at_walls` stands, all facing
/// +X: in the open, the eye three tenths off a wall in front, the collider a
/// hundredth off a wall on the right and off one behind.
const LOOKS_DOWN_AT: [(&str, Vec3); 4] = [
    ("open", Vec3::new(18.5, GROUND, 16.5)),
    ("front", Vec3::new(12.0 - 0.31, GROUND, 2.5)),
    ("side", Vec3::new(9.5, GROUND, 9.0 - 0.31)),
    ("back", Vec3::new(8.31, GROUND, 14.5)),
];

/// **"Руки выпирают или тело вжато ... выпирает если смотреть вниз"** and
/// **"а возле стены части тела исчезают"**: the eye's own body as the frame
/// draws it (`frame::scene`: the torso and legs in the world, the figure's
/// arms and what they hold in the hand's slice of the depth range), looking
/// 0, 20, 45, 70 and 90 degrees down, empty handed and with an axe, at the
/// owner's field of a hundred -- in the open, facing a wall at three tenths,
/// beside one and with the back to one (`LOOKS_DOWN_AT`).
///
/// ```text
/// GPU_REPRO_DIR=C:/abs/dir MOD_TAG=before \
///     cargo test -p primitive_client --lib the_body_looking_down_in_the_open_and_at_walls -- --ignored --nocapture
/// ```
///
/// `{tag}-{place}-{thing}-{down}.png`. `LOOKS_FOV` another field.
#[test]
#[ignore = "a tool: needs a GPU; photographs the eye's body looking down, in the open and at walls, to GPU_REPRO_DIR"]
fn the_body_looking_down_in_the_open_and_at_walls() {
    use primitive_shared::types::BLOCK_AIR;
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    let tag = std::env::var("MOD_TAG").unwrap_or_else(|_| "after".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let textures = TextureManager::load(device, queue, assets(), 16).expect("textures load");
    let world = world_of(device, queue, &textures, &walls_round_world(), &[]);
    let rig = Rig::new(device, queue, &textures, assets(), (960, 540), 4);
    let layers = textures.face_layers();
    let dt = 1.0 / FPS;
    let fov: f32 = std::env::var("LOOKS_FOV").ok().and_then(|f| f.parse().ok()).unwrap_or(100.0);
    rig.fov.set(fov);
    for (place, feet) in LOOKS_DOWN_AT {
        let eye = Resting::Standing.eye(feet.as_dvec3()).as_vec3();
        for (thing, held) in [("empty", BLOCK_AIR), ("axe", BLOCK_STONE_AXE)] {
            let shown = (held != BLOCK_AIR).then_some(held);
            for down in [0.0f32, 20.0, 45.0, 70.0, 89.5] {
                let pitch = -down.to_radians();
                let own = me(Posture::Standing, dressed(held), feet, 0.0, false);
                let mut body = OwnBody::new();
                let mut hand = crate::logic::hand::Hand::new();
                // Settled, as `frame` steps it: the body, what of it is in
                // a wall, the hand, the hand-over.
                for _ in 0..90 {
                    body.step(dt, &Moment { feet: feet.as_dvec3(), look_yaw: 0.0, pitch, on_ground: true, own: Some(&own), horse_yaw: None, oars_yaw: None, free_look: None, fov_y: fov.to_radians() });
                    body.leave_out_the_buried(dt, |corners| crate::logic::physics::box_in_solid(&world.chunks, feet.as_dvec3(), f64::from(feet.y), corners));
                    hand.update(dt, false, 0.0, true, shown);
                    body.step_hands(dt, shown, Some(&textures));
                    body.follow_hand(hand.body_motion(shown).stroke);
                    let mut scratch = crate::logic::own_body::FirstPersonHands::default();
                    body.build_held_into(ORIGIN, &layers, &world.light, Some(&textures), &mut scratch.held.0, &mut scratch.held.1, &mut scratch.items.0, &mut scratch.items.1);
                }
                let look = Vec3::new(pitch.cos(), pitch.sin(), 0.0);
                let to_world = glam::Mat4::look_to_rh(eye - ORIGIN, look, Vec3::Y).inverse();
                let mut g = Geometry::default();
                body.build_into(ORIGIN, &world.light, &mut g.actor.0, &mut g.actor.1);
                body.build_into(ORIGIN, &world.light, &mut g.trunk.0, &mut g.trunk.1);
                body.build_shadow_into(ORIGIN, &mut g.figures.0, &mut g.figures.1);
                g.own_figure = true;
                hand.set_body_holds(true);
                hand.build_into(!body.figure_arms(), shown, &layers, Some(&textures), crate::logic::entities::sampled_light(eye.as_dvec3(), &world.light), None, &mut g.hand.0, &mut g.hand.1);
                let mut hands = crate::logic::own_body::FirstPersonHands::default();
                if body.screen_hands() {
                    body.build_hands_into(ORIGIN, &world.light, to_world, fov.to_radians(), hand.body_motion(shown), shown, &layers, Some(&textures), &mut hands);
                }
                body.build_arms_into(ORIGIN, &world.light, &mut hands.arms.0, &mut hands.arms.1);
                body.build_buried_into(ORIGIN, &world.light, &mut hands.arms.0, &mut hands.arms.1);
                body.build_held_into(ORIGIN, &layers, &world.light, Some(&textures), &mut hands.held.0, &mut hands.held.1, &mut hands.items.0, &mut hands.items.1);
                if std::env::var_os("ARMS_IN_WORLD").is_some() {
                    // A diagnosis, not the game: the figure's arms in the
                    // world's depth with its torso, to see what drawing them
                    // over everything changes.
                    let base = g.actor.0.len() as u32;
                    g.actor.0.extend(hands.arms.0);
                    g.actor.1.extend(hands.arms.1.iter().map(|i| i + base));
                } else {
                    g.arms = hands.arms;
                }
                g.held = hands.held;
                g.held_items = hands.items;
                let models = models(device, &g);
                rig.frame(Look::After, Quality::Balanced, true, &world, &models, (eye, eye + look), 0.5);
                let path = format!("{out}/{tag}-{place}-{thing}-{:02.0}.png", down.floor());
                rig.read().save(&path).expect("write png");
                println!("{path}");
            }
        }
    }
}

/// What `the_body_in_the_open_at_walls_and_in_bed` stands and lies in:
/// `walls_round_world` with a plank bed and a straw pallet put down on the
/// open grass, each with its foot at x = 20 and its head at x = 21 -- a bed
/// facing west, whose head is the cell behind the way it faces
/// (`types::bed_partner`).
fn at_walls_and_in_bed_world() -> Vec<((i32, i32, i32), BlockId)> {
    use primitive_shared::types::{bed_half_of, Facing, BLOCK_BED, BLOCK_STRAW_BED};
    let mut placed = walls_round_world();
    for (z, kind) in [(12, BLOCK_BED), (14, BLOCK_STRAW_BED)] {
        placed.push(((20, 4, z), bed_half_of(kind, Facing::West, false)));
        placed.push(((21, 4, z), bed_half_of(kind, Facing::West, true)));
    }
    placed
}

/// **Where the real collider stops a player backing into what is behind
/// them**: put at `start` facing `yaw`, crouched or not, and walked
/// backwards along `back` for two seconds and let settle -- the feet, less
/// the step's trail. With the figure behind the eye given to the collider
/// (`heels_of`), as `frame::body` gives it.
fn backed_up(chunks: &crate::logic::chunk_manager::ChunkManager, start: Vec3, yaw: f32, back: Vec3, crouched: bool) -> Vec3 {
    let mut player = crate::logic::physics::Player::new(start.as_dvec3(), crate::logic::physics::DEFAULT_MOVE_SPEED);
    let facing = Vec3::new(yaw.cos(), 0.0, yaw.sin());
    if crouched {
        player.crouch_key(true, true);
    }
    heels_of(&mut player, yaw, crouched);
    for frame in 0..(3.0 * FPS) as usize {
        let wish = if frame < (2.0 * FPS) as usize { back.normalize() } else { Vec3::ZERO };
        player.update(chunks, &[], wish, facing, false, false, false, 1.0 / FPS);
    }
    (player.position - glam::DVec3::Y * f64::from(player.view_step_lag())).as_vec3()
}

/// The figure behind the eye handed to the collider: what `frame::body`
/// does, here for a player stood still facing `yaw`.
fn heels_of(player: &mut crate::logic::physics::Player, yaw: f32, crouched: bool) {
    player.heels = Some(primitive_shared::heels::Heels { yaw, crouched });
}

/// **"Лежа на кровати какой либо не видно тело"** and **"игрок будто висит
/// в воздухе от первого лица когда стоит у стены или в углу ... сильнее
/// заметно когда игрок приседает"**: the eye's own body as the frame draws
/// it (`frame::scene`), at the owner's field of ninety-five and at the
/// default seventy -- standing and crouched in the open, backed into a wall
/// and backed into a corner by the real collider (`backed_up`), looking
/// level, 45, 70 and 89.4 degrees down (the camera's limit); and lying in a
/// plank bed, looking straight up, along the bed as the game lays the look
/// down (`posture::LYING_PITCH`), down at the feet, left and right -- and on
/// a straw pallet, which has no blanket, the same.
///
/// ```text
/// GPU_REPRO_DIR=C:/Users/Admin/Downloads/flatcraft/target/own_body_v4/frames MOD_TAG=before \
///     cargo test -p primitive_client --lib the_body_in_the_open_at_walls_and_in_bed -- --ignored --nocapture
/// ```
///
/// `{tag}-{fov}-{case}.png` at full size; with both `before-` and `after-`
/// there, `SHEET` (a path; `{dir}/sheet.png` without it) is the two side by
/// side, and every `open` pair is compared byte for byte, the count of
/// differing bytes printed -- and asserted nought with `OPEN_MUST_MATCH=1`,
/// for a change that must not touch the open field. Each case prints where
/// the collider stopped, how far the eye is from what is behind it, and
/// which boxes of the figure were found in something
/// (`OwnBody::leave_out_the_buried`): nought is a figure wholly in the room.
#[test]
#[ignore = "a tool: needs a GPU; photographs the eye's body in the open, at walls and in bed to GPU_REPRO_DIR"]
fn the_body_in_the_open_at_walls_and_in_bed() {
    use primitive_shared::types::{collision_height, BLOCK_AIR, BLOCK_BED, BLOCK_STRAW_BED};
    use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, PI};
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    let tag = std::env::var("MOD_TAG").unwrap_or_else(|_| "after".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let textures = TextureManager::load(device, queue, assets(), 16).expect("textures load");
    let world = world_of(device, queue, &textures, &at_walls_and_in_bed_world(), &[]);
    let rig = Rig::new(device, queue, &textures, assets(), (960, 540), 4);
    let layers = textures.face_layers();
    let dt = 1.0 / FPS;
    // The wall behind is x = 7 (its face at x = 8); the corner's two walls
    // are x = 7 and z = 25, so a back put into it faces out of it, between
    // +X and -Z, and backs along (-1, 0, 1).
    struct Place {
        name: &'static str,
        start: Vec3,
        yaw: f32,
        back: Option<Vec3>,
    }
    let places = [
        Place { name: "open", start: Vec3::new(18.5, GROUND, 16.5), yaw: 0.0, back: None },
        Place { name: "wall", start: Vec3::new(9.6, GROUND, 14.5), yaw: 0.0, back: Some(-Vec3::X) },
        Place { name: "corner", start: Vec3::new(9.4, GROUND, 23.6), yaw: -FRAC_PI_4, back: Some(Vec3::new(-1.0, 0.0, 1.0)) },
    ];
    struct Case {
        name: String,
        posture: Posture,
        feet: Vec3,
        /// The snapshot's yaw: a sleeper's is the way the head lies.
        yaw: f32,
        look_yaw: f32,
        pitch: f32,
        eye: Vec3,
        /// The frame's height, degrees.
        fov: f32,
    }
    let mut cases = Vec::new();
    for fov in [95.0f32, 70.0] {
        for place in &places {
            for (stance, posture, eye_up) in [("stand", Posture::Standing, primitive_shared::geometry::EYE_HEIGHT), ("crouch", Posture::Crouching, primitive_shared::geometry::CROUCH_EYE)] {
                let crouched = posture == Posture::Crouching;
                let feet = place.back.map_or(place.start, |back| backed_up(&world.chunks, place.start, place.yaw, back, crouched));
                for down in [0.0f32, 45.0, 70.0, 89.4] {
                    let name = format!("{fov:.0}-{}-{stance}-{:02.0}", place.name, down.floor());
                    cases.push(Case { name, posture, feet, yaw: place.yaw, look_yaw: place.yaw, pitch: -down.to_radians(), eye: feet + Vec3::Y * eye_up, fov });
                }
            }
        }
        for (bed, z, kind) in [("bed", 12.5, BLOCK_BED), ("straw", 14.5, BLOCK_STRAW_BED)] {
            // Where the server lays a sleeper (`acts::sleep::lying_place`): the
            // middle of the two cells, on the bed's top, the head toward +X --
            // so the feet are toward -X, a look yaw of a half turn.
            let feet = Vec3::new(21.0, GROUND + collision_height(kind), z);
            let eye = Resting::Lying { head_yaw: 0.0 }.eye(feet.as_dvec3()).as_vec3();
            let looks: [(&str, f32, f32); 5] = [
                ("up", PI, 89.4f32.to_radians()),
                ("along", PI, crate::logic::posture::LYING_PITCH),
                ("feet", PI, -35f32.to_radians()),
                ("left", PI + FRAC_PI_2, -15f32.to_radians()),
                ("right", PI - FRAC_PI_2, -15f32.to_radians()),
            ];
            for (look, look_yaw, pitch) in looks {
                cases.push(Case { name: format!("{fov:.0}-{bed}-{look}"), posture: Posture::Lying, feet, yaw: 0.0, look_yaw, pitch, eye, fov });
            }
        }
    }
    for case in &cases {
        let Case { posture, feet, yaw, look_yaw, pitch, eye, fov, .. } = *case;
        rig.fov.set(fov);
        let own = me(posture, dressed(BLOCK_AIR), feet, yaw, false);
        let mut body = OwnBody::new();
        let mut hand = crate::logic::hand::Hand::new();
        // Settled, as `frame` steps it.
        for _ in 0..90 {
            body.step(dt, &Moment { feet: feet.as_dvec3(), look_yaw, pitch, on_ground: true, own: Some(&own), horse_yaw: None, oars_yaw: None, free_look: None, fov_y: fov.to_radians() });
            body.leave_out_the_buried(dt, |corners| crate::logic::physics::box_in_solid(&world.chunks, feet.as_dvec3(), f64::from(feet.y), corners));
            hand.update(dt, false, 0.0, true, None);
            body.step_hands(dt, None, Some(&textures));
            body.follow_hand(hand.body_motion(None).stroke);
        }
        let look = Vec3::new(look_yaw.cos() * pitch.cos(), pitch.sin(), look_yaw.sin() * pitch.cos());
        let to_world = glam::Mat4::look_to_rh(eye - ORIGIN, look, Vec3::Y).inverse();
        let mut g = Geometry::default();
        body.build_into(ORIGIN, &world.light, &mut g.actor.0, &mut g.actor.1);
        body.build_into(ORIGIN, &world.light, &mut g.trunk.0, &mut g.trunk.1);
        body.build_shadow_into(ORIGIN, &mut g.figures.0, &mut g.figures.1);
        g.own_figure = true;
        hand.set_body_holds(true);
        hand.build_into(!body.figure_arms(), None, &layers, Some(&textures), crate::logic::entities::sampled_light(eye.as_dvec3(), &world.light), None, &mut g.hand.0, &mut g.hand.1);
        let mut hands = crate::logic::own_body::FirstPersonHands::default();
        if body.screen_hands() {
            body.build_hands_into(ORIGIN, &world.light, to_world, fov.to_radians(), hand.body_motion(None), None, &layers, Some(&textures), &mut hands);
        }
        body.build_arms_into(ORIGIN, &world.light, &mut hands.arms.0, &mut hands.arms.1);
        body.build_buried_into(ORIGIN, &world.light, &mut hands.arms.0, &mut hands.arms.1);
        body.build_held_into(ORIGIN, &layers, &world.light, Some(&textures), &mut hands.held.0, &mut hands.held.1, &mut hands.items.0, &mut hands.items.1);
        g.arms = hands.arms;
        g.held = hands.held;
        g.held_items = hands.items;
        let models = models(device, &g);
        rig.frame(Look::After, Quality::Balanced, true, &world, &models, (eye, eye + look), 0.5);
        let path = format!("{out}/{tag}-{}.png", case.name);
        rig.read().save(&path).expect("write png");
        // The wall behind is at x = 8, the corner's other at z = 25.
        println!("{path}: feet ({:.3}, {:.3}, {:.3}), eye {:.3} off x = 8 and {:.3} off z = 25, left out {:#x}", feet.x, feet.y, feet.z, eye.x - 8.0, 25.0 - eye.z, body.left_out_for_test());
    }
    // The open field, byte for byte: the one frame nothing here may move.
    let mut changed = Vec::new();
    for case in cases.iter().filter(|case| case.name.contains("-open-")) {
        let read = |tag: &str| image::open(format!("{out}/{tag}-{}.png", case.name)).ok().map(|p| p.to_rgba8().into_raw());
        if let (Some(before), Some(after)) = (read("before"), read("after")) {
            let differ = before.iter().zip(&after).filter(|(a, b)| a != b).count() + before.len().abs_diff(after.len());
            println!("{}: {differ} bytes differ before and after", case.name);
            if differ > 0 {
                changed.push(case.name.clone());
            }
        }
    }
    let names: Vec<String> = cases.iter().map(|case| case.name.clone()).collect();
    let rows: Vec<Vec<String>> = names.chunks(4).map(<[String]>::to_vec).collect();
    if let Some(sheet) = compose_before_after(&out, &rows, None) {
        let path = std::env::var("SHEET").unwrap_or_else(|_| format!("{out}/sheet.png"));
        sheet.save(&path).expect("write the sheet");
        println!("{path}");
    }
    assert!(changed.is_empty() || std::env::var_os("OPEN_MUST_MATCH").is_none(), "the open field changed: {changed:?}");
}
