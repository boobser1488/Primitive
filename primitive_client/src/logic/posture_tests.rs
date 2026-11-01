use super::*;

#[test]
fn a_seated_eye_is_lower_than_a_standing_one_and_above_the_seat() {
    // The bug: a player "sitting" on a stool saw the world from
    // standing height, because nothing but the server knew they sat.
    let feet = Vec3::new(3.5, 10.5, 7.5);
    let standing = Resting::Standing.eye(feet.as_dvec3());
    let seated = Resting::Sitting { facing: None }.eye(feet.as_dvec3());
    assert!(seated.y < standing.y - 0.5, "sitting did not lower the eye");
    assert!(seated.y > f64::from(feet.y + 0.5), "the seated eye is down at the seat");
    assert_eq!((seated.x, seated.z), (f64::from(feet.x), f64::from(feet.z)));
}

#[test]
fn a_riders_eye_is_over_the_horses_head_and_not_down_in_its_back() {
    // "Я проваливаюсь в лошадь": the rider's eye was a stool-sitter's
    // over the feet the server puts a rider on, which is a quarter of a
    // block over the horse's back -- the crest and the ears in front of it.
    use primitive_shared::animals::Species;
    let horse_feet = glam::DVec3::new(3.5, 40.0, 7.5);
    let rider_feet = horse_feet + glam::DVec3::Y * f64::from(primitive_shared::horse::RIDER_LIFT);
    assert_eq!(Resting::from_wire(Posture::Mounted, 0.0, None), Resting::Astride);
    let eye = Resting::Astride.eye(rider_feet);
    let over = (eye.y - horse_feet.y) as f32;
    let saddle = crate::logic::animal_model::saddle_top();
    assert!((over - (saddle + SEATED_EYE)).abs() < 1e-4, "the eye is {over} over the hooves, the seat {saddle}");
    let head = Species::Horse.height() * 0.5 + Species::Horse.half_extents().1;
    assert!(over > head, "the eye ({over}) is under the top of the horse's head ({head})");
    assert!(Resting::Astride.is_sitting() && Resting::Astride.face_on_sitting_down().is_none());
}

#[test]
fn a_lying_eye_is_at_the_pillow_and_looks_toward_the_foot() {
    // A sleeper's body is laid across the middle of a two-cell bed; the
    // eye has to be at the head end of it, low, and the view along the
    // bed toward the foot -- the direction opposite the head.
    let feet = Vec3::new(10.0, 64.375, 5.5);
    for quarter in 0..4 {
        let head_yaw = quarter as f32 * std::f32::consts::FRAC_PI_2;
        let lying = Resting::Lying { head_yaw };
        let eye = lying.eye(feet.as_dvec3());
        let toward_head = Vec3::new(head_yaw.cos(), 0.0, head_yaw.sin());
        assert!((eye.as_vec3() - feet).dot(toward_head) > 0.5, "the eye is not at the head end");
        assert!(eye.y - f64::from(feet.y) < 0.5, "a lying eye at standing height");
        let (yaw, _) = lying.look_on_lying_down().unwrap();
        let looking = Vec3::new(yaw.cos(), 0.0, yaw.sin());
        assert!(looking.dot(toward_head) < -0.99, "the sleeper looks at the headboard");
    }
    assert_eq!(Resting::Sitting { facing: None }.look_on_lying_down(), None);
}

