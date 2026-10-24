//! **Walking backwards into things.** "Игрок может задом войти в блок":
//! backing up -- S, or the stick pulled back -- the player went into a wall
//! or a block, where walking forwards into the same wall they could not.
//! And then, with that mended by bringing the body forward out of the wall:
//! "если стоять рядом со стеной, то можно увидеть то, что на картинке" --
//! the shoulders across the bottom half of a look down.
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
//! * **nothing drawn of the body under the eye** (`OwnBody`) is in any of
//!   it: every triangle `build_into` hands the frame, sampled across its
//!   face, at every frame of the walk back and the stop.
//!
//! * **nothing of the body that would be drawn is left out** of it
//!   (`OwnBody::hidden`).
//!
//! And once the player has stopped with their back to it, looking ahead,
//! forty-five degrees down and eighty-nine: **the body fills no more of the
//! frame than in the same look from where they started**, a block and a
//! half out in the open, **or than a chest under the eye does** -- a fifth
//! at ninety-five degrees and over, a third at seventy, nothing looking
//! ahead.
//!
//! The third went red first. The collider has no front and was never in the
//! wall; the eye is at its middle and never was either. The figure under
//! the eye is stood back off the collider along the way it faces
//! (`own_body::SHOULDERS_INSIDE_THE_FRAME`, 0.41 at ninety degrees), so with
//! the collider against a wall behind, the figure's heels, calves and back
//! were up to a third of a block inside it. Then the last went red: the body
//! was brought forward until none of it was in the wall, which with the back
//! flat against one is the whole setback, and stood it under the eye. Then
//! the body stayed where it stood and what of it was in something was not
//! drawn, and the owner saw parts of the body go. Now it steps out of what is
//! round it, its pack pressed flat and its knees a little bent, leaning on
//! the wall (`OwnBody::keep_out_of_the_walls`), and the second half of the
//! fourth asks how much of a look a chest under the eye may fill.
//!
//! There is no crouch key in this game; the one crouch is the figure's at
//! work at its feet.

use super::*;
use glam::{Vec2, Vec3};
use primitive_shared::dig::lowered;
use primitive_shared::types as t;

/// How far into something a drawn point of the body may be and still be
/// called out of it: under the hair `physics::box_in_solid` calls touching.
const BODY_SLACK: f32 = 0.01;

/// How far the near plane reaches round the eye (`Camera::z_near`), with the
/// corners of the frame at the widest field a player can set.
const NEAR_REACH: f32 = 0.09;

/// How much more of the frame the body may cover against something than in
/// the open, as a share: a cell or two of `GRID` at the edge of a box.
const COVER_SLACK: f32 = 0.002;

/// The looks the frame is compared at, in degrees down.
const LOOKS: [f32; 3] = [0.0, 45.0, 89.0];

/// The worst of one backing-up, each as how deep into something it went.
#[derive(Debug, Default)]
struct Worst {
    collider: f32,
    eye: f32,
    /// Any point of any triangle of the body drawn, at any frame, and where
    /// it was from the feet, and the frame.
    drawn: f32,
    drawn_at: Option<(Vec3, usize)>,
    /// The furthest the feet got along the backing direction: proof the
    /// player reached what they were backing into.
    travelled: f64,
    /// How much of the frame the body covered at each of `LOOKS`, from where
    /// the player started and with their back to it.
    open: [f32; 3],
    backed: [f32; 3],
    /// What of the body that would be drawn was ever left out, by part.
    hidden: u32,
}

impl Worst {
    fn went_in(&self) -> bool {
        self.collider > 1e-3 || self.eye > 0.0 || self.drawn > BODY_SLACK || self.hidden != 0
    }

    /// More of the frame than in the open, past what a chest under the eye
    /// fills through a field `fov` high (degrees).
    fn shows_more(&self, fov: f32) -> bool {
        let most = |k: usize| -> f32 { if LOOKS[k] == 0.0 { 0.0 } else if fov >= 95.0 { 0.20 } else { 0.33 } };
        self.open.iter().zip(&self.backed).enumerate().any(|(k, (open, backed))| *backed > (open + COVER_SLACK).max(most(k)))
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
        for &b in boxes.iter().filter(|(_, bmax)| bmax.y > floor + 0.02) {
            if let Some(d) = depth_in(p, b) {
                if worst.is_none_or(|(w, _)| d > w) {
                    worst = Some((d, p));
                }
            }
        }
    }
    worst
}

