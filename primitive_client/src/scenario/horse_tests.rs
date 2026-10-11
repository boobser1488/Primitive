//! **Riding, as the rider sees it**: "когда на лошади еду меня
//! телепортирует. тело от первого лица на лошади сломано, лошадь дрожит".
//!
//! Each ride is measured a frame at a time the way the eye meets it: how far
//! the eye moved past what the horse's own speed carries it (a teleport),
//! how far it rose or fell in one frame (a jolt), and where the ridden
//! horse's neck and head were on a 1920x1080 screen (a shake) -- with the
//! anticheat on, so a correction is a failure whatever else was true.

use super::tests::{mount, saddled_horse};
use super::*;
use primitive_shared::dig::lowered;
use primitive_shared::types as t;

/// A hill of lips across the strip, nine wide: up a quarter at a time
/// onto a block, up again onto a second, and down the far side the same way
/// -- the "smooth transitions" the generator lays on every slope.
fn lip_hill(s: &mut Scenario, x0: i32, z: i32) {
    // Quarters over the field, a column at a time along +x.
    let rise: Vec<u8> = (1..=8).chain([8; 6]).chain((1..8).rev()).collect();
    let mut cells = Vec::new();
    for (i, &quarters) in rise.iter().enumerate() {
        let x = x0 + i as i32;
        for dz in -4..=4 {
            let whole = i32::from(quarters / 4);
            for y in 0..whole {
                let top = y == whole - 1 && quarters % 4 == 0;
                cells.push(((x, GROUND + 1 + y, z + dz), if top { t::BLOCK_GRASS } else { t::BLOCK_DIRT }));
            }
            if quarters % 4 != 0 {
                cells.push(((x, GROUND + 1 + whole, z + dz), lowered(t::BLOCK_GRASS, quarters % 4)));
            }
        }
    }
    s.build(&cells);
}

#[derive(Default)]
struct Ride {
    frames: usize,
    /// The most the eye moved across the ground in one frame past what the
    /// horse's own speed carries it.
    worst_slip: f64,
    /// The most the eye rose or fell in one frame.
    worst_pop: f64,
    /// Frames whose eye moved more than a tenth of a block up or down.
    pops: usize,
    /// The furthest the client's horse was from the server's.
    worst_apart: f64,
    /// Where the horse's head and neck were on a 1920x1080 screen, a frame
    /// at a time.
    heads: Vec<glam::Vec2>,
}

impl Ride {
    /// The most the head moved on the screen in one frame, and the root
    /// mean square of its second difference: what reads as a shake rather
    /// than as a turn.
    fn shake(&self) -> (f32, f32) {
        let most = self.heads.windows(2).map(|w| (w[1] - w[0]).length()).fold(0.0, f32::max);
        let jerks: Vec<f32> = self.heads.windows(3).map(|w| (w[2] - 2.0 * w[1] + w[0]).length()).collect();
        let rms = (jerks.iter().map(|j| j * j).sum::<f32>() / jerks.len().max(1) as f32).sqrt();
        (most, rms)
    }
}

/// The ridden horse's head and neck on a 1920x1080 screen, from the camera
/// as it is: the middle of whatever of the drawn horse is more than half a
/// block ahead of the saddle and over the rider's feet -- the neck and the
/// head, and not the legs, whose swing is the gait and not a shake.
pub(super) fn head_on_screen(s: &Scenario) -> Option<glam::Vec2> {
    let horseback = s.horseback.as_ref()?;
    let origin = s.camera.position.floor().as_vec3();
    let layers = crate::engine::texture::FaceLayers::empty_for_test();
    let (mut vertices, mut indices) = (Vec::new(), Vec::new());
    s.sim.build_meshes_into(origin, &layers, &primitive_shared::lighting::LightMap::new(), None, &mut vertices, &mut indices, &mut Vec::new(), &mut Vec::new());
    let (fx, fz) = horseback.body.forward();
    let ahead = glam::Vec3::new(fx, 0.0, fz);
    // The saddle as it is drawn: with the climb not yet shown taken off.
    let saddle = horseback.rider_feet().as_vec3() - glam::Vec3::Y * horseback.view_lag() - origin;
    let near: Vec<glam::Vec3> = vertices
        .iter()
        .map(|v| glam::Vec3::from(v.position))
        .filter(|p| (*p - saddle).dot(ahead) > 0.5 && p.y > saddle.y && (*p - saddle).length() < 3.0)
        .collect();
    if near.is_empty() {
        return None;
    }
    let middle = near.iter().copied().sum::<glam::Vec3>() / near.len() as f32;
    // Up and down in pixels of a screen 1080 high, and across in the same
    // pixels whatever the camera's own aspect.
    let clip = s.camera.view_proj_about(origin) * middle.extend(1.0);
    Some(glam::Vec2::new(clip.x / clip.w * 540.0 * s.camera.aspect, clip.y / clip.w * 540.0))
}

fn ride(s: &mut Scenario, seconds: f32, log: &mut Ride, horse: primitive_shared::protocol::EntityId) {
    let mut last = s.camera.eye();
    for _ in 0..(seconds / FRAME) as usize {
        let speed = f64::from(s.horseback.as_ref().expect("fell off").body.speed());
        s.frame();
        let Some(horseback) = s.horseback.as_ref() else {
            panic!("fell off: {}", super::tests::horse_story(s));
        };
        let eye = s.camera.eye();
        let moved = eye - last;
        let along = moved.x.hypot(moved.z);
        let carried = speed.max(f64::from(horseback.body.speed())) * f64::from(FRAME);
        log.worst_slip = log.worst_slip.max(along - carried);
        log.worst_pop = log.worst_pop.max(moved.y.abs());
        if moved.y.abs() > 0.1 {
            log.pops += 1;
        }
        if let Some(server) = s.server().animal_position(horse) {
            let feet = horseback.feet();
            log.worst_apart = log.worst_apart.max((feet.x - f64::from(server.0)).hypot(feet.z - f64::from(server.2)));
        }
        if let Some(head) = head_on_screen(s) {
            log.heads.push(head);
        }
        log.frames += 1;
        last = eye;
    }
}

