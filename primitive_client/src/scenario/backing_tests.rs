//! **Walking backwards into things.** "Игрок может задом войти в блок":
//! backing up -- S, or the stick pulled back -- the player went into a wall
//! or a block, where walking forwards into the same wall they could not.
//!
//! Played here as a player plays it, against the real server with the
//! anticheat on: the back to a wall at nought, thirty and forty-five
//! degrees, at a walk and with the run key held (a run is forwards only, so
//! held backwards it is a walk -- `physics::sprints_toward`), looking ahead
//! and looking down at the feet; the back into a corner; and the back into
//! a step, a slab, a lean-to, a table and a chest. Every frame asks three
//! things of what the collider walks into (`physics::solids_in`):
//!
//! * **the collider** -- the square the physics moves -- is in none of it;
//! * **the eye**, and the near plane round it, is in none of it;
//! * **the body drawn under the eye** (`OwnBody`) is in none of it: its
//!   trunk at every frame, and the whole of it -- boots, hands, everything
//!   drawn -- once the player has come to a stop. A foot or a hand in
//!   mid-swing reaches further behind the hips than the collider does, and
//!   may brush a face for a stride; how far is printed, and is the stride's
//!   (`OwnBody::stand_clear`).
//!
//! The third is the one that went red. The collider has no front and was
//! never in the wall; the eye is at its middle and never was either. The
//! figure under the eye is stood back off the collider along the way it
//! faces (`own_body::SHOULDERS_INSIDE_THE_FRAME`, 0.41 at ninety degrees),
//! so with the collider against a wall behind, the figure's heels, calves
//! and back were up to a third of a block inside it -- and a look down
//! found the player's legs going into the wall. Forwards the figure is
//! behind the eye, which is why only backwards did it.
//!
//! There is no crouch key in this game; the one crouch is the figure's at
//! work at its feet, which stands it further back still, and the look down
//! here is where that is measured.

use super::*;
use glam::Vec3;
use primitive_shared::dig::lowered;
use primitive_shared::types as t;

/// How far into something a corner of the drawn body may be and still be
/// called out of it: under the gap `room_behind` leaves off a wall's face.
const BODY_SLACK: f32 = 0.015;

/// How far the near plane reaches round the eye (`Camera::z_near`), with the
/// corners of the frame at the widest field a player can set.
const NEAR_REACH: f32 = 0.09;

/// The worst of one backing-up, each as how deep into something it went.
#[derive(Debug, Default)]
struct Worst {
    collider: f32,
    eye: f32,
    /// Any corner of the body, at any frame: a foot or a hand in mid-swing
    /// included. Told, not held to `BODY_SLACK` (see `OwnBody::stand_clear`).
    body: f32,
    /// Where the deepest corner of the body was, from the feet, and the frame.
    body_at: Option<(Vec3, usize)>,
    /// The torso -- the box no stride swings -- at any frame,
    /// moving or not, where standing it back put it.
    trunk: f32,
    trunk_at: Option<(Vec3, usize)>,
    /// Every corner standing it back put in something, once the player has
    /// stood still for half a second.
    standing: f32,
    /// The furthest the feet got along the backing direction: proof the
    /// player reached what they were backing into.
    travelled: f64,
}

impl Worst {
    fn went_in(&self) -> bool {
        self.collider > 1e-3 || self.eye > 0.0 || self.trunk > BODY_SLACK || self.standing > BODY_SLACK
    }
}

/// How deep `p` is inside the box, or nothing when it is not (touching is
/// not inside).
fn depth_in(p: Vec3, (bmin, bmax): (Vec3, Vec3)) -> Option<f32> {
    let depth = (0..3).map(|a| (p[a] - bmin[a]).min(bmax[a] - p[a])).fold(f32::MAX, f32::min);
    (depth > 0.0).then_some(depth)
}

/// How deep two boxes overlap, along the least of the three axes.
fn overlap((amin, amax): (Vec3, Vec3), (bmin, bmax): (Vec3, Vec3)) -> f32 {
    (0..3).map(|a| amax[a].min(bmax[a]) - amin[a].max(bmin[a])).fold(f32::MAX, f32::min).max(0.0)
}

