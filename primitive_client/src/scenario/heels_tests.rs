//! **The body behind the eye is part of the player** (`primitive_shared::
//! heels`): "игрок будто висит в воздухе от первого лица, когда стоит у стены
//! или в углу, сильнее присев", and the owner's answer, "просто передвигать
//! игрока".
//!
//! Played as a player plays it, against the real server with the anticheat
//! on, the figure under the eye stepped as `run` steps it and its heels
//! handed to the collider (`OwnBody::heels`): backing into a wall on the
//! feet and crouched, square and at a slant; turning round with the back to
//! a wall and in a corner; walking a corridor and a doorway a block wide in
//! all four directions, forwards, backwards and sideways, and turning round
//! in the corridor; sneaking along a ledge a block wide with the back to the
//! rock and the drop in front; and backing up and down a staircase.
//!
//! Every frame asks that the collider is in nothing, and at the end that the
//! server corrected nobody and that **no box of the figure is in anything**
//! (`OwnBody::left_out_for_test`, what `leave_out_the_buried` found): the
//! figure the eye sees at a wall is the figure it sees in a field.
//!
//! `PRIMITIVE_SCENARIO_NO_HEELS=1` is the collider without its heels from the
//! same binary: every wall case then ends with the figure's back and heels
//! in the stone.
//!
//! There is no stop at a ledge's lip for a crouch in this game; what the
//! ledge asks is that the push off a wall never puts a body over the drop.

use super::*;
use glam::Vec3;
use primitive_shared::geometry::{PLAYER_HALF_WIDTH, PLAYER_HEIGHT};
use primitive_shared::heels::{HEELS_HALF_SPAN, HEELS_REACH, HEELS_REACH_CROUCHED, PEG_HALF};
use primitive_shared::types as t;
use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, PI};

fn no_corrections(s: &Scenario) {
    assert!(s.corrections.is_empty(), "the server corrected the player: {:?}", s.corrections);
}

#[test]
fn looking_down_at_a_block_edge_keeps_the_same_torso_and_legs_as_on_level_ground() {
    use crate::logic::player_model::{SHIN_LEFT, TORSO};
    let mut s = Scenario::new();
    let (x, z) = FIELD;
    // Subscribe to this patch of ground before asking the server to edit it.
    s.stand_at(feet_on(x + 2, z));
    s.build(&[((x, GROUND + 1, z), t::BLOCK_STONE)]);
    s.stand_at((f64::from(x) - 0.12, f64::from(GROUND + 2), f64::from(z) - 0.12));
    s.face(0.0);
    s.camera.pitch = -89f32.to_radians();
    s.camera.fov_y_radians = 110f32.to_radians();
    for low in [false, true] {
        stance(&mut s, low);
        assert!((s.feet().y - f64::from(GROUND + 2)).abs() < 0.01);
        let boxes = s.own_body.drawn_boxes(s.feet().as_vec3());
        assert!(boxes.iter().any(|(p, _)| *p == SHIN_LEFT));
        // A missing tread behind the eye doesn't remove the torso from the
        // figure: the usual camera transform decides how much of it is seen.
        assert!(boxes.iter().any(|(p, _)| *p == TORSO));
    }
}

fn press_crouch(s: &mut Scenario) {
    s.hold(Action::Rein);
    s.frame();
    s.release(Action::Rein);
}

/// Crouched or up, as asked, and the figure with it: the server says the
/// posture back a round trip later.
fn stance(s: &mut Scenario, crouched: bool) {
    if s.player.crouched != crouched {
        press_crouch(s);
    }
    s.seconds(0.6);
    assert_eq!(s.player.crouched, crouched, "the crouch key did not take");
    assert_eq!(s.own_body.heels().map(|heels| heels.crouched), Some(crouched), "the figure is not {}", if crouched { "crouched" } else { "up" });
}

/// How deep the collider is in anything solid, along the least axis.
fn collider_in(s: &Scenario) -> f32 {
    let feet = s.feet().as_vec3();
    let high = if s.player.crouched { primitive_shared::geometry::CROUCH_HEIGHT } else { PLAYER_HEIGHT };
    let (min, max) = (feet - Vec3::new(PLAYER_HALF_WIDTH, 0.0, PLAYER_HALF_WIDTH), feet + Vec3::new(PLAYER_HALF_WIDTH, high, PLAYER_HALF_WIDTH));
    crate::logic::physics::solids_in(&s.chunks, min - Vec3::ONE, max + Vec3::ONE)
        .into_iter()
        .map(|(bmin, bmax)| (0..3).map(|a| max[a].min(bmax[a]) - min[a].max(bmin[a])).fold(f32::MAX, f32::min).max(0.0))
        .fold(0.0, f32::max)
}