#[test]
fn sitting_in_a_chair_faces_the_chair_and_sitting_on_a_stool_turns_nothing() {
    // A chair is put down facing something, and sitting in it looks
    // there. A stool has no front: the yaw the server sends with it is
    // the player's own, already stale by the time it arrives, and
    // turning the camera to it would be a jolt for nothing.
    use primitive_shared::types::{faced, seat_yaw, Facing, BLOCK_CHAIR, BLOCK_STOOL};
    let chair = faced(BLOCK_CHAIR, Facing::East);
    let yaw = seat_yaw(chair).expect("a chair faces a way");
    let seated = Resting::from_wire(Posture::Sitting, yaw, Some(chair));
    assert_eq!(seated.face_on_sitting_down(), Some(yaw));
    assert!(seated.is_sitting());
    let on_stool = Resting::from_wire(Posture::Sitting, 1.25, Some(BLOCK_STOOL));
    assert_eq!(on_stool.face_on_sitting_down(), None, "a stool turned the view");
    assert!(on_stool.is_sitting());
    assert_eq!(Resting::from_wire(Posture::Standing, yaw, Some(chair)).face_on_sitting_down(), None);
    // East is +x, which is a yaw of nought in the camera's convention.
    assert!(yaw.abs() < 1e-6, "an east-facing chair is sat in facing {yaw}");
}

const FRAME: f32 = 1.0 / 60.0;

#[test]
fn the_night_passes_in_the_dark_and_the_dark_lifts_on_a_player_still_lying_in_bed() {
    // The whole sequence a sleeper sees, a frame at a time: lying down,
    // the screen going dark gradually, the night passing (on the
    // server's clock) behind a screen that is already black, the waking,
    // a moment's more dark, the dark lifting -- and the body still in
    // the bed until a key is pressed.
    use primitive_shared::body::{FALLING_ASLEEP_SECONDS, NIGHT_PASSES_AFTER_SECONDS};
    let lying = Resting::Lying { head_yaw: 0.0 };
    let (mut sleep, mut rising) = (Sleep::default(), Rising::default());
    assert_eq!(sleep.darkness(), 0.0);

    sleep.set_asleep(true);
    let (mut t, mut last) = (0.0, 0.0);
    while t < FALLING_ASLEEP_SECONDS * 0.5 {
        assert!(!sleep.tick(FRAME), "a sleeper going to sleep was told it is morning");
        assert!(!rising.ask(lying, false));
        t += FRAME;
        assert!(sleep.darkness() >= last, "the dark flickered on the way down");
        last = sleep.darkness();
    }
    assert!(
        sleep.darkness() > 0.05 && sleep.darkness() < 0.95,
        "half way through the fall the screen is at {}, not part way dark",
        sleep.darkness()
    );
    while t < NIGHT_PASSES_AFTER_SECONDS {
        sleep.tick(FRAME);
        t += FRAME;
    }
    assert_eq!(
        sleep.darkness(),
        1.0,
        "the server passes the night at {NIGHT_PASSES_AFTER_SECONDS} s and the screen is not black yet"
    );

    // The new hour, then the waking.
    sleep.set_asleep(false);
    sleep.tick(DAWN_HOLD_SECONDS * 0.5);
    assert_eq!(sleep.darkness(), 1.0, "the dark lifted on the frame the waking came, before the sky caught up");
    let mut frames = 0;
    while !sleep.tick(FRAME) {
        frames += 1;
        assert!(frames < 600, "the dark never lifted, or lifted without the morning being said");
    }
    assert_eq!(sleep.darkness(), 0.0);
    assert!(!sleep.tick(FRAME), "the morning was said twice");

    // Still lying: nothing here gets anybody up until they ask.
    assert!(!rising.ask(lying, false));
    assert!(rising.ask(lying, true), "a step in the morning did not ask to get up");
    assert!(!rising.ask(lying, true), "a held key asked to get up every frame");
    assert!(!rising.ask(Resting::Standing, true));
}

#[test]
fn a_key_still_held_from_walking_to_the_bed_does_not_get_the_player_straight_back_up() {
    // The client's half of "при сне игрок сразу встает": the player walks
    // up holding forward and clicks the bed, and the key they were
    // already holding asked to get up on the first frame they lay there.
    for resting in [Resting::Lying { head_yaw: 1.0 }, Resting::Sitting { facing: None }] {
        let mut rising = Rising::default();
        for _ in 0..30 {
            assert!(!rising.ask(resting, true), "a key held since before {resting:?} got the player up");
        }
        assert!(!rising.ask(resting, false));
        assert!(rising.ask(resting, true), "a fresh press after letting go did not get them up");
    }
}

