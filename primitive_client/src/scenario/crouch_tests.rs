//! **The crouch**: "сделай функцию присесть на c, у игрока уменьшится
//! коллизия он будет медленно но тихо двигаться. проработай анимацию".
//!
//! Played with the anticheat on: under a gap a block and a half high that a
//! standing body cannot enter, and not up again inside it; a third of a walk
//! with no correction for the pace (`AntiCheat::set_crouching`); a deer that
//! lets a crouched stalker come closer than a walker (`PlayerSign::low`); and
//! a friend who sees the crouch (`Posture::Crouching`).

use super::*;
use primitive_shared::animals::Species;
use primitive_shared::protocol::Posture;
use primitive_shared::types as t;

/// The camera put at `from`, looking at `at`: a photographer, not the
/// player's own eye.
fn aim_camera(s: &mut Scenario, from: DVec3, at: DVec3) {
    let dir = (at - from).as_vec3().normalize();
    s.camera.position = from;
    s.camera.yaw = dir.z.atan2(dir.x);
    s.camera.pitch = dir.y.asin();
}

fn press_crouch(s: &mut Scenario) {
    s.hold(Action::Rein);
    s.frame();
    s.release(Action::Rein);
}

/// **Under a block and a half, crouched, and not up inside it.** A floor of
/// slabs (its top half a block over the field) under a roof of stone at
/// three blocks: a gap of one and a half. A body on its feet walks into the
/// lip of the roof and stops; crouched, it goes under; let go of the key
/// under the roof it stays down; out the far side it comes up by itself.
#[test]
fn a_crouched_player_goes_under_a_gap_a_block_and_a_half_high_and_cannot_stand_up_in_it() {
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    let g = GROUND;
    s.stand_at(feet_on(x0, z));
    s.seconds(0.5);
    s.fill((x0 + 3, g + 1, z - 1), (x0 + 9, g + 1, z + 1), t::BLOCK_TILE_SLAB);
    s.fill((x0 + 3, g + 3, z - 1), (x0 + 9, g + 3, z + 1), t::BLOCK_STONE);
    // Walls either side, so the only way on is under.
    s.fill((x0 + 3, g + 1, z - 2), (x0 + 9, g + 3, z - 2), t::BLOCK_STONE);
    s.fill((x0 + 3, g + 1, z + 2), (x0 + 9, g + 3, z + 2), t::BLOCK_STONE);
    s.stand_at(feet_on(x0, z));
    s.face(0.0);
    s.seconds(1.0);

    // Upright: stopped at the lip.
    s.hold(Action::Forward);
    s.seconds(2.0);
    assert!(s.feet().x < (x0 + 3) as f64, "a standing body went under a gap a block and a half high: at {:?}", s.feet());
    s.release(Action::Forward);
    s.seconds(0.3);

    // Down, and the eye going down with the knees, never in a jump.
    press_crouch(&mut s);
    let mut last = s.camera.position.y;
    let mut biggest = 0.0f64;
    for _ in 0..20 {
        s.frame();
        biggest = biggest.max((s.camera.position.y - last).abs());
        last = s.camera.position.y;
    }
    assert!(s.player.crouched, "the crouch key did not crouch");
    assert!(biggest < 0.12, "the eye dropped {biggest:.3} of a block in one frame: a snap, not a crouch");
    let dropped = (s.player.position.y + f64::from(primitive_shared::geometry::EYE_HEIGHT)) - s.camera.position.y;
    assert!(dropped > 0.3, "crouched, the eye is only {dropped:.2} under a standing one");

    // Under it.
    s.hold(Action::Forward);
    let under = s.until(8.0, |s| s.feet().x > (x0 + 5) as f64 + 0.5);
    assert!(under, "a crouched body did not go under the gap: at {:?}", s.feet());
    s.shot("crouch_under_the_gap");
    s.release(Action::Forward);
    // The key let go under the roof: still down.
    press_crouch(&mut s);
    s.seconds(0.5);
    assert!(!s.player.crouch_wanted, "the key did not let go");
    assert!(s.player.crouched, "the body stood up under a roof a block and a half high");
    assert!(s.player.eye_position().y < f64::from(g + 3), "the eye is in the roof");
    // ...and up by itself once out.
    s.hold(Action::Forward);
    let out = s.until(10.0, |s| s.feet().x > (x0 + 10) as f64 + 0.5 && !s.player.crouched);
    s.release_all();
    assert!(out, "never came out and stood up: at {:?}, crouched {}", s.feet(), s.player.crouched);
    s.seconds(1.0);
    assert!(s.corrections.is_empty(), "the server corrected the crouch: {:?}", s.corrections);
}