/// The deepest of `points` in anything solid round them **but the floor the
/// feet are on** -- a sole planted a hair into the turf is the stride's, and
/// is the same walking forwards.
fn deepest(s: &Scenario, points: &[Vec3], floor: f32) -> Option<(f32, Vec3)> {
    let (mut low, mut high) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
    for &p in points {
        low = low.min(p);
        high = high.max(p);
    }
    let boxes = crate::logic::physics::solids_in(&s.chunks, low - Vec3::splat(0.1), high + Vec3::splat(0.1));
    let mut worst: Option<(f32, Vec3)> = None;
    for &p in points {
        for &b in boxes.iter().filter(|(_, bmax)| bmax.y > floor + 0.01) {
            if let Some(d) = depth_in(p, b) {
                if worst.is_none_or(|(w, _)| d > w) {
                    worst = Some((d, p));
                }
            }
        }
    }
    worst
}

/// Stands at `start` facing `yaw`, looking `pitch` down, holds the back key
/// (and the run key, if `run`) for `seconds` and then lets go for a second,
/// reading every frame.
fn back_into(s: &mut Scenario, start: (f64, f64, f64), yaw: f32, pitch: f32, run: bool, seconds: f32) -> Worst {
    s.stand_at(start);
    s.face(yaw);
    s.camera.pitch = pitch;
    s.frames(20);
    let from = s.feet();
    let back = -glam::DVec3::new(f64::from(yaw.cos()), 0.0, f64::from(yaw.sin()));
    s.hold(Action::Back);
    if run {
        s.hold(Action::Sprint);
    }
    let mut worst = Worst::default();
    let half = primitive_shared::geometry::PLAYER_HALF_WIDTH;
    let held = (seconds / FRAME) as usize;
    let mut still_for = 0;
    for frame in 0..held + 60 {
        if frame == held {
            s.release_all();
        }
        s.frame();
        let feet = s.feet().as_vec3();
        let collider = (feet - Vec3::new(half, 0.0, half), feet + Vec3::new(half, primitive_shared::geometry::PLAYER_HEIGHT, half));
        let eye = s.camera.position.as_vec3();
        let near = (eye - Vec3::splat(NEAR_REACH), eye + Vec3::splat(NEAR_REACH));
        for b in crate::logic::physics::solids_in(&s.chunks, collider.0 - Vec3::ONE, collider.1 + Vec3::ONE) {
            worst.collider = worst.collider.max(overlap(collider, b));
            worst.eye = worst.eye.max(overlap(near, b));
        }
        still_for = if s.player.horizontal_speed() < 0.05 { still_for + 1 } else { 0 };
        let corners = super::tests::own_body_corners(s);
        // **Only what standing the body back carried in.** A corner that is
        // in something with the body on the collider -- an elbow at a wall
        // beside, a hand held out into a corner's other wall -- is there
        // walking forwards too, and is not this bug.
        let off = s.own_body.stood_off().unwrap_or(Vec3::ZERO);
        let carried: Vec<Vec3> = corners.iter().copied().filter(|&p| deepest(s, &[p - off], feet.y).is_none()).collect();
        let trunk: Vec<Vec3> = s
            .own_body
            .drawn_torso()
            .into_iter()
            .flatten()
            .filter(|&p| deepest(s, &[p - off], feet.y).is_none())
            .collect();
        if let Some((d, p)) = deepest(s, &trunk, feet.y) {
            if d > worst.trunk {
                worst.trunk = d;
                worst.trunk_at = Some((p - feet, frame));
            }
        }
        if still_for >= 30 {
            if let Some((d, _)) = deepest(s, &carried, feet.y) {
                worst.standing = worst.standing.max(d);
            }
        }
        if let Some((d, p)) = deepest(s, &corners, feet.y) {
            if d > worst.body {
                worst.body = d;
                worst.body_at = Some((p - feet, frame));
            }
        }
        worst.travelled = worst.travelled.max((s.feet() - from).dot(back));
    }
    assert!(still_for >= 30, "the player never came to a stop");
    worst
}

/// The body's corners as small white boxes, for a picture: the offscreen
/// renderer draws blocks and animals, not the player's own figure, so its
/// faces are drawn as a grid of specks (`Scenario::shot_with`).
fn body_specks(s: &Scenario) -> Vec<(glam::DVec3, f32, BlockId)> {
    let corners = super::tests::own_body_corners(s);
    let mut specks = Vec::new();
    for quad in corners.chunks_exact(4) {
        const N: usize = 7;
        for i in 0..=N {
            for j in 0..=N {
                let (u, v) = (i as f32 / N as f32, j as f32 / N as f32);
                let p = quad[0].lerp(quad[1], u).lerp(quad[3].lerp(quad[2], u), v);
                specks.push((p.as_dvec3(), 0.018, t::BLOCK_WOOL));
            }
        }
    }
    specks
}