/// The body as the frame draws it: its triangles, in world blocks.
fn drawn_triangles(s: &Scenario) -> Vec<[Vec3; 3]> {
    let (mut vertices, mut indices) = (Vec::new(), Vec::new());
    s.own_body.build_into(Vec3::ZERO, &primitive_shared::lighting::LightMap::new(), &mut vertices, &mut indices);
    indices.chunks_exact(3).map(|tri| [0, 1, 2].map(|k| Vec3::from(vertices[tri[k] as usize].position))).collect()
}

/// Points across every drawn triangle of the body, six to an edge.
fn drawn_points(s: &Scenario) -> Vec<Vec3> {
    let mut points = Vec::new();
    for [a, b, c] in drawn_triangles(s) {
        for i in 0..=6 {
            for j in 0..=(6 - i) {
                points.push(a + (b - a) * (i as f32 / 6.0) + (c - a) * (j as f32 / 6.0));
            }
        }
    }
    points
}

/// The frame's grid the body is filled into: sixteen by nine.
const GRID: (usize, usize) = (160, 90);

/// **What share of the frame the drawn body covers**, through the
/// scenario's camera as it stands: every triangle clipped at the near plane,
/// laid on a sixteen-by-nine frame and filled into `GRID`.
fn cover(s: &Scenario) -> f32 {
    let (yaw, pitch) = (s.camera.yaw, s.camera.pitch);
    let eye = s.camera.position.as_vec3();
    let look = Vec3::new(yaw.cos() * pitch.cos(), pitch.sin(), yaw.sin() * pitch.cos());
    let view = glam::Mat4::look_to_rh(eye, look, Vec3::Y);
    let half = (s.camera.fov_y_radians * 0.5).tan();
    const NEAR: f32 = 0.05;
    let mut filled = vec![false; GRID.0 * GRID.1];
    for tri in drawn_triangles(s) {
        // Clipped at the near plane in view space, then onto the screen.
        let seen: Vec<Vec3> = tri.iter().map(|p| view.transform_point3(*p)).collect();
        let mut clipped = Vec::new();
        for i in 0..3 {
            let (p, q) = (seen[i], seen[(i + 1) % 3]);
            let (dp, dq) = (-p.z - NEAR, -q.z - NEAR);
            if dp >= 0.0 {
                clipped.push(p);
            }
            if (dp >= 0.0) != (dq >= 0.0) {
                clipped.push(p.lerp(q, dp / (dp - dq)));
            }
        }
        if clipped.len() < 3 {
            continue;
        }
        let poly: Vec<Vec2> = clipped.iter().map(|p| Vec2::new(p.x / (-p.z * half * 16.0 / 9.0), p.y / (-p.z * half))).collect();
        let inside = |p: Vec2| {
            let sides: Vec<f32> = (0..poly.len()).map(|i| (poly[(i + 1) % poly.len()] - poly[i]).perp_dot(p - poly[i])).collect();
            sides.iter().all(|&d| d >= 0.0) || sides.iter().all(|&d| d <= 0.0)
        };
        for row in 0..GRID.1 {
            for col in 0..GRID.0 {
                let cell = row * GRID.0 + col;
                let p = Vec2::new((col as f32 + 0.5) / GRID.0 as f32 * 2.0 - 1.0, (row as f32 + 0.5) / GRID.1 as f32 * 2.0 - 1.0);
                if !filled[cell] && inside(p) {
                    filled[cell] = true;
                }
            }
        }
    }
    filled.iter().filter(|&&f| f).count() as f32 / filled.len() as f32
}

/// How much of the frame the body covers at each of `LOOKS`, a second
/// after the look is taken, standing still: the arms follow a look down on
/// a spring (`own_body::HAND_FOLLOW`). The look `pitch` put back after.
fn covers(s: &mut Scenario, pitch: f32) -> [f32; 3] {
    let mut out = [0.0; 3];
    for (k, down) in LOOKS.iter().enumerate() {
        s.camera.pitch = -down.to_radians();
        s.frames(60);
        out[k] = cover(s);
    }
    s.camera.pitch = pitch;
    out
}

