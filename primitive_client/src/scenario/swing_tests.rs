//! **An axe swung at the turf at the feet, and a look turned slowly with
//! it, as the player's own eye sees them** -- the server's echo of the dig
//! and all.
//!
//! "Топор при взмахе иногда резко отбрасывает влево. При ударе по дереву
//! такого нет" (at grass and into air, first person, a PC), and "левая рука
//! исчезает при повороте камеры с предметом в руке". The figure under the
//! eye works by what the server says of this player (`Gesture::digging`),
//! a round trip after the hand starts, on its own clock; both faults were
//! that figure's work reaching the eye's hands (`OwnBody::resting_pose`).
//! The unit tests beside `own_body` drive the figure by hand; this plays it:
//! the real button, the real mining, the real server and its echo.
//!
//! ```text
//! cargo test -p primitive_client --lib scenario::swing_tests
//! ```

use super::*;
use crate::logic::own_body::{HeldSeen, Moment, OwnBody};
use primitive_shared::types as t;

/// The owner's field of view.
const FOV_DEGREES: f32 = 95.0;

/// How long a haft the eye's fist holds a wedged axe by, in blocks: what the
/// atlas's model makes of it (`own_body::eye_hold`), which a scenario has no
/// atlas to ask.
const AXE_HAFT: f32 = 0.8;

/// What the eye sees of the axe this frame (`OwnBody::what_the_eye_sees_held`),
/// in the scenario's own figure -- and in a twin of it stepped through the
/// same frame from the same line, but told nobody is digging: the figure
/// idle. The twin is how "the figure's own work does not reach the eye's
/// hands" is a number.
fn seen_now(s: &mut Scenario, twin: &mut OwnBody) -> (HeldSeen, HeldSeen) {
    let held = s.inventory.block_in(s.input.hotbar_slot).expect("the axe is in hand");
    let origin = s.camera.position.floor().as_vec3();
    let to_world = s.camera.view_to_world_about(origin);
    let fov = s.camera.fov_y_radians;
    let motion = s.hand.body_motion(Some(held));
    let mut idle = s.remote.own_state().cloned().expect("the server has said who this player is");
    idle.gesture.digging = false;
    twin.step(
        FRAME,
        &Moment {
            feet: s.player.position - s.trail(),
            look_yaw: s.camera.yaw,
            pitch: s.camera.pitch,
            on_ground: s.player.grounded,
            own: Some(&idle),
            horse_yaw: None,
            oars_yaw: None,
            free_look: None,
            fov_y: fov,
        },
    );
    let worked = s.own_body.what_the_eye_sees_held(FRAME, origin, to_world, fov, motion, held, Some(AXE_HAFT));
    let still = twin.what_the_eye_sees_held(FRAME, origin, to_world, fov, motion, held, Some(AXE_HAFT));
    (worked, still)
}

/// A player with a wedged axe in hand in the field, at the owner's field of
/// view, the figure under the eye settled.
fn an_axe_in_the_field() -> Scenario {
    let mut s = Scenario::new();
    s.server().hold_wild_spawning();
    let (x0, z) = FIELD;
    s.stand_at(feet_on(x0, z));
    s.give(t::BLOCK_WEDGED_AXE, 1);
    s.select(t::BLOCK_WEDGED_AXE);
    s.camera.fov_y_radians = FOV_DEGREES.to_radians();
    s.input.mouse_grabbed = true;
    s.frames(30);
    s
}

/// **A dig at the turf at the feet and a slow turn looking down keep the
/// axe in one pair of fists, and the figure's own work out of the eye's
/// blow.** The button held on the turf two blocks ahead -- forty degrees
/// down, where the screen's arm has handed the axe most of the way to the
/// figure's fist (`HANDOFF`) -- for three seconds of blows, the server
/// echoing the dig to the figure under the eye; then the look swept slowly
/// round, sixty degrees down, the axe idle. Through all of it the axe never
/// changes fists, and every frame of the dig draws it where it would be
/// drawn with the figure idle.
#[test]
fn a_dig_at_the_turf_and_a_slow_turn_looking_down_keep_the_axe_in_one_pair_of_fists() {
    let mut s = an_axe_in_the_field();
    let (x0, z) = FIELD;
    let turf = (x0 + 2, GROUND, z);
    s.look_at_face(turf, (0, 1, 0));
    s.frames(40);
    assert_eq!(s.aimed().map(|(at, _)| at), Some(turf), "the crosshair is not on the turf");
    let mut twin = OwnBody::new();
    // The twin settles into the same stance before it is compared.
    for _ in 0..60 {
        s.frame();
        seen_now(&mut s, &mut twin);
    }
    s.input.breaking = true;
    let mut seen = Vec::new();
    let mut figure_dug = false;
    for _ in 0..180 {
        s.frame();
        figure_dug |= s.remote.own_state().is_some_and(|own| own.gesture.digging);
        seen.push(seen_now(&mut s, &mut twin));
    }
    s.input.breaking = false;
    assert!(figure_dug, "the server never told the figure under the eye that this player digs");
    let changes: Vec<usize> = seen.windows(2).enumerate().filter(|(_, w)| w[0].0.screen != w[1].0.screen).map(|(i, _)| i + 1).collect();
    assert!(changes.is_empty(), "digging at the turf, the axe changed fists at frames {changes:?}");
    let (worst, at) = seen
        .iter()
        .enumerate()
        .filter_map(|(i, (worked, still))| Some((worked.middle?.distance(still.middle?), i)))
        .fold((0.0f32, 0), |a, b| if b.0 > a.0 { b } else { a });
    assert!(
        worst < 0.03,
        "at frame {at} of the dig the axe was {worst:.3} of the frame's half-height from where it is with the figure idle: the figure's own blow reached the eye's"
    );

    // ...and the look swept slowly round, sixty degrees down, the axe idle.
    s.frames(60);
    let mut held_by = Vec::new();
    for frame in 0..180 {
        s.camera.yaw += 0.6 * FRAME;
        s.camera.pitch = -60f32.to_radians();
        s.frame();
        if frame >= 20 {
            held_by.push(seen_now(&mut s, &mut twin).0.screen);
        }
    }
    let changes: Vec<usize> = held_by.windows(2).enumerate().filter(|(_, w)| w[0] != w[1]).map(|(i, _)| i + 1).collect();
    assert!(changes.is_empty(), "turning slowly sixty degrees down, the axe changed fists -- and the left arm blinked -- at frames {changes:?}");
}
