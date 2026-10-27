use super::*;
use primitive_shared::types::{BLOCK_IRON_PICKAXE, BLOCK_STONE_AXE, BLOCK_STONE_PICKAXE};

fn holding(block: BlockId) -> Outfit {
    let mut outfit = Outfit::BARE;
    outfit.holding = block;
    outfit
}

/// **The spinning arm, held to an arm's reach.** "чуть ли не на 360
/// крутит рукой": a blow drew the haft to 217 degrees from straight down
/// at every chop and 229 at a strike, and the arm up to 159. Every chop
/// and every blow, at every weight of head in the game, aimed anywhere a
/// player can look, at every phase: the shoulder inside its natural arc,
/// the haft never further back than a pick laid over the shoulder, and a
/// chop's whole travel within the blow's.
#[test]
fn no_blow_ever_leaves_the_shoulder_s_natural_arc() {
    for heft in [0.0f32, 0.3, 0.6, 1.0] {
        for pitch in [-1.4f32, -0.6, 0.0, 0.6, 1.4] {
            let mut chop_range = (f32::MAX, f32::MIN);
            for i in 0..=200 {
                let t = i as f32 / 200.0;
                for arm in [Arm::Chop { phase: t, raised: 1.0 }, Arm::Swing(t), Arm::Thrust(t), Arm::Mow(t), Arm::Cast(t), Arm::Wind(t)] {
                    let pose = Pose { arm: Some(arm), heft, pitch, outfit: holding(BLOCK_STONE_PICKAXE), ..Pose::default() };
                    let rig = rig(&pose);
                    for side in 0..2 {
                        let s = rig.shoulder[side][0];
                        assert!(
                            s >= SHOULDER_ARC.0 - 1e-4 && s <= SHOULDER_ARC.1 + 1e-4,
                            "{arm:?} at heft {heft}, pitch {pitch}: a shoulder at {:.0} degrees",
                            s.to_degrees()
                        );
                    }
                    let haft = haft_angle(&rig);
                    assert!(
                        haft <= HAFT_REACH + 1e-4,
                        "{arm:?} at heft {heft}, pitch {pitch}: the haft points {:.0} degrees from straight down",
                        haft.to_degrees()
                    );
                    if matches!(arm, Arm::Chop { .. }) {
                        chop_range = (chop_range.0.min(rig.forearm(Side::Right)), chop_range.1.max(rig.forearm(Side::Right)));
                    }
                }
            }
            let travel = chop_range.1 - chop_range.0;
            assert!(travel > 0.5, "a chop at heft {heft} hardly moves the arm ({:.0} degrees)", travel.to_degrees());
            // The blow struck at somebody, which the digging rhythm now is
            // (`chop`): wide, and not a windmill.
            assert!(travel < 1.4, "a chop at heft {heft} swings the forearm {:.0} degrees", travel.to_degrees());
        }
    }
}

/// **...and not because something holds them there**: the chop and the
/// blow are *drawn* inside the reach, at every weight and every aim, and
/// the clamps in `rig` are a safety that never has to act on them.
#[test]
fn the_blows_are_drawn_inside_the_reach_before_anything_holds_them_there() {
    for heft in [0.0f32, 0.5, 1.0] {
        for aim in [-1.0f32, 0.0, 0.8] {
            for i in 0..=100 {
                let t = i as f32 / 100.0;
                for (name, upper) in [("a chop", chop(t, heft, aim)), ("a blow", swing(t, heft, aim))] {
                    let shoulder = upper.shoulder[0];
                    assert!(shoulder >= SHOULDER_ARC.0 && shoulder <= SHOULDER_ARC.1, "{name} at {t}: shoulder {shoulder}");
                    let haft = shoulder + upper.elbow + HAFT_OFFSET + upper.wrist;
                    assert!(haft <= HAFT_REACH + 1e-4, "{name} at heft {heft}, aim {aim}: haft at {:.0} degrees", haft.to_degrees());
                }
            }
        }
    }
}

