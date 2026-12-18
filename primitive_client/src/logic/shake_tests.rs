use super::*;

const RIGHT: Vec3 = Vec3::X;
const UP: Vec3 = Vec3::Y;

/// Everything below is measured with the setting at its maximum, so
/// a failure is about the shape of the bob rather than about how
/// much of it the default asks for.
fn shake() -> Shake {
    Shake::new(1.0)
}

fn run_for(shake: &mut Shake, seconds: f32, speed: f32, running: bool) {
    walk_for(shake, seconds, speed, running, running);
}

fn walk_for(shake: &mut Shake, seconds: f32, speed: f32, footed: bool, running: bool) {
    let step = 1.0 / 60.0;
    for _ in 0..((seconds / step) as usize) {
        shake.update(step, speed, footed, running);
    }
}

#[test]
fn standing_still_does_not_move_the_camera() {
    let mut shake = shake();
    run_for(&mut shake, 2.0, 0.0, false);
    assert_eq!(shake.offset(RIGHT, UP), Vec3::ZERO);
    assert_eq!(shake.angles(), Vec3::ZERO);
}

#[test]
fn walking_bobs_and_sprinting_bobs_harder() {
    // The player asked for a bob on foot; the sprint has to stay
    // the louder of the two or the gait stops carrying information.
    let mut walking = shake();
    walk_for(&mut walking, 2.0, 4.3, true, false);
    let mut sprinting = shake();
    walk_for(&mut sprinting, 2.0, 4.3, true, true);

    // Compared at the same phase -- both were fed the same speed
    // for the same time -- so the only difference left is the
    // blend.
    let (walk, sprint) = (walking.stride(), sprinting.stride());
    assert!(walk > 0.0, "a walk did not bob at all");
    assert!(
        sprint > walk * 1.2,
        "a sprint bobs {sprint} against a walk's {walk}, which is not a difference"
    );
    assert!(walking.offset(RIGHT, UP).length() > 0.0, "a walk moved nothing");
    assert!(walking.angles().length() > 0.0, "a walk tilted nothing");
}

#[test]
fn walking_into_a_wall_does_not_bob() {
    // **The classic way to get this wrong.** A phase advanced by
    // `dt` goes on bobbing while the player leans into stone and
    // goes nowhere; this one is advanced by `speed * dt`, and the
    // blend is let go of as well, so the head settles.
    let mut shake = shake();
    walk_for(&mut shake, 2.0, 4.3, true, false);
    assert!(shake.offset(RIGHT, UP).length() > 0.0);
    // Still holding W, still on the ground, going nowhere.
    walk_for(&mut shake, 1.0, 0.0, true, false);
    assert_eq!(shake.offset(RIGHT, UP), Vec3::ZERO, "the wall kept bobbing");
    assert_eq!(shake.angles(), Vec3::ZERO, "the wall kept tilting");
}

#[test]
fn the_bob_switched_off_is_a_bob_that_is_not_there() {
    // `view_bob = 0` is the whole of the setting's contract, and it
    // has to reach the tilt as well as the travel: half an effect
    // switched off is a view that rolls without moving.
    let mut off = Shake::new(0.0);
    walk_for(&mut off, 2.0, 8.8, true, true);
    assert_eq!(off.offset(RIGHT, UP), Vec3::ZERO);
    assert_eq!(off.angles(), Vec3::ZERO);
}

#[test]
fn a_quieter_setting_is_a_quieter_bob_and_not_a_shorter_stride() {
    let mut loud = Shake::new(1.0);
    let mut quiet = Shake::new(0.4);
    walk_for(&mut loud, 2.0, 8.8, true, true);
    walk_for(&mut quiet, 2.0, 8.8, true, true);
    // Same phase, so the ratio is the setting and nothing else.
    assert!(quiet.offset(RIGHT, UP).length() < loud.offset(RIGHT, UP).length());
    assert!(
        (quiet.run_phase - loud.run_phase).abs() < 1e-5,
        "the setting changed how long a stride is"
    );
}

