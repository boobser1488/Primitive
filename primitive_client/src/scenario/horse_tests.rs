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
    /// at a time; NaN where the drawn meshes changed under the measure.
    heads: Vec<glam::Vec2>,
    /// Which of the drawn vertices are the head and neck, and of how many.
    picked: Option<(usize, Vec<usize>)>,
}

impl Ride {
    /// The most the head moved on the screen in one frame, and the root
    /// mean square of its second difference: what reads as a shake rather
    /// than as a turn.
    fn shake(&self) -> (f32, f32) {
        let whole = |w: &&[glam::Vec2]| w.iter().all(|h| h.is_finite());
        let most = self.heads.windows(2).filter(whole).map(|w| (w[1] - w[0]).length()).fold(0.0, f32::max);
        let jerks: Vec<f32> = self.heads.windows(3).filter(whole).map(|w| (w[2] - 2.0 * w[1] + w[0]).length()).collect();
        let rms = (jerks.iter().map(|j| j * j).sum::<f32>() / jerks.len().max(1) as f32).sqrt();
        (most, rms)
    }
}

/// The ridden horse's head and neck on a 1920x1080 screen, from the camera
/// as it is: the middle of whatever of the drawn horse is more than half a
/// block ahead of the saddle and over the rider's feet -- the neck and the
/// head, and not the legs, whose swing is the gait and not a shake.
///
/// **The same vertices every frame** (`picked`), chosen on the first: chosen
/// afresh each frame, a neck whose underside sits at the saddle's height
/// went in and out of the choice as the head nodded, and the middle of what
/// was chosen jumped thirty pixels with nothing on the screen moving.
pub(super) fn head_on_screen(s: &Scenario, picked: &mut Option<(usize, Vec<usize>)>) -> Option<glam::Vec2> {
    let horseback = s.horseback.as_ref()?;
    let origin = s.camera.position.floor().as_vec3();
    let layers = crate::engine::texture::FaceLayers::empty_for_test();
    let (mut vertices, mut indices) = (Vec::new(), Vec::new());
    s.sim.build_meshes_into(origin, &layers, &primitive_shared::lighting::LightMap::new(), None, &mut vertices, &mut indices, &mut Vec::new(), &mut Vec::new());
    let (fx, fz) = horseback.body.forward();
    let ahead = glam::Vec3::new(fx, 0.0, fz);
    // The saddle as it is drawn: with the climb not yet shown taken off.
    let saddle = horseback.rider_feet().as_vec3() - glam::Vec3::Y * horseback.view_lag() - origin;
    let fresh = picked.as_ref().is_none_or(|(count, _)| *count != vertices.len());
    if fresh {
        let chosen = (0..vertices.len())
            .filter(|&i| {
                let p = glam::Vec3::from(vertices[i].position);
                (p - saddle).dot(ahead) > 0.5 && p.y > saddle.y && (p - saddle).length() < 3.0
            })
            .collect();
        *picked = Some((vertices.len(), chosen));
    }
    let near: Vec<glam::Vec3> =
        picked.as_ref().map_or(&[][..], |(_, chosen)| &chosen[..]).iter().map(|&i| glam::Vec3::from(vertices[i].position)).collect();
    if near.is_empty() {
        return None;
    }
    if fresh {
        // A new choice is a new measure: no step to the last one.
        return Some(glam::Vec2::NAN);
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
        // **The stride of the frame's own length** (`Scenario::took`), which
        // is `FRAME` on the frame's clock: a frame that took a tenth of a
        // second of the world carries the horse a tenth of a second's
        // gallop, and only what is past that is a throw.
        let carried = speed.max(f64::from(horseback.body.speed())) * f64::from(s.took.max(FRAME));
        log.worst_slip = log.worst_slip.max(along - carried);
        log.worst_pop = log.worst_pop.max(moved.y.abs());
        if moved.y.abs() > 0.1 {
            log.pops += 1;
        }
        if let Some(server) = s.server().animal_position(horse) {
            let feet = horseback.feet();
            log.worst_apart = log.worst_apart.max((feet.x - f64::from(server.0)).hypot(feet.z - f64::from(server.2)));
        }
        if let Some(head) = head_on_screen(s, &mut log.picked) {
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
///
/// **It did not hold on a busy one**: four nights in four it threw the
/// rider 4.4 to 4.9 blocks, because the pace could make up a half again
/// and the frames were running three and four times long. The horse is
/// carried by the frame's own length now, which here is the wall's
/// (`Scenario::took`), and the reins resent by the wall, as `run` does --
/// timed by the frame counter, a busy machine's quarter second of resend
/// was past the server's second of patience (`REINS_TIMEOUT`) and its
/// horse went slack under a galloping rider. The run that fails the same
/// way every time is the next one.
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

/// **The night's failure, made the same on every run.** The scenario above
/// went red four nights in four on a machine full of other builds -- "the
/// rider was thrown 4.77 past the horse's stride", 4.86, 4.37, 4.75 -- and
/// green on a quiet one, because how far its frames fell behind the
/// server's wall was whatever the load made it. Here every frame is four
/// of the frames it aims for (`Scenario::with_long_frames`): on the wall,
/// in the server's ticks, and in what `run` would measure -- while the body
/// steps by `FRAME`, as `run`'s clamp has it step a frame longer than a
/// tenth.
///
/// Before, the horse was carried by the clamped step too, a quarter of the
/// time the server's horse had; the pace made up a half again of it at the
/// most (`PACE_RANGE`) and the easing the rest at a twentieth a frame, so
/// the server's horse drew away down the line until it was `SNAP_BEYOND`
/// off and the rider was thrown onto it, four blocks and more, again and
/// again. Carried by the frame's own length, the two horses go together.
#[test]
fn a_rider_whose_frames_run_four_times_long_is_carried_with_the_server_s_horse_and_never_thrown() {
    let mut s = Scenario::with_long_frames(scenario_settings(), 4);
    let (x0, z) = FIELD;
    s.stand_at(feet_on(x0, z));
    let horse = saddled_horse(&mut s, x0, z, false);
    mount(&mut s, horse);
    s.hold(Action::Forward);
    s.hold(Action::Sprint);
    let mut log = Ride::default();
    ride(&mut s, 2.0, &mut log, horse);
    s.hold(Action::Right);
    ride(&mut s, 2.0, &mut log, horse);
    s.release_all();
    ride(&mut s, 1.0, &mut log, horse);
    report("frames four times long", &log, &s);
    assert!(s.corrections.is_empty(), "the server corrected the rider: {:?}", s.corrections);
    assert!(log.worst_slip < 0.5, "the rider was thrown {:.2} past the horse's stride in a frame", log.worst_slip);
    assert!(log.worst_apart < 2.5, "this client's horse got {:.2} from the server's", log.worst_apart);
}

/// A picture of the horse from five blocks off its right, for the sheet:
/// the camera put there for the one shot and put back.
fn side_shot(s: &mut Scenario, name: &str) {
    let Some(h) = s.horseback.as_ref() else {
        return;
    };
    let (feet, yaw) = (h.feet(), h.body.yaw);
    let kept = (s.camera.position, s.camera.yaw, s.camera.pitch);
    let right = glam::DVec3::new(-f64::from(yaw.sin()), 0.0, f64::from(yaw.cos()));
    s.camera.position = feet + right * 5.0 + glam::DVec3::Y * 1.8;
    s.camera.yaw = yaw - std::f32::consts::FRAC_PI_2;
    s.camera.pitch = -0.2;
    s.shot(name);
    (s.camera.position, s.camera.yaw, s.camera.pitch) = kept;
}

/// How far round from the horse the rider is looking, in radians.
fn look_off_the_horse(s: &Scenario) -> f32 {
    let horse = s.horseback.as_ref().expect("fell off").body.yaw;
    crate::logic::player_pose::shortest_turn(horse, s.camera.yaw)
}

/// "Проблема с лошадью. Крутить головой можно на 360." The mouse turned
/// the rider's look right round behind them, through their own back. Held
/// now at what a body in a saddle turns (`player_pose::RIDER_LOOK`): the
/// look goes to the stop and stays there however far the mouse goes on --
/// a fast flick past it included -- comes off it the moment the mouse comes
/// back, and is carried round with the horse; and the keys still ride the
/// horse its own way, whatever the rider is looking at.
#[test]
fn a_rider_looks_round_as_far_as_a_body_in_the_saddle_turns_and_never_through_their_own_back() {
    use crate::logic::player_pose::RIDER_LOOK;
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    s.stand_at(feet_on(x0, z));
    let horse = saddled_horse(&mut s, x0, z, false);
    mount(&mut s, horse);
    // A glance inside the reach is the rider's own, untouched.
    s.camera.yaw += 0.5;
    s.frame();
    assert!((look_off_the_horse(&s) - 0.5).abs() < 1e-3, "a glance of 0.5 was held at {:.3}", look_off_the_horse(&s));
    // The mouse on round, a little a frame, a whole turn and more.
    let mut furthest = 0.0f32;
    for _ in 0..140 {
        s.camera.yaw += 0.05;
        s.frame();
        furthest = furthest.max(look_off_the_horse(&s).abs());
    }
    assert!(furthest <= RIDER_LOOK + 1e-3, "the look went {:.0} degrees round", furthest.to_degrees());
    assert!((look_off_the_horse(&s) - RIDER_LOOK).abs() < 1e-3, "the look is not at the stop: {:.3}", look_off_the_horse(&s));
    // A flick past the stop, further than the gap behind, in one frame.
    s.camera.yaw += 2.6;
    s.frame();
    assert!((look_off_the_horse(&s) - RIDER_LOOK).abs() < 1e-3, "a flick took the look through the back to {:.3}", look_off_the_horse(&s));
    // Back off the stop answers at once.
    s.camera.yaw -= 0.3;
    s.frame();
    assert!((look_off_the_horse(&s) - (RIDER_LOOK - 0.3)).abs() < 1e-3, "coming back off the stop: {:.3}", look_off_the_horse(&s));
    // ...and the other way, to the other stop.
    for _ in 0..140 {
        s.camera.yaw -= 0.05;
        s.frame();
        furthest = furthest.max(look_off_the_horse(&s).abs());
    }
    assert!((look_off_the_horse(&s) + RIDER_LOOK).abs() < 1e-3, "the other stop: {:.3}", look_off_the_horse(&s));
    // Looking hard over the shoulder, the keys ride the horse the way it
    // faces -- and round a bend the look is carried with it, at the stop.
    let start = s.horseback.as_ref().expect("fell off").feet();
    s.hold(Action::Forward);
    s.seconds(2.0);
    let went = s.horseback.as_ref().expect("fell off").feet() - start;
    assert!(went.x > 4.0 && went.z.abs() < 0.3, "looking aside, forward rode the horse {:?} rather than along its way", went);
    s.hold(Action::Right);
    for _ in 0..(2.0 / FRAME) as usize {
        s.frame();
        assert!(look_off_the_horse(&s).abs() <= RIDER_LOOK + 1e-3, "round a bend the look went {:.3}", look_off_the_horse(&s));
    }
    let turned = s.horseback.as_ref().expect("fell off").body.yaw;
    assert!(crate::logic::player_pose::shortest_turn(0.0, turned).abs() > 0.5, "the right key did not turn the horse: {:.2}", turned);
    s.release_all();
    assert!(s.corrections.is_empty(), "the server corrected the rider: {:?}", s.corrections);
}

/// "Лошадь в воде не работает никак." Into a ford a block deep and through
/// it at a wade; on into a river three deep, swum with the horse's back at
/// the surface and the rider's eye above it; stopped in the middle of it,
/// turned and turned back; and out up the far bank -- without a correction,
/// and with this client's horse never far from the server's. It used to stop
/// dead at the edge of any water deeper than its belly, which is nearly all
/// the water a world has; and a horse that got into deep water could not get
/// out of it.
#[test]
fn a_rider_wades_a_ford_swims_a_river_stops_and_turns_in_it_and_rides_out_up_the_far_bank() {
    use primitive_shared::horse::{SWIMMING, TROT, WADING};
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    s.stand_at(feet_on(x0, z));
    // A ford a block deep, four wide; dry ground; a river three deep, eight wide.
    s.fill((x0 + 6, GROUND, z - 5), (x0 + 9, GROUND, z + 5), t::BLOCK_WATER);
    s.fill((x0 + 13, GROUND - 2, z - 5), (x0 + 20, GROUND, z + 5), t::BLOCK_WATER);
    let horse = saddled_horse(&mut s, x0, z, false);
    mount(&mut s, horse);
    s.hold(Action::Forward);
    let mut worst_apart = 0.0f64;
    let apart = |s: &Scenario, worst: &mut f64| {
        let (Some(h), Some(server)) = (s.horseback.as_ref(), s.server().animal_position(horse)) else {
            return;
        };
        let feet = h.feet();
        *worst = worst.max((feet.x - f64::from(server.0)).hypot(feet.z - f64::from(server.2)));
    };
    // The ford.
    // Three blocks into it: the trot it went in at taken off by then.
    let in_ford = s.until(6.0, |s| s.horseback.as_ref().is_some_and(|h| h.feet().x > f64::from(x0 + 9)));
    assert!(in_ford, "the horse never got into the ford: {}", super::tests::horse_story(&s));
    let mut wading = 0.0f32;
    for _ in 0..5 {
        s.frame();
        apart(&s, &mut worst_apart);
        wading = wading.max(s.horseback.as_ref().expect("fell off").body.speed());
    }
    assert!(wading < TROT * WADING + 0.2, "it went through the ford at {:.2}, faster than a wade", wading);
    s.shot("horse_water/ford");
    side_shot(&mut s, "horse_water/ford-side");
    // The river.
    let in_river = s.until(8.0, |s| s.horseback.as_ref().is_some_and(|h| h.feet().x > f64::from(x0 + 15)));
    assert!(in_river, "the horse never went into the river: {}", super::tests::horse_story(&s));
    let surface = f64::from(GROUND) + 0.875;
    let mut swum = 0.0f32;
    for _ in 0..30 {
        s.frame();
        apart(&s, &mut worst_apart);
        let h = s.horseback.as_ref().expect("fell off");
        swum = swum.max(h.body.speed());
        assert!(h.feet().y > f64::from(GROUND - 2) + 0.5, "the horse is on the river bed at {:.2}", h.feet().y);
        assert!(s.camera.eye().y > surface + 0.5, "the rider's eye is at {:.2}, the water at {:.2}", s.camera.eye().y, surface);
    }
    assert!(swum < SWIMMING + 0.2, "it crossed the river at {:.2}, faster than a swim", swum);
    let paddling = s.until(1.0, |s| {
        matches!(
            s.entities.get(&horse).map(|e| e.kind),
            Some(primitive_shared::protocol::EntityKind::Animal { attitude: primitive_shared::protocol::Attitude::Swimming, .. })
        )
    });
    assert!(paddling, "the horse in the river is not drawn swimming");
    s.shot("horse_water/swimming");
    side_shot(&mut s, "horse_water/swimming-side");
    // Stopped in it, turned and turned back.
    s.release_all();
    let stopped = s.until(3.0, |s| s.horseback.as_ref().is_some_and(|h| h.body.speed() < 0.1));
    assert!(stopped, "the horse would not stop in the water");
    s.hold(Action::Right);
    s.seconds(1.0);
    s.release(Action::Right);
    let yaw = s.horseback.as_ref().expect("fell off").body.yaw;
    assert!(crate::logic::player_pose::shortest_turn(0.0, yaw).abs() > 0.4, "the horse did not turn in the water: {:.2}", yaw);
    s.shot("horse_water/turned");
    side_shot(&mut s, "horse_water/turned-side");
    s.hold(Action::Left);
    s.until(3.0, |s| s.horseback.as_ref().is_some_and(|h| crate::logic::player_pose::shortest_turn(0.0, h.body.yaw).abs() < 0.05));
    s.release(Action::Left);
    // Out up the far bank.
    s.hold(Action::Forward);
    let mut out = false;
    for _ in 0..(20.0 / FRAME) as usize {
        s.frame();
        apart(&s, &mut worst_apart);
        if s.horseback.as_ref().is_some_and(|h| h.feet().x > f64::from(x0 + 22) && h.body.on_ground && h.feet().y > f64::from(GROUND + 1) - 0.01) {
            out = true;
            break;
        }
    }
    assert!(out, "the horse never got out of the river: {}", super::tests::horse_story(&s));
    s.release_all();
    s.seconds(1.0);
    s.shot("horse_water/out");
    side_shot(&mut s, "horse_water/out-side");
    eprintln!("[water] wading {:.2} swimming {:.2} worst apart {:.2} corrections {}", wading, swum, worst_apart, s.corrections.len());
    assert!(s.corrections.is_empty(), "the server corrected the rider: {:?}", s.corrections);
    assert!(worst_apart < 1.5, "this client's horse was {:.2} from the server's", worst_apart);
    assert_eq!(s.server().player_riding(), Some(horse), "the rider came off");
}

/// **"Её управление слишком казуальное"**, ridden against the real server
/// with the anticheat on: asked for a gallop from a stand the horse goes up
/// through a walk and a trot and is at full stretch only after three and a
/// half seconds (`horse::gait_acceleration`); held hard round at a gallop it
/// draws a circle no tighter than its twelve blocks (`horse::turn_radius`);
/// and let go, it runs on over a dozen blocks and more before it stands
/// (`horse::EASE_DOWN`) -- with the prediction and the server's horse never
/// once disagreeing enough for a correction.
#[test]
fn a_ridden_horse_builds_its_gallop_turns_wide_at_it_and_runs_on_when_let_go_and_the_server_agrees() {
    use primitive_shared::horse::{GALLOP, RADIUS_GALLOP, TROT};
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    s.stand_at(feet_on(x0, z));
    let horse = saddled_horse(&mut s, x0, z, false);
    mount(&mut s, horse);
    let speed = |s: &Scenario| s.horseback.as_ref().expect("fell off").body.speed();
    s.hold(Action::Forward);
    s.hold(Action::Sprint);
    let (mut seconds, mut after_one) = (0.0f32, None);
    while speed(&s) < GALLOP - 0.2 && seconds < 8.0 {
        s.frame();
        seconds += FRAME;
        if after_one.is_none() && seconds >= 1.0 {
            after_one = Some(speed(&s));
        }
    }
    let after_one = after_one.expect("not a second ridden");
    println!("[controls] a second in: {after_one:.2} b/s; full gallop after {seconds:.2} s");
    assert!(after_one < TROT, "a second after the spur the horse was at {after_one:.2}, past a trot");
    assert!((3.0..=5.0).contains(&seconds), "full gallop after {seconds:.2} s");

    // Hard round, at the gallop: the ground covered over the turn made.
    s.hold(Action::Right);
    s.seconds(0.5);
    let (mut covered, mut turned) = (0.0f64, 0.0f32);
    let mut last = s.horseback.as_ref().expect("fell off").body;
    for _ in 0..(3.0 / FRAME) as usize {
        s.frame();
        let now = s.horseback.as_ref().expect("fell off").body;
        covered += (now.x - last.x).hypot(now.z - last.z);
        turned += crate::logic::player_pose::shortest_turn(last.yaw, now.yaw);
        last = now;
    }
    let radius = covered as f32 / turned.abs().max(1e-3);
    println!("[controls] held hard round at a gallop: a circle {radius:.2} blocks out");
    assert!(radius > RADIUS_GALLOP - 1.0, "a galloping horse turned on a circle {radius:.2} out");

    // Let go of everything: it runs on, down through its gaits.
    s.release_all();
    let from = s.horseback.as_ref().expect("fell off").feet();
    let stood = s.until(6.0, |s| s.horseback.as_ref().is_some_and(|h| h.body.speed() < 0.05));
    assert!(stood, "the horse never came to a stand");
    let ran_on = (s.horseback.as_ref().expect("fell off").feet() - from).length();
    println!("[controls] let go at a gallop, it ran on {ran_on:.1} blocks; corrections {}", s.corrections.len());
    assert!((11.0..=19.0).contains(&ran_on), "let go at a gallop, it stood after {ran_on:.1} blocks");
    assert!(s.corrections.is_empty(), "the server corrected the rider: {:?}", s.corrections);
}

/// The ground a ridden horse is pushed on over in
/// `a_horse_ridden_forward_never_moves_back_against_its_rider_on_any_ground`,
/// laid along +x from a horse saddled at `x0`.
#[derive(Clone, Copy, Debug)]
enum Ground {
    Meadow,
    /// Up a block, up another, and down them both.
    Steps,
    /// A ditch of water a block deep and two wide across the way: the horse
    /// trots off the edge and meets the far bank before it has come down.
    Ditch,
    /// A ford a block deep up to a bank two blocks over its bed -- too high
    /// to climb -- and pushed into for seconds.
    FordToAWall,
    /// Along a river's ragged edge, the water a block deep and coming in
    /// under the horse and going out again every two blocks.
    RaggedBank,
    /// The generator's slope of quarter lips, up and down.
    Slope,
}

fn lay(s: &mut Scenario, ground: Ground, x0: i32, z: i32) {
    match ground {
        Ground::Meadow => {}
        Ground::Steps => {
            s.fill((x0 + 6, GROUND + 1, z - 4), (x0 + 17, GROUND + 1, z + 4), t::BLOCK_STONE);
            s.fill((x0 + 10, GROUND + 2, z - 4), (x0 + 13, GROUND + 2, z + 4), t::BLOCK_STONE);
        }
        Ground::Ditch => s.fill((x0 + 8, GROUND, z - 4), (x0 + 9, GROUND, z + 4), t::BLOCK_WATER),
        Ground::FordToAWall => {
            s.fill((x0 + 6, GROUND, z - 4), (x0 + 10, GROUND, z + 4), t::BLOCK_WATER);
            s.fill((x0 + 11, GROUND + 1, z - 4), (x0 + 20, GROUND + 1, z + 4), t::BLOCK_STONE);
        }
        Ground::RaggedBank => {
            for x in x0 + 4..x0 + 40 {
                let wet_from = if (x / 2) % 2 == 0 { z } else { z + 1 };
                s.fill((x, GROUND, wet_from), (x, GROUND, z + 5), t::BLOCK_WATER);
            }
        }
        Ground::Slope => lip_hill(s, x0 + 6, z),
    }
}

/// What a stretch of riding forward did against the rider's push.
#[derive(Default, Debug)]
struct Pushed {
    /// Frames on which the horse went backwards along its own nose.
    back_frames: usize,
    /// The most it went back in one frame, and in all, in blocks.
    worst: f64,
    total: f64,
    /// How far along its way it got.
    went: f64,
}

/// Rides `horse` with `actions` held for `seconds`, a frame at a time,
/// measuring every frame's move along the horse's own nose.
fn ride_forward(s: &mut Scenario, seconds: f32, horse: primitive_shared::protocol::EntityId) -> Pushed {
    let mut pushed = Pushed::default();
    let start = s.horseback.as_ref().expect("fell off").feet();
    for _ in 0..(seconds / FRAME) as usize {
        let before = s.horseback.as_ref().expect("fell off").feet();
        s.frame();
        let Some(h) = s.horseback.as_ref() else {
            panic!("fell off: {}", super::tests::horse_story(s));
        };
        let (fx, fz) = h.body.forward();
        let moved = (h.feet() - before).dot(glam::DVec3::new(f64::from(fx), 0.0, f64::from(fz)));
        // A millionth, for the rounding of an easing taken square across
        // the nose: nothing a rider could see, and a thousand times under
        // the least of what this caught.
        if moved < -1e-6 {
            pushed.back_frames += 1;
            pushed.total -= moved;
            pushed.worst = pushed.worst.max(-moved);
        }
    }
    pushed.went = s.horseback.as_ref().expect("fell off").feet().x - start.x;
    assert!(s.server().animal_position(horse).is_some(), "the horse is gone");
    pushed
}

/// **"Лошадь иногда отталкивает назад."** Forward held, at a trot and at
/// a walk, over every ground a ride meets -- the meadow, steps up and down,
/// a ditch of water across the way, a ford up to a bank too high to climb,
/// a river's ragged edge, a slope of lips, and the ditch again in rain --
/// and the horse never once goes backwards along its own nose, against the
/// rider's push, and the server never corrects the rider.
///
/// It went back off the far bank of every ditch it trotted into: it meets
/// that bank before it has come down, balks (a horse in the air climbs
/// nothing), stands -- and a standing horse used to be eased onto the
/// server's, which was a round trip behind and still coming. Here, on the
/// frame's clock, that was a centimetre and a half at worst in a frame;
/// against a server on its own clock, as a player has it, six centimetres a
/// frame and a quarter of a block in all, against a held key, before it
/// crept up to the bank again. And in a ford, pressed against a bank, the
/// same easing shuffled it back a hair every few frames for as long as the
/// key was held -- 134 frames of eight seconds.
#[test]
fn a_horse_ridden_forward_never_moves_back_against_its_rider_on_any_ground() {
    let rides: [(&str, Ground, &[Action], f32, bool); 9] = [
        ("the meadow at a trot", Ground::Meadow, &[Action::Forward], 4.0, false),
        ("steps at a trot", Ground::Steps, &[Action::Forward], 6.0, false),
        ("a ditch at a trot", Ground::Ditch, &[Action::Forward], 5.0, false),
        ("a ford to a wall at a trot", Ground::FordToAWall, &[Action::Forward], 6.0, false),
        ("a ford to a wall at a walk", Ground::FordToAWall, &[Action::Forward, Action::Rein], 8.0, false),
        ("a ragged bank at a trot", Ground::RaggedBank, &[Action::Forward], 6.0, false),
        ("a ragged bank at a walk", Ground::RaggedBank, &[Action::Forward, Action::Rein], 6.0, false),
        ("a slope at a trot", Ground::Slope, &[Action::Forward], 6.0, false),
        ("a ditch at a trot in rain", Ground::Ditch, &[Action::Forward], 5.0, true),
    ];
    let mut failed = Vec::new();
    for (name, ground, actions, seconds, rain) in rides {
        let mut s = Scenario::new();
        let (x0, z) = FIELD;
        s.stand_at(feet_on(x0, z));
        if rain {
            s.server().console_command("/weather rain");
        }
        lay(&mut s, ground, x0, z);
        let horse = saddled_horse(&mut s, x0, z, false);
        mount(&mut s, horse);
        for action in actions {
            s.hold(*action);
        }
        let pushed = ride_forward(&mut s, seconds, horse);
        eprintln!("[pushed back] {name}: {pushed:?} corrections {}", s.corrections.len());
        assert!(pushed.went > 3.0, "{name}: the horse went only {:.2} on: {}", pushed.went, super::tests::horse_story(&s));
        assert!(s.corrections.is_empty(), "{name}: the server corrected the rider: {:?}", s.corrections);
        if pushed.back_frames > 0 {
            failed.push(format!("{name}: back on {} frames, {:.4} at worst and {:.3} in all", pushed.back_frames, pushed.worst, pushed.total));
        }
    }
    assert!(failed.is_empty(), "the horse went back against its rider's push:\n{}", failed.join("\n"));
}

/// Whether the drawn eye is inside something solid: the walls seen from
/// inside, and through them whatever is behind.
fn eye_in_solid(s: &Scenario) -> bool {
    let eye = s.camera.position + s.camera.shake.as_dvec3();
    let (x, y, z) = (eye.x.floor() as i32, eye.y.floor() as i32, eye.z.floor() as i32);
    s.chunks
        .block_at(x, y, z)
        .and_then(|id| primitive_shared::geometry::block_box(id, x, y, z))
        .is_some_and(|(lo, hi)| (0..3).all(|i| f64::from(lo[i]) <= eye[i] && eye[i] <= f64::from(hi[i])))
}

/// The owner: "на лошади можно въехать в стену головой, если проём
/// маленький, и видеть через стены". Up to a door two blocks high at a
/// trot: the horse stops with its rider's head short of the lintel, the
/// eye never in the stone and the server never correcting. The same door
/// opened to three blocks is ridden through. And a horse mounted under a
/// roof two blocks up walks out from under it, its rider ducked, the eye
/// never in the roof.
#[test]
fn a_rider_is_stopped_at_a_low_door_never_sees_through_its_lintel_and_rides_through_a_high_one() {
    use primitive_shared::horse::RIDER_HALF_WIDTH;
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    s.stand_at(feet_on(x0, z));
    let wall = x0 + 9;
    s.fill((wall, GROUND + 1, z - 3), (wall, GROUND + 5, z + 3), t::BLOCK_STONE);
    s.fill((wall, GROUND + 1, z - 1), (wall, GROUND + 2, z + 1), t::BLOCK_AIR);
    let horse = saddled_horse(&mut s, x0, z, false);
    mount(&mut s, horse);
    s.hold(Action::Forward);
    let mut inside = 0;
    for _ in 0..(5.0 / FRAME) as usize {
        s.frame();
        inside += usize::from(eye_in_solid(&s));
    }
    let feet = s.horseback.as_ref().expect("fell off").feet();
    s.shot("horse_door/low");
    assert_eq!(inside, 0, "the eye was in the stone for {inside} frames: {}", super::tests::horse_story(&s));
    assert!(
        feet.x + f64::from(RIDER_HALF_WIDTH) <= f64::from(wall) + 0.01,
        "the horse carried its rider's head into the lintel: {}",
        super::tests::horse_story(&s)
    );
    assert!(feet.x > f64::from(wall) - 2.0, "the horse stopped well short of the door: {}", super::tests::horse_story(&s));

    s.fill((wall, GROUND + 3, z - 1), (wall, GROUND + 3, z + 1), t::BLOCK_AIR);
    let through = s.until(5.0, |s| s.horseback.as_ref().is_some_and(|h| h.feet().x > f64::from(wall + 2)));
    assert!(through, "a door three blocks high stopped the rider: {}", super::tests::horse_story(&s));
    assert!(s.corrections.is_empty(), "the server corrected the rider: {:?}", s.corrections);

    // A stable: a roof two blocks up over the horse where it stands.
    s.release(Action::Forward);
    s.seconds(1.0);
    let at = s.horseback.as_ref().expect("fell off").feet();
    let (hx, hz) = (at.x.floor() as i32, at.z.floor() as i32);
    s.fill((hx - 1, GROUND + 3, hz - 1), (hx + 1, GROUND + 3, hz + 1), t::BLOCK_STONE);
    s.seconds(0.5);
    let mut under = 0;
    s.hold(Action::Forward);
    for _ in 0..(3.0 / FRAME) as usize {
        s.frame();
        under += usize::from(eye_in_solid(&s));
    }
    s.shot("horse_door/stable");
    assert_eq!(under, 0, "the eye was in the stable's roof for {under} frames");
    let out = s.horseback.as_ref().expect("fell off").feet();
    assert!(out.x > at.x + 2.0, "the horse mounted under a low roof was frozen there: {}", super::tests::horse_story(&s));
}
