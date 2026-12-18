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
//!
//! **...and as the roadside sees it**: `riding_seen_from_the_saddle_and_the_roadside`
//! ("проблема с лошадью. крутить головой можно на 360, анимации странные").
//! From the saddle, the look turned off the horse's way by what the mouse
//! asks and held as the frame holds it (`Horseback::carry_look`), at a stand
//! and a gallop, with a blow and a drawn bow; from five blocks off the
//! horse's flank, somebody else riding it -- the horse sent as the server
//! sends it, the rider's line beside it with a look of their own, and both
//! put through what the frame puts them through (`RemotePlayers::mount`) --
//! standing, at each gait, round a bend, pulling up, looking about, striking
//! and shooting. The water is not here: this rig draws no water pass, so a
//! ford is a ditch; `scenario::horse_tests` photographs it through the game's
//! own renderer.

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
    /// How far round from the horse's way the rider turns to look, in
    /// radians, positive toward +z off a horse facing +x -- what the mouse asked for, before anything
    /// holds it (`Horseback::carry_look`).
    look: f32,
    /// What the hands are doing.
    act: Act,
    /// Frames a second.
    hz: f32,
    /// **The horse drawn on the moving geometry's clock**
    /// (`dynamic_rebuild_due`), as a horse under the eye was before
    /// `view_is_carried` -- rather than on every frame.
    on_clock: bool,
}

/// What the rider's hands are doing in a shot.
#[derive(Clone, Copy, PartialEq)]
enum Act {
    Rest,
    /// A blow with the axe, this far through.
    Strike(f32),
    /// A bow at full draw.
    Draw,
}

