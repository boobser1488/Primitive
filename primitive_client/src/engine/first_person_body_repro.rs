//! **The player's own body, from inside it, through the real pipeline.**
//!
//! ```text
//! GPU_REPRO_DIR=C:/Users/Admin/Downloads/flatcraft/shots/first-person-body \
//!     cargo test -p primitive_client --lib what_the_eye_sees_of_its_own_body -- --ignored --nocapture
//! ```
//!
//! Written for "сделай так, чтобы было видно тело от первого лица", and
//! taken again for "видно только ноги, туловища нету" -- the chest over
//! the legs, upright on the hips (`own_body::OwnBody::seen_by_the_eye`). Every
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
                    eye: eye.as_dvec3(),
                    look_yaw,
                    pitch: s.pitch,
                    on_ground: true,
                    own: Some(&own),
                    horse_yaw: s.horse.then_some(0.0),
                    // The world's own answers, as the game gives them: the
                    // body stands off the collider only into air.
                    ground: Some(&|low: glam::DVec3, high: glam::DVec3| {
                        crate::logic::physics::ground_under(&world.chunks, low.as_vec3(), high.as_vec3()).map(f64::from)
                    }),
                    clear: Some(&|low: glam::DVec3, high: glam::DVec3| {
                        crate::logic::physics::clear_of_solids(&world.chunks, low.as_vec3(), high.as_vec3())
                    }),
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
            body.build_shadow_into(ORIGIN, &mut g.figures.0, &mut g.figures.1);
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
                    eye: eye.as_dvec3(),
                    look_yaw: 0.0,
                    pitch: down,
                    on_ground: true,
                    own: Some(&own),
                    horse_yaw: None,
                    ground: Some(&|low: glam::DVec3, high: glam::DVec3| {
                        crate::logic::physics::ground_under(&world.chunks, low.as_vec3(), high.as_vec3()).map(f64::from)
                    }),
                    clear: Some(&|low: glam::DVec3, high: glam::DVec3| {
                        crate::logic::physics::clear_of_solids(&world.chunks, low.as_vec3(), high.as_vec3())
                    }),
                    free_look: None,
                    fov_y: rig.fov.get().to_radians(),
                },
            );
        }
        let mut g = Geometry::default();
        body.build_into(ORIGIN, &world.light, &mut g.actor.0, &mut g.actor.1);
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
}

const fn work(name: &'static str, held: BlockId) -> Work {
    Work { name, held, speed: 0.0, extra: 0, jump: None, turn: 0.0, blow: None, act: None, draw: None, loosed: None, down: 25.0 }
}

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
/// block set down, a mouthful, and a bow carried, drawn and let go.
#[test]
#[ignore = "a tool: needs a GPU; photographs the eye's hands at work to GPU_REPRO_DIR"]
fn the_eye_s_hands_at_work() {
    use primitive_shared::protocol::Action;
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let textures = TextureManager::load(device, queue, assets(), 16).expect("textures load");
    let world = world(device, queue, &textures);
    let rig = Rig::new(device, queue, &textures, assets(), (960, 540), 4);
    let layers = textures.face_layers();
    let bow = primitive_shared::arms::BLOCK_BOW;
    let arrow = primitive_shared::arms::BLOCK_FLINT_ARROW;
    let walking = crate::logic::physics::DEFAULT_MOVE_SPEED;
    let running = walking * crate::logic::physics::SPRINT_MULTIPLIER;
    let works = [
        work("rest", BLOCK_STONE_AXE),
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
        Work { draw: Some(1.0), ..work("bow-drawn", bow) },
        Work { loosed: Some(2), ..work("bow-loosed", bow) },
        // The legs under a look down, where "срез ног" was seen: a run, the
        // top of a jump and a look swept round.
        Work { speed: running, down: 55.0, ..work("legs-run", BLOCK_STONE_AXE) },
        Work { speed: running, extra: 9, down: 55.0, ..work("legs-run-b", BLOCK_STONE_AXE) },
        Work { jump: Some(0.3), down: 55.0, ..work("legs-jump", BLOCK_STONE_AXE) },
        Work { turn: 4.0, speed: walking, down: 55.0, ..work("legs-turn", BLOCK_STONE_AXE) },
    ];
    let settle = (1.5 * FPS) as usize;
    let dt = 1.0 / FPS;
    for fov in [70.0f32, 110.0, 120.0] {
        rig.fov.set(fov);
        let mut taken = Vec::new();
        for w in &works {
            let pitch = -w.down.to_radians();
            let own = me(Posture::Standing, dressed(w.held), STAND, 0.0, false);
            let mut body = OwnBody::new();
            let mut hand = crate::logic::hand::Hand::new();
            let mut arms = crate::logic::arms::Arms::default();
            hand.nock(Some(arrow));
            let frames = settle + w.extra;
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
                look_yaw = -w.turn * before;
                eye = crate::logic::posture::Resting::Standing.eye(feet.as_dvec3()).as_vec3();
                body.step(
                    dt,
                    &Moment {
                        feet: feet.as_dvec3(),
                        eye: eye.as_dvec3(),
                        look_yaw,
                        pitch,
                        on_ground: grounded,
                        own: Some(&own),
                        horse_yaw: None,
                        ground: Some(&|low: glam::DVec3, high: glam::DVec3| {
                            crate::logic::physics::ground_under(&world.chunks, low.as_vec3(), high.as_vec3()).map(f64::from)
                        }),
                        clear: Some(&|low: glam::DVec3, high: glam::DVec3| {
                            crate::logic::physics::clear_of_solids(&world.chunks, low.as_vec3(), high.as_vec3())
                        }),
                        free_look: None,
                        fov_y: fov.to_radians(),
                    },
                );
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
                        arms.fly(dt, (0.0, 0.0), |_, _, _| Some(primitive_shared::types::BLOCK_AIR));
                    }
                    _ => {}
                }
            }
            if let Some(phase) = w.blow {
                hand.strike(Some(w.held));
                hand.freeze(phase);
            }
            let mut g = Geometry::default();
            body.build_into(ORIGIN, &world.light, &mut g.actor.0, &mut g.actor.1);
            body.build_shadow_into(ORIGIN, &mut g.figures.0, &mut g.figures.1);
            if w.loosed.is_some() {
                let mut entities = Entities::default();
                entities.set_own_arrows(&arms, 1);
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
            let models = models(device, &g);
            rig.frame(Look::After, Quality::Balanced, true, &world, &models, (eye, eye + look), 0.5);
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

/// An arrow let go from the eye along `look`, as `frame::arms` lets it go.
fn loose(arms: &mut crate::logic::arms::Arms, eye: Vec3, look: Vec3, fov: f32, bow: BlockId, arrow: BlockId) {
    let from = crate::logic::own_body::eye_arrow_tip(fov.to_radians()) + Vec3::Z * primitive_shared::archery::NOCK_AHEAD;
    arms.loosed(eye.as_dvec3(), look, bow, 1.0, arrow, from);
}