#[test]
fn the_setting_never_shakes_the_screen_off_however_it_is_hand_edited() {
    // A settings file is user input, and this one is read straight
    // into an amplitude.
    for asked in [-4.0, f32::NAN, f32::INFINITY, 900.0] {
        let mut shake = Shake::new(asked);
        walk_for(&mut shake, 2.0, 8.8, true, true);
        let bob = shake.offset(RIGHT, UP).length();
        assert!(bob.is_finite(), "view_bob = {asked} gave {bob}");
        assert!(bob <= 0.12, "view_bob = {asked} threw the view {bob} blocks");
    }
}

#[test]
fn the_stride_passes_through_the_still_view_at_every_footfall() {
    // **What the crosshair is drawn against.** The bob is cosmetic
    // and the aim is not (see `Camera::shake`), so the two are only
    // ever the same picture at the instants the stride is at rest.
    // A waveform with a phase offset in it never has one: the head
    // is level exactly when the view is rolled, and the world
    // straightens under a still crosshair the moment the player
    // stops.
    //
    // Twice per cycle, because a stride is two footfalls.
    let mut shake = shake();
    walk_for(&mut shake, 1.0, 4.3, true, false);
    for footfall in [0.0, std::f32::consts::PI, std::f32::consts::TAU] {
        shake.run_phase = footfall;
        assert!(
            shake.offset(RIGHT, UP).length() < 1e-6,
            "the head is {} off the eye at phase {footfall}",
            shake.offset(RIGHT, UP).length()
        );
        assert!(
            shake.angles().length() < 1e-6,
            "the view is {} radians off level at phase {footfall}",
            shake.angles().length()
        );
    }
}

#[test]
fn the_shake_is_mostly_rotation_because_that_is_what_is_seen() {
    // Regression: the first version was translation only. Six
    // centimetres of head movement against terrain metres away is
    // nearly pure parallax, so the effect was invisible and read as
    // simply not working.
    let mut running = shake();
    run_for(&mut running, 2.0, 8.8, true);
    assert!(
        running.angles().length() > 0.0,
        "sprinting produced no rotation at all"
    );

    let mut hit = shake();
    hit.on_damage(10.0);
    hit.update(1.0 / 60.0, 0.0, false, false);
    assert!(hit.angles().length() > 0.0, "a hit produced no rotation");
}

#[test]
fn the_rotation_stays_small_enough_to_read_as_a_camera_and_not_a_fault() {
    // Big enough to see, small enough not to be motion sickness.
    let mut shake = shake();
    shake.on_damage(1000.0);
    let step = 1.0 / 60.0;
    let mut worst = 0.0f32;
    for _ in 0..600 {
        shake.update(step, 8.8, true, true);
        worst = worst.max(shake.angles().length());
    }
    let degrees = worst.to_degrees();
    assert!(degrees > 0.5, "the shake tops out at {degrees} degrees, invisible");
    assert!(degrees < 12.0, "the shake reaches {degrees} degrees, which is a lurch");
}

#[test]
fn nothing_off_the_ground_bobs() {
    // A footfall is the whole mechanism, so what has no feet on the
    // ground has no bob: a jump, a fall, a swim. This used to be
    // covered by "only a sprint bobs" and is not any more, which is
    // exactly why it is now stated on its own.
    let mut shake = shake();
    walk_for(&mut shake, 2.0, 5.5, false, false);
    assert_eq!(shake.offset(RIGHT, UP), Vec3::ZERO);
    assert_eq!(shake.angles(), Vec3::ZERO);
}

#[test]
fn the_stride_keeps_time_with_the_ground() {
    // Phase advances with distance, not with time, so slowing down
    // lengthens the stride instead of the legs spinning faster.
    // Kept short enough that neither phase wraps past a full turn,
    // or the comparison is between two angles modulo tau and means
    // nothing.
    let mut fast = shake();
    let mut slow = shake();
    for _ in 0..20 {
        fast.update(1.0 / 60.0, 8.8, true, true);
        slow.update(1.0 / 60.0, 2.0, true, true);
    }
    assert!(fast.run_phase < std::f32::consts::TAU);
    assert!(
        fast.run_phase > slow.run_phase,
        "the stride ignored how fast the player was going: {} vs {}",
        fast.run_phase,
        slow.run_phase
    );
}

