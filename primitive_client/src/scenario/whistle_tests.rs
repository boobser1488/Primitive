//! **The whistle**: "добавь возможность свистнуть чтобы легче находить
//! друзей". Two players on a real server with the anticheat on: one
//! whistles, and the other hears it from the side it came from, with a mark
//! at the edge of the screen pointing there (`ui::whistle`); a friend past
//! the reach hears nothing; a second whistle inside the cooldown is refused
//! by the server, not only by the client; and a whistle sends the deer near
//! the whistler running (`Animals::startle`).

use super::*;
use primitive_shared::animals::Species;

fn whistle(s: &mut Scenario) {
    s.hold(Action::Whistle);
    s.frame();
    s.release(Action::Whistle);
}

/// **B hears A on B's left, and the mark is on the left edge.** B faces
/// along +x with A thirty blocks off to the -z side, which with the game's
/// camera (`right_horizontal` = (-sin, 0, cos)) is B's left.
#[test]
fn a_friend_hears_a_whistle_from_the_side_it_came_from_and_the_mark_points_there() {
    let mut a = Scenario::new();
    let mut b = a.join("friend");
    let (x0, z) = FIELD;
    a.stand_at(feet_on(x0, z - 30));
    b.stand_at(feet_on(x0, z));
    b.face(0.0);
    a.until_both(&mut b, 1.0, |_, _| false);
    b.audio.set_listener(b.camera.position, b.camera.right_horizontal());
    b.audio.played.lock().unwrap_or_else(|e| e.into_inner()).clear();

    whistle(&mut a);
    let heard = a.until_both(&mut b, 2.0, |_, b| !b.remote.whistles.log.is_empty());
    assert!(heard, "the friend thirty blocks off never heard the whistle");
    assert!(a.until_both(&mut b, 1.0, |a, _| !a.remote.whistles.log.is_empty()), "the whistler did not hear their own");

    let played = b.audio.played.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let sound = played.iter().find(|p| p.sfx == crate::audio::Sfx::Whistle).expect("no whistle reached the friend's mixer");
    assert!(sound.pan < -0.5, "a whistle from the left was panned to {:.2}", sound.pan);
    assert!(sound.gain > 0.1, "a whistle at thirty blocks was played at {:.3}", sound.gain);
    let a_id = a.welcome.your_id;
    assert!(
        (sound.pitch - primitive_shared::whistle::pitch_of(a_id)).abs() < 1e-4,
        "the whistle was played at {} where the whistler's own pitch is {}",
        sound.pitch,
        primitive_shared::whistle::pitch_of(a_id)
    );

    b.frames(10);
    let marks = b.remote.whistles.marks(b.camera.position, b.camera.yaw);
    assert_eq!(marks.len(), 1, "the friend's screen shows {} marks", marks.len());
    let (mx, my) = crate::ui::whistle::mark_centre(marks[0].bearing, 16.0 / 9.0);
    assert!(mx < -1.0 && my.abs() < 0.3, "a whistle from the left is marked at ({mx:.2}, {my:.2})");
    assert!(
        a.remote.whistles.marks(a.camera.position, a.camera.yaw).is_empty(),
        "the whistler is shown a mark pointing at themselves"
    );
    // Gone in two seconds.
    b.seconds(crate::ui::whistle::MARK_SECONDS + 0.2);
    assert!(!b.remote.whistles.is_showing(), "the mark outstayed its two seconds");
    assert!(a.corrections.is_empty() && b.corrections.is_empty(), "corrected: {:?} {:?}", a.corrections, b.corrections);
}

/// **Past the reach nothing is heard, and the server keeps the cooldown.**
/// A friend 160 blocks off hears nothing; a second whistle sent straight
/// after the first -- past the client's own clock, as a modified client
/// would -- is dropped by the server; one after the cooldown goes.
#[test]
fn a_whistle_past_its_reach_is_not_heard_and_a_second_inside_the_cooldown_is_refused() {
    let mut a = Scenario::new();
    let mut far = a.join("far");
    let (x0, z) = FIELD;
    a.stand_at(feet_on(x0, z));
    far.stand_at(feet_on(x0 + 160, z));
    a.until_both(&mut far, 1.0, |_, _| false);

    whistle(&mut a);
    a.until_both(&mut far, 1.5, |_, _| false);
    assert_eq!(a.remote.whistles.log.len(), 1, "the whistler did not hear their own whistle");
    assert!(far.remote.whistles.log.is_empty(), "a friend 160 blocks off heard the whistle");

    // Straight past the client's clock: the server's own refuses it.
    a.send(ClientMessage::Whistle);
    a.seconds(1.0);
    assert_eq!(a.remote.whistles.log.len(), 1, "a second whistle inside the cooldown was passed on");
    // ...and the key itself, which the client's clock holds back.
    whistle(&mut a);
    a.seconds(0.5);
    assert_eq!(a.remote.whistles.log.len(), 1, "the key whistled again inside the cooldown");

    a.seconds(primitive_shared::whistle::COOLDOWN_SECONDS);
    whistle(&mut a);
    let again = a.until(1.5, |a| a.remote.whistles.log.len() == 2);
    assert!(again, "a whistle after the cooldown was refused");
}

/// **A whistle sends a deer running.** A deer twenty blocks off grazes on
/// while the player stands still; the whistle startles it
/// (`whistle::LOUDNESS_TO_AN_ANIMAL`, a deer hears it at forty-four).
#[test]
fn a_whistle_sends_a_nearby_deer_running() {
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    s.stand_at(feet_on(x0, z));
    s.face(0.0);
    s.seconds(0.5);
    let deer = s
        .server()
        .spawn_animal(Species::Deer, ((x0 + 20) as f32 + 0.5, (GROUND + 1) as f32, z as f32 + 0.5))
        .expect("a deer");
    s.seconds(1.5);
    assert!(!s.server().animal_is_fleeing(deer), "the deer ran before anybody whistled");
    let before = s.server().animal_position(deer).expect("the deer");
    whistle(&mut s);
    let ran = s.until(1.5, |s| s.server().animal_is_fleeing(deer));
    assert!(ran, "a whistle twenty blocks off left the deer grazing");
    s.seconds(1.5);
    let after = s.server().animal_position(deer).expect("the deer");
    let (from, to) = ((before.0 - x0 as f32).hypot(before.2 - z as f32), (after.0 - x0 as f32).hypot(after.2 - z as f32));
    assert!(to > from + 2.0, "the deer ran from {from:.1} to {to:.1} blocks off: not away");
}