/// Frames with the keys as they are, the collider asked every one of them;
/// the deepest it was in anything.
fn frames_watched(s: &mut Scenario, seconds: f32) -> f32 {
    let mut worst = 0.0f32;
    for _ in 0..(seconds / FRAME) as usize {
        s.frame();
        worst = worst.max(collider_in(s));
    }
    worst
}

/// **What of the figure is in anything**, settled at a look ahead, 45 and 89
/// degrees down, a second each: the boxes `leave_out_the_buried` found, as
/// bits, or nought.
fn figure_in_anything(s: &mut Scenario) -> u32 {
    let mut found = 0;
    for down in [0.0f32, 45.0, 89.0] {
        s.camera.pitch = -down.to_radians();
        s.seconds(1.0);
        let buried = s.own_body.left_out_for_test();
        if buried != 0 {
            let (mut vertices, mut indices) = (Vec::new(), Vec::new());
            s.own_body.build_buried_into(s.feet().as_vec3(), &primitive_shared::lighting::LightMap::new(), &mut vertices, &mut indices);
            assert!(!indices.is_empty(), "body parts {buried:#x} lost from the first-person pass looking {down} degrees down");
        }
        found |= buried;
    }
    s.camera.pitch = 0.0;
    found
}

/// How far behind the eye the heels reach toward a wall square across `-X`
/// for a body facing `yaw`: the back corner nearest it, and the peg's own
/// half (`Heels::pegs`).
fn reach_toward_minus_x(yaw: f32, crouched: bool) -> f32 {
    let reach = if crouched { HEELS_REACH_CROUCHED } else { HEELS_REACH };
    reach * yaw.cos() + HEELS_HALF_SPAN * yaw.sin().abs() + PEG_HALF
}

/// **Backing into a wall, on the feet and crouched, square on and at a
/// slant**: the player stops where the figure's heels and back meet the
/// wall -- the soles on the floor, the server silent, and nothing of the
/// figure in the stone at a look ahead, 45 and 89 degrees down.
#[test]
fn backing_into_a_wall_on_the_feet_or_crouched_stops_the_player_where_the_figure_meets_it() {
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    let g = GROUND;
    s.server().console_command("/time noon");
    s.stand_at(feet_on(x0 + 4, z));
    s.fill((x0, g + 1, z - 14), (x0, g + 3, z + 14), t::BLOCK_STONE);
    s.seconds(0.5);
    let face = f64::from(x0 + 1);
    let mut failures = Vec::new();
    for crouched in [false, true] {
        for degrees in [0.0f32, 30.0, -45.0] {
            let yaw = degrees.to_radians();
            s.stand_at((face + 2.0, f64::from(g + 1), f64::from(z) + 0.5));
            s.face(yaw);
            stance(&mut s, crouched);
            s.hold(Action::Back);
            let inside = frames_watched(&mut s, 3.0);
            s.release_all();
            let inside = inside.max(frames_watched(&mut s, 0.5));
            let off = (s.feet().x - face) as f32;
            let wanted = reach_toward_minus_x(yaw, crouched);
            let soles = (s.feet().y - f64::from(g + 1)).abs();
            let found = figure_in_anything(&mut s);
            let what = format!("{} at {degrees} degrees", if crouched { "crouched" } else { "standing" });
            println!("[heels] backed {what}: the eye {off:.3} off the wall (the heels want {wanted:.3}), soles {soles:.4} off the floor, figure in the wall {found:#x}, collider in {inside:.4}");
            if (off - wanted).abs() > 0.02 {
                failures.push(format!("{what}: stopped {off:.3} off the wall, the heels reach {wanted:.3}"));
            }
            if soles > 1e-3 || !s.player.grounded {
                failures.push(format!("{what}: the soles {soles:.3} off the floor"));
            }
            if found != 0 {
                failures.push(format!("{what}: the figure is in the wall ({found:#x})"));
            }
            if inside > 1e-3 {
                failures.push(format!("{what}: the collider went {inside:.3} into the wall"));
            }
        }
    }
    assert!(failures.is_empty(), "backing into a wall:\n{}", failures.join("\n"));
    no_corrections(&s);
}

