//! **Riding, as the eye in the saddle sees it**, through the real renderer.
//!
//! ```text
//! GPU_REPRO_DIR=C:/Users/Admin/Documents/primitive-horse/after \
//!     cargo test -p primitive_client --lib riding_from_the_saddle -- --ignored --nocapture
//! ```
//!
//! "когда на лошади еду меня телепортирует. тело от первого лица на лошади
//! сломано, лошадь дрожит". The frame's own order, step for step: the reins
//! into `Horseback::predict`, the eye on the seat (`Resting::Astride`), the
//! body under it (`OwnBody::step`), the horse drawn where the prediction has
//! it (`Entities::set_ridden`) with its legs on snapshots a server twenty
//! times a second would send, two ticks behind -- and the frame drawn. A run
//! of consecutive gallop frames is drawn as well, and the horse's head
//! measured on the screen from each to the next: how far the horse moves
//! under an eye that is riding it.

use super::first_person_body_repro::{dressed, me};
use super::*;
use crate::logic::horseback::Horseback;
use crate::logic::own_body::{Moment, OwnBody};
use crate::logic::posture::Resting;
use primitive_shared::horse::{self, Fettle, Reins};
use primitive_shared::protocol::Posture;
use primitive_shared::types::BLOCK_STONE_AXE;
use glam::{DVec3, Vec2, Vec3};

const FPS: f32 = 60.0;
const HORSE: primitive_shared::protocol::EntityId = 40;

/// One ride: how it starts, what the reins say, where the eye looks.
struct Ride {
    name: &'static str,
    /// Blocks a second the horse is already going at, along +x.
    speed: f32,
    reins: Reins,
    pitch: f32,
    /// Seconds ridden before the picture.
    seconds: f32,
}

/// Everything one frame of the ride leaves for the renderer.
struct Frame {
    eye: Vec3,
    look: Vec3,
    geometry: Geometry,
    /// The horse's head and neck on the screen, in pixels from the middle.
    head: Option<Vec2>,
}