/// A ride with nothing more to it than its reins and its look.
fn plain(name: &'static str, speed: f32, reins: Reins, pitch: f32, seconds: f32) -> Ride {
    Ride { name, speed, reins, pitch, seconds, look: 0.0, act: Act::Rest, hz: FPS, on_clock: false }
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
    let feet = LANE;
    let mut horseback = Horseback::new(HORSE, feet, 0.0, horse::GALLOP_SECONDS, Fettle::FRESH);
    horseback.body.vx = r.speed;
    let outfit = dressed(if r.act == Act::Draw { primitive_shared::arms::BLOCK_BOW } else { BLOCK_STONE_AXE });
    let mut body = OwnBody::new();
    // The camera, as the frame carries it: turned with the horse, then held.
    let mut camera_yaw = r.look;
    let mut entities = Entities::default();
    entities.set_tick_rate(20.0);
    let start = std::time::Instant::now();
    let frames = (r.seconds * r.hz) as usize;
    let mut history: Vec<horse::Mount> = Vec::new();
    let mut tick = 0u64;
    let mut out = Vec::new();
    // The frames a server's tick is, and the mesh the moving geometry last
    // drew the horse into, with when.
    let per_tick = (r.hz / 20.0).round().max(1.0) as usize;
    let mut built: Option<std::time::Instant> = None;
    let mut drawn: Option<(Vec<crate::engine::mesh::Vertex>, Vec<u32>)> = None;
    for frame in 0..frames {
        let now = start + std::time::Duration::from_secs_f32(frame as f32 / r.hz);
        let dt = 1.0 / r.hz;
        let yaw_before = horseback.body.yaw;
        horseback.predict(r.reins, &|x, y, z| world.chunks.block_at(x, y, z), dt);
        horseback.carry_look(yaw_before, &mut camera_yaw);
        // The server's horse, every tick, two ticks behind.
        if frame % per_tick == 0 {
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
                    tack: horse::TACK_SADDLE | horse::TACK_RIDDEN | horse::TACK_HALTER,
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
        let look_yaw = camera_yaw;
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
                oars_yaw: None,
                free_look: None,
                fov_y: rig.fov.get().to_radians(),
            },
        );
        let due = !r.on_clock || crate::dynamic_rebuild_due(false, crate::view_is_carried(false, false), built, now);
        if due {
            built = Some(now);
        }
        if frame + keep + 2 < frames {
            continue;
        }
        let mut g = Geometry::default();
        if due || drawn.is_none() {
            entities.build_meshes_into(ORIGIN, &layers, &world.light, Some(textures), &mut g.entity.0, &mut g.entity.1, &mut g.item.0, &mut g.item.1);
            drawn = Some(g.entity.clone());
        }
        if frame + keep < frames {
            continue;
        }
        g.entity = drawn.clone().expect("drawn on a frame before");
        let eye = eye.as_vec3();
        let look = Vec3::new(look_yaw.cos() * r.pitch.cos(), r.pitch.sin(), look_yaw.sin() * r.pitch.cos());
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
        body.build_arms_into(ORIGIN, &world.light, &mut g.actor.0, &mut g.actor.1);
        body.build_shadow_into(ORIGIN, &mut g.figures.0, &mut g.figures.1);
        g.own_figure = true;
        body.build_held_into(ORIGIN, &layers, &world.light, Some(textures), &mut g.entity.0, &mut g.entity.1, &mut g.item.0, &mut g.item.1);
        // One pair of arms, as `frame::scene` draws it (`OwnBody::screen_hands`).
        let screen = body.screen_hands();
        let mut hand = crate::logic::hand::Hand::new();
        match r.act {
            Act::Rest => {}
            Act::Strike(phase) => hand.freeze(phase),
            Act::Draw => {
                hand.nock(Some(primitive_shared::arms::BLOCK_FLINT_ARROW));
                for _ in 0..30 {
                    hand.set_arms(Some(1.0), None, 1.0 / FPS);
                }
            }
        }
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
        plain("standing-level", 0.0, slack, -0.1, 1.0),
        plain("standing-down-45", 0.0, slack, -45f32.to_radians(), 1.0),
        plain("standing-down-80", 0.0, slack, -80f32.to_radians(), 1.0),
        plain("walking-level", horse::WALK, walk, -0.1, 1.2),
        plain("galloping-level", horse::GALLOP, gallop, -0.1, 1.2),
        plain("galloping-turning", horse::GALLOP, gallop_round, -0.1, 1.2),
        plain("galloping-down-60", horse::GALLOP, gallop, -60f32.to_radians(), 1.2),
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
        let r = plain(name, horse::GALLOP, reins, -0.1, 1.4);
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

/// One frame of somebody else's ride, from the roadside.
struct Watched {
    geometry: Geometry,
    eye: Vec3,
    at: Vec3,
}

/// **Somebody else on a horse, as this client draws them**: the horse
/// stepped by `horse::step` and sent as the server sends it, twenty times a
/// second, the rider's line sent beside it on the saddle with their own look
/// (`r.look` off the horse's way) -- and both put through what the frame
/// puts them through (`RemotePlayers::tick`, `Entities::tick_at`,
/// `RemotePlayers::mount`), seen from `side` blocks off the horse's right.
fn watched(world: &World, textures: &TextureManager, r: &Ride, keep: usize, side: f32) -> Vec<Watched> {
    let layers = textures.face_layers();
    let mut horseback = Horseback::new(HORSE, LANE, 0.0, horse::GALLOP_SECONDS, Fettle::FRESH);
    horseback.body.vx = r.speed;
    let outfit = dressed(if r.act == Act::Draw { primitive_shared::arms::BLOCK_BOW } else { BLOCK_STONE_AXE });
    let mut entities = Entities::default();
    entities.set_tick_rate(20.0);
    let mut players = crate::net::remote_players::RemotePlayers::default();
    players.set_tick_rate(20.0);
    let start = std::time::Instant::now();
    let frames = (r.seconds * FPS) as usize;
    let mut rider = me(Posture::Mounted, outfit, Vec3::ZERO, 0.0, false);
    rider.id = 2;
    if r.act == Act::Draw {
        rider.arms = primitive_shared::protocol::Arms { guard: false, shield_index: 0, draw: 1.0 }.to_wire();
    }
    let strike_at = frames.saturating_sub((0.2 * FPS) as usize);
    let mut tick = 0u64;
    let mut out = Vec::new();
    for frame in 0..frames {
        let now = start + std::time::Duration::from_secs_f32(frame as f32 / FPS);
        let dt = 1.0 / FPS;
        horseback.predict(r.reins, &|x, y, z| world.chunks.block_at(x, y, z), dt);
        if matches!(r.act, Act::Strike(_)) && frame / 3 == strike_at / 3 && frame % 3 == 0 {
            rider.gesture.made(primitive_shared::protocol::Action::Strike);
        }
        if frame % 3 == 0 {
            let seen = horseback.body;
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
                    tack: horse::TACK_SADDLE | horse::TACK_RIDDEN | horse::TACK_HALTER,
                    glance: 0,
                },
            };
            entities.apply_snapshot_at(tick, std::slice::from_ref(&state), now);
            let saddle = seen.saddle();
            rider.x = saddle[0];
            rider.y = saddle[1];
            rider.z = saddle[2];
            rider.yaw = seen.yaw + r.look;
            rider.pitch = r.pitch;
            players.apply_snapshot(tick, std::slice::from_ref(&rider), None);
        }
        players.tick(dt);
        entities.tick_at(now, dt);
        let horses = entities.ridden_horses(now);
        players.mount(&horses);
        if frame + keep < frames {
            continue;
        }
        let Some(&crate::logic::entities::Saddled { feet, yaw, .. }) = horses.first() else {
            continue;
        };
        let mut g = Geometry::default();
        entities.build_meshes_into(ORIGIN, &layers, &world.light, Some(textures), &mut g.entity.0, &mut g.entity.1, &mut g.item.0, &mut g.item.1);
        crate::net::remote_players::build_actor_mesh_into(&players, None, ORIGIN, &world.light, &mut g.actor.0, &mut g.actor.1);
        crate::net::remote_players::build_actor_mesh_into(&players, None, ORIGIN, &world.light, &mut g.figures.0, &mut g.figures.1);
        crate::net::remote_players::build_held_items_into(&players, ORIGIN, &layers, &world.light, Some(textures), &mut g.entity.0, &mut g.entity.1, &mut g.item.0, &mut g.item.1);
        let feet = feet.as_vec3();
        let right = Vec3::new(-yaw.sin(), 0.0, yaw.cos());
        let at = feet + Vec3::Y * 1.3;
        out.push(Watched { geometry: g, eye: at + right * side + Vec3::Y * 0.3, at });
    }
    out
}