/// One half turn on the spot from `from` to `to`, at half a turn a second,
/// then a second and a half still: the most the feet moved in a frame, and
/// how deep the collider was in anything.
fn turn_round(s: &mut Scenario, from: f32, to: f32) -> (f32, f32) {
    s.face(from);
    s.seconds(1.0);
    let frames = (1.0 / FRAME) as usize;
    let (mut most, mut inside) = (0.0f32, 0.0f32);
    let mut last = s.feet();
    for k in 0..frames + (1.5 / FRAME) as usize {
        s.camera.yaw = from + (to - from) * ((k + 1) as f32 / frames as f32).min(1.0);
        s.frame();
        let moved = (s.feet() - last).with_y(0.0).length() as f32;
        most = most.max(moved);
        inside = inside.max(collider_in(s));
        last = s.feet();
    }
    (most, inside)
}

/// Turning in place must not walk the player away from a wall or corner.
#[test]
fn turning_round_against_a_wall_or_in_a_corner_keeps_the_player_in_place() {
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    let g = GROUND;
    s.server().console_command("/time noon");
    s.stand_at(feet_on(x0 + 6, z));
    // A wall across, and a second along it closing its near end: a corner
    // at (x0 + 1, z - 3) on the inside.
    s.fill((x0, g + 1, z - 4), (x0, g + 3, z + 8), t::BLOCK_STONE);
    s.fill((x0, g + 1, z - 4), (x0 + 6, g + 3, z - 4), t::BLOCK_STONE);
    s.seconds(0.5);
    let face = f64::from(x0 + 1);
    let side = f64::from(z - 3);
    let light = primitive_shared::lighting::LightMap::new();
    let check_mesh = |s: &Scenario| {
        let mut hands = crate::logic::own_body::FirstPersonHands::default();
        let (mut vertices, mut indices) = (Vec::new(), Vec::new());
        let origin = Vec3::new(face as f32, g as f32, side as f32);
        s.own_body.build_view_body_into(origin, &light, &mut vertices, &mut indices, &mut hands);
        assert!(!vertices.is_empty());
        assert!(vertices.iter().all(|v| v.position[0] >= 0.0 && v.position[2] >= 0.0), "visible body entered the wall");
    };
    let tolerance = 1e-3;
    let mut failures = Vec::new();
    for crouched in [false, true] {
        let what = if crouched { "crouched" } else { "standing" };
        // The wall: facing it, pressed against it, then turned round.
        // The figure comes round to face the wall first (it turns on the
        // spot at its own pace, `player_pose::TURN_RATE`), and the player is
        // put back against the wall after it has.
        let against = (face + 0.31, f64::from(g + 1), f64::from(z + 3) + 0.5);
        s.stand_at(against);
        s.face(PI);
        stance(&mut s, crouched);
        s.seconds(1.0);
        s.stand_at(against);
        s.seconds(0.3);
        let before = s.feet();
        let (most, inside) = turn_round(&mut s, PI, 0.0);
        check_mesh(&s);
        let off = (s.feet().x - face) as f32;
        let found = figure_in_anything(&mut s);
        println!("[heels] turned at the wall {what}: the eye {off:.3} off it, from {:.3}; the most in a frame {most:.4}, collider in {inside:.4}, figure in the wall {found:#x}", before.x - face);
        if (s.feet() - before).length() > 1e-3 {
            failures.push(format!("wall, {what}: the eye {off:.3} off the wall, the figure in it {found:#x}"));
        }
        if most > tolerance || inside > 1e-3 {
            failures.push(format!("wall, {what}: moved {most:.4} in a frame, the collider {inside:.4} into something"));
        }
        // Out along the way the figure faces, and the figure comes round
        // behind the look (`player_pose::TURN_FROM`): for part of the turn
        // it faces the wall at a slant, and the step out of its way slants
        // with it -- a few hundredths along the wall, never up it.
        if (s.feet().z - before.z).abs() > 0.1 || (s.feet().y - before.y).abs() > 1e-3 {
            failures.push(format!("wall, {what}: moved along the wall or up it, {:?} from {before:?}", s.feet()));
        }
        // The corner: square into it, then out of it.
        s.stand_at((face + 0.31, f64::from(g + 1), side + 0.31));
        s.seconds(0.3);
        let before = s.feet();
        let (most, inside) = turn_round(&mut s, -3.0 * FRAC_PI_4, FRAC_PI_4);
        check_mesh(&s);
        let off = ((s.feet().x - face) as f32, (s.feet().z - side) as f32);
        let found = figure_in_anything(&mut s);
        println!("[heels] turned in the corner {what}: the eye {off:.3?} off its walls; the most in a frame {most:.4}, collider in {inside:.4}, figure in the walls {found:#x}");
        if (s.feet() - before).length() > 1e-3 || most > tolerance || inside > 1e-3 {
            failures.push(format!("corner, {what}: off {off:.3?}, moved {most:.4} in a frame, collider {inside:.4} in, figure in the walls {found:#x}"));
        }
    }
    assert!(failures.is_empty(), "turning round with the back to a wall:\n{}", failures.join("\n"));
    no_corrections(&s);
}