/// A ride stepped to its end, `keep` frames from the end kept.
fn ride(rig: &Rig, world: &World, textures: &TextureManager, r: &Ride, keep: usize) -> Vec<Frame> {
    let layers = textures.face_layers();
    // Down the open lane south of the furniture (`features`), the bend
    // coming round short of the wall.
    let feet = DVec3::new(-14.5, f64::from(GROUND), -4.5);
    let mut horseback = Horseback::new(HORSE, feet, 0.0, horse::GALLOP_SECONDS, Fettle::FRESH);
    horseback.body.vx = r.speed;
    let outfit = dressed(BLOCK_STONE_AXE);
    let mut body = OwnBody::new();
    let mut entities = Entities::default();
    entities.set_tick_rate(20.0);
    let start = std::time::Instant::now();
    let frames = (r.seconds * FPS) as usize;
    let mut history: Vec<horse::Mount> = Vec::new();
    let mut tick = 0u64;
    let mut out = Vec::new();
    for frame in 0..frames {
        let now = start + std::time::Duration::from_secs_f32(frame as f32 / FPS);
        let dt = 1.0 / FPS;
        horseback.predict(r.reins, &|x, y, z| world.chunks.block_at(x, y, z), dt);
        // The server's horse, every third frame, two ticks behind.
        if frame % 3 == 0 {
            history.push(horseback.body);
            let seen = history[history.len().saturating_sub(3)];
            tick += 1;
            let state = EntityState {
                id: HORSE,
                x: seen.x,
                y: seen.y + f64::from(Species::Horse.height() * 0.5),
                z: seen.z,
                kind: EntityKind::Animal {
                    species: Species::Horse,
                    yaw: seen.yaw,
                    hurt: 0.0,
                    attitude: primitive_shared::protocol::Attitude::Easy,
                    growth: u8::MAX,
                    tack: horse::TACK_SADDLE | horse::TACK_RIDDEN,
                    glance: 0,
                },
            };
            entities.apply_snapshot_at(tick, std::slice::from_ref(&state), now);
        }
        entities.tick_at(now, dt);
        // Drawn, as `frame::body` hands it over and the frame lowers the eye:
        // the climb not yet shown taken off both (`Horseback::view_lag`).
        let lag = DVec3::Y * f64::from(horseback.view_lag());
        entities.set_ridden(Some((HORSE, horseback.drawn_feet(), horseback.body.yaw)));
        let rider = horseback.rider_feet() - lag;
        let eye = Resting::Astride.eye(rider);
        let look_yaw = horseback.body.yaw;
        let own = me(Posture::Mounted, outfit, rider.as_vec3(), look_yaw, false);
        body.step(
            dt,
            &Moment {
                feet: rider,
                look_yaw,
                pitch: r.pitch,
                on_ground: horseback.body.on_ground,
                own: Some(&own),
                horse_yaw: Some(horseback.body.yaw),
                free_look: None,
                fov_y: rig.fov.get().to_radians(),
            },
        );
        if frame + keep < frames {
            continue;
        }
        let eye = eye.as_vec3();
        let look = Vec3::new(look_yaw.cos() * r.pitch.cos(), r.pitch.sin(), look_yaw.sin() * r.pitch.cos());
        let mut g = Geometry::default();
        entities.build_meshes_into(ORIGIN, &layers, &world.light, Some(textures), &mut g.entity.0, &mut g.entity.1, &mut g.item.0, &mut g.item.1);
        // The head and neck: whatever of the horse is ahead of the saddle by
        // more than half a block and over the rider's feet -- not the legs,
        // whose swing is the gait.
        let (fx, fz) = horseback.body.forward();
        let ahead = Vec3::new(fx, 0.0, fz);
        let saddle = rider.as_vec3();
        let near: Vec<Vec3> = g
            .entity
            .0
            .iter()
            .map(|v| Vec3::from(v.position) + ORIGIN)
            .filter(|p| (*p - saddle).dot(ahead) > 0.5 && p.y > saddle.y && (*p - saddle).length() < 3.0)
            .collect();
        let head = (!near.is_empty()).then(|| {
            let middle = near.iter().copied().sum::<Vec3>() / near.len() as f32;
            let clip = rig.view_proj((eye, eye + look)) * middle.extend(1.0);
            Vec2::new(clip.x / clip.w * rig.width as f32 * 0.5, clip.y / clip.w * rig.height as f32 * 0.5)
        });
        body.build_into(ORIGIN, &world.light, &mut g.actor.0, &mut g.actor.1);
        body.build_shadow_into(ORIGIN, &mut g.figures.0, &mut g.figures.1);
        body.build_held_into(ORIGIN, &layers, &world.light, Some(textures), &mut g.entity.0, &mut g.entity.1, &mut g.item.0, &mut g.item.1);
        // One pair of arms, as `frame::scene` draws it (`OwnBody::screen_hands`).
        let screen = body.screen_hands();
        let hand = crate::logic::hand::Hand::new();
        hand.set_body_holds(true);
        hand.build_into(
            !body.figure_arms(),
            Some(outfit.holding),
            &layers,
            Some(textures),
            crate::logic::entities::sampled_light(eye.as_dvec3(), &world.light),
            None,
            &mut g.hand.0,
            &mut g.hand.1,
        );
        let to_world = glam::Mat4::look_to_rh(eye - ORIGIN, look, Vec3::Y).inverse();
        let mut hands = crate::logic::own_body::FirstPersonHands::default();
        if screen {
            body.build_hands_into(
                ORIGIN,
                &world.light,
                to_world,
                rig.fov.get().to_radians(),
                hand.body_motion(Some(outfit.holding)),
                Some(outfit.holding),
                &layers,
                Some(textures),
                &mut hands,
            );
        }
        g.arms = hands.arms;
        g.held = hands.held;
        g.held_items = hands.items;
        out.push(Frame { eye, look, geometry: g, head });
    }
    out
}

