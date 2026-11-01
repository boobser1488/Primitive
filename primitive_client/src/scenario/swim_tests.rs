//! **Swimming, lying along the water**: "во время плавания менять коллизию
//! игрока, чтобы он принимал горизонтальное положение", and "игрок слишком
//! быстро машет руками... сделать плавание похожим на плавание дельфина".
//!
//! Played with the anticheat on: a dive through a flooded tunnel a block
//! high that a body on its feet could not pass, up again on the far side and
//! out onto the bank (`physics::LYING_ALONG`, `Player::lying_along`); and a
//! swim along a pool as a friend on its bank sees it, the stroke counted off
//! the friend's own figure of the swimmer (`player_pose::swim_wave`,
//! `swim_strokes_per_second`).

use super::*;
use crate::logic::player_pose::{swim_strokes_per_second, SWIM_STROKE_TOP_SPEED};
use primitive_shared::protocol::Posture;
use primitive_shared::types as t;

fn no_corrections(s: &Scenario) {
    assert!(s.corrections.is_empty(), "the server corrected the player: {:?}", s.corrections);
}

/// A pool east of `x0`, `length` long and five wide either side of `z`: water
/// four deep with its surface a block under the field (the field's own top
/// cell cut out over it), so the far end is a bank one block up -- the bank
/// `a_swimmer_climbs_out_onto_a_bank_one_block_up_without_a_correction`
/// climbs. Poured a layer at a time, as `raft_tests::sea` does.
///
/// **In a basin of stone.** Cut straight into the field, the earth of its
/// sides came down into it while the swimmer was being set down -- the
/// pool four deep was a puddle on a bed of turf two blocks up by the time
/// anybody swam in it, which is the earth doing what earth does and not
/// what this scenario is about.
fn pool(s: &mut Scenario, x0: i32, z: i32, length: i32) {
    let g = GROUND;
    for y in g - 5..=g {
        s.fill((x0 - 1, y, z - 3), (x0 + length, y, z + 3), t::BLOCK_STONE);
    }
    for y in g - 4..g {
        s.fill((x0, y, z - 2), (x0 + length - 1, y, z + 2), t::BLOCK_WATER);
    }
    s.fill((x0, g, z - 2), (x0 + length - 1, g, z + 2), t::BLOCK_AIR);
}

/// Turns the eye at a point on the line `y`, `z` a little ahead of it, and
/// strokes on: the swimmer's way of following a line under the water, which
/// is where the look takes a stroke (`physics::stroke_direction`). Steeply,
/// as a diver looks at a hole: the water lifts a body under it, and a look
/// a block and a half ahead hung the diver at the wall a sixth of a block
/// over the hole (`a_swimmer_dives_through_a_tunnel_a_block_high_lying_along_the_water`).
fn swim_along(s: &mut Scenario, y: f64, z: f64) {
    let eye = s.player.eye_position();
    s.look_at(DVec3::new(eye.x + 0.6, y, z));
}