/// Where every ride starts: the open lane south of the furniture, the horse
/// facing +x.
const LANE: DVec3 = DVec3::new(-14.5, GROUND as f64, -4.5);

#[test]
#[ignore = "a tool: needs a GPU; photographs a ride from the saddle and from the roadside to GPU_REPRO_DIR"]
fn riding_seen_from_the_saddle_and_the_roadside() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let textures = TextureManager::load(device, queue, assets(), 16).expect("textures load");
    let world = world(device, queue, &textures);
    let rig = Rig::new(device, queue, &textures, assets(), (640, 360), 4);
    rig.fov.set(90.0);
    let slack = Reins::SLACK;
    let walk = Horseback::reins_from_keys(1.0, 0.0, false, true, false);
    let trot = Horseback::reins_from_keys(1.0, 0.0, false, false, false);
    let gallop = Horseback::reins_from_keys(1.0, 0.0, true, false, false);
    let round = Horseback::reins_from_keys(1.0, 1.0, true, false, false);
    let deg = |d: f32| d.to_radians();
    let with = |r: Ride, look: f32, act: Act| Ride { look, act, ..r };

    // From the saddle.
    let saddle = [
        plain("fp-stand-ahead", 0.0, slack, -0.1, 1.0),
        with(plain("fp-stand-left-90", 0.0, slack, -0.1, 1.0), deg(90.0), Act::Rest),
        with(plain("fp-stand-left-150", 0.0, slack, -0.1, 1.0), deg(150.0), Act::Rest),
        with(plain("fp-stand-back-180", 0.0, slack, -0.1, 1.0), deg(180.0), Act::Rest),
        with(plain("fp-stand-right-150", 0.0, slack, -0.1, 1.0), deg(-150.0), Act::Rest),
        plain("fp-stand-down-80", 0.0, slack, deg(-80.0), 1.0),
        with(plain("fp-gallop-left-150", horse::GALLOP, gallop, -0.1, 1.2), deg(150.0), Act::Rest),
        with(plain("fp-gallop-strike", horse::GALLOP, gallop, -0.1, 1.2), 0.0, Act::Strike(0.25)),
        with(plain("fp-gallop-bow", horse::GALLOP, gallop, -0.1, 1.2), 0.0, Act::Draw),
        with(plain("fp-bow-left-90", 0.0, slack, -0.1, 1.0), deg(90.0), Act::Draw),
    ];
    let mut taken = Vec::new();
    for r in &saddle {
        let frames = ride(&rig, &world, &textures, r, 1);
        let f = &frames[0];
        let models = models(device, &f.geometry);
        rig.frame(Look::After, Quality::Balanced, true, &world, &models, (f.eye, f.eye + f.look), 0.5);
        let picture = rig.read();
        picture.save(format!("{out}/{}.png", r.name)).expect("write png");
        println!("{}/{}.png", out, r.name);
        taken.push(picture);
    }
    let all: Vec<&image::RgbaImage> = taken.iter().collect();
    sheet(&all).save(format!("{out}/saddle.png")).expect("write sheet");

    // From the roadside, through a narrower lens so the rider fills it.
    rig.fov.set(40.0);
    let roadside = [
        plain("side-stand", 0.0, slack, 0.0, 1.0),
        plain("side-walk", horse::WALK, walk, 0.0, 1.2),
        plain("side-trot", horse::TROT, trot, 0.0, 1.2),
        plain("side-gallop", horse::GALLOP, gallop, 0.0, 1.2),
        plain("side-gallop-turning", horse::GALLOP, round, 0.0, 0.8),
        plain("side-pulling-up", horse::GALLOP, slack, 0.0, 0.5),
        with(plain("side-look-left-90", 0.0, slack, 0.0, 1.0), deg(90.0), Act::Rest),
        with(plain("side-look-right-150", 0.0, slack, 0.0, 1.0), deg(-150.0), Act::Rest),
        with(plain("side-look-back-180", 0.0, slack, 0.0, 1.0), deg(180.0), Act::Rest),
        with(plain("side-gallop-strike", horse::GALLOP, gallop, 0.0, 1.2), 0.0, Act::Strike(0.0)),
        with(plain("side-gallop-bow", horse::GALLOP, gallop, 0.0, 1.2), 0.0, Act::Draw),
        with(plain("side-bow-right-90", 0.0, slack, 0.0, 1.0), deg(-90.0), Act::Draw),
    ];
    let mut taken = Vec::new();
    for r in &roadside {
        let frames = watched(&world, &textures, r, 1, 4.5);
        let Some(f) = frames.first() else {
            println!("{}: no horse drawn", r.name);
            continue;
        };
        let models = models(device, &f.geometry);
        rig.frame(Look::After, Quality::Balanced, true, &world, &models, (f.eye, f.at), 0.5);
        let picture = rig.read();
        picture.save(format!("{out}/{}.png", r.name)).expect("write png");
        println!("{}/{}.png", out, r.name);
        taken.push(picture);
    }
    let all: Vec<&image::RgbaImage> = taken.iter().collect();
    sheet(&all).save(format!("{out}/roadside.png")).expect("write sheet");

    // A gallop and a trot from the roadside, a frame in three for a stride:
    // whether the rider goes up and down with the horse under them.
    for (name, reins, speed) in [("gallop", gallop, horse::GALLOP), ("trot", trot, horse::TROT)] {
        let r = plain(name, speed, reins, 0.0, 1.4);
        let frames = watched(&world, &textures, &r, 24, 3.2);
        let mut strip = Vec::new();
        for f in frames.iter().step_by(3) {
            let models = models(device, &f.geometry);
            rig.frame(Look::After, Quality::Balanced, true, &world, &models, (f.eye, f.at), 0.5);
            strip.push(rig.read());
        }
        let all: Vec<&image::RgbaImage> = strip.iter().collect();
        sheet(&all).save(format!("{out}/side-{name}-stride.png")).expect("write strip");
    }
}