#[test]
#[ignore = "a tool: needs a GPU; photographs riding from the saddle to GPU_REPRO_DIR"]
fn riding_from_the_saddle() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let textures = TextureManager::load(device, queue, assets(), 16).expect("textures load");
    let world = world(device, queue, &textures);
    let rig = Rig::new(device, queue, &textures, assets(), (960, 540), 4);
    rig.fov.set(std::env::var("FIRST_PERSON_FOV").ok().and_then(|v| v.parse().ok()).unwrap_or(90.0));
    let slack = Reins::SLACK;
    let walk = Horseback::reins_from_keys(1.0, 0.0, false, true, false);
    let gallop = Horseback::reins_from_keys(1.0, 0.0, true, false, false);
    let gallop_round = Horseback::reins_from_keys(1.0, 1.0, true, false, false);
    let rides = [
        Ride { name: "standing-level", speed: 0.0, reins: slack, pitch: -0.1, seconds: 1.0 },
        Ride { name: "standing-down-45", speed: 0.0, reins: slack, pitch: -45f32.to_radians(), seconds: 1.0 },
        Ride { name: "standing-down-80", speed: 0.0, reins: slack, pitch: -80f32.to_radians(), seconds: 1.0 },
        Ride { name: "walking-level", speed: horse::WALK, reins: walk, pitch: -0.1, seconds: 1.2 },
        Ride { name: "galloping-level", speed: horse::GALLOP, reins: gallop, pitch: -0.1, seconds: 1.2 },
        Ride { name: "galloping-turning", speed: horse::GALLOP, reins: gallop_round, pitch: -0.1, seconds: 1.2 },
        Ride { name: "galloping-down-60", speed: horse::GALLOP, reins: gallop, pitch: -60f32.to_radians(), seconds: 1.2 },
    ];
    let mut taken = Vec::new();
    for r in &rides {
        let frames = ride(&rig, &world, &textures, r, 1);
        let f = &frames[0];
        let models = models(device, &f.geometry);
        rig.frame(Look::After, Quality::Balanced, true, &world, &models, (f.eye, f.eye + f.look), 0.5);
        let picture = rig.read();
        let path = format!("{out}/{}.png", r.name);
        picture.save(&path).expect("write png");
        println!("{path}");
        taken.push(picture);
    }
    let all: Vec<&image::RgbaImage> = taken.iter().collect();
    sheet(&all).save(format!("{out}/sheet.png")).expect("write sheet");

    // Consecutive frames of a gallop and of a gallop round a bend: where the
    // horse's head is on the screen from one to the next.
    for (name, reins) in [("gallop", gallop), ("bend", gallop_round)] {
        let r = Ride { name, speed: horse::GALLOP, reins, pitch: -0.1, seconds: 1.4 };
        let frames = ride(&rig, &world, &textures, &r, 60);
        let heads: Vec<Vec2> = frames.iter().filter_map(|f| f.head).collect();
        let steps: Vec<f32> = heads.windows(2).map(|w| (w[1] - w[0]).length()).collect();
        let jerks: Vec<f32> = heads.windows(3).map(|w| (w[2] - 2.0 * w[1] + w[0]).length()).collect();
        let most = steps.iter().copied().fold(0.0f32, f32::max);
        let rms = (jerks.iter().map(|j| j * j).sum::<f32>() / jerks.len().max(1) as f32).sqrt();
        let spread_y = heads.iter().map(|h| h.y).fold(f32::MIN, f32::max) - heads.iter().map(|h| h.y).fold(f32::MAX, f32::min);
        println!("[head on screen] {name}: most a frame {most:.2} px, jerk rms {rms:.2} px, up and down over a second {spread_y:.2} px (960x540)");
        let ys: Vec<String> = heads.iter().map(|h| format!("{:.1}", h.y)).collect();
        println!("[head y] {name}: {}", ys.join(" "));
        std::fs::write(format!("{out}/{name}-head.txt"), ys.join("\n")).expect("write heads");
        // Six frames in a row, for the eye.
        let mut strip = Vec::new();
        for f in frames.iter().rev().take(6).rev() {
            let models = models(device, &f.geometry);
            rig.frame(Look::After, Quality::Balanced, true, &world, &models, (f.eye, f.eye + f.look), 0.5);
            strip.push(rig.read());
        }
        let all: Vec<&image::RgbaImage> = strip.iter().collect();
        sheet(&all).save(format!("{out}/{name}-frames.png")).expect("write strip");
    }
}