/// Stands at `start` facing `yaw`, measures the frame at each of `LOOKS`,
/// looks `pitch` down, holds the back key (and the run key, if `run`) for
/// `seconds` and then lets go for a second, reading every frame; and
/// measures the frame again where it stopped.
fn back_into(s: &mut Scenario, start: (f64, f64, f64), yaw: f32, pitch: f32, run: bool, seconds: f32) -> Worst {
    s.stand_at(start);
    s.face(yaw);
    s.frames(20);
    let mut worst = Worst { open: covers(s, pitch), ..Worst::default() };
    s.frames(20);
    let from = s.feet();
    let back = -glam::DVec3::new(f64::from(yaw.cos()), 0.0, f64::from(yaw.sin()));
    s.hold(Action::Back);
    if run {
        s.hold(Action::Sprint);
    }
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
        if let Some((d, p)) = deepest(s, &drawn_points(s), feet.y) {
            if d > worst.drawn {
                worst.drawn = d;
                worst.drawn_at = Some((p - feet, frame));
            }
        }
        worst.travelled = worst.travelled.max((s.feet() - from).dot(back));
        worst.hidden |= s.own_body.hidden();
    }
    assert!(still_for >= 30, "the player never came to a stop");
    worst.backed = covers(s, pitch);
    // ...and nothing drawn in anything at those looks either.
    for down in LOOKS {
        s.camera.pitch = -down.to_radians();
        s.frames(30);
        let feet = s.feet().as_vec3();
        if let Some((d, p)) = deepest(s, &drawn_points(s), feet.y) {
            if d > worst.drawn {
                worst.drawn = d;
                worst.drawn_at = Some((p - feet, usize::MAX));
            }
        }
    }
    s.camera.pitch = pitch;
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
        "[backing] {:<24} travelled {:.2}, collider {:.3}, eye {:.3}, drawn body {:.3} at {:?}, frame covered at 0/45/89 down: open {:.3?}, backed {:.3?}",
        fixture.name, worst.travelled, worst.collider, worst.eye, worst.drawn, worst.drawn_at, worst.open, worst.backed
    );
    photograph(s, fixture.name, fixture.side);
    worst
}

#[test]
fn backing_into_a_wall_puts_neither_the_body_nor_the_eye_into_it_nor_more_of_the_body_into_the_frame() {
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
        if worst.went_in() || worst.shows_more(s.camera.fov_y_radians.to_degrees().round()) {
            failures.push(format!("{}: {worst:?}", fixture.name));
        }
    }
    assert!(failures.is_empty(), "backing into a wall went into it, or showed more of the body than the open:\n{}", failures.join("\n"));
    assert!(s.corrections.is_empty(), "the server corrected the player: {:?}", s.corrections);
}

#[test]
fn backing_into_a_corner_a_step_a_slab_a_shelter_and_furniture_goes_into_none_of_them_and_shows_no_more_body() {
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
        if worst.went_in() || worst.shows_more(s.camera.fov_y_radians.to_degrees().round()) {
            failures.push(format!("{}: {worst:?}", fixture.name));
        }
    }
    assert!(failures.is_empty(), "backing into something went into it, or showed more of the body than the open:\n{}", failures.join("\n"));
    assert!(s.corrections.is_empty(), "the server corrected the player: {:?}", s.corrections);
}