/// **A third of a walk, and no correction for it** -- and no sprint under
/// it, however the sprint key is held.
#[test]
fn a_crouched_player_goes_a_third_of_a_walk_and_cannot_sprint_without_a_correction() {
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    s.stand_at(feet_on(x0 - 20, z));
    s.face(0.0);
    s.seconds(1.0);
    press_crouch(&mut s);
    s.hold(Action::Forward);
    s.hold(Action::Sprint);
    s.seconds(1.0);
    let from = s.feet();
    s.seconds(4.0);
    let to = s.feet();
    s.release_all();
    let pace = (to.x - from.x) / 4.0;
    let walk = f64::from(crate::logic::physics::DEFAULT_MOVE_SPEED);
    assert!(
        pace > walk * 0.25 && pace < walk * 0.4,
        "crouched with the sprint held went {pace:.2} b/s, where a walk is {walk:.2}"
    );
    s.seconds(1.0);
    assert!(s.corrections.is_empty(), "the server corrected the crouch's pace: {:?}", s.corrections);
    assert!(
        s.remote.own_state().is_some_and(|own| own.posture == Posture::Crouching),
        "the server does not have the player crouched"
    );
}

/// How close a player walking (or crouched) gets to a grazing deer before it
/// runs: walked straight at it from twenty-four blocks, **into the wind**.
///
/// Into the wind because a crouch hides a body from the ear and the eye and
/// not from the nose (`perceive`'s scent is the coat's, not the posture's):
/// walked at from upwind, the slow crouch spent three times as long inside
/// the deer's scent and was smelt further off than the walker -- which is
/// the stalk's other lesson, and not the one this asks.
fn closest_before_it_runs(s: &mut Scenario, z: i32, crouched: bool) -> f32 {
    let (x0, _) = FIELD;
    let wind = primitive_shared::raft::wind(s.server().world_days(), s.server().weather());
    let toward = wind.toward;
    let (px, pz) = (x0 + (toward.cos() * 24.0).round() as i32, z + (toward.sin() * 24.0).round() as i32);
    s.stand_at(feet_on(px, pz));
    s.face(toward + std::f32::consts::PI);
    s.seconds(0.5);
    let deer = s
        .server()
        .spawn_animal(Species::Deer, (x0 as f32 + 0.5, (GROUND + 1) as f32, z as f32 + 0.5))
        .expect("a deer");
    s.seconds(1.0);
    if crouched {
        press_crouch(s);
        s.seconds(0.3);
    }
    let deer_at = DVec3::new(x0 as f64 + 0.5, f64::from(GROUND + 1), z as f64 + 0.5);
    let mut closest = f32::MAX;
    s.hold(Action::Forward);
    for _ in 0..(30.0 / FRAME) as u32 {
        let eye = s.player.eye_position();
        s.camera.yaw = ((deer_at.z - eye.z) as f32).atan2((deer_at.x - eye.x) as f32);
        s.frame();
        let Some(at) = s.server().animal_position(deer) else { break };
        let feet = s.feet();
        let distance = (at.0 - feet.x as f32).hypot(at.2 - feet.z as f32);
        closest = closest.min(distance);
        if s.server().animal_is_fleeing(deer) || distance < 1.5 {
            break;
        }
    }
    s.release_all();
    if crouched {
        press_crouch(s);
    }
    s.seconds(0.5);
    closest
}

/// **A deer lets a crouched stalker closer than a walker.** The same meadow
/// in two worlds of its own, one deer each -- in one world the first deer's
/// flight would be the second's alarm -- walked at upright and crouched; the
/// crouch is heard at a fifth of a walk and seen at six tenths of a creep
/// (`PlayerSign::low`).
#[test]
fn a_deer_lets_a_crouched_player_come_closer_than_a_walking_one() {
    let (_, z) = FIELD;
    let mut upright = Scenario::new();
    let walking = closest_before_it_runs(&mut upright, z, false);
    assert!(upright.corrections.is_empty(), "the server corrected the walk: {:?}", upright.corrections);
    drop(upright);
    let mut low = Scenario::new();
    let crouched = closest_before_it_runs(&mut low, z, true);
    assert!(
        crouched < walking * 0.75,
        "a deer ran from a walker at {walking:.1} blocks and from a crouched stalker at {crouched:.1}"
    );
    assert!(low.corrections.is_empty(), "the server corrected the stalk: {:?}", low.corrections);
}