#[test]
fn sprinting_moves_the_camera_but_not_far() {
    let mut shake = shake();
    run_for(&mut shake, 2.0, 8.8, true);
    let offset = shake.offset(RIGHT, UP);
    assert!(offset.length() > 0.0, "no bob while sprinting");
    assert!(
        offset.length() < 0.12,
        "the bob is {} blocks, which is a lurch not a bob",
        offset.length()
    );
}

#[test]
fn the_bob_stays_within_its_bounds_over_a_long_run() {
    let mut shake = shake();
    let step = 1.0 / 60.0;
    let mut worst = 0.0f32;
    for _ in 0..2000 {
        shake.update(step, 8.8, true, true);
        worst = worst.max(shake.offset(RIGHT, UP).length());
    }
    let bound = (RUN_SWAY * RUN_SWAY + RUN_BOB * RUN_BOB).sqrt() + 1e-3;
    assert!(worst <= bound, "bob reached {worst}, bound is {bound}");
}

#[test]
fn the_bob_actually_oscillates_rather_than_drifting() {
    // A phase that only ever grows one way would slide the camera
    // off to the side instead of swaying.
    let mut shake = shake();
    let step = 1.0 / 60.0;
    let mut lowest = f32::MAX;
    let mut highest = f32::MIN;
    for _ in 0..600 {
        shake.update(step, 8.8, true, true);
        let x = shake.offset(RIGHT, UP).x;
        lowest = lowest.min(x);
        highest = highest.max(x);
    }
    assert!(lowest < 0.0 && highest > 0.0, "swayed only one way");
}

#[test]
fn stopping_eases_the_bob_out_instead_of_snapping() {
    let mut shake = shake();
    run_for(&mut shake, 2.0, 8.8, true);
    let moving = shake.offset(RIGHT, UP).length();
    assert!(moving > 0.0);

    // One frame after letting go it must have shrunk, not vanished.
    shake.update(1.0 / 60.0, 8.8, false, false);
    let just_after = shake.offset(RIGHT, UP).length();
    assert!(just_after < moving, "the bob did not start fading");
    assert!(just_after > 0.0, "the bob snapped off in a single frame");

    run_for(&mut shake, 1.0, 0.0, false);
    assert_eq!(shake.offset(RIGHT, UP), Vec3::ZERO, "the bob never settled");
    assert_eq!(shake.angles(), Vec3::ZERO, "the tilt never settled");
}

#[test]
fn taking_a_hit_shakes_the_view() {
    let mut shake = shake();
    shake.on_damage(6.0);
    shake.update(1.0 / 60.0, 0.0, false, false);
    assert!(shake.offset(RIGHT, UP).length() > 0.0, "a hit did nothing");
}

#[test]
fn a_bigger_hit_shakes_harder() {
    let mut small = shake();
    small.on_damage(2.0);
    small.update(1.0 / 60.0, 0.0, false, false);

    let mut big = shake();
    big.on_damage(18.0);
    big.update(1.0 / 60.0, 0.0, false, false);

    assert!(
        big.trauma() > small.trauma(),
        "damage size did not affect the shake"
    );
}

#[test]
fn the_shake_dies_down_on_its_own() {
    let mut shake = shake();
    shake.on_damage(20.0);
    run_for(&mut shake, 3.0, 0.0, false);
    assert_eq!(shake.trauma(), 0.0);
    assert_eq!(shake.offset(RIGHT, UP), Vec3::ZERO, "the shake never stopped");
}

#[test]
fn repeated_hits_do_not_shake_the_screen_off() {
    let mut shake = shake();
    for _ in 0..50 {
        shake.on_damage(20.0);
    }
    shake.update(1.0 / 60.0, 0.0, false, false);
    assert!(shake.trauma() <= 1.0, "trauma ran away: {}", shake.trauma());
    assert!(
        shake.offset(RIGHT, UP).length() <= TRAUMA_AMPLITUDE * 1.5,
        "the view was thrown {} blocks",
        shake.offset(RIGHT, UP).length()
    );
}