/// **A heavier head is drawn back further and never past the reach.**
#[test]
fn a_heavy_head_is_drawn_back_further_than_a_light_one() {
    let top = |heft: f32| {
        (0..100)
            .map(|i| haft_angle(&rig(&Pose { arm: Some(Arm::Chop { phase: i as f32 / 100.0, raised: 1.0 }), heft, ..Pose::default() })))
            .fold(f32::MIN, f32::max)
    };
    assert!(top(1.0) > top(0.0) + 0.05, "an iron pick is drawn back no further than a fist ({} against {})", top(1.0), top(0.0));
}

/// The figure's arm between two frames, at a frame rate, for somebody
/// digging and striking and changing tools, with one 200 ms frame in it.
fn worst_turn_in_a_frame(fps: f32) -> f32 {
    let mut animator = Animator::new();
    let mut drive = Drive { outfit: holding(BLOCK_STONE_PICKAXE), working: true, ..Drive::default() };
    let mut last: Option<Rig> = None;
    let mut worst = 0.0f32;
    let mut clock = 0.0f32;
    let mut frame = 0;
    while clock < 4.0 {
        let dt = if frame == 150 { 0.2 } else { 1.0 / fps };
        // A blow at somebody in the middle of the work, and an iron pick
        // swapped in mid-blow.
        if frame == 100 {
            animator.begin(Action::Strike, Some(BLOCK_STONE_AXE));
        }
        if frame == 120 {
            drive.outfit = holding(BLOCK_IRON_PICKAXE);
        }
        if frame == 200 {
            drive.working = false;
        }
        animator.step(dt, &drive);
        let shown = animator.shown(dt);
        if let Some(before) = last {
            let (a, b) = (before.values(), shown.values());
            for i in 1..a.len() {
                worst = worst.max((a[i] - b[i]).abs());
            }
        }
        last = Some(shown);
        clock += dt;
        frame += 1;
    }
    worst
}

/// **No joint jumps between two frames**: at sixty and a hundred and
/// forty-four, through a dig, a blow struck in the middle of it, a heavier
/// pick taken up mid-blow, a 200 ms stall and the work stopping -- every
/// angle of the body turns by at most `MAX_TURN_PER_FRAME` in one frame,
/// where the old arm turned 25 degrees a frame at sixty on every blow and
/// a stall put it wherever the clock had got to.
#[test]
fn no_joint_jumps_between_two_frames_even_across_a_stall() {
    for fps in [60.0, 144.0] {
        let worst = worst_turn_in_a_frame(fps);
        assert!(
            worst <= MAX_TURN_PER_FRAME + 1e-4,
            "at {fps} fps a joint turned {:.0} degrees in one frame",
            worst.to_degrees()
        );
    }
}

/// The digging rhythm is the hand's: the same number of blows a second on
/// another screen as in the digger's own hand and in the knocks the ear
/// hears, and slower with a heavier head.
#[test]
fn another_player_digs_at_the_rhythm_their_own_hand_digs_at() {
    for held in [BLOCK_STONE_PICKAXE, BLOCK_IRON_PICKAXE] {
        let mut animator = Animator::new();
        let drive = Drive { outfit: holding(held), working: true, ..Drive::default() };
        // Up into the work first.
        for _ in 0..60 {
            animator.step(1.0 / 60.0, &drive);
        }
        let mut wraps = 0;
        let mut last = animator.pose();
        for _ in 0..600 {
            animator.step(1.0 / 60.0, &drive);
            let pose = animator.pose();
            if let (Some(Arm::Chop { phase: a, .. }), Some(Arm::Chop { phase: b, .. })) = (last.arm, pose.arm) {
                wraps += u32::from(b < a);
            }
            last = pose;
        }
        let expected = 10.0 / crate::logic::hand::dig_seconds(Some(held));
        assert!((wraps as f32 - expected).abs() <= 1.0, "{wraps} blows in ten seconds against the hand's {expected:.1}");
    }
}

