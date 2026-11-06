//! **The spear, photographed everywhere it is drawn**: in the eye's fist
//! looking ahead, half way down and at the feet; in somebody else's fist from
//! the front and the side, standing and walking; through a thrust and a
//! throw, frame by frame, from the eye and from beside; in the air; standing
//! in a trunk and in the turf; and lying on the grass.
//!
//! ```text
//! GPU_REPRO_DIR=C:/abs/shots/spear SPEAR_TAG=before \
//!     cargo test -p primitive_client --lib the_spear_held_thrown_and_stuck -- --ignored --nocapture
//! ```
//!
//! Written for "сделай копью нормальную модель и проверь анимацию. пусть не
//! будет размером с ... и метается далеко": the spear was a block long in the
//! hand and half a block on the ground, and a throw of it was drawn as a
//! thrust. `SPEAR_TAG` names the run (`{tag}-{name}.png`), so a before built
//! from one tree and an after from another sit side by side in one folder.
//! Nothing here opens a window: every picture is the offscreen rig's.

use super::*;

/// The scene: the grass of `world_with`, a trunk four logs high to throw at,
/// and the eye's ground (`STAND`) clear in front of it.
fn spear_world() -> Vec<(usize, usize, usize, BlockId)> {
    (4..8).map(|y| (14, y, 9, primitive_shared::types::BLOCK_LOG)).collect()
}