/// **Through a flooded tunnel a block high, lying along the water, and out.**
/// The wall across the pool stands a block over the field, so the only way
/// on is the hole at the bottom of it: one cell high, which a body standing
/// in the water -- 1.8 tall -- could never enter, and which a swimmer lying
/// along the stroke (the top 0.6 of the body, `LYING_ALONG`) slides into.
/// On the far side the swimmer comes up, swims to the end of the pool and
/// climbs out onto the bank on their feet; the server agrees with every
/// step of it, and has the swimmer swimming in the tunnel too, where the
/// waist it asks about is in the rock (`waist_in_water`, the head's water).
#[test]
fn a_swimmer_lies_along_the_water_through_a_tunnel_a_block_high_comes_up_and_climbs_out_onto_the_bank() {
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    let g = GROUND;
    s.stand_at(feet_on(x0 - 2, z));
    pool(&mut s, x0, z, 14);
    // The wall, from the bed up a block over the field, and the hole through
    // it at the bottom: the cell over the wall's bottom row.
    s.fill((x0 + 5, g - 4, z - 2), (x0 + 7, g + 1, z + 2), t::BLOCK_STONE);
    s.fill((x0 + 5, g - 3, z), (x0 + 7, g - 3, z), t::BLOCK_WATER);
    let tunnel = (g - 3) as f64;
    const {
        assert!(
            primitive_shared::geometry::PLAYER_HEIGHT > 1.0,
            "a body on its feet would fit the tunnel, and the scenario proves nothing"
        )
    };

    s.stand_at((x0 as f64 + 1.5, (g - 2) as f64, z as f64 + 0.5));
    s.face(0.0);
    s.seconds(1.5);
    assert!(s.player.swimming, "the scenario did not put the player in deep water: {:?}", s.feet());
    assert!(s.player.lying_along, "a body afloat in water four deep is not lying along it");

    // Down to the hole and through it: the eye kept on the tunnel's floor,
    // which holds the body in the hole once it is in.
    s.hold(Action::Forward);
    let mut deepest_in = f64::MAX;
    let mut stood_in_tunnel = false;
    let mut server_swimming_in_tunnel = true;
    let mut frames_in = 0;
    let mut through = false;
    for _ in 0..(20.0 / FRAME) as u32 {
        swim_along(&mut s, tunnel + 0.25, z as f64 + 0.5);
        s.frame();
        let feet = s.feet();
        if feet.x > (x0 + 5) as f64 + 0.4 && feet.x < (x0 + 8) as f64 - 0.4 {
            frames_in += 1;
            deepest_in = deepest_in.min(feet.y);
            stood_in_tunnel |= !s.player.lying_along;
            server_swimming_in_tunnel &= s.remote.own_state().is_none_or(|own| own.posture == Posture::Swimming) || frames_in < 30;
            if frames_in == 60 {
                // Along the tunnel and down at the arms in it, the look put
                // back for the stroke after.
                let pitch = s.camera.pitch;
                s.shoot_own_body = true;
                for (name, look) in [("swim_tunnel_ahead", 0.0), ("swim_tunnel_own", -0.6)] {
                    s.camera.pitch = look;
                    s.shot(name);
                }
                s.shoot_own_body = false;
                s.camera.pitch = pitch;
            }
        }
        if feet.x > (x0 + 8) as f64 + 0.5 {
            through = true;
            break;
        }
    }
    assert!(through, "never got through the tunnel: at {:?}, lying along {}", s.feet(), s.player.lying_along);
    assert!(frames_in > 30, "went through a tunnel three blocks long in {frames_in} frames");
    assert!(!stood_in_tunnel, "the swimmer was stood up inside a tunnel a block high");
    assert!(deepest_in < tunnel, "the feet were at {deepest_in:.2} in the tunnel, over its floor: the body was not lying");
    assert!(server_swimming_in_tunnel, "the server had the swimmer in the tunnel standing in the rock");

    // Up on the far side, and on to the bank.
    for _ in 0..(6.0 / FRAME) as u32 {
        if !s.player.submerged {
            break;
        }
        swim_along(&mut s, (g + 1) as f64, z as f64 + 0.5);
        s.hold(Action::Forward);
        s.frame();
    }
    assert!(!s.player.submerged, "never came up after the tunnel: at {:?}", s.feet());
    s.face(0.0);
    s.hold(Action::Forward);
    s.hold(Action::Jump);
    let out = s.until(12.0, |s| s.player.grounded && s.feet().y >= (g + 1) as f64 - 0.01 && s.feet().x > (x0 + 14) as f64);
    s.release_all();
    s.shot("swim_tunnel_out");
    assert!(out, "never climbed out onto the bank: at {:?}, in water {}, lying {}", s.feet(), s.player.in_water, s.player.lying_along);
    assert!(!s.player.lying_along, "climbed out onto the bank still lying along the water");
    s.seconds(2.0);
    no_corrections(&s);
}