/// The arm opposite the leg on its own side: a walk, not a march; and the
/// feet opposite each other -- measured at the feet, because with a knee
/// the thigh of a leg swinging through leads its own foot.
#[test]
fn a_walking_player_swings_the_arm_opposite_the_leg() {
    use crate::logic::player_model::{Figure, PARTS, SHIN_LEFT, SHIN_RIGHT};
    // The moment the right foot comes down in front.
    let pose = Pose { speed: WALKING, phase: 0.0, yaw: -FRAC_PI_2, ..Pose::default() };
    let rig = rig(&pose);
    let figure = Figure::new(&pose, &rig, glam::Vec3::ZERO);
    // In the figure's own frame: -z ahead.
    let ahead = |part: usize| -figure.place(part, glam::Vec3::new(PARTS[part].at[0], 0.0, 0.0)).z * 16.0;
    assert!(ahead(SHIN_RIGHT) > 3.0, "the right foot is not out in front as it lands ({})", ahead(SHIN_RIGHT));
    assert!(ahead(SHIN_LEFT) < -1.0, "the left foot is not behind ({})", ahead(SHIN_LEFT));
    assert!(rig.shoulder[0][0] < -0.2, "the right arm swings with the right leg, which is a march");
    assert!(rig.shoulder[1][0] > 0.2, "the left arm is not forward as the right foot lands");
    // ...and the head looks where they look, whatever the stride.
    assert!((joint_angle(Joint::Head, &pose) - rig.lean).abs() < 1e-4, "the head nods with the stride");
    assert!(joint_angle(Joint::ArmRight, &pose) < 0.0 && joint_angle(Joint::ArmLeft, &pose) > 0.0);
    assert!(joint_angle(Joint::LegRight, &pose) > 0.0, "the landing leg is not reaching forward");
    let _ = joint_angle(Joint::LegLeft, &pose);
}

/// **A blow rocks the body back; it does not throw a limb about.** At the
/// height of the flinch, wherever the blow landed, the trunk leans back,
/// no arm comes forward -- a chest blow threw both forward, and the one
/// struck read as the one shoving with two hands -- and no joint is swung
/// as far as half a radian (an arm went seven tenths).
#[test]
fn a_blow_taken_rocks_the_body_back_and_throws_no_arm_forward() {
    use primitive_shared::injury::Part;
    let still = rig(&Pose::default());
    for part in [Part::Head, Part::Torso, Part::RightArm, Part::LeftArm, Part::RightLeg, Part::LeftLeg] {
        let struck = rig(&Pose { flinch: Some((part, 0.2)), ..Pose::default() });
        assert!(struck.lean < still.lean - 0.15, "a blow on the {part:?} did not rock the body back");
        for side in 0..2 {
            assert!(
                struck.shoulder[side][0] <= still.shoulder[side][0] + 1e-4,
                "a blow on the {part:?} threw an arm forward"
            );
        }
        let (a, b) = (still.values(), struck.values());
        let thrown = a.iter().zip(&b).skip(1).map(|(a, b)| (a - b).abs()).fold(0.0f32, f32::max);
        assert!(thrown < 0.5, "a blow on the {part:?} swung a joint {thrown:.2} radians");
    }
}

/// **A blow at somebody is one arm's**: the left arm stays where it was
/// through the whole of a swing with a fist or an axe, and the trunk turns
/// into it rather than leaning both shoulders at the target.
#[test]
fn a_blow_struck_at_somebody_is_struck_with_one_arm() {
    for (held, heft) in [(BLOCK_AIR, 0.0), (BLOCK_STONE_AXE, crate::logic::hand::heft(Some(BLOCK_STONE_AXE)))] {
        let still = rig(&Pose { outfit: holding(held), ..Pose::default() });
        for i in 0..=20 {
            let t = i as f32 / 20.0;
            let swung = rig(&Pose { arm: Some(Arm::Swing(t)), heft, outfit: holding(held), ..Pose::default() });
            let moved = (swung.shoulder[1][0] - still.shoulder[1][0]).abs().max((swung.elbow[1] - still.elbow[1]).abs());
            assert!(moved < 1e-4, "the left arm moved {moved:.2} at {t:.2} of a blow with {held}");
        }
    }
}