/// **A friend sees the crouch**, walking and still, and sees it end.
#[test]
fn a_friend_sees_a_crouched_player_crouched_and_walking_in_short_steps() {
    let mut a = Scenario::new();
    let mut b = a.join("friend");
    let (x0, z) = FIELD;
    a.stand_at(feet_on(x0, z));
    b.stand_at(feet_on(x0 + 4, z + 4));
    a.face(0.0);
    a.until_both(&mut b, 1.0, |_, _| false);
    press_crouch(&mut a);
    let seen = a.until_both(&mut b, 2.0, |_, b| b.remote.iter().next().is_some_and(|f| f.posture == Posture::Crouching));
    assert!(seen, "the friend never saw the crouch");
    a.until_both(&mut b, 0.6, |_, _| false);

    // The photographs: from the front and the side standing still, and from
    // the side in the middle of a step.
    b.shoot_others = true;
    let feet = a.feet();
    let chest = DVec3::new(feet.x, feet.y + 0.8, feet.z);
    for (name, from) in [("crouch_front", DVec3::new(3.2, 0.9, 0.0)), ("crouch_side", DVec3::new(0.0, 0.9, 3.2))] {
        aim_camera(&mut b, chest + from, chest);
        b.shot(name);
    }
    a.hold(Action::Forward);
    a.until_both(&mut b, 1.2, |_, _| false);
    let figure = b.remote.iter().next().expect("the friend's figure");
    assert_eq!(figure.posture, Posture::Crouching, "walking crouched, the friend drew {:?}", figure.posture);
    let feet = figure.drawn_pos();
    let chest = DVec3::new(feet.x, feet.y + 0.8, feet.z);
    aim_camera(&mut b, chest + DVec3::new(0.0, 0.9, 3.2), chest);
    b.shot("crouch_walking_side");
    a.release_all();
    b.shoot_others = false;

    press_crouch(&mut a);
    let stood = a.until_both(&mut b, 2.0, |_, b| b.remote.iter().next().is_some_and(|f| f.posture == Posture::Standing));
    assert!(stood, "the friend never saw the crouched player stand up");
    assert!(a.corrections.is_empty(), "corrected: {:?}", a.corrections);
}

/// **The player's own CROUCH button on the glass is the C key, edge for
/// edge** -- "свои кнопки, эмулирующие клавиши ПК". A button of the player's
/// own for the crouch's binding (`settings::Emits::Bound`), found by the
/// editor's own `room_for` on a 2400x1080 phone and pressed at its middle:
/// what reaches the game is the very event a keyboard's C sends with no text
/// (the frame's `glass_button_event`), and it is the shipped CROUCH button's
/// event too. Played through the world's key door, the thumb crouches the
/// player, the keyboard's C stands them up again -- one toggle, two hands --
/// and the thumb crouches them once more, with the anticheat on and no
/// correction. Rebound to X, the same button presses X.
#[test]
fn a_players_own_crouch_button_crouches_and_stands_exactly_as_the_c_key_does() {
    use crate::platform::touch::{room_for, Hit, Touch};
    use crate::platform::{Event, Key, Size, Text, TouchPhase};
    use crate::settings::{Emits, TouchLayout};
    use crate::ui::keybinds::Keybinds;
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    s.stand_at(feet_on(x0, z));
    s.seconds(1.0);
    let keys = Keybinds::default();
    let phone = Size::new(2400, 1080);
    let mut arrangement = TouchLayout::default();
    let placement = room_for(&arrangement, phone, 1.5, 360.0, Emits::Bound(Action::Rein)).expect("no room for one button");
    let slot = arrangement.add_custom(placement).expect("a slot");
    let mut touch = Touch::default();
    touch.resize(phone, arrangement, 1.5);
    touch.set_holding(Default::default());
    let button = touch.layout().buttons[slot];
    assert!(button.shown, "the player's own CROUCH is not on the glass");
    let key_c = |pressed| Event::Keyboard { key: Some(Key::KeyC), text: Text::default(), pressed, repeat: false };

    // The thumb, as the frame turns it into an event and hands it on.
    let thumb = |s: &mut Scenario, touch: &mut Touch, phase: TouchPhase| {
        let (slot, pressed) = match touch.handle(9, phase, button.centre.0, button.centre.1, std::time::Instant::now()) {
            Hit::Pressed(slot) => (slot, true),
            Hit::Released(slot) => (slot, false),
            Hit::Nothing => panic!("the thumb on the player's own CROUCH pressed nothing"),
        };
        let event = crate::frame::events::glass_button_event(arrangement.placement(slot).emits, pressed, touch, &mut s.input, &keys)
            .expect("the player's own CROUCH sent nothing");
        assert_eq!(event, key_c(pressed), "the button sent something other than the C key");
        let shipped = crate::frame::events::glass_button_event(Emits::Crouch, pressed, touch, &mut s.input, &keys);
        assert_eq!(Some(event), shipped, "the player's own CROUCH and the shipped one sent different things");
        let Event::Keyboard { key: Some(key), pressed, .. } = event else { unreachable!() };
        s.key(key, pressed);
        s.frame();
    };

    thumb(&mut s, &mut touch, TouchPhase::Started);
    thumb(&mut s, &mut touch, TouchPhase::Ended);
    s.seconds(0.5);
    assert!(s.player.crouched, "the thumb on the player's own CROUCH did not crouch");

    // The keyboard's C, the same toggle from the other hand.
    s.key(Key::KeyC, true);
    s.frame();
    s.key(Key::KeyC, false);
    s.seconds(0.5);
    assert!(!s.player.crouched, "C did not stand up a body the thumb had crouched: two toggles, not one");

    thumb(&mut s, &mut touch, TouchPhase::Started);
    thumb(&mut s, &mut touch, TouchPhase::Ended);
    s.seconds(0.5);
    assert!(s.player.crouched, "the second thumb did not crouch again");
    assert!(s.corrections.is_empty(), "the server corrected a crouch from the glass: {:?}", s.corrections);

    // Rebound, the button follows the binding and not the key it was made on.
    let mut moved = Keybinds::default();
    moved.write(Action::Rein, Some(Key::KeyX));
    let event = crate::frame::events::glass_button_event(Emits::Bound(Action::Rein), true, &touch, &mut s.input, &moved);
    assert_eq!(event, Some(Event::Keyboard { key: Some(Key::KeyX), text: Text::default(), pressed: true, repeat: false }), "the button kept pressing C after the crouch moved to X");
}