#[test]
#[ignore = "a tool: needs a GPU; photographs the spear held, thrown, flying, stuck and lying to GPU_REPRO_DIR"]
fn the_spear_held_thrown_and_stuck() {
    use primitive_shared::protocol::{Action, Gesture, PlayerState};
    use primitive_shared::types::{BLOCK_BONE_SPEAR, BLOCK_BRONZE_SPEAR, BLOCK_COPPER_SPEAR, BLOCK_FLINT_SPEAR, BLOCK_IRON_SPEAR};
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    let tag = std::env::var("SPEAR_TAG").unwrap_or_else(|_| "after".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let textures = TextureManager::load(device, queue, assets(), 16).expect("textures load");
    let world = world_with(device, queue, &textures, &spear_world());
    let rig = Rig::new(device, queue, &textures, assets(), (960, 540), 4);
    let layers = textures.face_layers();
    let spear = BLOCK_FLINT_SPEAR;
    let save = |picture: &image::RgbaImage, name: &str| {
        let path = format!("{out}/{tag}-{name}.png");
        picture.save(&path).expect("write png");
        println!("{path}");
    };

    // ---- in the eye's fist ----
    for (name, down) in [("fp-ahead", 0.0), ("fp-down-45", 45.0), ("fp-down-90", 89.0)] {
        let s = Mod { held: spear, fov: 95.0, ..modded(name, down) };
        save(&shoot_for_the_mod(&s, device, &rig, &world, &textures), name);
    }
    // ...from beside, the eye marked: where the haft goes past the body.
    for (name, down) in [("fp-side-ahead", 0.0), ("fp-side-down-90", 89.0)] {
        let s = Mod { held: spear, fov: 95.0, side: true, ..modded(name, down) };
        save(&shoot_for_the_mod(&s, device, &rig, &world, &textures), name);
    }
    // ...walking with it, and a thrust frozen at three moments.
    let walking = crate::logic::physics::DEFAULT_MOVE_SPEED;
    for (i, stop) in [60usize, 70, 80].into_iter().enumerate() {
        let s = Mod { held: spear, fov: 95.0, speed: walking, stop: Some(stop), ..modded("fp-walk", 0.0) };
        save(&shoot_for_the_mod(&s, device, &rig, &world, &textures), &format!("fp-walk-{i}"));
    }
    for (i, phase) in [0.15f32, 0.35, 0.55, 0.8].into_iter().enumerate() {
        let s = Mod { held: spear, fov: 95.0, blow: Some(phase), ..modded("fp-thrust", 0.0) };
        save(&shoot_for_the_mod(&s, device, &rig, &world, &textures), &format!("fp-thrust-{i}"));
    }

    // ---- a throw, from the eye: a second's wind-up and the release ----
    {
        let fov = 95.0;
        rig.fov.set(fov);
        let pitch = 12.0f32.to_radians();
        let look = Vec3::new(pitch.cos(), pitch.sin(), 0.0);
        let mut body = OwnBody::new();
        let mut hand = crate::logic::hand::Hand::new();
        let mut arms = crate::logic::arms::Arms::default();
        let dt = 1.0 / FPS;
        let wound = (1.2 * FPS) as usize;
        let release = wound + 1;
        let shots = [10usize, 40, wound, release + 2, release + 6, release + 14, release + 40];
        let mut row = 0;
        for frame in 0..=*shots.last().expect("a frame") {
            let held = if frame > release + 1 { primitive_shared::types::BLOCK_AIR } else { spear };
            let own = me(Posture::Standing, dressed(held), STAND, 0.0, false);
            let eye = step_for_the_mod(&mut body, STAND, Resting::Standing.eye(STAND.as_dvec3()).as_vec3(), 0.0, pitch, &own, false, None, fov);
            spear_throw_frame(&mut hand, &mut arms, frame, wound, release, eye, look, spear);
            hand.update(dt, false, 0.0, true, Some(held));
            arms.fly(dt, (0.0, 0.0), |x, y, z| world.chunks.block_at(x, y, z));
            body.step_hands(dt, Some(held), Some(&textures));
            let mut scratch = Geometry::default();
            body.build_held_into(ORIGIN, &layers, &world.light, Some(&textures), &mut scratch.entity.0, &mut scratch.entity.1, &mut scratch.item.0, &mut scratch.item.1);
            if !shots.contains(&frame) {
                continue;
            }
            let to_world = glam::Mat4::look_to_rh(eye - ORIGIN, look, Vec3::Y).inverse();
            let mut g = Geometry::default();
            draw_for_the_mod(&body, &hand, &world, &textures, eye, to_world, fov, held, &mut g);
            let mut entities = Entities::default();
            entities.set_own_arrows(&arms, 1);
            entities.build_meshes_as(ORIGIN, &layers, &world.light, Some(&textures), true, &mut g.entity.0, &mut g.entity.1, &mut g.item.0, &mut g.item.1);
            let models = models(device, &g);
            rig.frame(Look::After, Quality::Balanced, true, &world, &models, (eye, eye + look), 0.5);
            save(&rig.read(), &format!("fp-throw-{row}"));
            row += 1;
        }
    }

    // ---- somebody else holding it ----
    let figure = |feet: Vec3, holding: BlockId, plan: &[(f32, Option<Action>, bool)], speed: f32| {
        let mut outfit = dressed(holding);
        outfit.worn[primitive_shared::equipment::Slot::Back.index()] = primitive_shared::types::BLOCK_AIR;
        let mut state = PlayerState { id: 7, ..me(Posture::Standing, outfit, feet, 0.0, false) };
        state.gesture = Gesture::default();
        let mut players = RemotePlayers::default();
        players.set_tick_rate(20.0);
        let mut tick = 1;
        players.apply_snapshot(tick, &[state], None);
        // Each step of the plan: so many seconds at twenty snapshots a
        // second, a one-off at its start and the wind-up flag throughout.
        for &(seconds, action, digging) in plan {
            if let Some(action) = action {
                state.gesture.made(action);
            }
            state.gesture.digging = digging;
            let ticks = (seconds * 20.0).round().max(1.0) as usize;
            for _ in 0..ticks {
                tick += 1;
                state.x += f64::from(speed / 20.0);
                players.apply_snapshot(tick, &[state], None);
                for _ in 0..6 {
                    players.tick(1.0 / 120.0);
                }
            }
        }
        players
    };
    let shoot = |players: &RemotePlayers, entities: &Entities, name: &str, eye: Vec3, at: Vec3| {
        rig.fov.set(70.0);
        let mut g = Geometry::default();
        entities.build_meshes_as(ORIGIN, &layers, &world.light, Some(&textures), true, &mut g.entity.0, &mut g.entity.1, &mut g.item.0, &mut g.item.1);
        crate::net::remote_players::build_held_items_into(players, ORIGIN, &layers, &world.light, Some(&textures), &mut g.entity.0, &mut g.entity.1, &mut g.item.0, &mut g.item.1);
        crate::net::remote_players::build_actor_mesh_into(players, None, ORIGIN, &world.light, &mut g.actor.0, &mut g.actor.1);
        let models = models(device, &g);
        rig.frame(Look::After, Quality::Balanced, true, &world, &models, (eye, at), 0.4);
        save(&rig.read(), name);
    };
    let nobody = Entities::default();
    let feet = Vec3::new(8.5, GROUND, 6.5);
    let chest = feet + Vec3::new(0.0, 1.0, 0.0);
    let resting = figure(feet, spear, &[(0.5, None, false)], 0.0);
    shoot(&resting, &nobody, "tp-front", chest + Vec3::new(3.2, 0.3, 0.6), chest);
    shoot(&resting, &nobody, "tp-side", chest + Vec3::new(0.3, 0.2, 3.4), chest);
    shoot(&resting, &nobody, "tp-behind", chest + Vec3::new(-2.8, 0.8, -1.0), chest);
    // Walking past, from the side, at three moments of the stride.
    for (i, seconds) in [0.6f32, 0.75, 0.9].into_iter().enumerate() {
        let walker = figure(feet - Vec3::X * (walking * seconds), spear, &[(seconds, None, false)], walking);
        shoot(&walker, &nobody, &format!("tp-walk-{i}"), chest + Vec3::new(0.3, 0.2, 3.6), chest);
    }
    // A thrust, at the strike.
    let thrusting = figure(feet, spear, &[(0.3, None, false), (0.42, Some(Action::Strike), false)], 0.0);
    shoot(&thrusting, &nobody, "tp-thrust", chest + Vec3::new(0.3, 0.2, 3.4), chest + Vec3::new(0.4, 0.0, 0.0));
    // A throw: a second wound back, then the release and on through it.
    for (i, (wound, after)) in [(0.3f32, None), (1.0, None), (1.0, Some(0.08f32)), (1.0, Some(0.2)), (1.0, Some(0.4))].into_iter().enumerate() {
        let mut plan = vec![(0.2, None, false), (wound, None, true)];
        if let Some(after) = after {
            plan.push((after, Some(throw_action()), false));
        }
        let held = if after.is_some() { primitive_shared::types::BLOCK_AIR } else { spear };
        let thrower = figure(feet, held, &plan, 0.0);
        shoot(&thrower, &nobody, &format!("tp-throw-{i}"), chest + Vec3::new(0.3, 0.3, 3.6), chest + Vec3::new(0.3, 0.1, 0.0));
    }

    // ---- in the air, standing in a trunk and in the turf, lying ----
    let arrow = |id: u64, at: Vec3, velocity: [f32; 3], stuck: bool, block: BlockId| EntityState {
        id,
        x: f64::from(at.x),
        y: f64::from(at.y),
        z: f64::from(at.z),
        kind: EntityKind::Arrow { block, velocity, stuck, shooter: 2, lodged: None },
    };
    let settle = |states: &[EntityState]| {
        let mut entities = Entities::default();
        entities.set_tick_rate(20.0);
        for tick in 1..=60 {
            entities.apply_snapshot(tick, states);
            entities.tick(1.0 / 20.0);
        }
        // A drop lies down over a quarter of a second after the snapshot
        // that stopped it (`entities::tipped_over`), on the entities' own
        // clock, which is the wall's (`Entities::tick`): waited, and ticked.
        std::thread::sleep(std::time::Duration::from_millis(350));
        entities.tick(1.0 / 20.0);
        entities
    };
    let flying = settle(&[
        arrow(61, Vec3::new(9.0, GROUND + 2.4, 9.5), [20.0, 8.0, 0.0], false, BLOCK_FLINT_SPEAR),
        arrow(62, Vec3::new(11.5, GROUND + 2.0, 11.0), [18.0, -12.0, 0.0], false, BLOCK_IRON_SPEAR),
    ]);
    shoot(&RemotePlayers::default(), &flying, "flying", Vec3::new(10.0, GROUND + 2.0, 15.0), Vec3::new(10.0, GROUND + 2.0, 9.5));
    // Into the trunk's west face level, and into the turf at the angle a
    // throw of thirty blocks comes down at.
    let stuck = settle(&[
        arrow(71, Vec3::new(14.0 + 0.12, GROUND + 1.6, 9.5), [21.0, -2.0, 0.0], true, BLOCK_FLINT_SPEAR),
        arrow(72, Vec3::new(11.5, GROUND - 0.12, 7.5), [15.0, -15.0, 0.0], true, BLOCK_COPPER_SPEAR),
        arrow(73, Vec3::new(11.5, GROUND - 0.12, 11.5), [15.0, -15.0, 2.0], true, BLOCK_BONE_SPEAR),
    ]);
    shoot(&RemotePlayers::default(), &stuck, "stuck-side", Vec3::new(10.5, GROUND + 1.4, 16.0), Vec3::new(12.0, GROUND + 0.9, 9.5));
    shoot(&RemotePlayers::default(), &stuck, "stuck-behind", Vec3::new(6.0, GROUND + 2.0, 8.0), Vec3::new(12.5, GROUND + 0.8, 9.5));
    let lying: Vec<EntityState> = [BLOCK_FLINT_SPEAR, BLOCK_BONE_SPEAR, BLOCK_COPPER_SPEAR, BLOCK_BRONZE_SPEAR, BLOCK_IRON_SPEAR]
        .into_iter()
        .enumerate()
        .map(|(i, block)| EntityState {
            id: 80 + i as u64,
            x: 9.5 + i as f64 * 0.9,
            y: f64::from(GROUND + 0.15),
            z: 9.5,
            kind: EntityKind::Item { block, count: 1 },
        })
        .collect();
    let lying = settle(&lying);
    shoot(&RemotePlayers::default(), &lying, "lying", Vec3::new(11.3, GROUND + 2.6, 13.0), Vec3::new(11.3, GROUND, 9.5));
    // ...and beside a figure, for its size.
    shoot(&resting, &lying, "lying-beside-a-body", Vec3::new(10.5, GROUND + 2.0, 1.0), Vec3::new(10.0, GROUND + 0.5, 8.0));

    // ---- closer: the five heads, the wind-up from three sides, the stands ----
    shoot(&RemotePlayers::default(), &lying, "heads", Vec3::new(11.3, GROUND + 1.1, 11.2), Vec3::new(11.3, GROUND, 9.4));
    let poised = figure(feet, spear, &[(0.2, None, false), (1.0, None, true)], 0.0);
    shoot(&poised, &nobody, "tp-poise-front", chest + Vec3::new(2.6, 0.5, 1.2), chest + Vec3::Y * 0.4);
    shoot(&poised, &nobody, "tp-poise-behind", chest + Vec3::new(-2.4, 0.9, 1.4), chest + Vec3::Y * 0.4);
    shoot(&poised, &nobody, "tp-poise-above", chest + Vec3::new(0.6, 2.6, 0.9), chest + Vec3::Y * 0.4);
    shoot(&resting, &nobody, "tp-rest-front-close", chest + Vec3::new(2.2, 0.4, 0.3), chest + Vec3::Y * 0.2);
    shoot(&RemotePlayers::default(), &stuck, "stuck-close", Vec3::new(12.6, GROUND + 1.3, 12.5), Vec3::new(12.6, GROUND + 0.7, 9.0));
}

/// **What the frame does with a throw on `frame`**: the drop key held from
/// the start to `wound`, let go at `release` (`frame::arms`): the flight put
/// in the air from the hand and the arm sent after it.
#[allow(clippy::too_many_arguments)]
fn spear_throw_frame(
    hand: &mut crate::logic::hand::Hand,
    arms: &mut crate::logic::arms::Arms,
    frame: usize,
    _wound: usize,
    release: usize,
    eye: Vec3,
    look: Vec3,
    spear: BlockId,
) {
    let charge = (frame < release).then(|| primitive_shared::throwing::charge(frame as f32 / FPS));
    hand.wind_throw(charge, 1.0 / FPS);
    if frame == release {
        arms.thrown(eye.as_dvec3(), look, spear, 1.0, 100.0, crate::logic::hand::spear_let_go_from());
        hand.hurl();
    }
}

/// The one-off a watcher is sent for a throw.
fn throw_action() -> primitive_shared::protocol::Action {
    primitive_shared::protocol::Action::Throw
}

/// **The eye's spear through a wind-up, as numbers, frame by frame**: the
/// real spear model in the real fist (`OwnBody::build_hands_into` with the
/// atlas's models), its long axis and its middle in the eye's own space, for
/// a throw held a second and a thrust, at sixty frames a second and at a
/// frame rate that alternates a sixtieth and a thirtieth.
///
/// ```text
/// GPU_REPRO_DIR=C:/abs/shots/spear SPEAR_TAG=before \
///     cargo test -p primitive_client --lib the_spear_wound_up_frame_by_frame -- --ignored --nocapture
/// ```
///
/// Written for "при замахе копья оно немного дёргается": one line a frame
/// into `{tag}-windup.csv` -- the run, the time, the frame's length, how far
/// the point is pitched up off the look and turned off it in degrees, and the
/// middle of the spear -- which is what the before-and-after plot is drawn
/// from. A GPU only for the atlas: nothing is drawn.
#[test]
#[ignore = "a tool: needs a GPU for the atlas's models; writes the spear's wind-up frame by frame to GPU_REPRO_DIR"]
fn the_spear_wound_up_frame_by_frame() {
    use primitive_shared::types::BLOCK_FLINT_SPEAR;
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    let tag = std::env::var("SPEAR_TAG").unwrap_or_else(|_| "after".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let textures = TextureManager::load(device, queue, assets(), 16).expect("textures load");
    let world = world_with(device, queue, &textures, &spear_world());
    let layers = textures.face_layers();
    let spear = BLOCK_FLINT_SPEAR;
    let fov = 95.0f32;
    let mut csv = String::from("run,t,dt,pitch_deg,yaw_deg,mid_x,mid_y,mid_z\n");
    let even: Vec<f32> = vec![1.0 / 60.0; 110];
    let uneven: Vec<f32> = (0..110).map(|i| if i % 2 == 0 { 1.0 / 60.0 } else { 1.0 / 30.0 }).collect();
    for (rate, dts) in [("even", &even), ("uneven", &uneven)] {
        for what in ["throw", "thrust"] {
            let run = format!("{what}-{rate}");
            let mut body = OwnBody::new();
            let mut hand = crate::logic::hand::Hand::new();
            let own = me(Posture::Standing, dressed(spear), STAND, 0.0, false);
            let eye = Resting::Standing.eye(STAND.as_dvec3()).as_vec3();
            let look = Vec3::X;
            let to_view = glam::Mat4::look_to_rh(eye - ORIGIN, look, Vec3::Y);
            let (mut t, mut held) = (0.0f32, 0.0f32);
            for (frame, &dt) in dts.iter().enumerate() {
                t += dt;
                // The hold from the sixth frame, as `frame::arms` winds it;
                // the thrust a click on the sixth.
                if what == "throw" {
                    let charge = (frame >= 5).then(|| {
                        held += dt;
                        primitive_shared::throwing::charge(held)
                    });
                    hand.wind_throw(charge, dt);
                } else if frame == 5 {
                    hand.strike(Some(spear));
                }
                hand.update(dt, false, 0.0, true, Some(spear));
                body.step(
                    dt,
                    &Moment {
                        feet: STAND.as_dvec3(),
                        look_yaw: 0.0,
                        pitch: 0.0,
                        on_ground: true,
                        own: Some(&own),
                        horse_yaw: None,
                        oars_yaw: None,
                        free_look: None,
                        fov_y: fov.to_radians(),
                    },
                );
                body.step_hands(dt, Some(spear), Some(&textures));
                let mut hands = crate::logic::own_body::FirstPersonHands::default();
                body.build_hands_into(ORIGIN, &world.light, to_view.inverse(), fov.to_radians(), hand.body_motion(Some(spear)), Some(spear), &layers, Some(&textures), &mut hands);
                let points: Vec<Vec3> = hands.items.0.iter().map(|v| to_view.transform_point3(Vec3::from(v.position))).collect();
                if points.is_empty() {
                    continue;
                }
                let mid = points.iter().copied().sum::<Vec3>() / points.len() as f32;
                // The long axis: the corner farthest from the middle, and the
                // one farthest from that -- a spear is a line.
                let far = |from: Vec3| points.iter().copied().max_by(|a, b| (*a - from).length_squared().total_cmp(&(*b - from).length_squared())).unwrap_or(from);
                let (a, b) = (far(mid), far(far(mid)));
                // Point first: the end further along the look (-z in view).
                let axis = if a.z < b.z { a - b } else { b - a }.normalize_or_zero();
                let pitch = axis.y.asin().to_degrees();
                let yaw = axis.x.atan2(-axis.z).to_degrees();
                csv += &format!("{run},{t:.4},{dt:.4},{pitch:.3},{yaw:.3},{:.4},{:.4},{:.4}\n", mid.x, mid.y, mid.z);
            }
        }
    }
    let path = format!("{out}/{tag}-windup.csv");
    std::fs::write(&path, csv).expect("write csv");
    println!("{path}");
}