/// Standing still is standing still, whatever the phase was left at.
#[test]
fn a_player_who_is_not_moving_does_not_walk_on_the_spot() {
    let a = rig(&Pose { phase: 0.1, ..Pose::default() });
    let b = rig(&Pose { phase: 0.6, ..Pose::default() });
    assert_eq!(a, b);
}

/// **Getting up out of the water the arm never goes past its reach**,
/// on any frame between the stroke and the stand: the rigs drawn
/// between are held to the haft's reach as each target is.
#[test]
fn standing_up_out_of_a_stroke_never_carries_the_arm_past_its_reach() {
    let frame = 1.0 / 60.0;
    for age in [0.0f32, 0.3, 0.7, 1.1, 1.4] {
        let mut animator = Animator::new();
        let swim = Drive { posture: Posture::Swimming, on_ground: false, outfit: holding(BLOCK_STONE_AXE), pitch: -0.6, ..Drive::default() };
        for _ in 0..((age + 0.5) / frame) as usize {
            animator.step(frame, &swim);
            animator.shown(frame);
        }
        let stand = Drive { posture: Posture::Standing, on_ground: true, ..swim };
        for _ in 0..40 {
            animator.step(frame, &stand);
            let shown = animator.shown(frame);
            assert!(haft_angle(&shown) <= HAFT_REACH + 1e-4, "the arm went {:.0} degrees round", haft_angle(&shown).to_degrees());
        }
    }
}

/// A crouch and a landing keep the feet under the hips: the bend that
/// lowers the body puts the sole straight below the hip.
#[test]
fn a_crouch_keeps_the_feet_under_the_body() {
    use crate::logic::player_model::{Figure, PARTS, SHIN_RIGHT};
    for drop in [0.5f32, 2.0, 4.0] {
        let (hip, knee) = bend_for_drop(drop);
        let rig = Rig { drop, hip: [[hip, 0.0, 0.0]; 2], knee: [knee; 2], ..Rig::default() };
        let figure = Figure::new(&Pose { yaw: -FRAC_PI_2, ..Pose::default() }, &rig, glam::Vec3::ZERO);
        let sole = figure.place(SHIN_RIGHT, glam::Vec3::new(PARTS[SHIN_RIGHT].at[0], 0.0, 0.0)) * 16.0;
        assert!(sole.z.abs() < 1e-3, "a crouch of {drop} puts the foot {} off the hip", sole.z);
        assert!(sole.y.abs() < 1e-3, "a crouch of {drop} puts the foot at {}", sole.y);
    }
}

/// The head looks where the player does, and no further round than a
/// neck turns: past it, the body comes round too.
#[test]
fn the_head_turns_as_far_as_a_neck_does_and_then_the_body_follows() {
    let mut animator = Animator::new();
    animator.step(1.0 / 60.0, &Drive::default());
    let look = Drive { look_yaw: 2.5, ..Drive::default() };
    animator.step(1.0 / 60.0, &look);
    let pose = animator.pose();
    assert!(pose.head_yaw.abs() <= NECK + 1e-3, "the head turned {} on its neck", pose.head_yaw);
    assert!(shortest_turn(pose.yaw, 2.5).abs() <= NECK + 1e-3, "the body stayed behind a turned head");
    // Standing a while longer, the body comes round to face the look.
    for _ in 0..240 {
        animator.step(1.0 / 60.0, &look);
    }
    assert!(animator.pose().head_yaw.abs() < 0.1, "the body never came round to the look");
}