/// Walks with `key` held facing `yaw` from `start` until the feet are past
/// `done` or `seconds` run out: whether they got there, and how deep the
/// collider ever was in anything.
fn walk_through(s: &mut Scenario, start: (f64, f64, f64), yaw: f32, key: Action, seconds: f32, done: impl Fn(&Scenario) -> bool) -> (bool, f32) {
    s.stand_at(start);
    s.face(yaw);
    s.seconds(0.3);
    s.hold(key);
    let mut inside = 0.0f32;
    let mut through = false;
    for _ in 0..(seconds / FRAME) as usize {
        s.frame();
        inside = inside.max(collider_in(s));
        if done(s) {
            through = true;
            break;
        }
    }
    s.release_all();
    s.seconds(0.2);
    (through, inside)
}

/// A way through: its name, where the walk starts, the way along it, which
/// axis it runs on (0 X, 2 Z) and where along that axis its far end is.
type Passage = (&'static str, (f64, f64, f64), f32, usize, f64);

/// **A corridor and a doorway a block wide are walked through every way**:
/// along X and along Z, both ways along each, forwards, backwards and
/// sideways -- facing a side wall, the body's back to the other -- on the
/// feet and crouched. And turning round in the corridor's middle: on the
/// feet the figure fits across it (0.3 in front, 0.53 behind) and is
/// stepped clear; crouched it does not (0.77 behind), and the player goes no
/// further than the corridor's own room -- the heels left in the wall as
/// before there were heels, the player never pushed into the wall in front.
#[test]
fn a_corridor_and_a_doorway_a_block_wide_are_walked_through_every_way_and_turned_round_in() {
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    let g = GROUND;
    s.server().console_command("/time noon");
    s.stand_at(feet_on(x0 + 10, z + 10));
    // A corridor along X: the floor of cells z, walls at z - 1 and z + 1,
    // x0 + 4 to x0 + 10, two high with a roof.
    s.fill((x0 + 4, g + 1, z - 1), (x0 + 10, g + 3, z - 1), t::BLOCK_STONE);
    s.fill((x0 + 4, g + 1, z + 1), (x0 + 10, g + 3, z + 1), t::BLOCK_STONE);
    s.fill((x0 + 4, g + 3, z), (x0 + 10, g + 3, z), t::BLOCK_STONE);
    // A corridor along Z, the same, at x0 + 20.
    let cx = x0 + 20;
    s.fill((cx - 1, g + 1, z + 4), (cx - 1, g + 3, z + 10), t::BLOCK_STONE);
    s.fill((cx + 1, g + 1, z + 4), (cx + 1, g + 3, z + 10), t::BLOCK_STONE);
    s.fill((cx, g + 3, z + 4), (cx, g + 3, z + 10), t::BLOCK_STONE);
    // A wall across X with a doorway a block wide and two high, and one
    // across Z the same.
    let dx = x0 + 30;
    s.fill((dx, g + 1, z - 4), (dx, g + 3, z + 4), t::BLOCK_STONE);
    s.fill((dx, g + 1, z), (dx, g + 2, z), t::BLOCK_AIR);
    let dz = z + 20;
    s.fill((x0 + 36, g + 1, dz), (x0 + 44, g + 3, dz), t::BLOCK_STONE);
    s.fill((x0 + 40, g + 1, dz), (x0 + 40, g + 2, dz), t::BLOCK_AIR);
    s.seconds(0.5);
    let y = f64::from(g + 1);
    let mid = |c: i32| f64::from(c) + 0.5;
    let mut failures = Vec::new();
    let passages: [Passage; 8] = [
        ("corridor +X", (f64::from(x0 + 2), y, mid(z)), 0.0, 0, f64::from(x0 + 12)),
        ("corridor -X", (f64::from(x0 + 12), y, mid(z)), PI, 0, f64::from(x0 + 2)),
        ("corridor +Z", (mid(cx), y, f64::from(z + 2)), FRAC_PI_2, 2, f64::from(z + 12)),
        ("corridor -Z", (mid(cx), y, f64::from(z + 12)), -FRAC_PI_2, 2, f64::from(z + 2)),
        ("doorway +X", (f64::from(dx - 3), y, mid(z)), 0.0, 0, f64::from(dx + 3)),
        ("doorway -X", (f64::from(dx + 4), y, mid(z)), PI, 0, f64::from(dx - 2)),
        ("doorway +Z", (mid(x0 + 40), y, f64::from(dz - 3)), FRAC_PI_2, 2, f64::from(dz + 3)),
        ("doorway -Z", (mid(x0 + 40), y, f64::from(dz + 4)), -FRAC_PI_2, 2, f64::from(dz - 2)),
    ];
    for crouched in [false, true] {
        s.stand_at((f64::from(x0), y, mid(z - 6)));
        stance(&mut s, crouched);
        let seconds = if crouched { 12.0 } else { 5.0 };
        for (name, start, way, axis, end) in passages {
            let ahead = |s: &Scenario| {
                let at = if axis == 0 { s.feet().x } else { s.feet().z };
                if (end - if axis == 0 { start.0 } else { start.2 }) > 0.0 { at > end } else { at < end }
            };
            // Forwards; backwards, facing the way back; sideways, facing the
            // wall on the left of the way, the back to the one on the right, and
            // stepping to the left of that facing.
            for (how, yaw, key) in [("forwards", way, Action::Forward), ("backwards", way + PI, Action::Back), ("sideways", way + FRAC_PI_2, Action::Left)] {
                let (through, inside) = walk_through(&mut s, start, yaw, key, seconds, ahead);
                let what = format!("{name} {how}{}", if crouched { ", crouched" } else { "" });
                println!("[heels] {what}: through {through}, collider in {inside:.4}, at {:?}", s.feet());
                if !through || inside > 1e-3 {
                    failures.push(format!("{what}: through {through}, the collider {inside:.4} in something, stuck at {:?}", s.feet()));
                }
            }
        }
        // Turned round in the middle of the corridor along X, to face its
        // north wall with the back to the south one.
        let at = (mid(x0 + 7), y, mid(z));
        s.stand_at(at);
        s.seconds(0.3);
        let (most, inside) = turn_round(&mut s, 0.0, -FRAC_PI_2);
        let moved = (s.feet() - glam::DVec3::new(at.0, at.1, at.2)).length();
        let found = figure_in_anything(&mut s);
        println!("[heels] turned in the corridor{}: moved {moved:.3}, the most in a frame {most:.4}, collider in {inside:.4}, figure in the walls {found:#x}", if crouched { ", crouched" } else { "" });
        if inside > 1e-3 || most > 1e-3 || moved > 1e-3 {
            failures.push(format!("turned in the corridor, crouched {crouched}: the collider {inside:.4} in a wall, {most:.4} in a frame"));
        }
    }
    assert!(failures.is_empty(), "a corridor and a doorway a block wide:\n{}", failures.join("\n"));
    no_corrections(&s);
}

/// **Sneaking along a ledge a block wide with the back to the rock**: a
/// wall three high, the ledge before it, and a drop of four in front. The
/// figure's heels step the player off the rock toward the drop -- and the
/// push never goes past where the collider still stands on the ledge, so
/// sneaking along it sideways, turning on it, and backing into the rock keep
/// the player up on it, crouched and on the feet, the server silent.
#[test]
fn sneaking_along_a_ledge_with_the_back_to_the_rock_keeps_the_player_on_it() {
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    let g = GROUND;
    s.server().console_command("/time noon");
    s.stand_at(feet_on(x0 + 6, z + 8));
    s.fill((x0, g + 1, z - 6), (x0, g + 3, z + 6), t::BLOCK_STONE);
    s.fill((x0 + 2, g - 3, z - 6), (x0 + 6, g, z + 6), t::BLOCK_AIR);
    s.seconds(0.5);
    let face = f64::from(x0 + 1);
    let y = f64::from(g + 1);
    let mut failures = Vec::new();
    for crouched in [true, false] {
        let what = if crouched { "crouched" } else { "standing" };
        s.stand_at((face + 0.31, y, f64::from(z - 4) + 0.5));
        s.face(0.0);
        stance(&mut s, crouched);
        // Along the ledge sideways, the back to the rock.
        s.hold(Action::Right);
        let inside = frames_watched(&mut s, 4.0);
        s.release_all();
        let along = s.feet();
        // Round to face along it and back again, and backed into the rock.
        let (_, turned) = turn_round(&mut s, 0.0, FRAC_PI_2);
        let (_, back) = turn_round(&mut s, FRAC_PI_2, 0.0);
        s.hold(Action::Back);
        let backed = frames_watched(&mut s, 1.0);
        s.release_all();
        s.seconds(0.5);
        let found = figure_in_anything(&mut s);
        println!("[heels] the ledge {what}: along to {along:?}, now {:?}, collider in {:.4}, figure in the rock {found:#x}", s.feet(), inside.max(turned).max(back).max(backed));
        if (s.feet().y - y).abs() > 1e-3 || (along.y - y).abs() > 1e-3 {
            failures.push(format!("{what}: off the ledge, at {:?}", s.feet()));
        }
        if along.z < f64::from(z) + 1.0 {
            failures.push(format!("{what}: did not sneak along the ledge, at {along:?}"));
        }
        if inside.max(turned).max(back).max(backed) > 1e-3 {
            failures.push(format!("{what}: the collider went into the rock"));
        }
    }
    assert!(failures.is_empty(), "the ledge:\n{}", failures.join("\n"));
    no_corrections(&s);
}

/// **Backing up a staircase and down it**: the heels stand over a step
/// (`heels::HEELS_LOW`), so a flight a player walks up forwards is backed up
/// and down as it always was -- half a block at a time, to the landing and
/// back to the field, the server silent.
#[test]
fn a_staircase_is_backed_up_and_down_half_a_block_at_a_time() {
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    let g = GROUND;
    let step = t::faced(t::BLOCK_PLANK_STAIRS, t::Facing::West);
    let mut cells = Vec::new();
    for k in 0..4 {
        let x = x0 + 2 + k;
        for y in g + 1..g + 1 + k {
            cells.push(((x, y, z), t::BLOCK_PLANKS));
        }
        cells.push(((x, g + 1 + k, z), step));
    }
    for y in g + 1..g + 5 {
        cells.push(((x0 + 6, y, z), t::BLOCK_PLANKS));
        cells.push(((x0 + 7, y, z), t::BLOCK_PLANKS));
    }
    s.stand_at(feet_on(x0, z));
    s.build(&cells);
    // Up, backwards: facing -X, the back to the flight.
    let (up, inside) = walk_through(&mut s, feet_on(x0, z), PI, Action::Back, 8.0, |s| s.feet().x > f64::from(x0 + 6) + 0.2);
    let top = f64::from(g + 5);
    println!("[heels] backed up the stairs: {up}, at {:?}, collider in {inside:.4}", s.feet());
    assert!(up && (s.feet().y - top).abs() < 0.05, "backing up the stairs stopped at {:?}", s.feet());
    // Down, backwards: facing +X, the back to the field.
    let (down, inside_down) = walk_through(&mut s, (f64::from(x0 + 7) + 0.5, top, f64::from(z) + 0.5), 0.0, Action::Back, 8.0, |s| s.feet().x < f64::from(x0) + 0.5);
    println!("[heels] backed down the stairs: {down}, at {:?}, collider in {inside_down:.4}", s.feet());
    assert!(down && (s.feet().y - f64::from(g + 1)).abs() < 0.05, "backing down the stairs stopped at {:?}", s.feet());
    assert!(inside.max(inside_down) < 1e-3, "the collider went into the flight");
    no_corrections(&s);
}