/// **A friend on the bank sees a dolphin's stroke, slow, with the arms
/// together and a wave down the body.** The player swims the length of a
/// pool at the surface; the friend's own figure of them is asked, frame by
/// frame, how fast its stroke goes and whether the two arms keep together.
/// It was a crawl on the walking clock -- a stroke a second and the legs at
/// three -- and "слишком быстро машет руками".
///
/// With `PRIMITIVE_SCENARIO_SHOTS` it photographs one stroke from the side
/// at the water line, as the friend's client draws it (`swim_side_*`), and
/// the swimmer's own view along the stroke (`swim_own_*`).
#[test]
fn a_friend_on_the_bank_sees_a_slow_dolphin_stroke_with_both_arms_together() {
    let mut player = Scenario::new();
    let mut friend = player.join("friend");
    let (x0, z) = FIELD;
    let g = GROUND;
    player.stand_at(feet_on(x0 - 2, z));
    friend.stand_at(feet_on(x0 + 8, z + 5));
    pool(&mut player, x0, z, 24);
    player.stand_at((x0 as f64 + 1.5, (g - 2) as f64, z as f64 + 0.5));
    player.face(0.0);
    player.until_both(&mut friend, 1.5, |_, _| false);
    player.hold(Action::Forward);
    // Up to speed before anything is counted.
    player.until_both(&mut friend, 2.0, |_, _| false);

    let mut phases = Vec::new();
    let mut speeds = Vec::new();
    let mut apart = 0;
    let mut swimming = 0;
    for _ in 0..(5.0 / FRAME) as u32 {
        player.frame();
        friend.frame();
        let Some(figure) = friend.remote.iter().next() else {
            continue;
        };
        let pose = figure.pose();
        swimming += usize::from(figure.posture == Posture::Swimming);
        phases.push(pose.phase);
        speeds.push(pose.speed);
        apart += usize::from(figure.rig.shoulder[0] != figure.rig.shoulder[1] || figure.rig.hip[0] != figure.rig.hip[1]);
    }
    assert!(swimming > phases.len() * 9 / 10, "the friend drew a swimmer swimming on {swimming} of {} frames", phases.len());
    let turned: f32 = phases.windows(2).map(|w| (w[1] - w[0]).rem_euclid(1.0)).sum();
    let seconds = phases.len().saturating_sub(1) as f32 * FRAME;
    let rate = turned / seconds;
    let speed = speeds.iter().sum::<f32>() / speeds.len().max(1) as f32;
    assert!(speed > 0.5 * SWIM_STROKE_TOP_SPEED, "the friend saw the swimmer going at {speed:.2} b/s");
    assert!(rate < 0.7, "the friend saw {rate:.2} strokes a second -- the windmill again");
    assert!(
        (rate - swim_strokes_per_second(speed)).abs() < 0.12,
        "the friend saw {rate:.2} strokes a second at {speed:.2} b/s, where the stroke is {:.2}",
        swim_strokes_per_second(speed)
    );
    assert_eq!(apart, 0, "the friend saw the arms or the legs part company on {apart} frames");

    // One stroke, photographed: the friend's camera put at the water line
    // three blocks off the swimmer's side, and the swimmer's own eye.
    friend.shoot_others = true;
    player.shoot_own_body = true;
    let marks = [0.0f32, 0.2, 0.4, 0.5, 0.6, 0.75, 0.9];
    let mut next = 0;
    let mut last = friend.remote.iter().next().map_or(0.0, |f| f.pose().phase);
    let mut seen_wrap = false;
    for _ in 0..(6.0 / FRAME) as u32 {
        player.frame();
        friend.frame();
        let Some(figure) = friend.remote.iter().next() else {
            continue;
        };
        let phase = figure.pose().phase;
        if phase < last {
            seen_wrap = true;
        }
        last = phase;
        if !seen_wrap || next >= marks.len() || phase < marks[next] {
            continue;
        }
        let at = figure.interpolated_pos;
        let mark = (marks[next] * 100.0) as u32;
        // Side on, from under the water at the pool's edge -- the whole body
        // in profile, which from over the water is hidden by its surface --
        // and from the bank over it, as a friend standing there sees it.
        let (top, middle) = (f64::from(g), at.y + 1.3);
        for (name, from) in [
            ("swim_side", DVec3::new(at.x, at.y + 0.95, at.z + 2.4)),
            ("swim_bank", DVec3::new(at.x - 1.5, top + 1.8, at.z + 3.5)),
        ] {
            friend.camera.position = from;
            let dir = (DVec3::new(at.x, middle, at.z) - from).normalize();
            friend.camera.yaw = dir.z.atan2(dir.x) as f32;
            friend.camera.pitch = dir.y.asin() as f32;
            friend.shot(&format!("{name}_{mark:02}"));
        }
        if next % 3 == 0 {
            // A swimmer's own look a little down at the water ahead, where
            // the arms are: held level, they are under the surface's edge of
            // the frame. Only for the picture -- the stroke follows the look.
            let level = player.camera.pitch;
            player.camera.pitch = -0.6;
            player.shot(&format!("swim_own_{mark:02}"));
            player.camera.pitch = level;
        }
        next += 1;
    }
    player.release_all();
    no_corrections(&player);
}