#[test]
fn healing_is_not_a_hit() {
    let mut shake = shake();
    shake.on_damage(-5.0);
    shake.on_damage(0.0);
    assert_eq!(shake.trauma(), 0.0);
}

#[test]
fn a_long_frame_does_not_teleport_the_view() {
    // dt is clamped, so a stall cannot advance the phase by a whole
    // cycle and make the camera jump.
    let mut shake = shake();
    shake.on_damage(20.0);
    shake.update(5.0, 8.8, true, true);
    assert!(shake.offset(RIGHT, UP).length().is_finite());
    assert!(shake.trauma() >= 0.0);
}

#[test]
fn the_bob_follows_the_camera_rather_than_the_world() {
    // Running north and running east must look the same, so the
    // offset is built from the camera's own axes.
    let mut shake = shake();
    run_for(&mut shake, 1.0, 8.8, true);
    let east = shake.offset(Vec3::X, Vec3::Y);
    let north = shake.offset(Vec3::Z, Vec3::Y);
    assert!((east.length() - north.length()).abs() < 1e-6);
    assert_ne!(east, north, "the offset ignored the axes it was given");
}

// -------------------------------------------------------- the jolt

/// How many frames at sixty a second a jolt is allowed to last.
/// [`LANDING_SECONDS`] is 0.34, so two fifths of a second plus the
/// frame the decay finishes in; `HALF_WAY` is where a jolt must
/// still be visible.
const HALF_WAY: usize = 11;
const LANDING_FRAMES: usize = 21;

fn frames(shake: &mut Shake, count: usize) {
    for _ in 0..count {
        shake.update(1.0 / 60.0, 0.0, false, false);
    }
}

#[test]
fn a_hard_landing_jolts_and_the_jolt_comes_home() {
    // A body arriving is knees giving and straightening: a fifth of
    // a second in and it is still bent, two fifths and it is level
    // again. A jolt that never finished would go on refusing
    // quieter ones (`push` compares against what is left) for the
    // rest of the session.
    let mut landed = shake();
    landed.on_landing(1.0);
    frames(&mut landed, HALF_WAY);
    assert!(
        landed.angles().x < 0.0,
        "the landing was over before it should have been"
    );
    frames(&mut landed, LANDING_FRAMES - HALF_WAY);
    assert_eq!(landed.angles(), Vec3::ZERO, "the landing never came home");
}

#[test]
fn stepping_off_a_kerb_does_not_shake_the_screen() {
    // `soundscape` hands over a hardness of zero for anything under
    // its landing threshold, and zero has to mean nothing at all --
    // otherwise every stair in the game is a jolt.
    let mut shake = shake();
    shake.on_landing(0.0);
    assert_eq!(shake.angles(), Vec3::ZERO);
    assert_eq!(shake.offset(RIGHT, UP), Vec3::ZERO);
}

#[test]
fn a_short_drop_does_not_cut_short_the_jolt_of_a_long_fall() {
    // Down a shaft in steps is the ordinary way into a mine, and
    // the small push must not replace the big one -- nor the other
    // way about, or the first landing of a descent would be the
    // only one anybody felt.
    let mut shake = shake();
    shake.on_landing(1.0);
    let jolt = shake.angles().x;
    shake.on_landing(0.2);
    assert_eq!(shake.angles().x, jolt, "a step down swallowed the landing");

    // ...and the other way: once the jolt has faded, the next one
    // is felt.
    frames(&mut shake, LANDING_FRAMES);
    shake.on_landing(0.2);
    assert!(shake.angles().x < 0.0, "the tail of a jolt ate the next landing");
}

#[test]
fn the_recoil_is_not_the_bob_and_the_bob_setting_does_not_silence_it() {
    // Turning `view_bob` off is a statement about walking. A player
    // who turned it off and then stopped being told that their pick
    // had landed, or that the floor had arrived, would file that as
    // a second bug -- the same argument the trauma shake makes.
    let mut off = Shake::new(0.0);
    off.on_landing(1.0);
    assert!(off.angles().x < 0.0, "the bob setting silenced the jolt");
    assert!(off.offset(RIGHT, UP).y < 0.0, "the bob setting silenced the jolt");
}