#[test]
fn getting_up_before_the_screen_is_black_lifts_the_dark_at_once_and_is_not_a_morning() {
    let mut sleep = Sleep::default();
    sleep.set_asleep(true);
    sleep.tick(primitive_shared::body::FALLING_ASLEEP_SECONDS * 0.4);
    let partway = sleep.darkness();
    sleep.set_asleep(false);
    sleep.tick(FRAME);
    assert!(sleep.darkness() < partway, "a waking that interrupted the fall was held in the dark");
    let mut morning = false;
    for _ in 0..300 {
        morning |= sleep.tick(FRAME);
    }
    assert_eq!(sleep.darkness(), 0.0);
    assert!(!morning, "getting straight back up was greeted as the morning");
}

#[test]
fn a_sleeper_is_told_the_night_is_waiting_on_the_others_only_once_it_should_have_passed() {
    use primitive_shared::body::NIGHT_PASSES_AFTER_SECONDS;
    let mut sleep = Sleep::default();
    sleep.set_asleep(true);
    sleep.tick(NIGHT_PASSES_AFTER_SECONDS);
    assert!(!sleep.waiting(), "a lone sleeper was told somebody is awake before the night could pass");
    sleep.tick(LONELY_AFTER_SECONDS);
    assert!(sleep.waiting());
    sleep.set_asleep(false);
    assert!(!sleep.waiting(), "a waking sleeper is still waiting for the night");
}

/// **The height a ridden horse keeps clear over its back is the rider's
/// head** (`horse::RIDER_HEAD`): the seated eye over the saddle, as drawn,
/// and the crown of a head over that. Set by hand in the shared crate, which
/// cannot read the horse's model; if the saddle moves, this says so, rather
/// than a rider's eye going into the lintel of a door the horse passes.
#[test]
fn a_riders_head_is_inside_the_height_the_horse_keeps_clear_for_it() {
    use primitive_shared::geometry::PLAYER_HEIGHT;
    use primitive_shared::horse::{HEIGHT, RIDER_HEAD, RIDER_LIFT};
    let horse = glam::DVec3::new(0.5, 20.0, 0.5);
    let eye = Resting::Astride.eye(horse + glam::DVec3::Y * f64::from(RIDER_LIFT));
    let crown = eye.y + f64::from(PLAYER_HEIGHT - EYE_HEIGHT) - horse.y;
    assert!(eye.y - horse.y > f64::from(HEIGHT), "a rider's eye is inside the horse");
    assert!(crown <= f64::from(RIDER_HEAD) + 0.02, "the rider's head at {crown:.2} stands over the {RIDER_HEAD} kept clear");
    assert!(crown >= f64::from(RIDER_HEAD) - 0.25, "{RIDER_HEAD} is kept clear for a head at {crown:.2}: doors a rider fits are refused");
}

/// **A rider under a low roof ducks under it, and nobody else does.** The
/// eye in the saddle was in the stone of a stable's roof, the walls drawn
/// from inside; in the open it stays where it was.
#[test]
fn a_rider_under_a_low_roof_sees_from_under_it_and_a_stander_is_not_moved() {
    use primitive_shared::types::{BlockId, BLOCK_AIR, BLOCK_STONE};
    let eye = glam::DVec3::new(0.5, 22.3, 0.5);
    let roof = |_: i32, y: i32, _: i32| -> Option<BlockId> { Some(if y == 22 { BLOCK_STONE } else { BLOCK_AIR }) };
    let ducked = Resting::Astride.ducked(eye, roof);
    assert!(ducked.y < 22.0 - 0.1 + 1e-9, "the rider's eye stayed in the roof at {}", ducked.y);
    assert!(ducked.y >= eye.y - 0.9 - 1e-9, "the rider ducked further than a body bends");
    assert_eq!(Resting::Standing.ducked(eye, roof), eye, "a standing eye was moved");
    let open = |_: i32, _: i32, _: i32| -> Option<BlockId> { Some(BLOCK_AIR) };
    assert_eq!(Resting::Astride.ducked(eye, open), eye, "a rider in the open ducked");
    // An underside a hair over the eye cuts the view as well.
    let low = glam::DVec3::new(0.5, 21.95, 0.5);
    assert!(Resting::Astride.ducked(low, roof).y <= 22.0 - 0.12 + 1e-9);
}