/// How far the drawn torso moved, against the feet it is drawn from, over
/// the frames `dig` takes to break `cell` from where the player stands --
/// a block in front at the shins, or the one under the feet -- and what
/// share of a look straight down the body covered at its most.
fn torso_through_a_dig(s: &mut Scenario, cell: (i32, i32, i32)) -> (f32, usize) {
    let found = [0.5f64, 0.3, 0.7].into_iter().any(|up| {
        s.look_at(DVec3::new(f64::from(cell.0) + 0.5, f64::from(cell.1) + up, f64::from(cell.2) + 0.5));
        s.frame();
        s.aimed().map(|(at, _)| at) == Some(cell)
    });
    assert!(found, "{cell:?} could not be aimed at");
    // The look settled, the body turned to it and the arms after it.
    s.frames(60);
    let drawn_from = |s: &Scenario| (s.player.position - s.trail()).as_vec3();
    let start = s.own_body.drawn_torso().expect("a body").map(|c| c - drawn_from(s));
    s.input.breaking = true;
    let (mut moved, mut frames) = (0.0f32, 0);
    // **Between the drops of the ground under the feet**: a quarter dug
    // underfoot is the feet going down into a pit, its sides at the heels
    // of a figure stood back behind the eye, and the figure steps out of
    // them (`OwnBody::keep_out_of_the_walls`) -- once, eased, a third of a
    // second after the drop. Every stroke between is asked to move nothing.
    const SETTLES: usize = 20;
    let (mut start, mut last_y, mut since_drop) = (start, s.player.position.y, usize::MAX);
    while s.block(cell).is_some_and(|b| b != t::BLOCK_AIR) && frames < 20 * 60 {
        s.frame();
        frames += 1;
        let now = s.own_body.drawn_torso().expect("a body").map(|c| c - drawn_from(s));
        if (s.player.position.y - last_y).abs() > 1e-4 {
            since_drop = 0;
        }
        last_y = s.player.position.y;
        since_drop = since_drop.saturating_add(1);
        if since_drop <= SETTLES {
            start = now;
            continue;
        }
        moved = start.iter().zip(&now).map(|(a, b)| a.distance(*b)).fold(moved, f32::max);
    }
    s.input.breaking = false;
    assert!(s.block(cell).is_none_or(|b| b == t::BLOCK_AIR), "{cell:?} would not break in twenty seconds");
    (moved, frames)
}

/// **Breaking a block moves the arms and never the body under the eye** --
/// "иногда при ломании тело будто вперёд отодвигается". Played against the
/// real server with a pick: a block of dirt in front at the shins and the
/// ground under the feet, dug out in the open and with the back to a wall,
/// every frame of it. The torso, against the feet it is drawn from, stays
/// where it stood before the first stroke -- and underfoot, where it
/// stood a third of a second after the ground under the feet last went
/// down a quarter: in a pit a block across, a figure stood back behind the
/// eye has its heels in the pit's side, and steps out of it once.
///
/// Red two ways. Underfoot, in the open and at the wall alike, by 0.12: the
/// ground being dug goes down a quarter at a time, each quarter is a short
/// fall and a landing, and the air and the landing dropped the chest the
/// figure is stood back by (`own_body::still_under_the_blow`). And at the
/// wall with the body brought forward out of it: the room behind was
/// measured off the blow's own rig, whose trunk leans and twists into every
/// stroke and swings the pack back, so each stroke pulled the whole figure a
/// tenth of a block forward under the eye
/// (`own_body`'s `a_blow_at_a_wall_moves_the_arms_and_never_the_body`).
#[test]
fn breaking_a_block_in_front_or_underfoot_never_moves_the_body_at_a_wall_or_in_the_open() {
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    let g = GROUND;
    s.server().console_command("/time noon");
    s.stand_at(feet_on(x0 + 10, z));
    s.give(t::BLOCK_STONE_PICKAXE, 1);
    s.select(t::BLOCK_STONE_PICKAXE);
    // A wall three high across the field at x0, and the open twenty blocks on.
    s.fill((x0, g + 1, z - 3), (x0, g + 3, z + 3), t::BLOCK_STONE);
    let mut failures = Vec::new();
    for (place, feet_x) in [("open", f64::from(x0 + 20) + 0.5), ("wall", f64::from(x0 + 1) + primitive_shared::geometry::PLAYER_HALF_WIDTH as f64 + 0.01)] {
        let under = (feet_x.floor() as i32, g, z);
        let ahead = (under.0 + 1, g + 1, z);
        s.build(&[(ahead, t::BLOCK_DIRT)]);
        for (what, cell) in [("ahead", ahead), ("underfoot", under)] {
            s.stand_at((feet_x, f64::from(g + 1), f64::from(z) + 0.5));
            s.face(0.0);
            s.frames(30);
            let (moved, frames) = torso_through_a_dig(&mut s, cell);
            println!("[dig] {place} {what}: {frames} frames, the torso moved {moved:.4} against the feet");
            if moved > 1e-3 {
                failures.push(format!("{place}, {what}: the torso moved {moved:.3} in {frames} frames"));
            }
            // The ground put back for the next.
            s.build(&[(under, t::BLOCK_DIRT)]);
        }
    }
    assert!(failures.is_empty(), "digging moved the body:\n{}", failures.join("\n"));
}