#[test]
fn a_jolt_never_turns_the_view_sideways() {
    // Yaw is the one axis a mouse owns. A push that moved it would
    // be indistinguishable from the mouse having moved, which is
    // the one thing a first-person camera must never fake.
    //
    // **The trauma shake is the deliberate exception** and is not
    // asserted here: being hurt swings all three axes, because a
    // blow taken is supposed to read as the world hitting the
    // player rather than as the player looking about.
    let mut shake = shake();
    shake.on_landing(1.0);
    assert_eq!(shake.angles().y, 0.0);
    frames(&mut shake, LANDING_FRAMES);
    shake.on_landing(0.4);
    assert_eq!(shake.angles().y, 0.0);
}

#[test]
fn a_recoil_is_bounded_however_it_is_asked_for() {
    // `hardness` is arithmetic on a fall speed and is checked
    // nowhere else.
    for asked in [-3.0, f32::NAN, f32::INFINITY, 40.0] {
        let mut shake = shake();
        shake.on_landing(asked);
        let tilt = shake.angles().length();
        assert!(tilt.is_finite(), "{asked} gave {tilt}");
        assert!(
            tilt <= LANDING_ANGLE + 1e-6,
            "{asked} threw the view {tilt} radians"
        );
    }
}

#[test]
fn the_ground_shakes_for_as_long_as_it_was_told_and_then_is_still() {
    // A quake is seconds of shaking, swelling and dying away -- not a
    // blow's half second, and not a shake that never quite ends.
    let mut shake = Shake::new(0.0);
    shake.tremor(1.0, 4.0);
    assert!(shake.tremor_now() < 0.1, "the shaking began at full strength");
    let mut peak: f32 = 0.0;
    for _ in 0..(3.5 * 60.0) as usize {
        shake.update(1.0 / 60.0, 0.0, true, false);
        peak = peak.max(shake.tremor_now());
    }
    assert!(peak > 0.9, "the shaking never swelled: {peak}");
    assert!(shake.offset(Vec3::X, Vec3::Y).length() > 0.0 || shake.angles().length() > 0.0);
    for _ in 0..60 {
        shake.update(1.0 / 60.0, 0.0, true, false);
    }
    assert_eq!(shake.tremor_now(), 0.0, "the ground was still shaking after it was told to stop");
    assert_eq!(shake.offset(Vec3::X, Vec3::Y), Vec3::ZERO);
}

#[test]
fn a_weaker_rumble_does_not_cut_short_the_quake() {
    // The foreshock and the main shock are the same call at two
    // strengths: the rumble arriving late must not shorten the quake.
    let mut shake = Shake::new(1.0);
    shake.tremor(0.9, 5.0);
    frames(&mut shake, 60);
    shake.tremor(0.2, 1.0);
    frames(&mut shake, 90);
    assert!(shake.tremor_now() > 0.5, "a rumble cut the quake short");
    // ...and nonsense is nothing.
    let mut still = Shake::new(1.0);
    still.tremor(f32::NAN, 3.0);
    still.tremor(1.0, -1.0);
    assert_eq!(still.tremor_now(), 0.0);
}

/// **An axe biting into a trunk nudges the view, and only as far as the
/// bob setting lets it**: "лёгкий толчок камеры" asked for one push the old
/// recoil was taken out for, and whoever turned the bob off turned that
/// off too -- the view does not move for them at all.
#[test]
fn a_chop_into_wood_tips_the_view_a_little_and_not_with_the_bob_off() {
    let mut on = Shake::new(1.0);
    on.on_chop(1.0);
    let tilt = on.angles().x.abs();
    assert!(tilt > 0.001 && tilt < 0.02, "a chop tips the view {tilt} rad");
    let mut off = Shake::new(0.0);
    off.on_chop(1.0);
    assert_eq!(off.angles(), Vec3::ZERO, "with the bob off a chop still moved the view");
}