/// **The head turns first**: a glance aside leaves the body where it
/// stands however long it is held, and a look past the dead zone brings
/// the body round -- over a fraction of a second, not in a frame, and
/// with the feet stepping round under it.
#[test]
fn a_glance_turns_only_the_head_and_a_look_well_round_turns_the_body_with_its_feet() {
    let frame = 1.0 / 60.0;
    let mut animator = Animator::new();
    animator.step(frame, &Drive::default());
    let glance = Drive { look_yaw: 0.6, ..Drive::default() };
    for _ in 0..240 {
        animator.step(frame, &glance);
    }
    assert!(animator.pose().yaw.abs() < 1e-4, "a glance of 35 degrees turned the body to {}", animator.pose().yaw);
    assert!((animator.pose().head_yaw - 0.6).abs() < 1e-4, "the head did not take the glance");

    let round = Drive { look_yaw: 1.1, ..Drive::default() };
    let phase = animator.pose().phase;
    animator.step(frame, &round);
    assert!(animator.pose().yaw < 0.1, "the body spun round in one frame, to {}", animator.pose().yaw);
    let mut stepped = 0.0f32;
    for _ in 0..12 {
        animator.step(frame, &round);
        stepped = stepped.max(animator.pose().shuffle);
    }
    assert!(stepped > 0.5, "the feet did not step round under the turn ({stepped})");
    assert!(animator.pose().phase != phase, "the stride clock stood still through a turn on the spot");
    let turning = rig(&animator.pose());
    assert!(turning.hip[0][0] != turning.hip[1][0], "the two legs moved as one through the turn");
    for _ in 0..60 {
        animator.step(frame, &round);
    }
    assert!(shortest_turn(animator.pose().yaw, 1.1).abs() < TURN_DONE + 0.02, "the body did not come round in a second");
}

/// **A free look turns the head and leaves the body**, as far round as a
/// neck and shoulders go and no further: the body holds, or turns to
/// the way the keys steer.
#[test]
fn a_free_look_turns_the_head_a_hundred_degrees_and_never_the_body() {
    let frame = 1.0 / 60.0;
    let mut animator = Animator::new();
    animator.step(frame, &Drive::default());
    let look = Drive { look_yaw: 1.7, free_look: true, ..Drive::default() };
    for _ in 0..120 {
        animator.step(frame, &look);
    }
    let pose = animator.pose();
    assert!(pose.yaw.abs() < 1e-4, "a free look turned the body to {}", pose.yaw);
    let shown = rig(&pose);
    // In the figure's own turn, the yaw's the other way round (`rig`).
    let turned = -(shown.head[1] + shown.twist);
    assert!((turned - 1.7).abs() < 0.02, "the head and shoulders looked {turned} round, not 1.7");
    // Past the limit the body is dragged, as by a neck: the look is the
    // free look's to hold inside it (`free_look::FreeLook`).
    let too_far = Drive { look_yaw: 2.6, ..look };
    animator.step(frame, &too_far);
    assert!(shortest_turn(animator.pose().yaw, 2.6).abs() <= FREE_LOOK + 1e-4);
    // Steered, the body turns to the keys' way, not to the look.
    let steered = Drive { look_yaw: 1.0, steer: Some(-0.5), velocity: glam::Vec2::new(0.0, -3.0), ..look };
    for _ in 0..120 {
        animator.step(frame, &steered);
    }
    assert!((animator.pose().yaw + 0.5).abs() < 0.05, "the body faces {} and the keys walk -0.5", animator.pose().yaw);
}

/// The trunk's lean off upright as the figure draws it, in radians, forward
/// positive: the torso box's own up, seen from the side the figure faces.
fn drawn_lean(pose: &Pose, rig: &Rig) -> f32 {
    use crate::logic::player_model::{Figure, TORSO};
    // Faced along +x (`Figure::new`: a yaw of nought looks along +X).
    let figure = Figure::new(&Pose { yaw: 0.0, ..*pose }, rig, glam::Vec3::ZERO);
    let up = figure.orientation(TORSO) * glam::Vec3::Y;
    up.x.atan2(up.y)
}