/// **A swimmer at the surface is over the water or under it -- never with
/// the near plane through its lid.** "через воду видно что под землей,
/// особенно при всплытии": afloat, the eye rode a few hundredths over the
/// water, nearer than the view's near plane reaches (`Camera::near_reach`),
/// and the lid under the eye was clipped off across the lower half of the
/// screen -- the pool's bed and banks drawn dry through the cut. Coming up
/// from a dive the eye crossed the same band from below.
///
/// Asked of the eye as the frame draws it, every frame of a float, a dive
/// and a rise to the surface, at the owner's field of view: the lid in the
/// eye's column (`posture::lid_near`) is further from the eye than the near
/// plane reaches, and on the side the underwater fog says the eye is on
/// (`player.submerged`). With `PRIMITIVE_SCENARIO_SHOTS` it photographs the
/// float looking down at the water ahead, as the owner's screenshot did.
#[test]
fn a_swimmer_afloat_or_coming_up_never_has_the_near_plane_across_the_waters_lid() {
    use crate::logic::posture::lid_near;
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    let g = GROUND;
    s.stand_at(feet_on(x0 - 2, z));
    pool(&mut s, x0, z, 14);
    s.camera.fov_y_radians = 100f32.to_radians();
    s.stand_at((x0 as f64 + 3.5, (g - 2) as f64, z as f64 + 0.5));
    s.face(0.0);

    let mut crossed = Vec::new();
    let mut frames_at_the_lid = 0;
    let mut check = |s: &Scenario, when: &str| {
        let eye = s.camera.eye();
        let reach = f64::from(s.camera.near_reach());
        let Some(lid) = lid_near(eye, reach, |x, y, z| s.chunks.block_at(x, y, z)) else {
            return;
        };
        if (eye.y - lid).abs() < 0.5 {
            frames_at_the_lid += 1;
        }
        let under = s.player.submerged;
        let clear = if under { lid - eye.y } else { eye.y - lid };
        if clear < reach && crossed.len() < 6 {
            crossed.push(format!(
                "{when}: eye {:.3} against the lid at {lid:.3}, {clear:+.3} on the {} side, the near plane reaching {reach:.3}",
                eye.y,
                if under { "water's" } else { "air's" }
            ));
        }
    };

    // Afloat, looking down at the water ahead as the owner was.
    s.camera.pitch = -0.45;
    for _ in 0..(3.0 / FRAME) as u32 {
        s.frame();
        check(&s, "afloat");
    }
    assert!(s.player.swimming, "the scenario did not put the player in deep water: {:?}", s.feet());
    s.shot("surfacing_afloat_down");
    s.camera.pitch = 0.0;
    s.shot("surfacing_afloat_level");

    // Down to the bed, and up again to the surface.
    s.hold(Action::Forward);
    for _ in 0..(1.2 / FRAME) as u32 {
        swim_along(&mut s, (g - 4) as f64 + 0.3, z as f64 + 0.5);
        s.frame();
        check(&s, "diving");
    }
    let dived = s.player.submerged;
    let mut surfaced = false;
    for _ in 0..(4.0 / FRAME) as u32 {
        swim_along(&mut s, (g + 2) as f64, z as f64 + 0.5);
        s.frame();
        check(&s, "coming up");
        surfaced |= !s.player.submerged;
    }
    s.release_all();
    s.camera.pitch = -0.45;
    for _ in 0..(2.0 / FRAME) as u32 {
        s.frame();
        check(&s, "afloat again");
    }
    assert!(dived, "the swimmer never got under the water: at {:?}", s.feet());
    assert!(surfaced, "the swimmer never came up: at {:?}", s.feet());
    assert!(frames_at_the_lid > 60, "the eye was near the lid on {frames_at_the_lid} frames: the scenario looked at nothing");
    assert!(crossed.is_empty(), "the near plane reached across the water's lid:\n{}", crossed.join("\n"));
    no_corrections(&s);
}