/// PROBE (temporary): the first-person arms frame by frame, walking upright
/// and crouched, empty-handed and with a tool.
#[test]
#[ignore = "probe"]
fn probe_the_arms_while_crouch_walking() {
    use crate::logic::own_body::FirstPersonHands;
    let layers = crate::engine::texture::FaceLayers::empty_for_test();
    let light = primitive_shared::lighting::LightMap::new();
    for held in [None, Some(t::BLOCK_STONE_PICKAXE)] {
        for crouched in [false, true] {
            let mut s = Scenario::new();
            s.server().hold_wild_spawning();
            let (x0, z) = FIELD;
            s.stand_at(feet_on(x0, z));
            s.face(0.0);
            s.seconds(0.5);
            if let Some(tool) = held {
                s.give(tool, 1);
                s.select(tool);
            }
            if crouched {
                press_crouch(&mut s);
            }
            s.seconds(1.0);
            s.hold(Action::Forward);
            let mut last: Option<Vec3> = None;
            let (mut worst, mut worst_at, mut steps) = (0.0f32, 0u32, Vec::new());
            for frame in 0..240u32 {
                s.frame();
                let held_now = s.inventory.block_in(s.input.hotbar_slot);
                let origin = s.camera.position.as_vec3().floor();
                let eye = (s.camera.position - origin.as_dvec3()).as_vec3();
                let to_view = glam::Mat4::look_to_rh(eye, s.camera.forward(), Vec3::Y);
                let mut hands = FirstPersonHands::default();
                s.own_body.build_hands_into(origin, &light, to_view.inverse(), s.camera.fov_y_radians, s.hand.body_motion(held_now), held_now, &layers, None, &mut hands);
                if hands.arms.0.is_empty() {
                    continue;
                }
                let middle = hands.arms.0.iter().map(|v| to_view.transform_point3(Vec3::from(v.position))).sum::<Vec3>() / hands.arms.0.len() as f32;
                if let Some(last) = last {
                    let step = (middle - last).length();
                    steps.push(step);
                    if step > worst {
                        (worst, worst_at) = (step, frame);
                    }
                }
                last = Some(middle);
            }
            s.release(Action::Forward);
            steps.sort_by(f32::total_cmp);
            let median = steps.get(steps.len() / 2).copied().unwrap_or(0.0);
            let p95 = steps.get(steps.len() * 95 / 100).copied().unwrap_or(0.0);
            println!(
                "[arms] held {:?} crouched {crouched}: {} frames, a frame's step of the arms' middle: median {median:.4}, p95 {p95:.4}, worst {worst:.4} on frame {worst_at}; posture told {:?}, feet went {:.2}",
                held.map(t::block_name),
                steps.len(),
                s.remote.own_state().map(|own| own.posture),
                s.feet().x - f64::from(x0)
            );
        }
    }
}