/// Photographs the body against what is behind it from beside, at the
/// height of its knees, and from the eye looking down; the scenario's own
/// camera put back after.
fn photograph(s: &mut Scenario, name: &str, side: Vec3) {
    let specks = body_specks(s);
    let kept = (s.camera.position, s.camera.yaw, s.camera.pitch);
    let look_down = kept.2.min(-1.1);
    s.camera.pitch = look_down;
    s.shot_with(&format!("backing/{name}-eye"), &specks);
    let feet = s.feet();
    let ahead = Vec3::new(kept.1.cos(), 0.0, kept.1.sin());
    // Along the wall's face, where what is behind the face is hidden by it,
    // and from in front and to the side, the body against what it backed into.
    for (view, from) in [("side", side * 2.6 + Vec3::Y * 1.1), ("front", side * 1.5 + ahead * 1.7 + Vec3::Y * 1.3)] {
        let from = feet + from.as_dvec3();
        let at = feet + glam::DVec3::Y * 0.7;
        let dir = (at - from).as_vec3().normalize();
        s.camera.position = from;
        s.camera.yaw = dir.z.atan2(dir.x);
        s.camera.pitch = dir.y.asin();
        s.shot_with(&format!("backing/{name}-{view}"), &specks);
    }
    (s.camera.position, s.camera.yaw, s.camera.pitch) = kept;
}

/// One fixture: what is built, where the player starts, which way they face.
struct Fixture {
    name: &'static str,
    yaw: f32,
    pitch: f32,
    run: bool,
    start: (f64, f64, f64),
    /// Which way to photograph it from, across the backing direction.
    side: Vec3,
    seconds: f32,
}

fn play(s: &mut Scenario, fixture: &Fixture) -> Worst {
    let worst = back_into(s, fixture.start, fixture.yaw, fixture.pitch, fixture.run, fixture.seconds);
    println!(
        "[backing] {:<24} travelled {:.2}, collider {:.3}, eye {:.3}, torso {:.3} at {:?}, standing {:.3}, any corner {:.3} at {:?}",
        fixture.name, worst.travelled, worst.collider, worst.eye, worst.trunk, worst.trunk_at, worst.standing, worst.body, worst.body_at
    );
    photograph(s, fixture.name, fixture.side);
    worst
}

#[test]
fn backing_into_a_wall_puts_neither_the_body_nor_the_eye_into_it() {
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    let g = GROUND;
    s.server().console_command("/time noon");
    s.stand_at(feet_on(x0 + 4, z));
    // A wall across the field, three high and thirteen long; the player
    // starts a block and a half in front of it with their back to it.
    s.fill((x0, g + 1, z - 6), (x0, g + 3, z + 6), t::BLOCK_STONE);
    let face = f64::from(x0 + 1);
    let start = (face + 1.6, f64::from(g + 1), f64::from(z) + 0.5);
    let side = Vec3::Z;
    let mut fixtures = Vec::new();
    for (degrees, run, pitch, name) in [
        (0.0f32, false, 0.0f32, "wall-0-walk"),
        (0.0, true, 0.0, "wall-0-run"),
        (0.0, false, -1.35, "wall-0-looking-down"),
        (30.0, false, 0.0, "wall-30-walk"),
        (30.0, true, -0.9, "wall-30-run-looking-down"),
        (45.0, false, 0.0, "wall-45-walk"),
        (-45.0, true, -1.35, "wall-45-run-looking-down"),
    ] {
        fixtures.push(Fixture { name, yaw: degrees.to_radians(), pitch, run, start, side, seconds: 2.0 });
    }
    let mut failures = Vec::new();
    for fixture in &fixtures {
        let worst = play(&mut s, fixture);
        assert!(worst.travelled > 0.8, "{}: the player never got back to the wall ({:.2})", fixture.name, worst.travelled);
        if worst.went_in() {
            failures.push(format!("{}: {worst:?}", fixture.name));
        }
    }
    assert!(failures.is_empty(), "backing into a wall went into it:\n{}", failures.join("\n"));
    assert!(s.corrections.is_empty(), "the server corrected the player: {:?}", s.corrections);
}