/// **"Игрок почему-то сгибается назад, когда ломает."** Every blow at a
/// block -- the digging rhythm and the blow struck with it, with a bare
/// fist, a stick, a pick and an axe, looking ahead or down at the feet and
/// crouched to them -- keeps the trunk from upright forward: drawn up
/// straighter for the wind-up, and never past upright behind. The wind-up
/// used to take the trunk two hundredths of a radian behind the hips, from
/// a tenth and a half in front of them at the blow: an eleven-degree rock
/// back on every blow, three times a second, that ended leaning back. Asked
/// of the figure as drawn (`Figure`) and of the rig the animator eases
/// toward a watcher's screen, so neither the pose nor its easing can do it.
#[test]
fn a_body_breaking_a_block_never_leans_back_past_upright() {
    use primitive_shared::types::{BLOCK_AIR, BLOCK_STICK};
    for held in [BLOCK_AIR, BLOCK_STICK, BLOCK_STONE_PICKAXE, BLOCK_STONE_AXE, BLOCK_IRON_PICKAXE] {
        let hand = Some(held).filter(|&b| b != BLOCK_AIR);
        let heft = crate::logic::hand::heft(hand);
        for (pitch, crouch) in [(0.6f32, 0.0f32), (0.0, 0.0), (-0.7, 0.0), (-1.2, 1.0)] {
            for i in 0..=100 {
                let t = i as f32 / 100.0;
                for arm in [Arm::Chop { phase: t, raised: 1.0 }, Arm::Swing(t)] {
                    let pose = Pose { arm: Some(arm), heft, pitch, crouch, outfit: holding(held), ..Pose::default() };
                    let lean = drawn_lean(&pose, &rig(&pose));
                    assert!(
                        lean >= -1e-4,
                        "{arm:?} with {held} looking {pitch:+.1}, crouched {crouch}: the trunk leans {:.1} degrees back",
                        -lean.to_degrees()
                    );
                }
            }
            // ...and through the animator, as a friend's screen eases it.
            let mut animator = Animator::new();
            let drive = Drive { outfit: holding(held), working: true, pitch, crouch: crouch > 0.0, ..Drive::default() };
            for frame in 0..600 {
                animator.step(1.0 / 60.0, &drive);
                if frame % 50 == 0 {
                    animator.begin(primitive_shared::protocol::Action::Strike, hand);
                }
                let shown = animator.shown(1.0 / 60.0);
                let lean = drawn_lean(&animator.pose(), &shown);
                assert!(lean >= -1e-4, "{held} looking {pitch:+.1}: frame {frame} of a dig leans {:.1} degrees back", -lean.to_degrees());
            }
        }
    }
}

/// **The swimmer's wave runs from the head to the feet**, twice a stroke:
/// over each half of a stroke the head's swing peaks first, then the
/// chest's, then the thighs', then the knees' straightening -- a dolphin's
/// body, not a plank rocking or a pair of legs fluttering on their own
/// (`swim_wave`). The thighs beat down as the hands go in and as they come
/// out (`SWIM_GLIDE`, `SWIM_PULL_ENDS`).
#[test]
fn a_swimmers_wave_runs_from_the_head_to_the_feet_twice_a_stroke() {
    let peak = |pick: &dyn Fn(&SwimWave) -> f32, from: f32| {
        (0..500)
            .map(|i| from + i as f32 / 1000.0)
            .max_by(|a, b| pick(&swim_wave(*a, 1.0)).total_cmp(&pick(&swim_wave(*b, 1.0))))
            .unwrap()
    };
    for half in [0.0, 0.5] {
        // Searched from a little before the head's peak, so a lag is a later
        // number and never a wrap.
        let from = half + 0.125 - 0.2;
        let head = peak(&|w| w.head, from);
        let chest = peak(&|w| w.chest, from);
        let hips = peak(&|w| w.hips, from);
        let knees = peak(&|w| -w.knees, from);
        assert!(
            head < chest && chest < hips && hips < knees,
            "the wave at {half}: head {head:.3}, chest {chest:.3}, hips {hips:.3}, knees straightest {knees:.3}"
        );
    }
    let beats = [peak(&|w| w.hips, -0.125), peak(&|w| w.hips, 0.375)];
    assert!((beats[0] - 0.125).abs() < 0.01 && (beats[1] - 0.625).abs() < 0.01, "the legs beat at {beats:?}");
    assert!((beats[1] - SWIM_PULL_ENDS).abs() < 0.05, "the second beat is not as the hands leave the water");
}