/// **An eye within the near plane's reach of the water's lid is put off it,
/// on the side the fog is drawn for -- and nowhere else is moved.** Afloat,
/// the owner's eye was four hundredths over the lid at 67.88 and the lid
/// was clipped off across the lower screen; coming up, the eye passed the
/// same band from under it. A diver deep down, a swimmer well clear and an
/// eye over dry ground stay where they are, and under ice the lid is the
/// ice's underside, a whole block up.
#[test]
fn an_eye_at_the_waterline_is_kept_off_the_lid_on_the_side_the_fog_says() {
    use primitive_shared::types::{BlockId, BLOCK_AIR, BLOCK_ICE, BLOCK_STONE, BLOCK_WATER};
    let pool = |_: i32, y: i32, _: i32| -> Option<BlockId> {
        Some(match y {
            ..=64 => BLOCK_STONE,
            65..=67 => BLOCK_WATER,
            _ => BLOCK_AIR,
        })
    };
    let lid = 67.0 + f64::from(primitive_shared::fluid::surface_height(BLOCK_WATER));
    let reach = 0.08;
    let at = |y: f64| glam::DVec3::new(-3.2, y, 26.0);

    // The owner's float: over the lid by less than the reach.
    let afloat = clear_of_the_lid(at(lid + 0.04), false, reach, pool);
    assert!(afloat.y > lid + reach, "afloat, the eye stayed at {:.3} over a lid at {lid:.3}", afloat.y);
    assert!(afloat.y < lid + reach + 0.02, "afloat, the eye was lifted to {:.3}: further than the band", afloat.y);
    assert_eq!((afloat.x, afloat.z), (-3.2, 26.0), "the eye was moved sideways");
    // Coming up: under the lid by a few hundredths, the fog still on.
    let rising = clear_of_the_lid(at(lid - 0.03), true, reach, pool);
    assert!(rising.y < lid - reach, "coming up, the eye stayed at {:.3} under a lid at {lid:.3}", rising.y);
    // The fog's side wins over the eye's: a dry eye trailing under the lid
    // (a step's ease, standing up out of the shallows) is put over it.
    let trailing = clear_of_the_lid(at(lid - 0.6), false, reach, pool);
    assert!(trailing.y > lid + reach, "a dry eye was left under the water at {:.3}", trailing.y);

    for (eye, under, what) in [
        (lid - 1.5, true, "a diver deep in the pool"),
        (lid + 0.3, false, "a swimmer's eye well over the water"),
        (lid - 0.3, true, "a swimmer's eye well under the water"),
    ] {
        assert_eq!(clear_of_the_lid(at(eye), under, reach, pool), at(eye), "{what} was moved");
    }
    let dry = |_: i32, y: i32, _: i32| -> Option<BlockId> { Some(if y <= 66 { BLOCK_STONE } else { BLOCK_AIR }) };
    assert_eq!(clear_of_the_lid(at(67.03), false, reach, dry), at(67.03), "an eye over dry ground was moved");

    let frozen = |_: i32, y: i32, _: i32| -> Option<BlockId> {
        Some(match y {
            ..=64 => BLOCK_STONE,
            65..=67 => BLOCK_WATER,
            68 => BLOCK_ICE,
            _ => BLOCK_AIR,
        })
    };
    let under_ice = clear_of_the_lid(at(67.97), true, reach, frozen);
    assert!(under_ice.y < 68.0 - reach, "under ice the eye stayed at {:.3}, in reach of its underside", under_ice.y);
}