/// **The horse's before-and-after sheet** ("модель лошади переделай, её
/// седло и прочее выглядит странно"; "лошадь дёргается под игроком при
/// поворотах"): the horse standing bare and saddled from the side, the
/// front, behind and a quarter in front; somebody sitting it, from the
/// roadside, standing and at a trot; and six frames in a row from the
/// saddle round a bend at a gallop, at 144 frames a second -- the horse
/// drawn on the moving geometry's clock (`HORSE_TAG=before`) or on every
/// frame (anything else), with the head's place on the screen measured.
///
/// ```text
/// HORSE_ASSETS=<a copy of assets/ as it was> HORSE_TAG=before GPU_REPRO_DIR=<abs dir> \
///     cargo test -p primitive_client --lib the_horse_for_the_sheet -- --ignored --nocapture
/// ```
///
/// The models and the pictures are read from `HORSE_ASSETS` (the
/// workspace's own by default), as the game reads them (`models::load`), so
/// one binary photographs the old horse and the new.
#[test]
#[ignore = "a tool: needs a GPU; photographs the horse and a bend from its saddle to GPU_REPRO_DIR"]
fn the_horse_for_the_sheet() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let tag = std::env::var("HORSE_TAG").unwrap_or_else(|_| "after".to_string());
    let dir = std::env::var("HORSE_ASSETS").map(std::path::PathBuf::from).unwrap_or_else(|_| assets().to_path_buf());
    crate::logic::models::load(&dir);
    let textures = TextureManager::load(device, queue, &dir, 16).expect("textures load");
    let world = world(device, queue, &textures);
    let layers = textures.face_layers();
    let rig = Rig::new(device, queue, &textures, &dir, (480, 360), 4);

    // The horse standing in the lane, facing +x, wearing `tack`.
    rig.fov.set(40.0);
    use primitive_shared::horse::{TACK_HALTER, TACK_SADDLE};
    let at = LANE.as_vec3() + Vec3::Y * 0.9;
    for (worn, tack) in [("bare", TACK_HALTER), ("saddled", TACK_SADDLE | TACK_HALTER)] {
        let mut entities = Entities::default();
        entities.set_tick_rate(20.0);
        let start = std::time::Instant::now();
        let state = EntityState {
            id: HORSE,
            x: LANE.x,
            y: LANE.y + f64::from(Species::Horse.height() * 0.5),
            z: LANE.z,
            kind: EntityKind::Animal {
                species: Species::Horse,
                yaw: 0.0,
                hurt: 0.0,
                attitude: primitive_shared::protocol::Attitude::Easy,
                growth: u8::MAX,
                tack,
                glance: 0,
            },
        };
        entities.apply_snapshot_at(1, std::slice::from_ref(&state), start);
        entities.tick_at(start, 0.0);
        let mut g = Geometry::default();
        entities.build_meshes_into(ORIGIN, &layers, &world.light, Some(&textures), &mut g.entity.0, &mut g.entity.1, &mut g.item.0, &mut g.item.1);
        let models = models(device, &g);
        for (view, from) in [
            ("side", Vec3::new(0.0, 0.12, 1.0)),
            ("front", Vec3::new(1.0, 0.15, 0.0)),
            ("back", Vec3::new(-1.0, 0.25, 0.08)),
            ("quarter", Vec3::new(0.75, 0.4, 0.6)),
        ] {
            let eye = at + from.normalize() * 4.6;
            rig.frame(Look::After, Quality::Balanced, true, &world, &models, (eye, at), 0.4);
            let path = format!("{out}/{tag}-{worn}-{view}.png");
            rig.read().save(&path).expect("write png");
            println!("{path}");
        }
    }

    // Somebody on it, from the roadside.
    let slack = Reins::SLACK;
    let trot = Horseback::reins_from_keys(1.0, 0.0, false, false, false);
    for (name, r) in [("rider-stand", plain("stand", 0.0, slack, 0.0, 1.0)), ("rider-trot", plain("trot", horse::TROT, trot, 0.0, 1.2))] {
        let frames = watched(&world, &textures, &r, 1, 5.5);
        let Some(f) = frames.first() else {
            continue;
        };
        let models = models(device, &f.geometry);
        rig.frame(Look::After, Quality::Balanced, true, &world, &models, (f.eye, f.at + Vec3::new(0.5, 0.0, 0.0)), 0.4);
        let path = format!("{out}/{tag}-{name}.png");
        rig.read().save(&path).expect("write png");
        println!("{path}");
    }

    // From the saddle round a bend at a gallop, 144 frames a second.
    rig.fov.set(80.0);
    let round = Horseback::reins_from_keys(1.0, 1.0, true, false, false);
    let r = Ride { hz: 144.0, on_clock: tag == "before", ..plain("bend", horse::GALLOP, round, -0.15, 1.5) };
    let frames = ride(&rig, &world, &textures, &r, 24);
    let heads: Vec<Vec2> = frames.iter().filter_map(|f| f.head).collect();
    let steps: Vec<f32> = heads.windows(2).map(|w| (w[1] - w[0]).length()).collect();
    let jerks: Vec<f32> = heads.windows(3).map(|w| (w[2] - 2.0 * w[1] + w[0]).length()).collect();
    let most = steps.iter().copied().fold(0.0f32, f32::max);
    let worst = jerks.iter().copied().fold(0.0f32, f32::max);
    let rms = (jerks.iter().map(|j| j * j).sum::<f32>() / jerks.len().max(1) as f32).sqrt();
    let line = format!("{tag}: the head from frame to frame (480x360, 144 Hz, a gallop round a bend): most {most:.2} px, jerk worst {worst:.2} px, rms {rms:.2} px");
    println!("{line}");
    let xs: Vec<String> = heads.iter().map(|h| format!("{:.2} {:.2}", h.x, h.y)).collect();
    std::fs::write(format!("{out}/{tag}-bend-heads.txt"), format!("{line}\n{}", xs.join("\n"))).expect("write heads");
    for (i, f) in frames.iter().rev().take(6).rev().enumerate() {
        let models = models(device, &f.geometry);
        rig.frame(Look::After, Quality::Balanced, true, &world, &models, (f.eye, f.eye + f.look), 0.4);
        let path = format!("{out}/{tag}-bend-{i}.png");
        rig.read().save(&path).expect("write png");
        println!("{path}");
    }
}