#[test]
fn backing_into_a_corner_a_step_a_slab_a_shelter_and_furniture_goes_into_none_of_them() {
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    let g = GROUND;
    s.server().console_command("/time noon");
    // In the middle of the stretch, so every fixture's chunk is sent.
    s.stand_at(feet_on(x0 + 22, z + 5));
    let y = f64::from(g + 1);
    let zc = f64::from(z) + 0.5;
    // Each fixture its own stretch of the field, eight blocks apart along x,
    // the player backing towards -x.
    let at = |i: i32| x0 + 8 * i;

    // A corner: a wall across, and one along it closing the near side.
    let corner = at(0);
    s.fill((corner, g + 1, z - 3), (corner, g + 3, z + 3), t::BLOCK_STONE);
    s.fill((corner, g + 1, z - 3), (corner + 4, g + 3, z - 3), t::BLOCK_STONE);
    // A row of steps, a row of slabs, a lean-to, a table and a chest.
    let step = at(1);
    s.fill((step, g + 1, z - 3), (step, g + 1, z + 3), t::BLOCK_COBBLESTONE_STAIRS);
    s.fill((step - 1, g + 1, z - 3), (step - 1, g + 3, z + 3), t::BLOCK_STONE);
    let slab = at(2);
    s.fill((slab - 1, g + 1, z - 3), (slab, g + 1, z + 3), lowered(t::BLOCK_STONE, 2));
    s.fill((slab - 2, g + 1, z - 3), (slab - 2, g + 3, z + 3), t::BLOCK_STONE);
    let shelter = at(3);
    s.build(&[((shelter, g + 1, z), t::BLOCK_LEAN_TO)]);
    let table = at(4);
    s.build(&[((table, g + 1, z), t::BLOCK_TABLE)]);
    let chest = at(5);
    s.build(&[((chest, g + 1, z), t::BLOCK_CHEST)]);

    let face = |x: i32| f64::from(x + 1);
    let fixtures = [
        // Into the corner square-on to its bisector, and half turned.
        Fixture {
            name: "corner-45",
            yaw: 45f32.to_radians(),
            pitch: 0.0,
            run: false,
            start: (face(corner) + 1.6, y, f64::from(z - 2) + 1.6),
            side: Vec3::new(1.0, 0.0, -1.0).normalize(),
            seconds: 2.0,
        },
        Fixture {
            name: "corner-30-looking-down",
            yaw: 30f32.to_radians(),
            pitch: -1.35,
            run: true,
            start: (face(corner) + 1.6, y, f64::from(z - 2) + 1.6),
            side: Vec3::new(1.0, 0.0, -1.0).normalize(),
            seconds: 2.0,
        },
        Fixture { name: "step", yaw: 0.0, pitch: -1.35, run: false, start: (face(step) + 1.6, y, zc), side: Vec3::Z, seconds: 2.0 },
        Fixture { name: "slab", yaw: 0.0, pitch: -1.35, run: false, start: (face(slab) + 1.6, y, zc), side: Vec3::Z, seconds: 2.0 },
        Fixture { name: "slab-30", yaw: 30f32.to_radians(), pitch: 0.0, run: true, start: (face(slab) + 1.6, y, zc), side: Vec3::Z, seconds: 2.0 },
        Fixture { name: "lean-to", yaw: 0.0, pitch: -1.35, run: false, start: (face(shelter) + 1.6, y, zc), side: Vec3::Z, seconds: 2.0 },
        Fixture { name: "table", yaw: 0.0, pitch: -1.35, run: false, start: (face(table) + 1.6, y, zc), side: Vec3::Z, seconds: 2.0 },
        Fixture { name: "chest", yaw: 0.0, pitch: -1.35, run: false, start: (face(chest) + 1.6, y, zc), side: Vec3::Z, seconds: 2.0 },
    ];
    let mut failures = Vec::new();
    for fixture in &fixtures {
        let worst = play(&mut s, fixture);
        assert!(worst.travelled > 0.6, "{}: the player never got back to it ({:.2})", fixture.name, worst.travelled);
        if worst.went_in() {
            failures.push(format!("{}: {worst:?}", fixture.name));
        }
    }
    assert!(failures.is_empty(), "backing into something went into it:\n{}", failures.join("\n"));
    assert!(s.corrections.is_empty(), "the server corrected the player: {:?}", s.corrections);
}