fn report(name: &str, log: &Ride, s: &Scenario) {
    let (most, rms) = log.shake();
    eprintln!(
        "[ride] {name}: frames {} slip {:.3} pop {:.3} pops {} apart {:.2} head most {most:.1}px jerk {rms:.2}px corrections {}",
        log.frames, log.worst_slip, log.worst_pop, log.pops, log.worst_apart, s.corrections.len()
    );
}

/// Asserts a stretch of riding was ridden clean: never corrected, never a
/// jump of the eye, never a jolt of it, and the horse held still in the
/// frame -- `shake` the most the neck and head may move on the screen in a
/// frame, in pixels of 1080, and the root mean square of their second
/// difference, the shake proper.
fn ridden_clean(name: &str, log: &Ride, s: &Scenario, shake: (f32, f32)) {
    report(name, log, s);
    assert!(s.corrections.is_empty(), "{name}: the server corrected the rider: {:?}", s.corrections);
    assert!(log.worst_slip < 0.05, "{name}: the eye was thrown {:.2} past the horse's stride in a frame", log.worst_slip);
    assert!(log.worst_pop < 0.07, "{name}: the eye jolted {:.3} up or down in a frame", log.worst_pop);
    let (most, rms) = log.shake();
    assert!(most < shake.0 && rms < shake.1, "{name}: the horse moved {most:.1} px in a frame, shaking {rms:.2} px");
}

/// "Когда на лошади еду меня телепортирует ... лошадь дрожит." Up and over a
/// hill of quarter lips at a trot, on at a gallop, round a bend each way and
/// to a stand: twenty-five seconds without a correction, a jump or a jolt of
/// the eye, and the horse in front of it holding still in the frame.
#[test]
fn a_rider_over_lips_and_round_bends_is_never_thrown_never_jolted_and_the_horse_holds_still() {
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    s.stand_at(feet_on(x0, z));
    lip_hill(&mut s, x0 + 8, z);
    let horse = saddled_horse(&mut s, x0, z, false);
    mount(&mut s, horse);
    s.hold(Action::Forward);
    let mut log = Ride::default();
    ride(&mut s, 7.0, &mut log, horse);
    let up = s.horseback.as_ref().is_some_and(|h| h.feet().x > f64::from(x0 + 30));
    assert!(up, "the horse never got over the hill: {}", super::tests::horse_story(&s));
    ridden_clean("trotting over the lips", &log, &s, (12.0, 4.0));
    s.hold(Action::Sprint);
    let mut log = Ride::default();
    ride(&mut s, 3.0, &mut log, horse);
    ridden_clean("galloping on", &log, &s, (12.0, 4.0));
    s.hold(Action::Right);
    let mut log = Ride::default();
    ride(&mut s, 5.0, &mut log, horse);
    ridden_clean("galloping round to the right", &log, &s, (12.0, 4.0));
    s.release(Action::Right);
    s.hold(Action::Left);
    let mut log = Ride::default();
    ride(&mut s, 5.0, &mut log, horse);
    ridden_clean("galloping round to the left", &log, &s, (12.0, 4.0));
    s.release_all();
    let mut log = Ride::default();
    ride(&mut s, 3.0, &mut log, horse);
    // A horse stood still looks about (`animal_model::fidget`): its head
    // turns across the frame at a steady sixteen pixels a frame, which is
    // a glance and not a shake.
    ridden_clean("pulling up", &log, &s, (25.0, 4.0));
    let at = s.horseback.as_ref().expect("fell off").feet();
    let server = s.server().animal_position(horse).expect("the horse is gone");
    let apart = (at.x - f64::from(server.0)).hypot(at.z - f64::from(server.2));
    assert!(apart < 0.2, "the rider's horse stood {apart:.2} from the server's");
    s.shot("horse_over_the_lips");
}

/// The same gallop against **a server on its own wall clock**, as a player's
/// is -- not the frame's, which the other scenarios lend it so that time is
/// the frame counter. A debug build, loaded, draws slower than its frames
/// say, so this client's clock runs behind the server's the way a hitching
/// frame's does, and by how much changes with the machine: the prediction
/// keeps up by the server's pace (`Horseback::pace`) and eases what is left.
/// Measured on a quiet machine the rider ended 3.7 blocks from the server's
/// horse before that and 0.6 after; what is asserted is what holds on a
/// busy one -- no correction, and no frame that throws the rider.
#[test]
fn a_rider_galloping_against_a_server_on_its_own_clock_is_never_thrown() {
    let mut s = Scenario::with_a_server_on_its_own_clock(scenario_settings());
    let (x0, z) = FIELD;
    s.stand_at(feet_on(x0, z));
    let horse = saddled_horse(&mut s, x0, z, false);
    mount(&mut s, horse);
    s.hold(Action::Forward);
    s.hold(Action::Sprint);
    let mut log = Ride::default();
    ride(&mut s, 4.0, &mut log, horse);
    s.hold(Action::Right);
    ride(&mut s, 4.0, &mut log, horse);
    s.release_all();
    ride(&mut s, 2.0, &mut log, horse);
    report("against the wall clock", &log, &s);
    assert!(s.corrections.is_empty(), "the server corrected the rider: {:?}", s.corrections);
    assert!(log.worst_slip < 1.0, "the rider was thrown {:.2} past the horse's stride in a frame", log.worst_slip);
}
