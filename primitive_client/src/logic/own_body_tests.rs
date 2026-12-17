use super::*;
use crate::logic::player_model::PARTS;
use primitive_shared::equipment::Slot;
use primitive_shared::protocol::Outfit;
use primitive_shared::types::BLOCK_LEATHER_CAP;

const FEET: DVec3 = DVec3::new(10.5, 64.0, -3.5);
const FRAME: f32 = 1.0 / 60.0;

#[test]
fn looking_down_during_a_slot_change_never_restores_a_delayed_server_item() {
    use primitive_shared::arms::BLOCK_BOW;
    use primitive_shared::types::{BLOCK_AIR, BLOCK_APPLE};
    let own = me(Posture::Standing, dressed_with(BLOCK_APPLE));
    let mut body = OwnBody::new();
    for slot in [Some(BLOCK_APPLE), Some(BLOCK_BOW), None, Some(BLOCK_APPLE)] {
        for frame in 0..36 {
            let pitch = if frame % 2 == 0 { -1.4 } else { -0.2 };
            let moment = Moment { feet: FEET, look_yaw: 0.0, pitch, on_ground: true, own: Some(&own), horse_yaw: None, oars_yaw: None, free_look: None, fov_y: 1.6 };
            body.step_local(FRAME, &moment, slot, None);
            let visible = body.visual_slot(slot);
            assert_eq!(body.pose().unwrap().outfit.holding, visible.unwrap_or(BLOCK_AIR));
            if frame >= 8 {
                assert_eq!(visible, slot);
            }
        }
    }
    assert_eq!(own.outfit.holding, BLOCK_APPLE);
}

#[test]
fn both_bow_contacts_survive_the_turn_from_screen_to_body() {
    for name in ["bow", "composite_bow"] {
        let (_, _, nock, _, _) = drawn_bow(name);
        for angle in [0.0f32, 25.0, 55.0, 89.0] {
            let arm = Mat4::from_rotation_x(view_model_lag(angle.to_radians()));
            let item = Mat4::from_rotation_y(angle.to_radians() * 0.4) * Mat4::from_scale(Vec3::new(1.2, 1.2, 1.0));
            let mut contacts = Vec::new();
            for fist in [BOW_GRIP, nock] {
                let pinned = pin_fist(arm, item, fist);
                contacts.push(pinned.transform_point3(fist));
                assert!(pinned.transform_vector3(Vec3::Y).distance(arm.transform_vector3(Vec3::Y)) < 1e-5);
            }
            assert!((contacts[1] - contacts[0]).distance(item.transform_vector3(nock - BOW_GRIP)) < 1e-5);
        }
    }
}

#[test]
fn wall_contact_never_switches_the_walking_body_between_depth_passes() {
    for posture in [Posture::Standing, Posture::Crouching] {
        let own = me(posture, dressed_with(primitive_shared::arms::BLOCK_BOW));
        let mut body = OwnBody::new();
        let moment = Moment { feet: FEET, look_yaw: 0.0, pitch: -1.3, on_ground: true, own: Some(&own), horse_yaw: None, oars_yaw: None, free_look: None, fov_y: 1.6 };
        for _ in 0..60 {
            body.step(FRAME, &moment);
        }
        let light = LightMap::new();
        let mut reference = (Vec::new(), Vec::new());
        body.build_into(Vec3::ZERO, &light, &mut reference.0, &mut reference.1);
        assert!(!reference.1.is_empty());
        for contact in [false, true, false] {
            body.leave_out_the_buried(1.0, |_| contact);
            let (mut world, mut indices) = (Vec::new(), Vec::new());
            let mut hands = FirstPersonHands::default();
            body.build_view_body_into(Vec3::ZERO, &light, &mut world, &mut indices, &mut hands);
            assert!(hands.arms.0.is_empty() && hands.arms.1.is_empty());
            assert_eq!(indices, reference.1);
            assert_eq!(hands.trunk.1, indices);
            assert!(world.iter().map(|v| v.position).eq(reference.0.iter().map(|v| v.position)));
            assert!(hands.trunk.0.iter().map(|v| v.position).eq(world.iter().map(|v| v.position)));
        }
    }
}

#[test]
fn crouch_at_a_corner_keeps_shoulders_below_the_eased_eye_during_mouse_turns() {
    use primitive_shared::geometry::{CROUCH_EYE, EYE_HEIGHT};
    let mut body = OwnBody::new();
    let mut drop = 0.0;
    let light = LightMap::new();
    let mut previous = None;
    for frame in 0..180 {
        let crouched = (30..100).contains(&frame) || (112..120).contains(&frame);
        let target = if crouched { EYE_HEIGHT - CROUCH_EYE } else { 0.0 };
        drop += (target - drop) * (1.0 - (-FRAME / 0.1).exp());
        // Deliberately late server stance, even on rapid changes of direction.
        let echoed = if (46..116).contains(&frame) { Posture::Crouching } else { Posture::Standing };
        let own = me(echoed, dressed_with(primitive_shared::arms::BLOCK_BOW));
        let yaw = 0.78 + 1.1 * (frame as f32 * 0.22).sin();
        let moment = Moment { feet: FEET, look_yaw: yaw, pitch: -1.54, on_ground: true, own: Some(&own), horse_yaw: None, oars_yaw: None, free_look: None, fov_y: 100f32.to_radians() };
        body.set_local_view(16.0 / 9.0, crouched, drop);
        body.step_local(FRAME, &moment, Some(primitive_shared::arms::BLOCK_BOW), None);
        let pose = body.pose().unwrap();
        assert_eq!(pose.posture == Posture::Crouching, crouched);
        let neck = crate::logic::player_model::neck_front(pose, &body.rig, (body.drawn_feet().unwrap() - FEET).as_vec3());
        let gap = EYE_HEIGHT - drop - neck.y;
        assert!(gap > 0.02, "frame {frame}: eye inside shoulder, gap {gap}");
        if let Some(last) = previous {
            assert!(f32::abs(gap - last) < 0.045, "frame {frame}: gap {last} -> {gap}");
        }
        previous = Some(gap);
        body.body_room = Some((Vec3::new(-0.305, f32::NEG_INFINITY, -0.305), Vec3::splat(f32::INFINITY)));
        let mut hands = FirstPersonHands::default();
        let (mut world, mut indices) = (Vec::new(), Vec::new());
        body.build_view_body_into(FEET.as_vec3(), &light, &mut world, &mut indices, &mut hands);
        assert!(!world.is_empty() && hands.arms.0.is_empty(), "frame {frame}: torso on top of wall");
        assert!(world.iter().all(|v| v.position[0] > -0.31 && v.position[2] > -0.31), "frame {frame}: body in corner");
    }
}

#[test]
fn the_knife_alternates_only_on_new_blows_and_field_work_draws_back_toward_the_player() {
    use crate::logic::hand::{BodyMotion, Hand};
    use primitive_shared::types::{BLOCK_COPPER_HOE, BLOCK_FLINT_KNIFE};
    let knife = Some(BLOCK_FLINT_KNIFE);
    let mut hand = Hand::new();
    let reach = |motion: BodyMotion, held| right_hand(EyeHold::Haft(REACH_OF), &motion, held, Vec3::ZERO).fist;
    for jab in [false, true, false] {
        hand.strike(knife);
        hand.strike(knife);
        let mut motion = hand.body_motion(knife);
        assert_eq!(motion.knife_jab, jab);
        let stroke = motion.stroke.as_mut().unwrap();
        stroke.phase = stroke.impact;
        let fist = reach(motion, knife);
        assert!(if jab { fist.z < -0.25 } else { fist.x < -0.14 });
        for _ in 0..120 { hand.update(FRAME, false, 0.0, true, knife); }
    }
    let till = |t| reach(BodyMotion { till: Some(t), ..Default::default() }, Some(BLOCK_COPPER_HOE));
    assert!(till(0.76).z - till(0.47).z > 0.2);
    let cut = |t| reach(BodyMotion { cut: Some(t), ..Default::default() }, knife);
    assert!(cut(0.41).z > cut(0.18).z && cut(0.82).z > cut(0.56).z);
    assert_eq!(cut(1.0), Vec3::ZERO);
}

/// The field the tests look through unless they say otherwise: the
/// default slider (`ClientSettings::fov_degrees`).
const FOV: f32 = 70.0 * std::f32::consts::PI / 180.0;

fn me(posture: Posture, outfit: Outfit) -> PlayerState {
    PlayerState {
        id: 1,
        x: FEET.x,
        y: FEET.y,
        z: FEET.z,
        yaw: 0.0,
        pitch: 0.0,
        on_ground: true,
        outfit,
        posture,
        gesture: Default::default(),
        limp: 0,
        limp_left: false,
        arms: 0,
        moved_at: 0,
        skin: 2,
        free_look: false,
    }
}

/// Where the game puts the eye over the feet, posture by posture
/// (`Resting::eye`, `downed::CRAWL_EYE`, and standing height swimming).
fn eye_over(posture: Posture, feet: DVec3, head_yaw: f32) -> DVec3 {
    use crate::logic::posture::Resting;
    match posture {
        Posture::Crawling => feet + DVec3::Y * f64::from(primitive_shared::downed::CRAWL_EYE),
        Posture::Sitting => Resting::Sitting { facing: None }.eye(feet),
        Posture::Mounted => Resting::Astride.eye(feet),
        Posture::Lying => Resting::Lying { head_yaw }.eye(feet),
        _ => Resting::Standing.eye(feet),
    }
}

fn helmeted() -> Outfit {
    let mut outfit = Outfit::BARE;
    outfit.worn[Slot::Head.index()] = BLOCK_LEATHER_CAP;
    outfit
}

#[test]
fn the_body_comes_round_after_the_look_and_a_walk_moves_its_legs() {
    let own = me(Posture::Standing, Outfit::BARE);
    let mut body = OwnBody::new();
    let mut feet = FEET;
    let step = |body: &mut OwnBody, feet: DVec3, look_yaw: f32| {
        body.step(FRAME, &Moment { feet, look_yaw, pitch: 0.0, on_ground: true, own: Some(&own), horse_yaw: None, oars_yaw: None, free_look: None, fov_y: FOV });
    };
    step(&mut body, feet, 0.0);
    // A look turned a right angle: the body lags it, and then follows.
    step(&mut body, feet, 1.5);
    let lagging = body.pose().expect("a body").yaw;
    assert!(lagging < 1.0, "the body turned at once with the look, to {lagging}");
    for _ in 0..180 {
        step(&mut body, feet, 1.5);
    }
    let turned = body.pose().expect("a body").yaw;
    assert!((turned - 1.5).abs() < 0.1, "the body never came round to the look: {turned}");
    // A walk along the look moves the stride clock.
    let phase = body.pose().expect("a body").phase;
    for _ in 0..20 {
        feet += DVec3::new(1.5f64.cos(), 0.0, 1.5f64.sin()) * 4.3 * f64::from(FRAME);
        step(&mut body, feet, 1.5);
    }
    let walked = body.pose().expect("a body");
    assert!(walked.speed > 2.0, "a walk read as {} blocks a second", walked.speed);
    assert!((walked.phase - phase).abs() > 0.05, "a walk did not move the legs");
}

#[test]
fn a_dig_at_the_feet_crouches_the_body_and_keeps_its_feet_on_the_ground() {
    let mut own = me(Posture::Standing, Outfit::BARE);
    own.gesture.digging = true;
    let mut body = OwnBody::new();
    for _ in 0..60 {
        body.step(FRAME, &Moment { feet: FEET, look_yaw: 0.0, pitch: -1.3, on_ground: true, own: Some(&own), horse_yaw: None, oars_yaw: None, free_look: None, fov_y: FOV });
    }
    assert!(body.pose().expect("a body").crouch > 0.6, "digging at the feet did not crouch");
    let (mut vertices, mut indices) = (Vec::new(), Vec::new());
    body.build_into(Vec3::ZERO, &LightMap::new(), &mut vertices, &mut indices);
    body.build_arms_into(Vec3::ZERO, &LightMap::new(), &mut vertices, &mut indices);
    let lowest = vertices.iter().map(|v| v.position[1]).fold(f32::MAX, f32::min);
    // Within a sixteenth and a half: a crouched shin stands tilted, and
    // the toe of its sole dips that far under the ground on everybody
    // else's figure too. Placed by the eye, the soles would stand a fifth of a
    // block in the air.
    assert!((lowest - FEET.y as f32).abs() < 0.1, "the crouching body's soles are at {lowest}, the ground at {}", FEET.y);
}

#[test]
fn there_is_no_body_before_the_server_says_whose_it_is_nor_while_it_lies_dead() {
    let mut body = OwnBody::new();
    let moment = |own| Moment { feet: FEET, look_yaw: 0.0, pitch: 0.0, on_ground: true, own, horse_yaw: None, oars_yaw: None, free_look: None, fov_y: FOV };
    body.step(FRAME, &moment(None));
    assert!(body.pose().is_none());
    let dead = me(Posture::Fallen, Outfit::BARE);
    body.step(FRAME, &moment(Some(&dead)));
    assert!(body.pose().is_none());
    let (mut vertices, mut indices) = (Vec::new(), Vec::new());
    body.build_into(Vec3::ZERO, &LightMap::new(), &mut vertices, &mut indices);
    assert!(vertices.is_empty());
}

/// The view-space point of `v` for an eye at `eye` looking `pitch` along
/// +x: x right, y up, z back.
fn in_view(v: Vec3, eye: Vec3, pitch: f32) -> Vec3 {
    let look = Vec3::new(pitch.cos(), pitch.sin(), 0.0);
    let right = look.cross(Vec3::Y).normalize();
    let up = right.cross(look);
    let d = v - eye;
    Vec3::new(d.dot(right), d.dot(up), -d.dot(look))
}

/// The arms as `build_hands_into` draws them, for an eye at `eye` looking
/// `pitch` along +x through a field `fov` high, holding an axe; in the view
/// space of that eye.
fn arms_in_view(pitch: f32, fov: f32) -> Vec<Vec3> {
    let own = PlayerState { outfit: Outfit { holding: primitive_shared::types::BLOCK_STONE_AXE, ..Outfit::BARE }, ..me(Posture::Standing, Outfit::BARE) };
    let eye = eye_over(Posture::Standing, FEET, 0.0);
    let mut body = OwnBody::new();
    for _ in 0..30 {
        body.step(
            FRAME,
            &Moment { feet: FEET, look_yaw: 0.0, pitch, on_ground: true, own: Some(&own), horse_yaw: None, oars_yaw: None, free_look: None, fov_y: FOV },
        );
    }
    let eye = eye.as_vec3();
    let look = Vec3::new(pitch.cos(), pitch.sin(), 0.0);
    let to_world = Mat4::look_to_rh(eye, look, Vec3::Y).inverse();
    let mut hands = FirstPersonHands::default();
    body.build_hands_into(
        Vec3::ZERO,
        &LightMap::new(),
        to_world,
        fov,
        crate::logic::hand::BodyMotion::default(),
        Some(primitive_shared::types::BLOCK_STONE_AXE),
        &crate::engine::texture::FaceLayers::empty_for_test(),
        None,
        &mut hands,
    );
    hands.arms.0.iter().map(|v| in_view(Vec3::from(v.position), eye, pitch)).collect()
}

/// Where a view-space point lands on the screen, in the frame's halves:
/// -1..1 across and up for a field `fov` high at sixteen by nine.
fn on_screen(p: Vec3, fov: f32) -> Vec2 {
    let half = (fov * 0.5).tan();
    Vec2::new(p.x / (-p.z * half * 16.0 / 9.0), p.y / (-p.z * half))
}

/// **The arms are a view model, drawn through the hand's own field**
/// ("руки странные"): at the owner's hundred degrees they land on the
/// screen exactly where they land at seventy -- one picture of one's own
/// arms whatever the slider says, not one stretched to the corners.
#[test]
fn the_arms_land_on_the_same_place_on_the_screen_at_every_field_of_view() {
    // Before the hand-over begins (`HANDOFF`), which takes the widening
    // back out on the way to the figure's fist.
    let pitch = -10f32.to_radians();
    let (wide, narrow) = (100f32.to_radians(), 70f32.to_radians());
    let (a, b) = (arms_in_view(pitch, wide), arms_in_view(pitch, narrow));
    assert!(!a.is_empty() && a.len() == b.len());
    for (p, q) in a.iter().zip(&b) {
        if p.z < -0.06 && q.z < -0.06 {
            let (p, q) = (on_screen(*p, wide), on_screen(*q, narrow));
            assert!((p - q).length() < 1e-3 * (1.0 + p.length()), "a corner of an arm is at {p} at a hundred degrees and {q} at seventy");
        }
    }
    // ...and held where a picture of one's own hand at work has it: the
    // right fist's arm comes into the bottom right of the frame.
    let right = a.iter().filter(|p| p.z < -0.06).map(|p| on_screen(*p, wide)).filter(|s| s.x.abs() <= 1.0 && s.y.abs() <= 1.0);
    let lowest_right = right.filter(|s| s.x > 0.2).map(|s| s.y).fold(f32::MAX, f32::min);
    assert!(lowest_right < -0.5, "nothing of the right arm is in the bottom right of the frame");
}

/// `arms_in_view`, with the triangles: three indices each.
fn arm_triangles(pitch: f32, fov: f32) -> (Vec<Vec3>, Vec<u32>) {
    let own = PlayerState { outfit: Outfit { holding: primitive_shared::types::BLOCK_STONE_AXE, ..Outfit::BARE }, ..me(Posture::Standing, Outfit::BARE) };
    let eye = eye_over(Posture::Standing, FEET, 0.0);
    let mut body = OwnBody::new();
    body.step(
        FRAME,
        &Moment { feet: FEET, look_yaw: 0.0, pitch, on_ground: true, own: Some(&own), horse_yaw: None, oars_yaw: None, free_look: None, fov_y: FOV },
    );
    let eye = eye.as_vec3();
    let look = Vec3::new(pitch.cos(), pitch.sin(), 0.0);
    let mut hands = FirstPersonHands::default();
    body.build_hands_into(
        Vec3::ZERO,
        &LightMap::new(),
        Mat4::look_to_rh(eye, look, Vec3::Y).inverse(),
        fov,
        crate::logic::hand::BodyMotion::default(),
        Some(primitive_shared::types::BLOCK_STONE_AXE),
        &crate::engine::texture::FaceLayers::empty_for_test(),
        None,
        &mut hands,
    );
    (hands.arms.0.iter().map(|v| in_view(Vec3::from(v.position), eye, pitch)).collect(), hands.arms.1)
}

/// **No arm ends in the frame** ("руки выглядят обрубленными", "руки не
/// обрываются в кадре"): the forearms alone were drawn once, and each ended
/// in a flat cut in the middle of the frame. Each arm is one box from the
/// shoulder to the fist now, and its one free end -- the top of the box, a
/// little past the shoulder -- is wholly outside the frame at the hand's
/// field, which is the field every setting draws the arms through: under
/// its bottom plane, or out past its side even in a square window, the
/// narrowest the game is played in. And wherever the near plane opens an
/// arm, the cut is off the frame too.
#[test]
fn the_arms_come_into_the_frame_whole_from_off_its_edges() {
    use crate::logic::player_model::{arm_overhang, ARM_RIGHT};
    use crate::logic::player_pose::Side;
    let half = crate::engine::renderer::HAND_FOV_Y * 0.5;
    // Every corner of the box's top is within the half-diagonal of its
    // section of the top's middle.
    let section = &PARTS[ARM_RIGHT].size;
    let radius = Vec2::new(section[0], section[2]).length() * 0.5 * crate::logic::player_model::SCALE;
    let mut stood = vec![
        (Side::Right, HELD_AT, RIGHT_ARM_FROM),
        (Side::Left, BOW_GRIP, BOW_ARM_FROM),
    ];
    // The bow arm as the bow comes up from carried to held out.
    stood.extend((0..=4).map(|step| {
        let raised = step as f32 / 4.0;
        let grip = BOW_CARRIED.lerp(BOW_GRIP, raised);
        (Side::Left, grip, BOW_CARRIED_FROM.lerp(BOW_ARM_FROM, raised))
    }));
    // The drawing arm's, everywhere the nock goes as the string comes back.
    stood.extend((0..=8).map(|step| {
        let draw = step as f32 / 8.0;
        (Side::Right, BOW_GRIP.lerp(BOW_NOCK, draw), DRAWING_ARM_NOCKING.lerp(DRAWING_ARM_FROM, draw))
    }));
    for (side, fist, from) in stood {
        let shoulder = view_shoulder(side, fist, from);
        let top = shoulder + from.normalize() * arm_overhang(side);
        let over_the_bottom = top.y * half.cos() - top.z * half.sin();
        let past_the_side = top.x.abs() * half.cos() + top.z * half.sin();
        assert!(
            over_the_bottom < -radius || past_the_side > radius,
            "the top of the arm at {top} is {over_the_bottom} over the frame's bottom and {past_the_side} past its side, its corners {radius} round"
        );
    }
    let near = 0.05;
    for degrees in [70.0f32, 100.0, 120.0] {
        let fov = degrees.to_radians();
        for pitch in [0.0f32, -0.6, -1.5] {
            let (corners, indices) = arm_triangles(pitch, fov);
            assert!(!indices.is_empty());
            for triangle in indices.chunks_exact(3) {
                for (a, b) in [(0, 1), (1, 2), (2, 0)] {
                    let (p, q) = (corners[triangle[a] as usize], corners[triangle[b] as usize]);
                    if (p.z + near) * (q.z + near) >= 0.0 {
                        continue;
                    }
                    let cut = p + (q - p) * ((-near - p.z) / (q.z - p.z));
                    let s = on_screen(cut, fov);
                    assert!(s.x.abs() > 1.0 || s.y.abs() > 1.0, "at {degrees} degrees the near plane cuts an arm open at {s}, in the frame");
                }
            }
        }
    }
}

/// The most field of view the settings let a player have
/// (`ClientSettings::sanitize`).
fn widest_field() -> f32 {
    let mut settings = crate::settings::ClientSettings { fov_degrees: 1000.0, ..Default::default() };
    settings.sanitize();
    settings.fov_degrees
}

/// The eye's own drawn bow, laid out as `build_hands_into` lays it, in the
/// view model's space: the stave's middle, its string's line, the nock the
/// string's middle is drawn back to, where the arrow rests on the bow fist,
/// and the string's middle undrawn.
fn drawn_bow(name: &str) -> (Vec3, Vec3, Vec3, Vec3, Vec3) {
    let parts = shipped_bow(name);
    let grip = BOW_GRIP + Vec3::Y * STAVE_LIFT;
    let (belly, up, full_draw) = eye_bow_axes(Mat3::IDENTITY, grip, BOW_NOCK, 1.0);
    let (frame, span) = crate::logic::player_model::bow_at_the_eye_frame(&parts, grip, belly, up, BOW_HEIGHT);
    let pull = crate::logic::player_model::eye_bow_full_pull(&parts, span, BOW_HEIGHT, full_draw);
    let nock = frame.transform_point3(parts.nock_point(pull));
    let rest = BOW_GRIP + Vec3::new(ARROW_SIDE, ARROW_REST, 0.0);
    (grip, up, nock, rest, frame.transform_point3(parts.string_middle()))
}

/// **A drawn arrow points where the eye looks** ("лук в сторону смотрит").
/// The nock was right of the grip and nearer the eye, so the shaft from the
/// drawing fist to the bow crossed the frame forty degrees off the look --
/// and the view model is widened at a wide field, which doubles a sideways
/// run: sixty degrees at a hundred and ten. Read off the string the picture
/// draws and the rest the arrow lies on, through the hand's own field and
/// widened to a hundred and ten and to the settings' most: the arrow is
/// within ten degrees of the look, its head past the stave and its nock
/// nearer the eye; the stave stands square across the look within fifteen;
/// and the string's middle is nearer the eye than the stave, the belly away
/// ("лук повёрнут не той стороной").
#[test]
fn the_eye_s_drawn_arrow_points_along_the_look_across_a_stave_square_to_it() {
    for name in ["bow", "composite_bow"] {
        let (grip, up, nock, rest, string) = drawn_bow(name);
        let tip = rest + (rest - nock).normalize() * crate::logic::player_model::EYE_ARROW_PAST;
        assert!(string.length() < grip.length() - 0.02, "{name}: the string at {string} is not nearer the eye than the stave at {grip}");
        for degrees in [70.0f32, 110.0, widest_field()] {
            let widen = (degrees.to_radians() * 0.5).tan() / (crate::engine::renderer::HAND_FOV_Y * 0.5).tan();
            let w = |v: Vec3| Vec3::new(v.x * widen, v.y * widen, v.z);
            let arrow = (w(tip) - w(nock)).normalize();
            let off = arrow.dot(Vec3::NEG_Z).clamp(-1.0, 1.0).acos().to_degrees();
            assert!(off < 10.0, "{name} at {degrees}: the arrow points {off} degrees off the look");
            assert!(w(tip).z < w(grip).z && w(nock).z > w(grip).z, "{name} at {degrees}: the arrow's head is not past the stave or its nock not nearer the eye");
            let stave = (w(grip + up * 0.3) - w(grip - up * 0.3)).normalize();
            let square = stave.dot(Vec3::NEG_Z).clamp(-1.0, 1.0).acos().to_degrees();
            assert!((square - 90.0).abs() < 15.0, "{name} at {degrees}: the stave stands {square} degrees from the look");
        }
    }
}

/// **A bow carried points forward and down, not across the frame** ("лук в
/// руке смотрит в сторону"): its belly is within twenty degrees of the
/// look's own heading and points down; and from the eye the string is not
/// out beside the stave, which is the bow's whole flat side turned to it --
/// the string's middle and the grip are within a fortieth of the frame's
/// width of each other.
#[test]
fn the_eye_s_carried_bow_points_forward_and_down_not_across_the_frame() {
    let parts = shipped_bow("bow");
    let (belly, up, _) = eye_bow_axes(Mat3::IDENTITY, BOW_CARRIED, BOW_NOCK, 0.0);
    let heading = (-belly.x).atan2(-belly.z).to_degrees();
    let down = (-belly.y).atan2(Vec2::new(belly.x, belly.z).length()).to_degrees();
    assert!(heading.abs() < 20.0, "the carried bow points {heading} degrees off the look's heading");
    assert!((10.0..50.0).contains(&down), "the carried bow points {down} degrees down");
    let (frame, _) = crate::logic::player_model::bow_at_the_eye_frame(&parts, BOW_CARRIED, belly, up, BOW_HEIGHT);
    let fov = crate::engine::renderer::HAND_FOV_Y;
    let (string, grip) = (on_screen(frame.transform_point3(parts.string_middle()), fov), on_screen(BOW_CARRIED, fov));
    let apart = (string.x - grip.x).abs() * 0.5;
    assert!(apart < 0.025, "the carried bow's string is {apart} of the frame off its grip: its flat side is to the eye");
}

/// **Each arm the eye sees is one straight box** ("руки огромные, смятые":
/// an upper arm, a forearm and two rounding caps, four boxes at four
/// angles, with bright wedges where they stood out of each other). Read off
/// the geometry the frame draws, through the hand's own field, where the
/// view model is not widened: every face of an arm looks along one of three
/// square directions, and every corner is on the two faces of the arm's
/// section across the other two -- nothing in it bends, and nothing stands
/// out of it.
#[test]
fn every_arm_the_eye_sees_is_one_straight_box() {
    use crate::logic::player_model::{ARM_RIGHT, SCALE};
    let section = PARTS[ARM_RIGHT].size;
    // Thinned as the eye's arms are (`player_model::EYE_ARM_THIN`).
    let thin = crate::logic::player_model::EYE_ARM_THIN;
    let (across, deep) = (section[0] * SCALE * thin, section[2] * SCALE * thin);
    // Ahead, and on the way to the figure's fist (`HANDOFF`): past it the
    // screen's arms are not drawn.
    for pitch in [0.0f32, -0.3, -0.6] {
        let own = PlayerState { outfit: Outfit { holding: primitive_shared::types::BLOCK_STONE_AXE, ..helmeted() }, ..me(Posture::Standing, helmeted()) };
        let eye = eye_over(Posture::Standing, FEET, 0.0);
        let mut body = OwnBody::new();
        body.step(
            FRAME,
            &Moment { feet: FEET, look_yaw: 0.0, pitch, on_ground: true, own: Some(&own), horse_yaw: None, oars_yaw: None, free_look: None, fov_y: FOV },
        );
        let look = Vec3::new(pitch.cos(), pitch.sin(), 0.0);
        let mut hands = FirstPersonHands::default();
        body.build_hands_into(
            Vec3::ZERO,
            &LightMap::new(),
            Mat4::look_to_rh(eye.as_vec3(), look, Vec3::Y).inverse(),
            crate::engine::renderer::HAND_FOV_Y,
            crate::logic::hand::BodyMotion::default(),
            Some(primitive_shared::types::BLOCK_STONE_AXE),
            &crate::engine::texture::FaceLayers::empty_for_test(),
            None,
            &mut hands,
        );
        let corners: Vec<Vec3> = hands.arms.0.iter().map(|v| Vec3::from(v.position)).collect();
        // The right arm's corners are right of the look, which is +z here.
        // The right arm alone: the left is drawn only holding a bow.
        {
            let right = true;
            let quads: Vec<&[Vec3]> = corners.chunks_exact(4).filter(|q| (q[0].z > eye.z as f32) == right).collect();
            assert!(quads.len() >= 6, "looking {pitch} down, an arm is {} faces", quads.len());
            // The square directions, out of the faces themselves.
            let mut axes: Vec<Vec3> = Vec::new();
            for q in &quads {
                let n = (q[1] - q[0]).cross(q[2] - q[0]).normalize();
                if !axes.iter().any(|a| a.dot(n).abs() > 0.999) {
                    axes.push(n);
                }
            }
            assert_eq!(axes.len(), 3, "looking {pitch} down, an arm's faces look {} ways: it is not one box", axes.len());
            for (i, a) in axes.iter().enumerate() {
                for b in &axes[i + 1..] {
                    assert!(a.dot(*b).abs() < 1e-3, "looking {pitch} down, two faces of an arm meet off square");
                }
            }
            // The axis along the arm is the one its corners spread furthest
            // on; across the other two every corner is on one of the
            // section's two faces.
            let all: Vec<Vec3> = quads.iter().flat_map(|q| q.iter().copied()).collect();
            let spread = |a: Vec3| {
                let d = all.iter().map(|p| p.dot(a));
                (d.clone().fold(f32::MAX, f32::min), d.fold(f32::MIN, f32::max))
            };
            let length = |a: Vec3| spread(a).1 - spread(a).0;
            let along = (0..3).max_by(|&i, &j| length(axes[i]).total_cmp(&length(axes[j]))).expect("three axes");
            let mut widths = Vec::new();
            for a in axes.iter().enumerate().filter(|&(i, _)| i != along).map(|(_, a)| *a) {
                let (low, high) = spread(a);
                widths.push(high - low);
                for p in &all {
                    let d = p.dot(a);
                    assert!(
                        (d - low).abs() < 1e-4 || (d - high).abs() < 1e-4,
                        "looking {pitch} down, a corner of an arm is inside its section: something stands out of the box"
                    );
                }
            }
            widths.sort_by(f32::total_cmp);
            assert!(
                (widths[0] - across).abs() < 1e-3 && (widths[1] - deep).abs() < 1e-3,
                "an arm's section is {widths:?}, the figure's arm's is {across} by {deep}"
            );
        }
    }
}

/// What the body is doing for `moving`: standing, walking, sprinting, at the
/// top of a jump, and a look swept round at speed.
#[derive(Clone, Copy, Debug)]
enum Going {
    Still,
    Walking,
    Running,
    Jumping,
    Turning,
}

const GOINGS: [Going; 5] = [Going::Still, Going::Walking, Going::Running, Going::Jumping, Going::Turning];

/// A body stepped for `frames` frames of `going`, looking `pitch` down
/// through a field `fov` high, in the open: the body, and the eye and the
/// look it ended on.
fn moving(going: Going, pitch: f32, frames: usize) -> (OwnBody, Vec3, f32) {
    let own = PlayerState { outfit: Outfit { holding: primitive_shared::types::BLOCK_STONE_AXE, ..Outfit::BARE }, ..me(Posture::Standing, Outfit::BARE) };
    let mut body = OwnBody::new();
    let (mut eye, mut look_yaw) = (DVec3::ZERO, 0.0);
    for frame in 0..=frames {
        let t = frame as f64 * f64::from(FRAME);
        let mut feet = FEET;
        let mut on_ground = true;
        match going {
            Going::Walking => feet.x += t * f64::from(crate::logic::player_pose::WALKING),
            Going::Running => feet.x += t * f64::from(crate::logic::player_pose::WALKING) * 1.5,
            Going::Jumping => {
                let up = (frames - frame) as f64 * f64::from(FRAME);
                if up < 0.3 {
                    let air = 0.3 - up;
                    feet.y += 8.0 * air - 11.0 * air * air;
                    on_ground = false;
                }
            }
            Going::Turning => look_yaw = (t * 4.0) as f32,
            Going::Still => {}
        }
        eye = eye_over(Posture::Standing, feet, 0.0);
        body.step(
            FRAME,
            &Moment { feet, look_yaw, pitch, on_ground, own: Some(&own), horse_yaw: None, oars_yaw: None, free_look: None, fov_y: FOV },
        );
    }
    (body, eye.as_vec3(), look_yaw)
}

/// Into the view space of an eye at `eye` looking `look_yaw` and `pitch`.
fn into_view(v: Vec3, eye: Vec3, look_yaw: f32, pitch: f32) -> Vec3 {
    let look = Vec3::new(look_yaw.cos() * pitch.cos(), pitch.sin(), look_yaw.sin() * pitch.cos());
    Mat4::look_to_rh(eye, look, Vec3::Y).transform_point3(v)
}

/// Whether a view-space point is inside a frame `fov` high, at sixteen by
/// nine.
fn in_frame(p: Vec3, fov: f32) -> bool {
    p.z < -1e-4 && {
        let s = on_screen(p, fov);
        s.x.abs() <= 1.0 && s.y.abs() <= 1.0
    }
}

/// The arms' quads in view space, built as the frame builds them for an eye
/// moving `going` and a hand doing `motion`.
fn arms_moving(going: Going, pitch: f32, fov: f32, motion: crate::logic::hand::BodyMotion, held: Option<primitive_shared::types::BlockId>) -> (Vec<[Vec3; 4]>, Vec3) {
    let (body, eye, look_yaw) = moving(going, pitch, 40);
    let look = Vec3::new(look_yaw.cos() * pitch.cos(), pitch.sin(), look_yaw.sin() * pitch.cos());
    let mut hands = FirstPersonHands::default();
    // An axe is held as a haft, as the atlas's model would have it held:
    // its blows are the chop's, not a block's push.
    let hold = if held == Some(primitive_shared::types::BLOCK_STONE_AXE) { EyeHold::Haft(0.8) } else { eye_hold(held, None) };
    body.build_hands_holding(
        Vec3::ZERO,
        &LightMap::new(),
        Mat4::look_to_rh(eye, look, Vec3::Y).inverse(),
        fov,
        motion,
        held,
        hold,
        &crate::engine::texture::FaceLayers::empty_for_test(),
        None,
        &mut hands,
    );
    let quads = hands.arms.0.chunks_exact(4).map(|q| std::array::from_fn(|i| into_view(Vec3::from(q[i].position), eye, look_yaw, pitch))).collect();
    // ...and the middle of what the fist holds, which is at the fist's end.
    let held: Vec<Vec3> = hands.held.0.iter().map(|v| into_view(Vec3::from(v.position), eye, look_yaw, pitch)).collect();
    (quads, held.iter().copied().sum::<Vec3>() / held.len().max(1) as f32)
}

/// **No arm is ever seen opened** -- by the near plane, or at the shoulder
/// end of its one box -- in any movement the arms now make ("руки
/// статичные": they sway with the stride, sink in a run, rise off the
/// ground, trail a turn, and go to the mouth, the block and the blow), at
/// the narrowest and the widest field the settings allow.
#[test]
fn in_every_movement_no_arm_is_opened_in_the_frame() {
    use crate::logic::hand::BodyMotion;
    use primitive_shared::protocol::Action;
    let near = 0.05;
    let motions = [
        BodyMotion::default(),
        // A chop's wind-up, its arrival, its rebound off wood and its
        // follow-through into air (`Swing::keys`).
        BodyMotion { ready: 1.0, stroke: Some(crate::logic::hand::Stroke { phase: 0.22, impact: 0.4, heft: 0.6, target: Some(primitive_shared::blocks::Work::Wood) }), ..BodyMotion::default() },
        BodyMotion { ready: 1.0, stroke: Some(crate::logic::hand::Stroke { phase: 0.4, impact: 0.4, heft: 0.6, target: Some(primitive_shared::blocks::Work::Wood) }), ..BodyMotion::default() },
        BodyMotion { ready: 1.0, stroke: Some(crate::logic::hand::Stroke { phase: 0.49, impact: 0.4, heft: 0.6, target: Some(primitive_shared::blocks::Work::Wood) }), ..BodyMotion::default() },
        BodyMotion { ready: 1.0, stroke: Some(crate::logic::hand::Stroke { phase: 0.58, impact: 0.4, heft: 0.6, target: None }), ..BodyMotion::default() },
        BodyMotion { act: Some((Action::Eat, 0.5)), ..BodyMotion::default() },
        BodyMotion { act: Some((Action::Place, 0.5)), ..BodyMotion::default() },
    ];
    for degrees in [70.0f32, 120.0] {
        let fov = degrees.to_radians();
        // Ahead and on the way to the figure's fist (`HANDOFF`); past it
        // the screen's arms are not drawn.
        for pitch in [0.0f32, -0.35, -0.6] {
            for going in GOINGS {
                for motion in motions {
                    let (quads, held) = arms_moving(going, pitch, fov, motion, Some(primitive_shared::types::BLOCK_STONE_AXE));
                    assert!(!quads.is_empty());
                    for q in &quads {
                        for (a, b) in [(0, 1), (1, 2), (2, 3), (3, 0)] {
                            let (p, r) = (q[a], q[b]);
                            if (p.z + near) * (r.z + near) < 0.0 {
                                let cut = p + (r - p) * ((-near - p.z) / (r.z - p.z));
                                let s = on_screen(cut, fov);
                                assert!(s.x.abs() > 1.0 || s.y.abs() > 1.0, "{going:?} {motion:?} at {degrees}: the near plane opens an arm at {s}");
                            }
                        }
                    }
                    // Each arm's two end caps are the faces whose way occurs
                    // once; the shoulder's is the one away from what the
                    // fist holds, and none of it is in the frame. (It was
                    // told by being the lower on the screen, which an arm
                    // carried to the figure's fist under the eye
                    // (`HANDOFF`) is not.)
                    // The right arm alone: the left is drawn only holding a bow.
                    {
                        let right = true;
                        // Every quad: a blow's follow-through takes the right
                        // fist across the middle of the frame.
                        let arm: Vec<&[Vec3; 4]> = quads.iter().filter(|_| right).collect();
                        let normal = |q: &[Vec3; 4]| (q[1] - q[0]).cross(q[2] - q[0]).normalize();
                        let caps: Vec<&[Vec3; 4]> = arm.iter().copied().filter(|q| arm.iter().filter(|o| normal(o).dot(normal(q)) > 0.999).count() == 1).collect();
                        assert_eq!(caps.len(), 2, "{going:?} {motion:?}: an arm has {} ends", caps.len());
                        let off = |q: &[Vec3; 4]| (q.iter().copied().sum::<Vec3>() * 0.25).distance(held);
                        let shoulder = if off(caps[0]) > off(caps[1]) { caps[0] } else { caps[1] };
                        assert!(
                            shoulder.iter().all(|p| !in_frame(*p, fov)),
                            "{going:?} {motion:?} at {degrees} looking {pitch}: the shoulder end of an arm is in the frame at {:?}", shoulder.iter().map(|p| (on_screen(*p, fov), p.z)).collect::<Vec<_>>()
                        );
                    }
                }
            }
        }
    }
}

/// **The arms move with the body** ("руки статичные"): a stride sways them
/// across, a run carries them lower than a walk and a walk lower than
/// standing, a look swept round leaves them behind on the side it came
/// from, and the top of a jump lifts them -- each read off where the right
/// arm is on the screen.
#[test]
fn the_arms_sway_with_a_stride_sink_in_a_run_and_trail_a_turn() {
    use crate::logic::hand::BodyMotion;
    let fov = 70f32.to_radians();
    let pitch = -0.3f32;
    let middle = |going: Going, frames: usize| {
        let (body, eye, look_yaw) = moving(going, pitch, frames);
        let look = Vec3::new(look_yaw.cos() * pitch.cos(), pitch.sin(), look_yaw.sin() * pitch.cos());
        let mut hands = FirstPersonHands::default();
        body.build_hands_into(
            Vec3::ZERO,
            &LightMap::new(),
            Mat4::look_to_rh(eye, look, Vec3::Y).inverse(),
            fov,
            BodyMotion::default(),
            None,
            &crate::engine::texture::FaceLayers::empty_for_test(),
            None,
            &mut hands,
        );
        let right: Vec<Vec2> = hands
            .arms
            .0
            .iter()
            .map(|v| into_view(Vec3::from(v.position), eye, look_yaw, pitch))
            .filter(|p| p.x > 0.0 && p.z < -0.1)
            .map(|p| on_screen(p, fov))
            .collect();
        // The fist's end, the highest of the arm on the screen: the middle
        // of every corner was moved by the run-on past the shoulder
        // (`player_model::EYE_ARM_PAST_SHOULDER`), far off the frame.
        right.iter().copied().max_by(|a, b| a.y.total_cmp(&b.y)).expect("an arm")
    };
    let still = middle(Going::Still, 60);
    let strides: Vec<Vec2> = (40..70).step_by(3).map(|frames| middle(Going::Walking, frames)).collect();
    let across = strides.iter().map(|s| s.x).fold(f32::MIN, f32::max) - strides.iter().map(|s| s.x).fold(f32::MAX, f32::min);
    assert!(across > 0.02, "a walk sways the arm {across} of the frame across");
    let walk = strides.iter().map(|s| s.y).sum::<f32>() / strides.len() as f32;
    let run = (40..70).step_by(3).map(|frames| middle(Going::Running, frames).y).sum::<f32>() / 10.0;
    assert!(run < walk - 0.03 && walk < still.y, "the arm is at {} still, {walk} walking and {run} running", still.y);
    // Turning right, the arm is left behind on the left.
    let turning = middle(Going::Turning, 30);
    assert!(turning.x < still.x - 0.05, "a turn leaves the arm at {} against {} still", turning.x, still.x);
    let jumping = middle(Going::Jumping, 60);
    assert!(jumping.y > still.y + 0.01, "the top of a jump has the arm at {} against {} still", jumping.y, still.y);
}

/// The shipped bow `name`, stave and string apart, as the atlas builds it.
fn shipped_bow(name: &str) -> crate::engine::item_model::BowParts {
    let bytes = crate::embedded::texture(&format!("arms/{name}.png")).expect("a picture this build ships");
    let image = image::load_from_memory(bytes).expect("a PNG").to_rgba8();
    let mut parts = crate::engine::item_model::BowParts::from_image(&image).expect("a bow with a string");
    let model = crate::logic::models::item(name).expect("a bow built of parts");
    parts.fit_model(model.build(|_| Some(0), |b| !b.string).expect("the stave builds"), model.string_ends());
    parts
}

/// "Тетива лука не касается его": the string was tied where the bow's
/// *picture* ends its string, and the stave drawn is the model's, whose
/// limbs go on past that and off the diagonal -- the string hung in the air
/// short of each tip. At the eye each end of the string is on its tip:
/// within a texel and a half of the stave's furthest reach that way, and of
/// the stave itself.
#[test]
fn the_ends_of_the_eye_s_bowstring_are_the_tips_of_its_stave() {
    for name in ["bow", "composite_bow"] {
        let parts = shipped_bow(name);
        let (belly, up, _) = eye_bow_axes(Mat3::IDENTITY, BOW_GRIP, BOW_NOCK, 1.0);
        let (frame, span) = crate::logic::player_model::bow_at_the_eye_frame(&parts, BOW_GRIP, belly, up, BOW_HEIGHT);
        let texel = BOW_HEIGHT / span / 16.0;
        let stave: Vec<Vec3> = parts.stave.quads.iter().flat_map(|q| q.corners.map(|c| frame.transform_point3(Vec3::from(c)))).collect();
        for (i, sign) in [(0usize, 1.0f32), (1, -1.0)] {
            let nock = frame.transform_point3(Vec3::new(parts.nocks[i][0], parts.nocks[i][1], 0.0));
            let tip = stave.iter().map(|p| p.dot(up) * sign).fold(f32::MIN, f32::max);
            let short = tip - nock.dot(up) * sign;
            assert!(short.abs() < 1.5 * texel, "{name}: the string ends {short} short of the tip, a texel is {texel}");
            let nearest = stave.iter().map(|p| p.distance(nock)).fold(f32::MAX, f32::min);
            assert!(nearest < 1.5 * texel, "{name}: the string's end is {nearest} from the stave, a texel is {texel}");
        }
    }
}

/// "Лук в руке тонет, а при стрельбе увеличивается": carried it was a haft
/// stretched to a tool's length down the forearm, drawn this picture at
/// another size. Carried and at a full draw it is one picture at one height,
/// the stave tip to tip the same -- and it stands nearly upright, its top a
/// little to the left ("наклонён непонятно куда").
#[test]
fn the_eye_s_bow_is_one_size_carried_and_drawn() {
    let parts = shipped_bow("bow");
    let height = |raised: f32, grip: Vec3| {
        let (belly, up, _) = eye_bow_axes(Mat3::IDENTITY, grip, BOW_NOCK, raised);
        let (frame, _) = crate::logic::player_model::bow_at_the_eye_frame(&parts, grip, belly, up, BOW_HEIGHT);
        let along: Vec<f32> = parts.stave.quads.iter().flat_map(|q| q.corners.map(|c| frame.transform_point3(Vec3::from(c)).dot(up))).collect();
        along.iter().fold(f32::MIN, |a, b| a.max(*b)) - along.iter().fold(f32::MAX, |a, b| a.min(*b))
    };
    let (carried, drawn) = (height(0.0, BOW_CARRIED), height(1.0, BOW_GRIP));
    assert!((carried - drawn).abs() < 1e-4, "the bow is {carried} tall carried and {drawn} drawn");
    // On the screen: the stave's top left of its bottom, by a little.
    for (raised, grip) in [(0.0, BOW_CARRIED), (1.0, BOW_GRIP)] {
        let (_, up, _) = eye_bow_axes(Mat3::IDENTITY, grip, BOW_NOCK, raised);
        let (top, bottom) = (on_screen(grip + up * 0.3, 70f32.to_radians()), on_screen(grip - up * 0.3, 70f32.to_radians()));
        let lean = (bottom.x - top.x).atan2(top.y - bottom.y).to_degrees();
        // Nearly upright ("лук почти вертикально"): drawn, its top a little
        // to the left; carried at the side, as a let-down hand carries it.
        let leans = if raised > 0.5 { 1.0..15.0 } else { -8.0..15.0 };
        assert!(leans.contains(&lean), "raised {raised}, the stave's top leans {lean} degrees to the left on the screen");
    }
}

/// "Стрелы летят из центра": a loosed arrow was first drawn where the old
/// corner view model held its bow, right of the crosshair, while the eye's
/// bow was in the left fist. It leaves from the tip of the arrow on that
/// bow: left of the crosshair, by the stave on the screen, at every field.
#[test]
fn a_loosed_arrow_leaves_from_the_bow_the_eye_holds() {
    for degrees in [70.0f32, 110.0, 120.0] {
        let fov = degrees.to_radians();
        let widen = (fov * 0.5).tan() / (crate::engine::renderer::HAND_FOV_Y * 0.5).tan();
        let stave = on_screen(Vec3::new(BOW_GRIP.x * widen, BOW_GRIP.y * widen, BOW_GRIP.z), fov);
        let s = on_screen(eye_arrow_tip(fov), fov);
        assert!(s.x < 0.0 && (s.x - stave.x).abs() < 0.15 && (s.y - stave.y).abs() < 0.35, "at {degrees}: the arrow leaves from {s}, the bow is at {stave}");
    }
}

/// "Предметы в руках тонут": a tool laid in the arm's own frame leaned down
/// the arm and half of it was inside the arm's box. In the eye's fist it is
/// held by its grip -- inside the fist's end of the arm -- and the rest of it
/// stands out of the arm: its head up out of the fist, and nearly all of it
/// outside the box.
#[test]
fn a_tool_in_the_eye_s_fist_is_held_by_its_grip_and_stands_out_of_the_arm() {
    use crate::logic::player_model::{eye_held_transform, first_person_arm_figure, fist_of, Grip};
    use crate::logic::player_pose::Side;
    let pose = Pose { posture: Posture::Standing, ..Pose::default() };
    let rig = Rig::default();
    let eye = Vec3::new(0.0, primitive_shared::geometry::EYE_HEIGHT, 0.0);
    let feet = Vec3::ZERO;
    // Looking along +x: the view model's right is the world's +z.
    let level = Mat3::from_cols(Vec3::Z, Vec3::Y, Vec3::NEG_X);
    let shoulder = eye + level * view_shoulder(Side::Right, HELD_AT, RIGHT_ARM_FROM);
    let shoulders = crate::logic::player_model::first_person_shoulders(&pose, &rig, feet);
    let shift = shoulder - shoulders[0];
    let figure = first_person_arm_figure(&pose, &rig, feet + shift, [Some(eye + level * HELD_AT), None]);
    let (mut vertices, mut indices) = (Vec::new(), Vec::new());
    crate::logic::player_model::append_straight_arms(&figure, &pose, [true, false], &mut vertices, &mut indices);
    let corners: Vec<Vec3> = vertices.iter().map(|v| Vec3::from(v.position)).collect();
    // The arm's box: its three ways, out of its own faces, and its extent
    // along each.
    let mut axes: Vec<Vec3> = Vec::new();
    for q in corners.chunks_exact(4) {
        let n = (q[1] - q[0]).cross(q[2] - q[0]).normalize();
        if !axes.iter().any(|a| a.dot(n).abs() > 0.999) {
            axes.push(n);
        }
    }
    let spans: Vec<(f32, f32)> =
        axes.iter().map(|a| (corners.iter().map(|p| p.dot(*a)).fold(f32::MAX, f32::min), corners.iter().map(|p| p.dot(*a)).fold(f32::MIN, f32::max))).collect();
    let inside = |p: Vec3| axes.iter().zip(&spans).all(|(a, (low, high))| p.dot(*a) > *low && p.dot(*a) < *high);
    let fist = fist_of(&figure, Side::Right);
    for name in ["stone_axe", "stone_pickaxe", "flint_knife", "copper_shovel"] {
        let model = crate::logic::models::item(name).expect("a tool built of parts").build(|_| Some(0), |_| true).expect("builds");
        let transform = eye_held_transform(&model, Grip::Haft, fist, level * HAFT_UP, level * HEAD_WAY);
        let grip = transform.transform_point3(Vec3::from(model.grip.expect("a grip")));
        assert!(inside(grip), "{name}: the grip at {grip} is not in the fist");
        let points: Vec<Vec3> = model.quads.iter().flat_map(|q| q.corners.map(|c| transform.transform_point3(Vec3::from(c)))).collect();
        let sunk = points.iter().filter(|p| inside(**p)).count() as f32 / points.len() as f32;
        assert!(sunk < 0.2, "{name}: {:.0}% of it is inside the arm", sunk * 100.0);
        let head = points.iter().copied().max_by(|a, b| a.distance(grip).total_cmp(&b.distance(grip))).expect("corners");
        assert!(!inside(head) && head.y > grip.y + 0.25, "{name}: its head at {head} is not up out of the fist at {grip}");
    }
}

/// **At rest the fist is let down** ("руки в покое должны быть
/// опущены"): with nothing to do, the right fist is in the bottom sixth of
/// the frame, and at work it comes up above that, where a blow starts from.
#[test]
fn at_rest_the_fist_is_low_in_the_frame_and_comes_up_for_work() {
    let (body, _, _) = moving(Going::Still, -0.3, 60);
    let fov = crate::engine::renderer::HAND_FOV_Y;
    let y = on_screen(body.right_rest(0.0), fov).y;
    assert!(y < -2.0 / 3.0, "at rest the right fist is {y} up the frame");
    let working = on_screen(body.right_rest(1.0), fov).y;
    assert!(working > -2.0 / 3.0 && working > on_screen(body.right_rest(0.0), fov).y + 0.2, "at work the right fist is only at {working}");
}

/// **A run swings the arm** ("при беге -- анимация бега с руками"):
/// through a sprint the right fist goes forward and back against the right
/// leg, by a good part of a forearm; standing still, not at all.
#[test]
fn running_the_right_fist_swings_forward_and_back() {
    let (mut forward, mut back) = (0.0f32, 0.0f32);
    for frames in (40..80).step_by(3) {
        let (body, _, _) = moving(Going::Running, -0.3, frames);
        let z = body.pump(0.0).z;
        forward = forward.min(z);
        back = back.max(z);
    }
    assert!(forward < -0.05 && back > 0.05, "a sprint swings the fist {forward} forward and {back} back");
    let (still, _, _) = moving(Going::Still, -0.3, 60);
    assert!(still.pump(0.0).length() < 1e-3, "standing still the arm swings");
}

/// **What is held has weight** ("вес предмета не чувствуется, инерции
/// нет"), and it is the whole arm's (`heaviness`): round a look swept round
/// and let go, the arm holding the heaviest thing there is trails further
/// behind the eye than an empty one, and is still coming round when the
/// empty one has caught up -- and it does it as one body with what it holds
/// (`what_the_eye_s_fist_holds_moves_with_the_arm_as_one_body`).
#[test]
fn a_heavy_thing_slows_the_whole_arm_round_a_turn() {
    let trailing = |heavy: f32| {
        let mut sway = Sway { heavy, ..Sway::default() };
        let (mut most, mut late) = (0.0f32, 0.0f32);
        for frame in 0..60 {
            // Half a radian in a sixth of a second, then still.
            let yaw = (frame as f32 * FRAME / (1.0 / 6.0)).min(1.0) * 0.5;
            sway.step(FRAME, Vec2::new(yaw, 0.0), Vec3::ZERO, true);
            let gap = wrap(sway.eye.x - sway.look.expect("a look").x).abs();
            most = most.max(gap);
            if frame == 20 {
                late = gap;
            }
        }
        (most, late)
    };
    let (empty, heaviest) = (trailing(0.0), trailing(1.0));
    assert!(heaviest.0 > empty.0 * 1.25, "the heaviest arm trails a turn by {} and an empty one by {}", heaviest.0, empty.0);
    assert!(heaviest.1 > empty.1 * 2.0, "after the turn a heavy arm is {} behind and an empty one {}", heaviest.1, empty.1);
    use primitive_shared::types::{BLOCK_FLINT_KNIFE, BLOCK_IRON_AXE};
    assert!(heaviness(Some(BLOCK_IRON_AXE), 0.9) > heaviness(Some(BLOCK_FLINT_KNIFE), 0.4) + 0.3, "an iron axe is no heavier than a knife");
}

/// **A chop is an axe swung at a trunk** ("рубка как в The Forest"): the
/// wind-up takes the fist up and back to the right with the head back over
/// the shoulder; the arrival is down and across to the left with the head
/// forward; off wood it jolts back up, into air it carries on down. And the
/// arm does the travelling -- the tool turns with it and not in the fist.
#[test]
fn a_chop_winds_up_over_the_shoulder_comes_down_across_and_rebounds_off_wood() {
    use crate::logic::hand::Stroke;
    use primitive_shared::blocks::Work;
    let impact = 0.4;
    let reach = |phase: f32, target: Option<Work>| stroke_at(CHOP, 1.0, &Stroke { phase, impact, heft: 0.5, target });
    let at = |phase: f32, target: Option<Work>| reach(phase, target).fist;
    let wind = at(WIND_SHARE * impact, Some(Work::Wood));
    assert!(wind.x > 0.1 && wind.y > 0.2 && wind.z > 0.05, "the wind-up is at {wind}");
    let hit = at(impact, Some(Work::Wood));
    assert!(hit.x < -0.1 && hit.y < 0.0 && hit.z < -0.1, "the arrival is at {hit}");
    let after = impact + REBOUND_SHARE * (1.0 - impact);
    let rebound = at(after, Some(Work::Wood));
    let through = at(after, None);
    assert!(rebound.y > hit.y + 0.02, "off the wood the fist is at {rebound}, from {hit}");
    assert!(through.y < hit.y - 0.02, "into air the fist is at {through}, from {hit}");
    // The head goes back over the shoulder and comes down forward because
    // the arm does: from its shoulder the arm leans back at the wind-up and
    // forward at the arrival, by a good part of a right angle between them.
    let shoulder = view_shoulder(crate::logic::player_pose::Side::Right, HELD_AT, RIGHT_ARM_FROM);
    let lean = |r: crate::logic::keyframes::Reach| {
        let arm = HELD_AT + r.fist - (shoulder + r.shoulder);
        arm.z.atan2(arm.y)
    };
    let swing = lean(reach(WIND_SHARE * impact, Some(Work::Wood))) - lean(reach(impact, Some(Work::Wood)));
    // ...and the forearm rolls the edge over onto the wood: the head leans
    // back to the right at the wind-up and across to the left at the hit.
    assert!(reach(WIND_SHARE * impact, Some(Work::Wood)).roll < -0.1 && reach(impact, Some(Work::Wood)).roll > 0.1, "the forearm does not roll the edge onto the wood");
    assert!(swing > 0.6, "the arm swings only {swing} radians from the wind-up to the arrival");
    // The arm does the travelling: from the wind-up to the arrival the
    // fist crosses half a block, not the tenth the wrist flick had.
    let travel = (wind - hit).length();
    assert!(travel > 0.4, "the fist travels {travel} from the wind-up to the arrival");
}

// ---- the body, as the mod draws it ----

/// A body stepped half a second in `posture`, the eye looking `look_yaw`
/// and `pitch` (`free`: with Alt held), on a horse facing 0.4 if astride;
/// and what `build_into` draws, in world blocks.
fn settled(posture: Posture, outfit: Outfit, look_yaw: f32, pitch: f32, free: Option<LookingAbout>) -> (OwnBody, Vec<Vec3>) {
    let own = me(posture, outfit);
    let mut body = OwnBody::new();
    for _ in 0..30 {
        body.step(FRAME, &Moment { feet: FEET, look_yaw, pitch, on_ground: true, own: Some(&own), horse_yaw: Some(0.4), oars_yaw: None, free_look: free, fov_y: FOV });
    }
    let (mut vertices, mut indices) = (Vec::new(), Vec::new());
    body.build_into(Vec3::ZERO, &LightMap::new(), &mut vertices, &mut indices);
    body.build_arms_into(Vec3::ZERO, &LightMap::new(), &mut vertices, &mut indices);
    (body, vertices.iter().map(|v| Vec3::from(v.position)).collect())
}

/// How many corners the figure less its head draws, with its arms or
/// without, for the pose and rig a body was stepped to.
fn corners_with_arms(body: &OwnBody, arms: bool) -> usize {
    let (mut vertices, mut indices) = (Vec::new(), Vec::new());
    crate::logic::player_model::append_first_person(body.pose().expect("a body"), &body.rig, Vec3::ZERO, arms, 0, &mut vertices, &mut indices);
    vertices.len()
}

/// **The body the eye sees is the figure everybody else sees, less its
/// head** -- the mod's whole idea. It used to be its own thing: thinned,
/// its chest cut along a plane through the eye and stretched up under the
/// chin, boots of its own, and every one of those was a way for it to stop
/// matching the figure the others see. Every corner drawn is a corner of the
/// whole figure stood at the same place; what is left out is everything over
/// the neck, the cap with the head.
#[test]
fn the_body_the_eye_sees_is_everybody_else_s_figure_less_its_head() {
    for pitch in [-0.2f32, -1.2] {
        let (body, seen) = settled(Posture::Standing, helmeted(), 0.0, pitch, None);
        let feet = body.drawn_feet().expect("a body").as_vec3();
        let (mut whole, mut indices) = (Vec::new(), Vec::new());
        crate::logic::player_model::append_rigged(body.pose().expect("a body"), &body.rig, feet, [1.0; 3], &mut whole, &mut indices);
        let whole: Vec<Vec3> = whole.iter().map(|v| Vec3::from(v.position)).collect();
        assert!(!seen.is_empty(), "no body looking {pitch}");
        for p in &seen {
            assert!(whole.iter().any(|q| (*q - *p).length() < 1e-5), "a corner at {p} is not the figure's");
        }
        let neck = FEET.y as f32 + 21.0 * crate::logic::player_model::SCALE;
        assert!(whole.iter().any(|q| q.y > neck + 0.2), "the whole figure has no head to leave out");
        // A sixteenth over it at most: the top of an arm hung a little
        // forward from the shoulder, never the head.
        assert!(seen.iter().all(|p| p.y <= neck + 0.07), "something over the neck is drawn looking {pitch}");
    }
}

/// **One pair of arms, never two, never none** -- the mod's dynamic hands.
/// On the feet the screen's arms are drawn to forty degrees down
/// (`screen_hands`), carried to the figure's fist from fifteen
/// (`HANDOFF`); the figure's past it -- they came in at thirty while the
/// screen's were still there to thirty-five. With Alt held, the figure's at every look: the screen's are the eye's,
/// and would turn with a head turned off the body ("руки двигаются с
/// камерой").
#[test]
fn there_is_one_pair_of_arms_at_every_look() {
    for degrees in [-30.0f32, 0.0, 10.0, 20.0, 29.0, 31.0, 34.0, 36.0, 39.0, 41.0, 45.0, 60.0, 75.0, 89.0] {
        let (body, seen) = settled(Posture::Standing, Outfit::BARE, 0.0, -degrees.to_radians(), None);
        assert_eq!(body.screen_hands(), degrees < 40.0, "looking {degrees} down the screen's arms are wrong");
        let figure = degrees > 40.0;
        assert_eq!(body.figure_arms(), figure, "looking {degrees} down the figure's arms are wrong");
        let (with, without) = (corners_with_arms(&body, true), corners_with_arms(&body, false));
        assert!(with > without, "the figure has no arms to draw");
        assert_eq!(seen.len(), if figure { with } else { without }, "looking {degrees} down the figure draws the wrong arms");
    }
    // Seated or astride, the screen's at every look: the figure's fists are
    // in front of the chest the eye is over.
    for posture in [Posture::Sitting, Posture::Mounted] {
        for degrees in [0.0f32, 45.0, 89.0] {
            let (body, seen) = settled(posture, Outfit::BARE, 0.0, -degrees.to_radians(), None);
            assert!(body.screen_hands(), "{posture:?} looking {degrees} down the screen's arms are off");
            assert_eq!(seen.len(), corners_with_arms(&body, false), "{posture:?} looking {degrees} down the figure's arms are drawn too");
        }
    }
    let about = LookingAbout { yaw: 0.0, pitch: -0.2, held: true };
    let (body, seen) = settled(Posture::Standing, Outfit::BARE, 1.0, -0.2, Some(about));
    assert!(!body.screen_hands() && body.figure_arms(), "with Alt held the screen's arms are still drawn");
    assert_eq!(seen.len(), corners_with_arms(&body, true), "with Alt held the figure has no arms");
}

/// **The body stands as far back, along its own facing, whatever the
/// look** -- as far as puts the top of its chest on the bottom edge of a
/// look straight down (`SHOULDERS_INSIDE_THE_FRAME`). It used to be set back
/// by a table of the look -- "ноги и тело двигаются назад, когда смотрю
/// вниз" -- and then by whatever kept the eye in front of the chest and the
/// room behind: a body that moved while the player stood still.
#[test]
fn the_body_stands_as_far_back_whatever_the_look_with_its_shoulders_on_the_frame_s_edge() {
    let behind = |body: &OwnBody| {
        let pose = body.pose().expect("a body");
        let neck = crate::logic::player_model::neck_front(pose, &body.rig, body.drawn_feet().expect("a body").as_vec3());
        let eye = eye_over(Posture::Standing, FEET, 0.0).as_vec3();
        let facing = Vec3::new(pose.yaw.cos(), 0.0, pose.yaw.sin());
        ((eye - neck).dot(facing), eye.y - neck.y)
    };
    let (level, _) = settled(Posture::Standing, Outfit::BARE, 0.0, 0.0, None);
    let back = (level.drawn_feet().expect("a body") - FEET).length();
    let (edge, under) = behind(&level);
    assert!((edge - under * (FOV.max(NARROWEST_FIELD) * 0.5 - SHOULDERS_INSIDE_THE_FRAME).tan()).abs() < 1e-4, "the chest's top is {edge} behind the eye and {under} under it");
    for pitch in [0.4f32, -0.5, -1.0, -1.3, -1.55] {
        let (body, _) = settled(Posture::Standing, Outfit::BARE, 0.0, pitch, None);
        let at = body.drawn_feet().expect("a body");
        assert!((at - (FEET - DVec3::X * back)).length() < 1e-5, "looking {pitch} the body stands at {at}");
    }
    // ...along the way the body faces, not the look: a head turned inside
    // the neck's reach turns no body and moves none of it.
    let (body, _) = settled(Posture::Standing, Outfit::BARE, 0.6, -0.8, None);
    let yaw = f64::from(body.pose().expect("a body").yaw);
    let at = body.drawn_feet().expect("a body");
    assert!((at - (FEET - DVec3::new(yaw.cos(), 0.0, yaw.sin()) * back)).length() < 1e-5);
}

/// **A look down moves none of the body**, legs or chest: only the hidden
/// head and, once the figure's arms are drawn, where they hold the tool.
#[test]
fn a_look_down_on_a_still_body_moves_none_of_its_legs() {
    let hips = FEET.y as f32 + 12.0 * crate::logic::player_model::SCALE;
    let legs = |pitch: f32| {
        let (_, seen) = settled(Posture::Standing, Outfit::BARE, 0.0, pitch, None);
        seen.into_iter().filter(|p| p.y < hips - 1e-3).collect::<Vec<_>>()
    };
    let (level, down) = (legs(-0.75), legs(-1.5));
    assert!(!level.is_empty() && level.len() == down.len());
    for (a, b) in level.iter().zip(&down) {
        assert!((*a - *b).length() < 1e-5, "a corner of a leg moved from {a} to {b} under a look down");
    }
}

/// **With Alt held the body stands and the head alone goes round**: the
/// figure is driven by the body's own look (`LookingAbout`), so it neither
/// turns nor twists its shoulders after the eye ("тело крутится даже когда
/// зажимаю alt"), and it stays where it stood.
#[test]
fn with_alt_held_the_body_stands_and_the_head_alone_goes_round() {
    let own = me(Posture::Standing, Outfit::BARE);
    let mut body = OwnBody::new();
    let about = LookingAbout { yaw: 0.0, pitch: -0.3, held: true };
    for frame in 0..90 {
        let look_yaw = (frame as f32 / 30.0).min(1.0) * 1.7;
        let free = (frame >= 10).then_some(about);
        body.step(FRAME, &Moment { feet: FEET, look_yaw: if frame < 10 { 0.0 } else { look_yaw }, pitch: -0.3, on_ground: true, own: Some(&own), horse_yaw: None, oars_yaw: None, free_look: free, fov_y: FOV });
    }
    let pose = body.pose().expect("a body");
    assert!(pose.yaw.abs() < 1e-4, "the body turned to {} with the head", pose.yaw);
    assert!(body.rig.twist.abs() < 1e-4, "the shoulders twisted {} after the head", body.rig.twist);
    let (still, _) = settled(Posture::Standing, Outfit::BARE, 0.0, -0.3, None);
    assert!((body.drawn_feet().expect("a body") - still.drawn_feet().expect("a body")).length() < 1e-5, "the body moved under a free look");
}

/// **No box of the body is at the eye, in any posture it is drawn in**:
/// on the feet, crouched, running, seated and astride, nothing within a
/// tenth of a block under the eye's height, so neither the near plane nor a
/// look ahead finds the inside of a box; lying along the look, swimming or
/// crawling, no corner within the near plane's reach of the eye.
#[test]
fn no_box_of_the_body_is_at_the_eye_in_any_posture() {
    use crate::logic::posture::Resting;
    for posture in [Posture::Standing, Posture::Sitting, Posture::Mounted, Posture::Swimming, Posture::Crawling] {
        for pitch in [0.5f32, 0.0, -0.6, -1.2, -1.55] {
            let mut outfit = helmeted();
            outfit.holding = primitive_shared::types::BLOCK_STONE_AXE;
            let (_, seen) = settled(posture, outfit, 0.0, pitch, None);
            assert!(!seen.is_empty(), "no body {posture:?}");
            let eye = match posture {
                Posture::Sitting => Resting::Sitting { facing: None }.eye(FEET),
                Posture::Mounted => Resting::Astride.eye(FEET),
                Posture::Crawling => FEET + DVec3::Y * f64::from(primitive_shared::downed::CRAWL_EYE),
                _ => Resting::Standing.eye(FEET),
            }
            .as_vec3();
            match posture {
                Posture::Swimming | Posture::Crawling => {
                    let nearest = seen.iter().map(|p| (*p - eye).length()).fold(f32::MAX, f32::min);
                    assert!(nearest > 0.1, "{posture:?} looking {pitch}: a corner {nearest} from the eye");
                }
                _ => {
                    let highest = seen.iter().map(|p| p.y).fold(f32::MIN, f32::max);
                    assert!(highest < eye.y - 0.1, "{posture:?} looking {pitch}: the body reaches {} under the eye", eye.y - highest);
                }
            }
        }
    }
}

/// A box of the figure as `drawn_boxes` gives it: its first corner and its
/// three edges from there (bits 0, 1 and 2 of the corner's index).
fn box_axes(c: &[Vec3; 8]) -> (Vec3, [Vec3; 3]) {
    (c[0], [c[1] - c[0], c[2] - c[0], c[4] - c[0]])
}

/// Whether the segment from `from` to `to` passes through the box short of
/// its last thousandth: the slab test in the box's own frame.
fn segment_through_box(c: &[Vec3; 8], from: Vec3, to: Vec3) -> bool {
    let (o, edges) = box_axes(c);
    let (mut enter, mut leave) = (0.0f32, 0.999f32);
    for e in edges {
        let length = e.length().max(1e-6);
        let axis = e / length;
        let (start, along) = ((from - o).dot(axis), (to - from).dot(axis));
        if along.abs() < 1e-7 {
            if start < 0.0 || start > length {
                return false;
            }
            continue;
        }
        let (a, b) = (-start / along, (length - start) / along);
        enter = enter.max(a.min(b));
        leave = leave.min(a.max(b));
    }
    enter < leave
}

/// **Every face of the figure that faces the head of the bed and that the
/// eye could see**: a face the eye is in front of, sampled on a grid inset
/// from its edges, and each sample not hidden from the eye behind another
/// box. Empty when no cut end -- the neck, the tops of the arms -- can be
/// seen from `eye` at any look: a face is seen from its front or not at
/// all, and through nothing.
fn headward_faces_seen(boxes: &[(usize, [Vec3; 8])], eye: Vec3, head: Vec3) -> Vec<String> {
    let mut seen = Vec::new();
    for (k, (part, c)) in boxes.iter().enumerate() {
        let (o, edges) = box_axes(c);
        for axis in 0..3 {
            for far in [false, true] {
                let normal = edges[axis].normalize() * if far { 1.0 } else { -1.0 };
                if normal.dot(head) < 0.5 {
                    continue;
                }
                let corner = if far { o + edges[axis] } else { o };
                if (eye - corner).dot(normal) <= 0.0 {
                    continue;
                }
                let (u, v) = (edges[(axis + 1) % 3], edges[(axis + 2) % 3]);
                for i in 1..8 {
                    for j in 1..8 {
                        let p = corner + u * (i as f32 / 8.0) + v * (j as f32 / 8.0);
                        let hidden = boxes.iter().enumerate().any(|(other, (_, d))| other != k && segment_through_box(d, eye, p));
                        if !hidden {
                            seen.push(format!("part {part}'s end at {p}"));
                        }
                    }
                }
            }
        }
    }
    seen
}

/// **In bed the body lies along the bed under the eye** -- "лежа на кровати
/// какой либо не видно тело". Laid on its back toward the foot of the bed,
/// the front of its chest under the eye and its legs on toward the feet,
/// with its arms drawn with it in the world and nothing over it; and the
/// figure the sun sees with it.
#[test]
fn in_bed_the_body_lies_along_the_bed_under_the_eye() {
    for head_yaw in [0.0f32, 1.1, -2.4] {
        let own = PlayerState { yaw: head_yaw, ..me(Posture::Lying, dressed_with(primitive_shared::types::BLOCK_AIR)) };
        let mut body = OwnBody::new();
        for _ in 0..60 {
            body.step(FRAME, &Moment { feet: FEET, look_yaw: head_yaw + std::f32::consts::PI, pitch: -0.3, on_ground: true, own: Some(&own), horse_yaw: None, oars_yaw: None, free_look: None, fov_y: FOV });
            body.leave_out_the_buried(FRAME, |_| true);
        }
        assert!(body.pose().is_some(), "no body in bed");
        assert_eq!(body.left_out_for_test(), 0, "something of a sleeper was left out of the world");
        let eye = eye_over(Posture::Lying, FEET, head_yaw).as_vec3();
        let head = Vec3::new(head_yaw.cos(), 0.0, head_yaw.sin());
        let boxes = body.drawn_boxes(Vec3::ZERO);
        let torso = body.drawn_torso().expect("a body");
        let chest = torso.iter().map(|c| c.y).fold(f32::MIN, f32::max);
        // A pack's straps stand off the chest and take it a little lower.
        assert!((lying_clear(FOV).0 - 0.005..0.25).contains(&(eye.y - chest)), "head yaw {head_yaw}: the chest is {} under the eye", eye.y - chest);
        let over = torso.iter().map(|c| (*c - eye).dot(head)).fold(f32::MIN, f32::max);
        assert!(over > NECK_PAST_THE_EYE - 0.005, "head yaw {head_yaw}: the neck is {over} up the bed from the eye");
        // ...and over a plank bed's pillow and the turn of its blanket,
        // eight sixteenths up where its mattress is six (the eye is laid
        // `LYING_EYE` over the mattress): under them, the straps and the
        // arms stood up through the pillow.
        let pillow = primitive_shared::geometry::LYING_EYE - 2.0 / 16.0;
        assert!(eye.y - chest < pillow, "head yaw {head_yaw}: the chest is {} under the eye, under a plank bed's pillow", eye.y - chest);
        let footmost = boxes.iter().flat_map(|(_, c)| c.iter()).map(|c| (*c - eye).dot(head)).fold(f32::MAX, f32::min);
        assert!(footmost < -1.2, "head yaw {head_yaw}: the body ends {footmost} along the bed from the eye -- it does not lie toward the feet");
        assert!(boxes.iter().any(|(part, _)| *part == crate::logic::player_model::ARM_LEFT), "a sleeper's arms are not drawn");
        let (mut over, mut indices) = (Vec::new(), Vec::new());
        body.build_arms_into(Vec3::ZERO, &LightMap::new(), &mut over, &mut indices);
        body.build_buried_into(Vec3::ZERO, &LightMap::new(), &mut over, &mut indices);
        assert!(over.is_empty(), "something of a sleeper is drawn over the world, through the bed");
        let (mut shadow, mut indices) = (Vec::new(), Vec::new());
        body.build_shadow_into(Vec3::ZERO, &mut shadow, &mut indices);
        assert!(!shadow.is_empty(), "a sleeper casts no shadow");
    }
}

/// **In bed no look finds a cut end, and no box comes inside the near
/// plane**: the owner's rule for a body in bed, "без срезов". The neck,
/// where the head is left out, and the tops of the arms beside it, end in
/// flat faces toward the head of the bed -- the brown slabs a figure sunk
/// under the eye showed either side of it. Through a whole breath, bare,
/// dressed with a pack, and with the bed laid three ways: every face of the
/// figure that faces the bed's head is behind the eye or hidden behind
/// another box from it (`headward_faces_seen`), which is what no look can
/// find; and at every look a sleeper can take -- all the way round, from
/// straight down to straight up -- no corner of the near plane at the
/// widest field the slider gives is inside a box, and no box is nearer the
/// eye than that plane reaches.
#[test]
fn in_bed_no_look_finds_a_cut_end_and_no_box_comes_inside_the_near_plane() {
    use primitive_shared::types::{BLOCK_AIR, BLOCK_STONE_AXE};
    // `Camera::near_reach` at a hundred and twenty degrees.
    const NEAR: f32 = 0.05;
    let widest = 120f32.to_radians();
    let reach = NEAR / (widest * 0.5).cos();
    let mut wrong = Vec::new();
    for outfit in [Outfit::BARE, dressed_with(BLOCK_AIR), dressed_with(BLOCK_STONE_AXE)] {
        for head_yaw in [0.0f32, 1.1, -2.4] {
            let own = PlayerState { yaw: head_yaw, ..me(Posture::Lying, outfit) };
            let eye = eye_over(Posture::Lying, FEET, head_yaw).as_vec3();
            let head = Vec3::new(head_yaw.cos(), 0.0, head_yaw.sin());
            let mut body = OwnBody::new();
            // A breath is five seconds (`player_pose::BREATHS_PER_SECOND`):
            // looked at every half second of one, after a second to settle.
            for frame in 0..360 {
                let t = frame as f32 / 360.0;
                let (look_yaw, pitch) = (t * std::f32::consts::TAU * 3.0, (t * 7.0).sin() * 1.5);
                body.step(FRAME, &Moment { feet: FEET, look_yaw, pitch, on_ground: true, own: Some(&own), horse_yaw: None, oars_yaw: None, free_look: None, fov_y: widest });
                body.leave_out_the_buried(FRAME, |_| false);
                if frame < 60 || frame % 30 != 0 {
                    continue;
                }
                let what = format!("{:?} head yaw {head_yaw} frame {frame}", outfit.worn);
                let boxes = body.drawn_boxes(Vec3::ZERO);
                assert!(!boxes.is_empty(), "{what}: no body");
                for seen in headward_faces_seen(&boxes, eye, head).into_iter().take(3) {
                    wrong.push(format!("{what}: {seen} is seen from the eye"));
                }
                for (part, c) in &boxes {
                    let near = distance_to_box(c, eye);
                    if near < reach + 0.01 {
                        wrong.push(format!("{what}: part {part} is {near:.3} from the eye"));
                    }
                }
                for yaw_step in 0..36 {
                    for pitch_step in -11..=11 {
                        let (yaw, pitch) = (yaw_step as f32 * 10f32.to_radians(), (pitch_step as f32 * 8.1).to_radians());
                        let look = Vec3::new(yaw.cos() * pitch.cos(), pitch.sin(), yaw.sin() * pitch.cos());
                        let right = look.cross(Vec3::Y).normalize();
                        let up = right.cross(look);
                        let (high, wide) = (NEAR * (widest * 0.5).tan(), NEAR * (widest * 0.5).tan() * VIEW_ASPECT);
                        for (a, b) in [(-1.0, -1.0), (-1.0, 1.0), (1.0, -1.0), (1.0, 1.0), (0.0, 0.0)] {
                            let corner = eye + look * NEAR + right * (wide * a) + up * (high * b);
                            if let Some((part, _)) = boxes.iter().find(|(_, c)| distance_to_box(c, corner) == 0.0) {
                                wrong.push(format!("{what}: looking {yaw:.2}/{pitch:.2}, the near plane is inside part {part}"));
                            }
                        }
                    }
                }
            }
        }
    }
    wrong.dedup();
    assert!(wrong.is_empty(), "{} faults in bed:\n{}", wrong.len(), wrong.iter().take(40).cloned().collect::<Vec<_>>().join("\n"));
}

/// **The heels the collider keeps out of walls are the figure's own back**
/// (`primitive_shared::heels`): at the reference field, and at the default
/// seventy, which stands the figure exactly as far back, the rearmost corner
/// of every box but the arms is `HEELS_REACH` behind the eye on the feet and
/// `HEELS_REACH_CROUCHED` crouched, none further across than
/// `HEELS_HALF_SPAN`, and nothing behind the collider above `HEELS_HIGH`.
/// The shared numbers are written down there, where the client's figure is
/// not; this is what keeps them the figure's when the figure changes.
#[test]
fn the_heels_are_the_figure_s_own_back_at_the_reference_field() {
    use primitive_shared::geometry::PLAYER_HALF_WIDTH;
    use primitive_shared::heels::{HEELS_HALF_SPAN, HEELS_HIGH, HEELS_HIGH_CROUCHED, REFERENCE_FIELD};
    for fov in [REFERENCE_FIELD, FOV] {
        for (posture, crouched) in [(Posture::Standing, false), (Posture::Crouching, true)] {
            for yaw in [0.0f32, 0.7, -2.4] {
                let own = PlayerState { yaw, ..me(posture, Outfit::BARE) };
                let mut body = OwnBody::new();
                for _ in 0..60 {
                    body.step(FRAME, &Moment { feet: FEET, look_yaw: yaw, pitch: -1.0, on_ground: true, own: Some(&own), horse_yaw: None, oars_yaw: None, free_look: None, fov_y: fov });
                }
                let heels = body.heels().expect("a figure on its feet has heels");
                assert_eq!(heels.crouched, crouched);
                assert!((heels.yaw - yaw).abs() < 1e-4, "the heels face {} where the figure faces {yaw}", heels.yaw);
                let pose = body.pose().expect("a body");
                let from = (body.drawn_feet().expect("a body") - FEET).as_vec3();
                let (fx, fz) = (yaw.cos(), yaw.sin());
                let (mut deepest, mut widest, mut highest) = (0.0f32, 0.0f32, 0.0f32);
                for (part, corners) in crate::logic::player_model::first_person_boxes(pose, &body.seen_rig(), from) {
                    if ARM_PARTS.contains(&part) {
                        continue;
                    }
                    for c in corners {
                        let behind = -(c.x * fx + c.z * fz);
                        deepest = deepest.max(behind);
                        if behind > PLAYER_HALF_WIDTH {
                            widest = widest.max((c.x * -fz + c.z * fx).abs());
                            highest = highest.max(c.y);
                        }
                    }
                }
                let what = format!("{posture:?} at {:.0} degrees facing {yaw}", fov.to_degrees());
                assert!((deepest - heels.reach()).abs() < 2e-3, "{what}: the figure reaches {deepest} behind the eye, the heels {}", heels.reach());
                assert!(widest <= HEELS_HALF_SPAN + 1e-3, "{what}: the figure is {widest} aside behind the collider");
                let high = if crouched { HEELS_HIGH_CROUCHED } else { HEELS_HIGH };
                assert!(highest <= high + 0.05, "{what}: the figure's back is {highest} up, the heels {high}");
            }
        }
    }
    // Off the feet, no heels: the collider is the square it always was.
    for posture in [Posture::Sitting, Posture::Mounted, Posture::Crawling, Posture::Swimming] {
        let (body, _) = settled(posture, Outfit::BARE, 0.0, -0.5, None);
        assert_eq!(body.heels(), None, "{posture:?} has heels");
    }
}

/// **Astride, the body faces the horse** however the eye looks -- a body
/// easing round behind a turning horse is legs through its flanks -- and is
/// stood back along the horse's way, not the look's.
#[test]
fn a_rider_faces_the_horse_however_the_eye_looks() {
    let (rider, _) = settled(Posture::Mounted, Outfit::BARE, 2.0, 0.0, None);
    assert!((rider.pose().expect("a rider").yaw - 0.4).abs() < 1e-5, "the rider sat a different way from the horse");
    let at = rider.drawn_feet().expect("a rider");
    let back = at - FEET;
    assert!(back.y.abs() < 1e-9 && back.normalize().dot(-DVec3::new(0.4f64.cos(), 0.0, 0.4f64.sin())) > 1.0 - 1e-6, "the rider is stood back {back}, not along the horse");
}

/// **A blow is struck by the figure when the hand strikes it, and once**:
/// looked down at, the figure's own arm swings the axe on the hand's blow
/// (`OwnBody::follow_hand`), at the hand's moment in it. The server's word
/// of the same blow, a round trip later, used to begin the figure's swing
/// (as another player's is begun): a second blow, late, on its own clock
/// -- the axe thrown about past the eye at a look down. A spear still
/// thrusts by the server's word: the hand's thrust is not a blow it lends.
#[test]
fn a_blow_is_struck_by_the_figure_when_the_hand_strikes_it_and_not_again_when_the_server_says_so() {
    use crate::logic::player_pose::Arm;
    let mut own = me(Posture::Standing, Outfit { holding: primitive_shared::types::BLOCK_STONE_AXE, ..Outfit::BARE });
    own.gesture.last = primitive_shared::protocol::Action::Strike;
    own.gesture.count = 3;
    let mut body = OwnBody::new();
    let step = |body: &mut OwnBody, own: &PlayerState| {
        body.step(FRAME, &Moment { feet: FEET, look_yaw: 0.0, pitch: -1.0, on_ground: true, own: Some(own), horse_yaw: None, oars_yaw: None, free_look: None, fov_y: FOV });
    };
    step(&mut body, &own);
    assert!(body.pose().expect("a body").arm.is_none(), "a blow struck before the first line was begun");
    own.gesture.count = 4;
    step(&mut body, &own);
    assert!(body.pose().expect("a body").arm.is_none(), "the server's word of the hand's blow struck it again: {:?}", body.pose().map(|p| p.arm));
    body.follow_hand(Some(crate::logic::hand::Stroke { phase: 0.3, impact: 0.42, heft: 0.5, target: None }));
    step(&mut body, &own);
    match body.pose().expect("a body").arm {
        Some(Arm::Chop { phase, .. }) => assert!((phase - 0.3).abs() < 1e-6, "the figure's blow is at {phase}, the hand's at 0.3"),
        other => panic!("the hand struck and the figure did not: {other:?}"),
    }
    // ...and a spear's thrust is still the server's to tell.
    let mut spear = me(Posture::Standing, Outfit { holding: primitive_shared::types::BLOCK_FLINT_SPEAR, ..Outfit::BARE });
    spear.gesture.last = primitive_shared::protocol::Action::Strike;
    spear.gesture.count = 1;
    let mut body = OwnBody::new();
    step(&mut body, &spear);
    spear.gesture.count = 2;
    step(&mut body, &spear);
    assert!(matches!(body.pose().expect("a body").arm, Some(Arm::Thrust(_))), "the spear did not thrust");
}

/// **What the figure's fist holds is drawn only while its arms are**, and
/// then on every frame (`figure_holds`): at a level look the screen's arm
/// has it.
#[test]
fn the_figure_holds_what_is_held_only_while_its_arms_are_drawn() {
    let axe = Outfit { holding: primitive_shared::types::BLOCK_STONE_AXE, ..Outfit::BARE };
    assert!(!settled(Posture::Standing, axe, 0.0, -0.2, None).0.figure_holds());
    assert!(settled(Posture::Standing, axe, 0.0, -1.0, None).0.figure_holds());
    assert!(!settled(Posture::Standing, Outfit::BARE, 0.0, -1.0, None).0.figure_holds());
}

/// **The figure's arms come in from behind** (the mod's `rightArm.xRot +=
/// offset`): swung back at the shoulder as the look passes thirty degrees
/// down, and where everybody else sees them from forty.
#[test]
fn the_figure_s_arms_come_forward_from_behind_as_the_look_goes_down() {
    let (body, _) = settled(Posture::Standing, Outfit::BARE, 0.0, -31f32.to_radians(), None);
    let back = body.rig.shoulder[0][0] - body.seen_rig().shoulder[0][0];
    assert!(back > 0.3, "at thirty-one degrees the figure's arm is swung back only {back}");
    let (body, _) = settled(Posture::Standing, Outfit::BARE, 0.0, -45f32.to_radians(), None);
    assert_eq!(body.seen_rig(), body.rig, "at forty-five degrees the figure's arms are not where everybody else sees them");
}

/// One state of the body the frame is checked in: posture, what is held,
/// how fast the feet go (blocks a second, along the body's facing), a dig
/// at the feet, the head turned with Alt held (degrees off the body) or
/// within the neck's reach without it, how far down the look is, and the
/// frame's height -- both in degrees.
#[derive(Clone, Copy, Debug)]
struct Seen {
    posture: Posture,
    held: primitive_shared::types::BlockId,
    speed: f32,
    digging: bool,
    /// A bow drawn to the full.
    draw: bool,
    alt: Option<f32>,
    turn: f32,
    down: f32,
    fov: f32,
}

/// What the eye sees of the figure in one state: the share of the frame the
/// biggest box covers, how near the nearest box comes to the eye, how high
/// up the frame the top of the shoulders reaches (a share of its height
/// from the bottom edge), and whether anything of the boots is in it.
#[derive(Debug)]
struct Framed {
    cover: f32,
    nearest: f32,
    shoulders: f32,
    boots: bool,
}

/// Keeps the part of a convex polygon where `d` is not negative, `d`
/// linear: a near plane, a plane through the shoulders, a frame's edge.
fn clip_by<T: Copy>(poly: &[T], d: impl Fn(T) -> f32, lerp: impl Fn(T, T, f32) -> T) -> Vec<T> {
    let mut out = Vec::new();
    for i in 0..poly.len() {
        let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
        let (da, db) = (d(a), d(b));
        if da >= 0.0 {
            out.push(a);
        }
        if (da >= 0.0) != (db >= 0.0) {
            out.push(lerp(a, b, da / (da - db)));
        }
    }
    out
}

/// The convex hull of points on the screen, counter-clockwise.
fn hull(mut points: Vec<Vec2>) -> Vec<Vec2> {
    points.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    let cross = |o: Vec2, a: Vec2, b: Vec2| (a - o).perp_dot(b - o);
    let mut lower: Vec<Vec2> = Vec::new();
    for &p in &points {
        while lower.len() >= 2 && cross(lower[lower.len() - 2], lower[lower.len() - 1], p) <= 0.0 {
            lower.pop();
        }
        lower.push(p);
    }
    let mut upper: Vec<Vec2> = Vec::new();
    for &p in points.iter().rev() {
        while upper.len() >= 2 && cross(upper[upper.len() - 2], upper[upper.len() - 1], p) <= 0.0 {
            upper.pop();
        }
        upper.push(p);
    }
    lower.pop();
    upper.pop();
    lower.extend(upper);
    lower
}

/// What of a screen polygon is inside the frame.
fn in_the_frame(poly: &[Vec2]) -> Vec<Vec2> {
    let lerp = |a: Vec2, b: Vec2, t: f32| a.lerp(b, t);
    let mut poly = poly.to_vec();
    for d in [|p: Vec2| 1.0 - p.x, |p: Vec2| 1.0 + p.x, |p: Vec2| 1.0 - p.y, |p: Vec2| 1.0 + p.y] {
        poly = clip_by(&poly, d, lerp);
    }
    poly
}

fn area(poly: &[Vec2]) -> f32 {
    (0..poly.len()).map(|i| poly[i].perp_dot(poly[(i + 1) % poly.len()])).sum::<f32>().abs() * 0.5
}

/// How near `p` comes to a triangle (Ericson's closest point, by regions).
fn to_triangle(p: Vec3, [a, b, c]: [Vec3; 3]) -> f32 {
    let (ab, ac, ap) = (b - a, c - a, p - a);
    let (d1, d2) = (ab.dot(ap), ac.dot(ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return ap.length();
    }
    let bp = p - b;
    let (d3, d4) = (ab.dot(bp), ac.dot(bp));
    if d3 >= 0.0 && d4 <= d3 {
        return bp.length();
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        return (p - (a + ab * (d1 / (d1 - d3)))).length();
    }
    let cp = p - c;
    let (d5, d6) = (ab.dot(cp), ac.dot(cp));
    if d6 >= 0.0 && d5 <= d6 {
        return cp.length();
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        return (p - (a + ac * (d2 / (d2 - d6)))).length();
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        return (p - (b + (c - b) * ((d4 - d3) / ((d4 - d3) + (d5 - d6))))).length();
    }
    let denom = 1.0 / (va + vb + vc);
    (p - (a + ab * (vb * denom) + ac * (vc * denom))).length()
}

/// The near plane the frame is drawn with (`Camera::z_near`).
const NEAR: f32 = 0.05;

/// A body stepped a second and a half into `seen`, as the frame steps it,
/// and what the eye then sees of what `build_into` draws.
fn framed(seen: Seen) -> Framed {
    let mut own = me(seen.posture, Outfit { holding: seen.held, ..Outfit::BARE });
    own.gesture.digging = seen.digging;
    if seen.draw {
        own.arms = primitive_shared::protocol::Arms { guard: false, shield_index: 0, draw: 1.0 }.to_wire();
    }
    let pitch = -seen.down.to_radians();
    let mut body = OwnBody::new();
    let frames = 90;
    let mut feet = FEET;
    let mut look_yaw = 0.0;
    for frame in 0..=frames {
        feet = FEET + DVec3::X * f64::from(seen.speed * frame as f32 * FRAME);
        // With Alt held the head goes round over the last half second, as
        // a mouse turns it, the body's look held where it was.
        let k = ((frame as f32 * FRAME - 1.0) / 0.5).clamp(0.0, 1.0);
        let free = seen.alt.map(|_| LookingAbout { yaw: 0.0, pitch, held: true });
        look_yaw = seen.alt.map_or(seen.turn, |alt| alt * k).to_radians();
        let horse_yaw = (seen.posture == Posture::Mounted).then_some(0.0);
        body.step(
            FRAME,
            &Moment { feet, look_yaw, pitch, on_ground: true, own: Some(&own), horse_yaw, oars_yaw: None, free_look: free, fov_y: seen.fov.to_radians() },
        );
    }
    let eye = eye_over(seen.posture, feet, 0.0).as_vec3();
    let (mut vertices, mut indices) = (Vec::new(), Vec::new());
    body.build_into(Vec3::ZERO, &LightMap::new(), &mut vertices, &mut indices);
    body.build_arms_into(Vec3::ZERO, &LightMap::new(), &mut vertices, &mut indices);
    assert!(!vertices.is_empty() && indices.len() % 36 == 0, "{seen:?}: the figure is not whole boxes");
    let at = |i: u32| Vec3::from(vertices[i as usize].position);
    let look = Vec3::new(look_yaw.cos() * pitch.cos(), pitch.sin(), look_yaw.sin() * pitch.cos());
    let view = Mat4::look_to_rh(eye, look, Vec3::Y);
    let fov = seen.fov.to_radians();
    let lerp3 = |a: Vec3, b: Vec3, t: f32| a.lerp(b, t);
    // Clipped at the near plane in view space, then onto the screen.
    let screen = |world: &[Vec3]| -> Vec<Vec2> {
        let in_view: Vec<Vec3> = world.iter().map(|p| view.transform_point3(*p)).collect();
        clip_by(&in_view, |p| -p.z - NEAR, lerp3).into_iter().map(|p| on_screen(p, fov)).collect()
    };
    let top = vertices.iter().map(|v| v.position[1]).fold(f32::MIN, f32::max);
    let shoulder_line = top - 2.0 * crate::logic::player_model::SCALE;
    let boot_line = feet.y as f32 + 3.0 * crate::logic::player_model::SCALE;
    let mut framed = Framed { cover: 0.0, nearest: f32::MAX, shoulders: 0.0, boots: false };
    for boxed in indices.chunks(36) {
        let mut corners = Vec::new();
        for tri in boxed.chunks(3) {
            let tri = [at(tri[0]), at(tri[1]), at(tri[2])];
            framed.nearest = framed.nearest.min(to_triangle(eye, tri));
            corners.extend(screen(&tri));
            // The tops of the shoulders: what faces up, near the top. The
            // chest's front under its top edge is in the mod's picture too,
            // and is what a look down is meant to find.
            let up = (tri[1] - tri[0]).cross(tri[2] - tri[0]).normalize_or_zero().y > 0.9;
            let shoulders = if up { in_the_frame(&screen(&clip_by(&tri, |p| p.y - shoulder_line, lerp3))) } else { Vec::new() };
            if let Some(high) = shoulders.iter().map(|p| p.y).reduce(f32::max) {
                framed.shoulders = framed.shoulders.max((high + 1.0) * 0.5);
            }
            framed.boots |= area(&in_the_frame(&screen(&clip_by(&tri, |p| boot_line - p.y, lerp3)))) > 1e-5;
        }
        if corners.len() >= 3 {
            framed.cover = framed.cover.max(area(&in_the_frame(&hull(corners))) / 4.0);
        }
    }
    framed
}

/// Every state the frame is checked in: on the feet still, walking and
/// running, empty handed, with an axe and with a bow; crouched at a dig;
/// the head turned inside the neck's reach and round with Alt; on a seat
/// and astride -- at every look from level to straight down, through the
/// three fields the slider is checked at.
fn every_state() -> Vec<Seen> {
    use primitive_shared::types::{BLOCK_AIR, BLOCK_STONE_AXE, BLOCK_STONE_PICKAXE};
    let still = Seen { posture: Posture::Standing, held: BLOCK_STONE_AXE, speed: 0.0, digging: false, draw: false, alt: None, turn: 0.0, down: 0.0, fov: 70.0 };
    let walking = crate::logic::player_pose::WALKING;
    let mut states = Vec::new();
    for fov in [70.0, 90.0, 120.0] {
        for down in [0.0, 30.0, 45.0, 55.0, 60.0, 75.0, 89.0] {
            let at = Seen { down, fov, ..still };
            states.push(at);
            states.push(Seen { held: BLOCK_AIR, ..at });
            states.push(Seen { held: primitive_shared::arms::BLOCK_BOW, ..at });
            states.push(Seen { held: primitive_shared::arms::BLOCK_BOW, draw: true, ..at });
            states.push(Seen { speed: walking, ..at });
            states.push(Seen { speed: walking * 1.5, ..at });
            states.push(Seen { turn: 40.0, ..at });
            states.push(Seen { posture: Posture::Sitting, ..at });
            states.push(Seen { posture: Posture::Mounted, ..at });
            if down > 54.0 {
                states.push(Seen { digging: true, held: BLOCK_STONE_PICKAXE, ..at });
            }
        }
        for (alt, down) in [(60.0, 45.0), (90.0, 45.0), (90.0, 75.0), (-90.0, 75.0), (60.0, 89.0)] {
            states.push(Seen { alt: Some(alt), down, fov, ..still });
        }
    }
    states
}

/// **No box of the figure is in the eye's face, and looking down the
/// shoulders are under the frame** -- the mod's picture, on this figure.
///
/// The mod's own numbers were carried over as they were (a quarter block
/// back on the feet, a third of one crouched, a fifth seated), and they are
/// numbers for Minecraft's figure at Minecraft's seventy degrees. "На фото
/// всё сломано буквально": looking straight down, the tops of the
/// shoulders a third of the way up the frame at every field (36% at
/// seventy, 35% at ninety, 41% at a hundred and twenty; two thirds of it
/// at a run), two arms' boxes filling its corners; Alt held, the chest's
/// side 29% of the frame; crouched, the arms gathered up at the camera.
/// See `SHOULDERS_INSIDE_THE_FRAME` for what replaced them.
///
/// Measured over the drawn triangles, not their corners: each box clipped
/// at the near plane, laid on the screen, and the hull of it cut to the
/// frame. In no state does a box come within `NEAR` and a tenth of the eye
/// or cover more than a quarter of the frame; looking 75 degrees down or
/// more, what faces up in the top two sixteenths of the figure -- the tops
/// of the shoulders, not the front of the chest under them, which the
/// mod's look down finds too -- reaches no more than a twentieth of the way
/// up the frame at seventy and ninety degrees and three twentieths at a
/// hundred and twenty, but for a head turned over a shoulder with Alt,
/// which is looking at it on purpose; and on the feet the boots are
/// in the picture from 75 degrees down -- from 55 at ninety and over. Not
/// from 55 at seventy, in the mod's picture either: there the frame's
/// bottom edge is the plumb line through the eye, and every foot is
/// behind it.
#[test]
fn looking_down_the_shoulders_are_under_the_frame_and_no_box_fills_it() {
    let states = every_state();
    let mut wrong = Vec::new();
    for &seen in &states {
        let f = framed(seen);
        let shoulders_allowed = if seen.fov > 100.0 { 0.15 } else { 0.05 };
        let on_feet = seen.posture == Posture::Standing && seen.alt.is_none() && !seen.digging && !seen.draw && seen.turn == 0.0;
        let boots_wanted = on_feet && (seen.down >= 75.0 || (seen.down >= 55.0 && seen.fov >= 90.0));
        if f.nearest < NEAR + 0.1 || f.cover > 0.25 || (seen.down >= 75.0 && seen.alt.is_none() && f.shoulders > shoulders_allowed) || (boots_wanted && !f.boots) {
            wrong.push(format!("{seen:?}: {f:?}"));
        }
    }
    assert!(wrong.is_empty(), "{} states of {} are wrong:\n{}", wrong.len(), states.len(), wrong.join("\n"));
}

// ---- what the fists hold ----

/// What the eye's arms are drawn as and what the right fist holds, a frame
/// at a time, for an eye going `going` and looking `pitch`, a hand doing
/// `motion(frame)`, the slot holding `held(frame)` the way `hold` says --
/// built as `build_hands_into` builds it, the old thing while it is lowered
/// (`Equip`). Through the hand's own seventy-degree field, so nothing is
/// widened and every distance in the world is a distance in the view model.
fn hands_frame_by_frame(
    going: Going,
    frames: usize,
    pitch: f32,
    motion: impl Fn(usize) -> crate::logic::hand::BodyMotion,
    held: impl Fn(usize) -> primitive_shared::types::BlockId,
    hold: EyeHold,
) -> Vec<(Vec<Vec3>, Vec<Vec3>)> {
    let mut body = OwnBody::new();
    let mut out = Vec::new();
    for frame in 0..=frames {
        let in_slot = held(frame);
        let own = PlayerState { outfit: Outfit { holding: in_slot, ..Outfit::BARE }, ..me(Posture::Standing, Outfit::BARE) };
        let t = frame as f64 * f64::from(FRAME);
        let mut feet = FEET;
        let mut look_yaw = 0.0;
        match going {
            Going::Walking => feet.x += t * f64::from(crate::logic::player_pose::WALKING),
            Going::Running => feet.x += t * f64::from(crate::logic::player_pose::WALKING) * 1.5,
            // Swept round fast for a third of a second, then let go.
            Going::Turning => look_yaw = (t.min(0.33) * 6.0) as f32,
            _ => {}
        }
        body.step(FRAME, &Moment { feet, look_yaw, pitch, on_ground: true, own: Some(&own), horse_yaw: None, oars_yaw: None, free_look: None, fov_y: FOV });
        body.step_hands_holding(FRAME, Some(in_slot), hold, None);
        let eye = eye_over(Posture::Standing, feet, 0.0).as_vec3();
        let look = Vec3::new(look_yaw.cos() * pitch.cos(), pitch.sin(), look_yaw.sin() * pitch.cos());
        let mut hands = FirstPersonHands::default();
        body.build_hands_holding(
            Vec3::ZERO,
            &LightMap::new(),
            Mat4::look_to_rh(eye, look, Vec3::Y).inverse(),
            crate::engine::renderer::HAND_FOV_Y,
            motion(frame),
            body.equip.shows(Some(in_slot)),
            hold,
            &crate::engine::texture::FaceLayers::empty_for_test(),
            None,
            &mut hands,
        );
        out.push((hands.arms.0.iter().map(|v| Vec3::from(v.position)).collect(), hands.held.0.iter().map(|v| Vec3::from(v.position)).collect()));
    }
    out
}

/// **"Топор в обычной, как и другое, ведёт себя как сосиска"** and
/// **"предметы в руках просто болтаются внутри руки"**: what the eye's fist
/// holds is one body with the arm holding it -- through a look swept round
/// and let go, a walk, a sprint, a chop at a trunk, a pick at stone, a
/// knife's cut, a block pushed and a block set down, a mouthful and a change
/// of slot -- every corner of the held thing stays as far from every corner
/// of the arm as it was. And the same with the look twenty-five degrees
/// down, where the screen's fist is part of the way to the figure's
/// (`handed_over`): there the thing was turned towards the figure's hold by
/// a share of *where the arm happened to be* (`carried_over`), so through
/// every blow at a look that low it swam in the fist.
///
/// The tool used to hang on a spring of its own about the fist
/// (`HeldWeight`), swinging on after a turn or a stride had stopped, and to
/// tip through a right angle in a fist whose arm turned a fraction of that:
/// the haft bent at the end of a straight arm like a string of sausages.
/// Weight is the whole arm's to show (`Sway::heavy`), and a turn of the
/// tool is the whole arm's turn (`keyframes::Reach`), never a joint in the
/// fist that is not drawn.
#[test]
fn what_the_eye_s_fist_holds_moves_with_the_arm_as_one_body() {
    use crate::logic::hand::{BodyMotion, Stroke};
    use primitive_shared::blocks::Work;
    use primitive_shared::protocol::Action;
    use primitive_shared::types::{BLOCK_COBBLESTONE, BLOCK_DIRT, BLOCK_FLINT_KNIFE, BLOCK_STONE_AXE, BLOCK_STONE_PICKAXE};
    let axe = EyeHold::Haft(0.8);
    let still = |_| BodyMotion::default();
    let blow = |target: Option<Work>| {
        move |frame: usize| BodyMotion {
            ready: 1.0,
            stroke: Some(Stroke { phase: (frame as f32 / 40.0).min(1.0), impact: 0.4, heft: 0.6, target }),
            ..BodyMotion::default()
        }
    };
    let act = |action: Action| move |frame: usize| BodyMotion { ready: 1.0, act: Some((action, (frame as f32 / 40.0).min(1.0))), ..BodyMotion::default() };
    let level = -0.2;
    let down = -25f32.to_radians();
    let one = |block| move |_| block;
    let runs = [
        ("a turn", hands_frame_by_frame(Going::Turning, 60, level, still, one(BLOCK_STONE_AXE), axe)),
        ("a walk", hands_frame_by_frame(Going::Walking, 60, level, still, one(BLOCK_STONE_AXE), axe)),
        ("a sprint", hands_frame_by_frame(Going::Running, 60, level, still, one(BLOCK_STONE_AXE), axe)),
        ("a chop", hands_frame_by_frame(Going::Still, 45, level, blow(Some(Work::Wood)), one(BLOCK_STONE_AXE), axe)),
        ("a pick at stone", hands_frame_by_frame(Going::Still, 45, level, blow(Some(Work::Stone)), one(BLOCK_STONE_PICKAXE), axe)),
        ("a knife's cut", hands_frame_by_frame(Going::Still, 45, level, blow(None), one(BLOCK_FLINT_KNIFE), EyeHold::Haft(0.4))),
        ("a push", hands_frame_by_frame(Going::Still, 45, level, blow(Some(Work::Stone)), one(BLOCK_COBBLESTONE), EyeHold::Block)),
        ("a block set down", hands_frame_by_frame(Going::Still, 45, level, act(Action::Place), one(BLOCK_COBBLESTONE), EyeHold::Block)),
        ("a mouthful", hands_frame_by_frame(Going::Still, 45, level, act(Action::Eat), one(BLOCK_COBBLESTONE), EyeHold::Block)),
        ("a change of slot", hands_frame_by_frame(Going::Still, 40, level, still, |frame| if frame < 10 { BLOCK_COBBLESTONE } else { BLOCK_DIRT }, EyeHold::Block)),
        // The figure the hand-over carries the thing towards settles into
        // its stance over the first half second; the blow is struck after.
        ("standing looking down", hands_frame_by_frame(Going::Still, 75, down, still, one(BLOCK_STONE_AXE), axe)),
        ("a chop looking down", hands_frame_by_frame(Going::Still, 75, down, |frame| blow(Some(Work::Wood))(frame.saturating_sub(30)), one(BLOCK_STONE_AXE), axe)),
        ("a pick looking down", hands_frame_by_frame(Going::Still, 75, down, |frame| blow(Some(Work::Stone))(frame.saturating_sub(30)), one(BLOCK_STONE_PICKAXE), axe)),
    ];
    let mut standing_down = 0.0f32;
    for (name, frames) in runs {
        let frames = if name.ends_with("looking down") { &frames[30..] } else { &frames[..] };
        let (arm, held) = &frames[0];
        assert!(!arm.is_empty() && !held.is_empty(), "{name}: nothing drawn");
        let mut worst = (0.0f32, 0);
        for (frame, (arm_now, held_now)) in frames.iter().enumerate() {
            assert_eq!((arm_now.len(), held_now.len()), (arm.len(), held.len()), "{name}: frame {frame} drew something else");
            for (a, a_now) in arm.iter().zip(arm_now) {
                for (h, h_now) in held.iter().zip(held_now) {
                    let moved = (a.distance(*h) - a_now.distance(*h_now)).abs();
                    if moved > worst.0 {
                        worst = (moved, frame);
                    }
                }
            }
        }
        // Looking down, the thing is turned a share of the way to the
        // figure's hold, and the figure is still settling into its stance:
        // that, standing still, is the most a blow may add to. (Turned by
        // the arm as it was, a chop there moved the axe a tenth of a block
        // in the fist, and a pick three quarters of that.)
        let allowed = if name.ends_with("looking down") { 2e-3 + standing_down } else { 2e-3 };
        if name == "standing looking down" {
            standing_down = worst.0;
            assert!(worst.0 < 5e-3, "standing still looking down, what the fist holds moved {} blocks against the arm", worst.0);
            continue;
        }
        assert!(worst.0 < allowed, "{name}: at frame {} what the fist holds had moved {} blocks against the arm holding it", worst.1, worst.0);
    }
}

/// The corners of the box the screen's right arm is drawn as, and whether a
/// point is inside it, for an arm resting where `build_hands_holding` rests
/// it at work, looking along +x.
fn resting_right_arm() -> (crate::logic::player_model::Figure, Mat3, Vec3) {
    use crate::logic::player_model::{first_person_arm_figure, first_person_shoulders};
    use crate::logic::player_pose::Side;
    let pose = Pose { posture: Posture::Standing, ..Pose::default() };
    let rig = Rig::default();
    let eye = Vec3::new(0.0, primitive_shared::geometry::EYE_HEIGHT, 0.0);
    // Looking along +x: the view model's right is the world's +z.
    let level = Mat3::from_cols(Vec3::Z, Vec3::Y, Vec3::NEG_X);
    let shoulder = eye + level * view_shoulder(Side::Right, HELD_AT, RIGHT_ARM_FROM);
    let shift = shoulder - first_person_shoulders(&pose, &rig, Vec3::ZERO)[0];
    let figure = first_person_arm_figure(&pose, &rig, shift, [Some(eye + level * HELD_AT), None]);
    (figure, level, eye)
}

/// Whether `p` is inside the forearm of the arm's box -- all of it but the
/// hand at its end (`HAND_LENGTH`), which a haft goes through -- deeper than
/// a haft clipping its edge is let go (`SEAT_GRAZE`): the price of a slide
/// that does not jump as the haft turns (`seat_out_of_the_arm`).
fn inside_the_forearm(arm: (Mat4, Vec3, Vec3), p: Vec3) -> bool {
    let (to_unit, low, high) = arm;
    let edge = Vec3::splat(SEAT_GRAZE / crate::logic::player_model::SCALE);
    let low = low + Vec3::Y * (HAND_LENGTH / crate::logic::player_model::SCALE) + edge;
    let q = to_unit.transform_point3(p);
    q.cmpgt(low).all() && q.cmplt(high - edge).all()
}

/// **"Предметы в руках просто болтаются внутри руки"**: no corner of a tool
/// in the eye's fist is inside the forearm its arm is drawn as -- an axe, a
/// pick, a knife, a spade, a spear, a stick -- and the haft still goes
/// through the hand at the box's end, not off it.
///
/// Gripped where the fist is -- on the arm's centre line, a hand's breadth
/// short of the box's end -- with the arm coming in from behind the eye
/// (`RIGHT_ARM_FROM`), everything of a haft under its grip ran back down
/// inside the forearm, a third of a right angle off the arm's own line, a
/// quarter of a block deep: six corners of every tool, half a spear. It is
/// slid up its own length until it is out (`seat_out_of_the_arm`); without
/// the slide this is red for every one of them.
#[test]
fn nothing_the_eye_s_fist_holds_is_inside_its_arm() {
    use crate::logic::player_model::{eye_arm_box, eye_held_transform, fist_of, Grip, SPEAR_CARRIED};
    use crate::logic::player_pose::Side;
    let (figure, level, _) = resting_right_arm();
    let arm = eye_arm_box(&figure, Side::Right);
    let fist = fist_of(&figure, Side::Right);
    let (to_unit, low, high) = arm;
    for (name, grip) in [
        ("stone_axe", Grip::Haft),
        ("stone_pickaxe", Grip::Haft),
        ("flint_knife", Grip::Haft),
        ("copper_shovel", Grip::Haft),
        ("flint_spear", Grip::Spear),
        ("stick", Grip::Haft),
    ] {
        let Some(model) = crate::logic::models::item(name).and_then(|item| item.build(|_| Some(0), |_| true).ok()) else {
            panic!("{name}: no model to hold");
        };
        let (along, across) = if grip == Grip::Spear { (SPEAR_CARRIED, Vec3::Y) } else { (HAFT_UP, HEAD_WAY) };
        let (along, across) = (level * along, level * across);
        let transform = eye_held_transform(&model, grip, fist, along, across);
        let corners: Vec<Vec3> = model.quads.iter().flat_map(|q| q.corners.map(|c| transform.transform_point3(Vec3::from(c)))).collect();
        let slide = along.normalize() * seat_out_of_the_arm(corners.iter().copied(), along, arm);
        let sunk: Vec<Vec3> = corners.iter().map(|p| *p + slide).filter(|p| inside_the_forearm(arm, *p)).collect();
        assert!(sunk.is_empty(), "{name}: {} of its {} corners are inside the arm, the first at {}", sunk.len(), corners.len(), sunk[0]);
        // ...and it is still held: slid along the line through the grip,
        // which is on the arm's own line, it touches the end of the box --
        // it comes out of the fist, it does not float off it.
        let gap = corners
            .iter()
            .map(|p| {
                let q = to_unit.transform_point3(*p + slide);
                (low - q).max(q - high).max(Vec3::ZERO).length() * crate::logic::player_model::SCALE
            })
            .fold(f32::MAX, f32::min);
        // Within a texel: the slide that does not jump (`SEAT_GRAZE`) leaves
        // a spear's haft a twentieth of a block clear of the box's corner.
        assert!(gap < 1.0 / 16.0, "{name}: {gap} blocks off the hand -- not held any more");
        // A tool goes a little way; still not by the end of its butt.
        //
        // **A spear goes most of its butt**, and that is the price of its
        // length (`throwing::SPEAR_LENGTH`, two blocks): the 0.86 of haft
        // behind its grip runs back from the fist into the forearm whichever
        // way it is carried -- measured at sixteen carries from level to
        // steep and from left to right, every one slid 0.79 -- so the eye's
        // fist holds it near its butt, with the whole of it out in front
        // where the eye can see it. What still holds is that the fist is on
        // the haft and not off its end.
        let most = if grip == Grip::Spear { butt_behind_grip(&model) * crate::engine::item_model::spear_scale(&model) } else { 0.15 };
        assert!(slide.length() < most, "{name}: slid {} up its haft -- held by the end of the butt", slide.length());
    }
}

/// **A change of slot lowers the old thing and raises the new one**
/// (vanilla's `equippedProgress`), the whole arm with it: the fist goes down
/// out of the frame with the old thing in it, the new one is in it only from
/// the bottom, and it comes back up to where it is held -- one way down and
/// one way up, without a jump. It used to change in the fist between two
/// frames, an axe becoming a loaf in place.
#[test]
fn a_change_of_slot_lowers_the_old_thing_and_raises_the_new() {
    use primitive_shared::types::{BLOCK_COBBLESTONE, BLOCK_STONE_AXE};
    let mut body = OwnBody::new();
    let (mut lows, mut shown) = (Vec::new(), Vec::new());
    for frame in 0..60 {
        let held = if frame < 10 { BLOCK_STONE_AXE } else { BLOCK_COBBLESTONE };
        body.step_hands_holding(FRAME, Some(held), EyeHold::Block, None);
        lows.push(body.equip.reach().fist.y);
        shown.push(body.equip.shows(Some(held)));
    }
    assert!(lows[..10].iter().all(|y| y.abs() < 1e-6), "the arm moved before the slot changed");
    let bottom = lows.iter().enumerate().min_by(|a, b| a.1.total_cmp(b.1)).map(|(i, _)| i).unwrap_or(0);
    assert!(lows[bottom] < -0.35, "the arm only goes {} down for a change of slot", lows[bottom]);
    assert!(lows[10..=bottom].windows(2).all(|w| w[1] <= w[0] + 1e-6), "the arm does not go straight down: {:?}", &lows[10..=bottom]);
    assert!(lows[bottom..].windows(2).all(|w| w[1] >= w[0] - 1e-6), "the arm does not come straight up: {:?}", &lows[bottom..]);
    assert!(lows.windows(2).all(|w| (w[1] - w[0]).abs() < 0.12), "the arm jumps: {lows:?}");
    assert!(lows[59].abs() < 1e-6, "the new thing is not held up by a second");
    assert!(shown[10..bottom].iter().all(|s| *s == Some(BLOCK_STONE_AXE)), "the new thing is in the fist before the old one is down");
    assert!(shown[bottom..].iter().all(|s| *s == Some(BLOCK_COBBLESTONE)), "the old thing comes back up");
    // At the bottom the fist is out of the frame.
    let fov = crate::engine::renderer::HAND_FOV_Y;
    assert!(on_screen(HELD_DOWN + body_reach_at(lows[bottom]), fov).y < -1.0, "at the bottom of a change of slot the fist is still in the frame");
}

fn body_reach_at(y: f32) -> Vec3 {
    EQUIP_DROP.fist * (y / EQUIP_DROP.fist.y)
}

/// **Every blow moves the arm one way between two keys**: from rest up to
/// the wind-up, down to the hit, off it to the rebound or through, and
/// home -- the fist always on its way from the key before to the next, never
/// past it and back, for an axe, a pick, a spade, a knife, a push and a
/// punch, into wood, stone and air. A hitch in the middle of a blow is the
/// thing that reads as "анимации сломаны".
#[test]
fn every_blow_moves_the_arm_one_way_between_its_keys() {
    use crate::logic::hand::Stroke;
    use primitive_shared::blocks::Work;
    for (name, swing) in [("chop", CHOP), ("overhead", OVERHEAD), ("scoop", SCOOP), ("slash", SLASH), ("push", PUSH), ("punch", PUNCH)] {
        for target in [Some(Work::Wood), Some(Work::Stone), None] {
            let stroke = Stroke { phase: 0.0, impact: 0.4, heft: 0.5, target };
            let keys = swing.keys(&stroke);
            for pair in keys.windows(2) {
                let (from, to) = (pair[0], pair[1]);
                let way = to.reach.fist - from.reach.fist;
                let mut last = -1e-3;
                for i in 0..=40 {
                    let phase = from.at + (to.at - from.at) * i as f32 / 40.0;
                    let at = stroke_at(swing, 1.0, &Stroke { phase, ..stroke });
                    if phase <= 0.0 || phase >= 1.0 {
                        continue;
                    }
                    let along = (at.fist - from.reach.fist).dot(way) / way.length_squared().max(1e-9);
                    assert!(along >= last - 1e-4 && along <= 1.0 + 1e-4, "{name} into {target:?}: at {phase} the fist is {along} of the way from {} to {}", from.at, to.at);
                    last = along;
                }
            }
            // The head arrives at the hit fastest: the last stretch before
            // the arrival covers more than the first stretch after the
            // wind-up.
            let at = |phase: f32| stroke_at(swing, 1.0, &Stroke { phase, ..stroke }).fist;
            let (wound, hit) = (keys[1].at, keys[2].at);
            let step = (hit - wound) * 0.1;
            assert!(at(hit - step).distance(at(hit - 1e-4)) > 2.0 * at(wound).distance(at(wound + step)), "{name}: the blow does not gather speed to the hit");
        }
    }
}

/// **"Старая рука хороша и правильная, а новая неправильна. Топор в ней
/// держится не так, как в обычной"**: the figure -- the one everybody else
/// sees, and the eye past forty degrees down -- holds an axe, a pick, a
/// knife and a spear as the screen's fist does: standing still, the same
/// turn and the same size (the haft up out of the fist, the head forward,
/// the edge away; `HAFT_UP`, `HEAD_WAY`, `EYE_ITEM_SCALE`) -- a haft tipped
/// forward as a whole by `FIGURE_HAFT_TIP`, its fist being at the hip and
/// not out in front of the eye -- and the fist closed on the model's own
/// grip. The figure carried a haft level ahead of
/// the fist with its head standing up off the far end -- the blade to the
/// sky, a quarter turn from the screen's axe -- and every haft stretched to
/// one length, a knife as long as an axe; its spear was stretched to nearly
/// two blocks and raised over the head.
#[test]
fn another_player_holds_a_tool_the_way_the_eye_s_own_fist_does() {
    use crate::logic::player_model::{eye_held_transform, hand_point, held_sprite_transform, Grip};
    use primitive_shared::types::{BLOCK_FLINT_KNIFE, BLOCK_FLINT_SPEAR, BLOCK_STONE_AXE, BLOCK_STONE_PICKAXE};
    // A yaw of nought looks along +x: the view model's right is +z.
    let level = Mat3::from_cols(Vec3::Z, Vec3::Y, Vec3::NEG_X);
    // Tipped forward: about the body's right, which at a yaw of nought is +z.
    let tip = Mat3::from_rotation_z(-crate::logic::player_model::FIGURE_HAFT_TIP);
    for (name, block, along, across, tipped) in [
        ("stone_axe", BLOCK_STONE_AXE, HAFT_UP, HEAD_WAY, tip),
        ("stone_pickaxe", BLOCK_STONE_PICKAXE, HAFT_UP, HEAD_WAY, tip),
        ("flint_knife", BLOCK_FLINT_KNIFE, HAFT_UP, HEAD_WAY, tip),
        ("flint_spear", BLOCK_FLINT_SPEAR, SPEAR_CARRIED, Vec3::Y, Mat3::IDENTITY),
    ] {
        let model = crate::logic::models::item(name).expect("a model built of parts").build(|_| Some(0), |_| true).expect("builds");
        let grip = Grip::of(block, true);
        let pose = Pose { posture: Posture::Standing, outfit: Outfit { holding: block, ..Outfit::BARE }, ..Pose::default() };
        let rig = crate::logic::player_pose::rig(&pose);
        let figure = held_sprite_transform(&pose, &rig, Vec3::ZERO, Vec3::ZERO, grip, &model);
        let eye = eye_held_transform(&model, grip, Vec3::ZERO, tipped * (level * along), tipped * (level * across));
        let (f, e) = (Mat3::from_mat4(figure), Mat3::from_mat4(eye));
        for axis in [Vec3::X, Vec3::Y, Vec3::Z] {
            let (by_figure, by_eye) = (f * axis, e * axis);
            let off = by_figure.angle_between(by_eye);
            assert!(off < 0.15, "{name}: the figure holds it {:.0} degrees off the screen's fist ({by_figure} against {by_eye})", off.to_degrees());
            let size = by_figure.length() / by_eye.length();
            assert!((size - 1.0).abs() < 0.02, "{name}: the figure's is {size} times the size of the screen's");
        }
        let gripped = figure.transform_point3(Vec3::from(model.grip.expect("a grip")));
        let fist = hand_point(&pose, Vec3::ZERO);
        assert!(gripped.distance(fist) < 0.01, "{name}: the figure's fist is {} from the grip", gripped.distance(fist));
    }
}

/// **"Проблема с опущенной рукой есть"**: the look brought down from level
/// to sixty degrees a degree a frame, a block in the fist -- on every frame
/// it is drawn once, by the screen's fist or the figure's and never both
/// nor neither, and it never moves further in a frame than the look's own
/// degree and the hand-over carry it. It was the mod's dynamic hands: the
/// screen's arm sunk out of the frame from fifteen degrees to thirty-five
/// and the figure's came in at thirty swung back -- two of the thing for
/// five degrees, and then a jump of most of a block from the bottom of the
/// frame into the figure's fist (`HANDOFF`).
#[test]
fn as_the_look_comes_down_what_is_held_passes_from_the_screen_s_fist_to_the_figure_s_without_a_jump() {
    use primitive_shared::types::BLOCK_COBBLESTONE;
    let own = PlayerState { outfit: Outfit { holding: BLOCK_COBBLESTONE, ..Outfit::BARE }, ..me(Posture::Standing, Outfit::BARE) };
    let fov = 95f32.to_radians();
    let layers = crate::engine::texture::FaceLayers::empty_for_test();
    let mut body = OwnBody::new();
    let mut last: Option<Vec<Vec3>> = None;
    let mut worst = (0.0f32, 0);
    for frame in 0..=90usize {
        let degrees = frame.saturating_sub(30) as f32;
        let pitch = -degrees.to_radians();
        body.step(FRAME, &Moment { feet: FEET, look_yaw: 0.0, pitch, on_ground: true, own: Some(&own), horse_yaw: None, oars_yaw: None, free_look: None, fov_y: fov });
        let eye = eye_over(Posture::Standing, FEET, 0.0).as_vec3();
        let look = Vec3::new(pitch.cos(), pitch.sin(), 0.0);
        let mut hands = FirstPersonHands::default();
        if body.screen_hands() {
            body.build_hands_holding(
                Vec3::ZERO,
                &LightMap::new(),
                Mat4::look_to_rh(eye, look, Vec3::Y).inverse(),
                fov,
                crate::logic::hand::BodyMotion::default(),
                Some(BLOCK_COBBLESTONE),
                EyeHold::Block,
                &layers,
                None,
                &mut hands,
            );
        }
        let (mut figure, mut figure_indices, mut items, mut item_indices) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        body.build_held_into(Vec3::ZERO, &layers, &LightMap::new(), None, &mut figure, &mut figure_indices, &mut items, &mut item_indices);
        let screen: Vec<Vec3> = hands.held.0.iter().map(|v| Vec3::from(v.position)).collect();
        let figure: Vec<Vec3> = figure.iter().map(|v| Vec3::from(v.position)).collect();
        assert!(
            screen.is_empty() != figure.is_empty(),
            "at {degrees} degrees down the block is drawn {} times",
            usize::from(!screen.is_empty()) + usize::from(!figure.is_empty())
        );
        let now = if screen.is_empty() { figure } else { screen };
        if let Some(last) = &last {
            assert_eq!(last.len(), now.len(), "at {degrees} degrees the block is another shape");
            let moved = last.iter().zip(&now).map(|(a, b)| a.distance(*b)).fold(0.0f32, f32::max);
            if moved > worst.0 {
                worst = (moved, frame.saturating_sub(30));
            }
        }
        last = Some(now);
    }
    assert!(worst.0 < 0.08, "at {} degrees down the block jumped {} blocks in a frame", worst.1, worst.0);
}

/// **The screen's right arm comes from behind the eye**, as it did before
/// the mod ("рука сейчас идёт снизу под наклоном, это странно"; "старая
/// рука хороша и правильная"): from where its fist rests, the shoulder it
/// is stood from is further back than it is down, so the arm is seen along
/// the look, end on, a fist in the bottom right corner -- not a forearm
/// standing up out of the bottom edge.
#[test]
fn the_screen_s_right_arm_comes_from_behind_the_eye_and_not_up_out_of_the_bottom_edge() {
    let from = RIGHT_ARM_FROM.normalize();
    assert!(from.z > -from.y, "the arm comes {:.0} degrees up out of the bottom of the frame", (-from.y).atan2(from.z).to_degrees());
    let fov = crate::engine::renderer::HAND_FOV_Y;
    let fist = on_screen(HELD_DOWN, fov);
    assert!(fist.x > 0.3 && fist.y < -0.7, "the resting fist is at {fist}, not in the bottom right corner");
}

// ---- the thing held, counted on the screen ----

/// One frame of `held_on_screen`: how many of the two fists draw the thing
/// with a corner in the frame, and the middle of the one drawn, on the
/// screen (-1..1 each way).
struct HeldOnScreen {
    seen: usize,
    middle: Option<Vec2>,
}

/// The thing held, frame by frame, as the frame draws it -- the screen's
/// fist when its arms are drawn (`screen_hands`), the figure's always
/// (`build_held_into`) -- for a body going `speed` blocks a second along
/// the look, the look `down(frame)` degrees under the level through a field
/// `fov_degrees` high.
fn held_on_screen(held: primitive_shared::types::BlockId, hold: EyeHold, speed: f64, fov_degrees: f32, frames: usize, down: impl Fn(usize) -> f32) -> Vec<HeldOnScreen> {
    let own = PlayerState { outfit: Outfit { holding: held, ..Outfit::BARE }, ..me(Posture::Standing, Outfit::BARE) };
    let fov = fov_degrees.to_radians();
    let layers = crate::engine::texture::FaceLayers::empty_for_test();
    let mut body = OwnBody::new();
    let mut out = Vec::new();
    for frame in 0..frames {
        let pitch = -down(frame).to_radians();
        let mut feet = FEET;
        feet.x += frame as f64 * f64::from(FRAME) * speed;
        body.step(FRAME, &Moment { feet, look_yaw: 0.0, pitch, on_ground: true, own: Some(&own), horse_yaw: None, oars_yaw: None, free_look: None, fov_y: fov });
        body.step_hands_holding(FRAME, Some(held), hold, None);
        let eye = eye_over(Posture::Standing, feet, 0.0).as_vec3();
        let look = Vec3::new(pitch.cos(), pitch.sin(), 0.0);
        let mut hands = FirstPersonHands::default();
        if body.screen_hands() {
            body.build_hands_holding(
                Vec3::ZERO,
                &LightMap::new(),
                Mat4::look_to_rh(eye, look, Vec3::Y).inverse(),
                fov,
                crate::logic::hand::BodyMotion::default(),
                Some(held),
                hold,
                &layers,
                None,
                &mut hands,
            );
        }
        let (mut figure, mut figure_indices, mut items, mut item_indices) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        body.build_held_into(Vec3::ZERO, &layers, &LightMap::new(), None, &mut figure, &mut figure_indices, &mut items, &mut item_indices);
        let mut seen = 0;
        let mut middle = None;
        for corners in [hands.held.0.iter().map(|v| Vec3::from(v.position)).collect::<Vec<_>>(), figure.iter().map(|v| Vec3::from(v.position)).collect()] {
            if corners.is_empty() {
                continue;
            }
            let view: Vec<Vec3> = corners.iter().map(|&p| in_view(p, eye, pitch)).collect();
            if view.iter().any(|&p| p.z < -NEAR && {
                let s = on_screen(p, fov);
                s.x.abs() <= 1.0 && s.y.abs() <= 1.0
            }) {
                seen += 1;
            }
            let centre = view.iter().copied().sum::<Vec3>() / view.len() as f32;
            middle = Some(on_screen(centre, fov));
        }
        out.push(HeldOnScreen { seen, middle });
    }
    out
}

/// A sprint, in blocks a second.
fn sprint() -> f64 {
    f64::from(crate::logic::physics::DEFAULT_MOVE_SPEED * crate::logic::physics::SPRINT_MULTIPLIER)
}

/// **"Можно найти угол, при котором предмет в руках исчезает"**: at every
/// look from level to 89 degrees down, standing, walking and sprinting, at
/// fields of 70, 95 and 120, the thing held is drawn exactly once -- by
/// the screen's fist or the figure's -- and with some of it in the frame.
/// A sprint 45 and 60 degrees down left it out of the frame for two
/// frames in three: the figure's fist swung back behind the eye at the
/// height of the eye (`CARRY_FORWARD_MOST`).
#[test]
fn at_every_look_and_gait_the_thing_held_is_drawn_once_and_in_the_frame() {
    use primitive_shared::types::BLOCK_STONE_AXE;
    const AT_EACH: usize = 24;
    for (gait, speed) in [("standing", 0.0), ("walking", f64::from(crate::logic::physics::DEFAULT_MOVE_SPEED)), ("sprinting", sprint())] {
        for fov in [70.0, 95.0, 120.0] {
            let frames = held_on_screen(BLOCK_STONE_AXE, EyeHold::Haft(0.8), speed, fov, 30 + 90 * AT_EACH, |f| (f.saturating_sub(30) / AT_EACH) as f32);
            let wrong: Vec<String> =
                frames.iter().enumerate().skip(30).filter(|(_, f)| f.seen != 1).map(|(i, f)| format!("{}:{}", (i - 30) / AT_EACH, f.seen)).collect();
            assert!(wrong.is_empty(), "{gait} at {fov}: degrees down and times the axe is in the frame: {}", wrong.join(" "));
        }
    }
}

/// **"Предмет дёргается и пропадает"**: sprinting with the look 30, 45 and
/// 60 degrees down, the thing held moves on the screen no further in a
/// frame than a twelfth of the frame's height -- the stride's bob, and not
/// the figure's arm swinging the thing out of the frame and back, which was
/// a jump of the whole frame and more.
#[test]
fn sprinting_with_the_look_down_the_thing_held_does_not_jump_about_the_screen() {
    use primitive_shared::types::BLOCK_STONE_AXE;
    for degrees in [30.0, 45.0, 60.0] {
        let frames = held_on_screen(BLOCK_STONE_AXE, EyeHold::Haft(0.8), sprint(), 95.0, 120, |_| degrees);
        let mut worst = (0.0f32, 0);
        for (i, pair) in frames[60..].windows(2).enumerate() {
            let (Some(a), Some(b)) = (pair[0].middle, pair[1].middle) else {
                panic!("at {degrees} degrees nothing is held at frame {}", i + 60);
            };
            if a.distance(b) > worst.0 {
                worst = (a.distance(b), i + 61);
            }
        }
        assert!(worst.0 < 1.0 / 6.0, "at {degrees} degrees down the axe moved {:.2} of the frame's half-height in frame {}", worst.0, worst.1);
    }
}

/// **"Опускание предмета слишком резкое"**: the look nodded from level to
/// sixty degrees down in three tenths of a second, as a flick of the mouse
/// does -- the thing held goes down after it, drawn once on every frame,
/// and no further in a frame than a twelfth of the frame's height. It was
/// carried by the mouse's own look from fifteen degrees to forty: the whole
/// way in seven frames, more than a quarter of the frame in one of them.
#[test]
fn a_quick_nod_brings_the_thing_held_down_after_it_and_does_not_throw_it() {
    use primitive_shared::types::{BLOCK_COBBLESTONE, BLOCK_STONE_AXE};
    for (name, held, hold) in [("axe", BLOCK_STONE_AXE, EyeHold::Haft(0.8)), ("block", BLOCK_COBBLESTONE, EyeHold::Block)] {
        for fov in [70.0, 95.0, 120.0] {
            let frames = held_on_screen(held, hold, 0.0, fov, 90, |f| (f.saturating_sub(10) as f32 * 60.0 / 18.0).min(60.0));
            let mut worst = (0.0f32, 0);
            for (i, pair) in frames.windows(2).enumerate() {
                assert_eq!(pair[1].seen, 1, "{name} at {fov}: at frame {} of the nod the thing is in the frame {} times", i + 1, pair[1].seen);
                let (Some(a), Some(b)) = (pair[0].middle, pair[1].middle) else { unreachable!() };
                if a.distance(b) > worst.0 {
                    worst = (a.distance(b), i + 1);
                }
            }
            assert!(worst.0 < 1.0 / 6.0, "{name} at {fov}: the nod threw the thing {:.2} of the frame's half-height in frame {}", worst.0, worst.1);
        }
    }
}

/// One frame of `slow_look_down`: whether the screen's arms drew, where the
/// middle of the thing held is on the screen, and which way one edge of it
/// points in the eye's view space.
struct Tilted {
    down: f32,
    screen: bool,
    middle: Vec2,
    edge: Vec3,
}

/// **The look brought down steadily from level to eighty degrees**, at
/// `rate` degrees a second, with frames `dt(frame)` long -- a sixtieth, or
/// the uneven tenth and twentieth of a debug build -- holding a block, built
/// as the frame builds it: the screen's fist while its arms are drawn, the
/// figure's always.
fn slow_look_down(rate: f32, fov_degrees: f32, dt: impl Fn(usize) -> f32) -> Vec<Tilted> {
    use primitive_shared::types::BLOCK_COBBLESTONE;
    let own = PlayerState { outfit: Outfit { holding: BLOCK_COBBLESTONE, ..Outfit::BARE }, ..me(Posture::Standing, Outfit::BARE) };
    let fov = fov_degrees.to_radians();
    let layers = crate::engine::texture::FaceLayers::empty_for_test();
    let eye = eye_over(Posture::Standing, FEET, 0.0).as_vec3();
    let mut body = OwnBody::new();
    let (mut t, mut frame) = (0.0f32, 0usize);
    let mut out = Vec::new();
    while t < 0.3 + 80.0 / rate + 0.3 {
        let step = dt(frame);
        t += step;
        frame += 1;
        let down = ((t - 0.3).max(0.0) * rate).min(80.0);
        let pitch = -down.to_radians();
        body.step(step, &Moment { feet: FEET, look_yaw: 0.0, pitch, on_ground: true, own: Some(&own), horse_yaw: None, oars_yaw: None, free_look: None, fov_y: fov });
        body.step_hands_holding(step, Some(BLOCK_COBBLESTONE), EyeHold::Block, None);
        let look = Vec3::new(pitch.cos(), pitch.sin(), 0.0);
        let mut hands = FirstPersonHands::default();
        let screen = body.screen_hands();
        if screen {
            body.build_hands_holding(
                Vec3::ZERO,
                &LightMap::new(),
                Mat4::look_to_rh(eye, look, Vec3::Y).inverse(),
                fov,
                crate::logic::hand::BodyMotion::default(),
                Some(BLOCK_COBBLESTONE),
                EyeHold::Block,
                &layers,
                None,
                &mut hands,
            );
        }
        let (mut figure, mut figure_indices, mut items, mut item_indices) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        body.build_held_into(Vec3::ZERO, &layers, &LightMap::new(), None, &mut figure, &mut figure_indices, &mut items, &mut item_indices);
        let drawn: Vec<Vec3> = if screen { hands.held.0.iter() } else { figure.iter() }.map(|v| in_view(Vec3::from(v.position), eye, pitch)).collect();
        assert_eq!(drawn.len(), 24, "at {down} degrees the block is drawn by {} fists", usize::from(!hands.held.0.is_empty()) + usize::from(!figure.is_empty()));
        let centre = drawn.iter().copied().sum::<Vec3>() / drawn.len() as f32;
        out.push(Tilted { down, screen, middle: on_screen(centre, fov), edge: (drawn[1] - drawn[0]).normalize() });
    }
    out
}

/// **"При взгляде вниз рука трясётся и мерцает"**: a look brought down
/// slowly from level to eighty degrees, at sixty frames a second and at a
/// debug build's uneven ten to twenty-five, at fields of seventy, ninety-five
/// and a hundred and twenty. The arms pass from the screen's to the figure's
/// **once**, and are never taken back while the look goes on down; the thing
/// held moves down the frame and turns one way, a little on every frame,
/// with no frame throwing it.
///
/// It went to the figure's fist and back on every other frame for three
/// degrees of the look -- sixty to sixty-three for a pebble, forty-seven to
/// fifty for a stick: the figure's hold on what it held was meant to have a
/// little slack under the floor once it had it (`FLOOR_SLACK`), and had it
/// over the floor instead, so the frame after it took the thing it was below
/// its own bar, the screen's arm took it back, and the frame after that the
/// figure's passed the plain bar again. Two arms of two shapes in turn,
/// thirty times a second -- and at a debug build's twelve, a slower shake.
///
/// And it turns **no more than two and a half degrees for a degree of the
/// look** ("камень в руке крутится как попало"): a block turned five and a
/// half on the way to a figure's fist that held it a third of a right angle
/// round from the eye's hold, and three and a half once both held it alike,
/// because it was turned to the figure's fist as the arms came forward from
/// behind (`player_model::in_the_fist`, `OwnBody::unswung`).
#[test]
fn a_slow_look_down_hands_the_arms_over_once_and_moves_what_is_held_one_way() {
    let uneven = [0.055, 0.09, 0.048, 0.1, 0.062, 0.04, 0.085, 0.07];
    for (pace, rate) in [("sixty a second", 20.0), ("a debug build's", 20.0), ("sixty a second, slower", 8.0)] {
        for fov in [70.0, 95.0, 120.0] {
            let frames = if pace.starts_with("sixty") { slow_look_down(rate, fov, |_| FRAME) } else { slow_look_down(rate, fov, |f| uneven[f % uneven.len()]) };
            let handovers: Vec<f32> = frames.windows(2).filter(|w| w[0].screen != w[1].screen).map(|w| w[1].down).collect();
            assert!(handovers.len() <= 1, "{pace} at {fov}: the arms changed hands {} times, at {handovers:?} degrees down", handovers.len());
            assert!(frames.windows(2).all(|w| w[0].screen || !w[1].screen), "{pace} at {fov}: the screen's arm took the thing back from the figure");
            // Down the frame and back up it once the figure holds it, and
            // a frame's move no more than the look's own degree carries it.
            let mut turned = 0;
            let mut worst = (0.0f32, 0.0f32);
            for w in frames.windows(3) {
                let (a, b, c) = (w[0].middle.y, w[1].middle.y, w[2].middle.y);
                if (b - a) * (c - b) < -1e-6 && (b - a).abs() > 2e-3 && (c - b).abs() > 2e-3 {
                    turned += 1;
                }
                let moved = w[1].middle.distance(w[2].middle);
                let spun = w[1].edge.angle_between(w[2].edge).to_degrees();
                let look = (w[2].down - w[1].down).max(0.3);
                if moved / look > worst.0 {
                    worst.0 = moved / look;
                }
                if spun / look > worst.1 {
                    worst.1 = spun / look;
                }
            }
            assert!(turned <= 2, "{pace} at {fov}: the thing held went up and down the frame {turned} times");
            assert!(worst.0 < 0.1, "{pace} at {fov}: the thing held moved {:.3} of the frame's half-height for a degree of the look", worst.0);
            assert!(worst.1 < 2.5, "{pace} at {fov}: the thing held turned {:.1} degrees for a degree of the look", worst.1);
        }
    }
}

/// How high up the frame the eye's own trunk -- the chest, the hips and the
/// legs, with what is worn on them and the pack (`OwnBody::trunk`) --
/// reaches through a look `look_yaw`, `pitch` and a field `fov` high: 0 the
/// bottom edge, 1 the top; nothing when none of it is in the frame. Over the
/// drawn triangles, each clipped at the near plane and cut to the frame.
fn trunk_top(body: &OwnBody, look_yaw: f32, pitch: f32, fov: f32) -> Option<f32> {
    let (corners, indices) = body.trunk(Vec3::ZERO);
    let eye = eye_over(Posture::Standing, FEET, 0.0).as_vec3();
    let look = Vec3::new(look_yaw.cos() * pitch.cos(), pitch.sin(), look_yaw.sin() * pitch.cos());
    let view = Mat4::look_to_rh(eye, look, Vec3::Y);
    let lerp3 = |a: Vec3, b: Vec3, t: f32| a.lerp(b, t);
    let mut top: Option<f32> = None;
    for tri in indices.chunks(3) {
        let tri: Vec<Vec3> = tri.iter().map(|&i| view.transform_point3(corners[i as usize])).collect();
        let seen: Vec<Vec2> = clip_by(&tri, |p| -p.z - NEAR, lerp3).into_iter().map(|p| on_screen(p, fov)).collect();
        if seen.len() < 3 {
            continue;
        }
        if let Some(high) = in_the_frame(&seen).iter().map(|p| (p.y + 1.0) * 0.5).reduce(f32::max) {
            top = Some(top.map_or(high, |t| t.max(high)));
        }
    }
    top
}

/// **A blow moves the arms, and never the body under the eye** ("когда
/// ломаешь, игрок отклоняется назад, будто жопу подставляет"). At every look
/// from thirty degrees up to straight down, through the three fields the
/// slider is checked at, empty handed and with a pick and an axe, dressed
/// and carrying a pack, the digging rhythm and blows struck one after
/// another: on every frame of them the chest, the hips and the legs are
/// where they stood the moment before the first blow, corner for corner, and
/// so no higher in the frame than they were -- nothing of them comes into a
/// look that did not see them standing.
///
/// It went red three ways: every stroke leaned the trunk forward and back,
/// and the figure, stood back by the top of its own chest, slid its legs a
/// tenth of a block back and forth under a look down with it; a dig at the
/// feet crouched it and took it a third of a block back, the hips under the
/// eye; and a blow's twist swung the chest's corners round. See
/// `still_under_the_blow`.
#[test]
fn a_blow_moves_the_arms_and_never_the_body_under_the_eye() {
    use primitive_shared::protocol::Action;
    use primitive_shared::types::{BLOCK_AIR, BLOCK_LEATHER_TUNIC, BLOCK_RUCKSACK, BLOCK_STONE_AXE, BLOCK_STONE_PICKAXE, BLOCK_WOOL_LEGGINGS};
    let mut wrong = Vec::new();
    for fov_degrees in [70.0f32, 95.0, 120.0] {
        let fov = fov_degrees.to_radians();
        for down in [-30.0f32, 0.0, 30.0, 45.0, 60.0, 75.0, 89.0] {
            let pitch = -down.to_radians();
            for held in [BLOCK_AIR, BLOCK_STONE_PICKAXE, BLOCK_STONE_AXE] {
                for striking in [false, true] {
                    let mut outfit = Outfit { holding: held, ..Outfit::BARE };
                    outfit.worn[Slot::Chest.index()] = BLOCK_LEATHER_TUNIC;
                    outfit.worn[Slot::Legs.index()] = BLOCK_WOOL_LEGGINGS;
                    outfit.worn[Slot::Back.index()] = BLOCK_RUCKSACK;
                    let mut own = me(Posture::Standing, outfit);
                    let mut body = OwnBody::new();
                    let step = |body: &mut OwnBody, own: &PlayerState| {
                        body.step(FRAME, &Moment { feet: FEET, look_yaw: 0.0, pitch, on_ground: true, own: Some(own), horse_yaw: None, oars_yaw: None, free_look: None, fov_y: fov });
                    };
                    for _ in 0..60 {
                        step(&mut body, &own);
                    }
                    let (before, _) = body.trunk(Vec3::ZERO);
                    let top_before = trunk_top(&body, 0.0, pitch, fov);
                    // To work: the rhythm at a block, or a blow struck every
                    // half second -- each begun as the server's line says it.
                    own.gesture.digging = !striking;
                    let mut moved = 0.0f32;
                    let mut highest = top_before;
                    for frame in 0..150 {
                        if striking && frame % 30 == 0 {
                            own.gesture.last = Action::Strike;
                            own.gesture.count = own.gesture.count.wrapping_add(1);
                        }
                        step(&mut body, &own);
                        let (now, _) = body.trunk(Vec3::ZERO);
                        assert_eq!(now.len(), before.len());
                        moved = before.iter().zip(&now).map(|(a, b)| a.distance(*b)).fold(moved, f32::max);
                        highest = match (highest, trunk_top(&body, 0.0, pitch, fov)) {
                            (a, None) => a,
                            (None, b) => b,
                            (Some(a), Some(b)) => Some(a.max(b)),
                        };
                    }
                    let higher = match (top_before, highest) {
                        (_, None) => false,
                        (None, Some(_)) => true,
                        (Some(a), Some(b)) => b > a + 1e-3,
                    };
                    if moved > 1e-3 || higher {
                        let work = if striking { "blows" } else { "digging" };
                        wrong.push(format!("{work} with {held}, {down} degrees down at {fov_degrees}: the body moved {moved:.3}, its top in the frame {top_before:?} -> {highest:?}"));
                    }
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{} of 126 moved the body under the eye:\n{}", wrong.len(), wrong.join("\n"));
}

// ---- with the back to something ----

/// Where the wall behind a body at `FEET` facing +X stands, from the feet:
/// the collider's back a hundredth off its face.
const WALL_AT: f32 = -primitive_shared::geometry::PLAYER_HALF_WIDTH - 0.01;

/// The frame's grid the body is filled into (`body_cover`): sixteen by nine.
const GRID: (usize, usize) = (192, 108);

/// **What share of the frame the body `build_into` draws covers**, through
/// a look `look_yaw`, `pitch` from `eye` and a field `fov` high: every drawn
/// triangle clipped at the near plane, laid on the screen and filled into a
/// grid of cells -- the union of the boxes, not the biggest of them.
fn body_cover(body: &OwnBody, eye: Vec3, look_yaw: f32, pitch: f32, fov: f32) -> f32 {
    let (mut vertices, mut indices) = (Vec::new(), Vec::new());
    body.build_into(Vec3::ZERO, &LightMap::new(), &mut vertices, &mut indices);
    body.build_arms_into(Vec3::ZERO, &LightMap::new(), &mut vertices, &mut indices);
    let look = Vec3::new(look_yaw.cos() * pitch.cos(), pitch.sin(), look_yaw.sin() * pitch.cos());
    let view = Mat4::look_to_rh(eye, look, Vec3::Y);
    let lerp3 = |a: Vec3, b: Vec3, t: f32| a.lerp(b, t);
    let mut filled = vec![false; GRID.0 * GRID.1];
    for tri in indices.chunks(3) {
        let tri: Vec<Vec3> = tri.iter().map(|&i| view.transform_point3(Vec3::from(vertices[i as usize].position))).collect();
        let seen: Vec<Vec2> = clip_by(&tri, |p| -p.z - NEAR, lerp3).into_iter().map(|p| on_screen(p, fov)).collect();
        let poly = in_the_frame(&seen);
        if poly.len() < 3 {
            continue;
        }
        let inside = |p: Vec2| {
            let signs: Vec<f32> = (0..poly.len()).map(|i| (poly[(i + 1) % poly.len()] - poly[i]).perp_dot(p - poly[i])).collect();
            signs.iter().all(|&s| s >= 0.0) || signs.iter().all(|&s| s <= 0.0)
        };
        for row in 0..GRID.1 {
            for col in 0..GRID.0 {
                let p = Vec2::new((col as f32 + 0.5) / GRID.0 as f32 * 2.0 - 1.0, (row as f32 + 0.5) / GRID.1 as f32 * 2.0 - 1.0);
                if !filled[row * GRID.0 + col] && inside(p) {
                    filled[row * GRID.0 + col] = true;
                }
            }
        }
    }
    filled.iter().filter(|&&f| f).count() as f32 / filled.len() as f32
}

/// The body's drawn triangles, sampled on a grid of each, that are inside the
/// wall at `WALL_AT` (above the floor the feet are on): how deep the deepest is.
fn deepest_in_the_wall(body: &OwnBody) -> f32 {
    let (mut vertices, mut indices) = (Vec::new(), Vec::new());
    body.build_into(Vec3::ZERO, &LightMap::new(), &mut vertices, &mut indices);
    let wall = FEET.x as f32 + WALL_AT;
    let mut deepest = 0.0f32;
    for tri in indices.chunks(3) {
        let [a, b, c] = [0, 1, 2].map(|k| Vec3::from(vertices[tri[k] as usize].position));
        for i in 0..=6 {
            for j in 0..=(6 - i) {
                let p = a + (b - a) * (i as f32 / 6.0) + (c - a) * (j as f32 / 6.0);
                if p.y > FEET.y as f32 + 0.01 {
                    deepest = deepest.max(wall - p.x);
                }
            }
        }
    }
    deepest
}

/// Asks of `body` what the frame asks after `step`, of a wall behind it at
/// `WALL_AT` from the feet: a box is in it when it reaches past its face by
/// more than a hair, anywhere above the floor.
fn against_the_wall(body: &mut OwnBody) {
    body.leave_out_the_buried(FRAME, |corners| corners.iter().any(|c| c.x < WALL_AT - 0.003) && corners.iter().any(|c| c.y > 0.02));
}

fn dressed_with(held: primitive_shared::types::BlockId) -> Outfit {
    use primitive_shared::types::{BLOCK_LEATHER_BOOTS, BLOCK_LEATHER_TUNIC, BLOCK_RUCKSACK, BLOCK_WOOL_LEGGINGS};
    let mut outfit = Outfit { holding: held, ..Outfit::BARE };
    outfit.worn[Slot::Chest.index()] = BLOCK_LEATHER_TUNIC;
    outfit.worn[Slot::Legs.index()] = BLOCK_WOOL_LEGGINGS;
    outfit.worn[Slot::Feet.index()] = BLOCK_LEATHER_BOOTS;
    outfit.worn[Slot::Back.index()] = BLOCK_RUCKSACK;
    outfit
}

/// **With the back to a wall the eye sees no more of its body than in a
/// field, and nothing of it inside the wall** -- "если стоять рядом со
/// стеной, то можно увидеть то, что на картинке": the shoulders across the
/// bottom of the frame. Dressed and carrying a pack, empty handed and with
/// a pick, through the three fields the slider is checked at, from a level
/// look to straight down: the share of the frame the drawn body covers, as
/// the union of its triangles, is no more than the same body's in the open,
/// and no point of a drawn triangle is past the wall's face.
///
/// Red on the rule before it (`stand_clear`, the body brought forward until
/// none of it was in the wall): 51% of a look straight down at seventy
/// degrees against 18% in a field, 21% of a look sixty degrees down at
/// ninety-five against 2%, 16% at forty-five degrees and a hundred and
/// twenty against nothing -- and the pack and the boots it did not bring
/// out 0.14 into the wall at every look.
#[test]
fn with_the_back_to_a_wall_the_body_is_in_the_frame_no_more_than_in_a_field_and_none_of_it_in_the_wall() {
    use primitive_shared::types::{BLOCK_AIR, BLOCK_STONE_PICKAXE};
    let eye = eye_over(Posture::Standing, FEET, 0.0).as_vec3();
    let mut wrong = Vec::new();
    let mut table = Vec::new();
    for fov_degrees in [70.0f32, 95.0, 120.0] {
        let fov = fov_degrees.to_radians();
        for down in [0.0f32, 45.0, 60.0, 75.0, 89.0] {
            let pitch = -down.to_radians();
            for held in [BLOCK_AIR, BLOCK_STONE_PICKAXE] {
                let own = me(Posture::Standing, dressed_with(held));
                let settle = |walled: bool| {
                    let mut body = OwnBody::new();
                    for _ in 0..90 {
                        body.step(FRAME, &Moment { feet: FEET, look_yaw: 0.0, pitch, on_ground: true, own: Some(&own), horse_yaw: None, oars_yaw: None, free_look: None, fov_y: fov });
                        if walled {
                            against_the_wall(&mut body);
                        }
                    }
                    body
                };
                let (field, walled) = (settle(false), settle(true));
                let (open, back) = (body_cover(&field, eye, 0.0, pitch, fov), body_cover(&walled, eye, 0.0, pitch, fov));
                let deep = deepest_in_the_wall(&walled);
                table.push(format!("{fov_degrees} {down} {held}: field {open:.4}, wall {back:.4}, in the wall {deep:.3}"));
                if back > open + 0.002 || deep > 0.005 {
                    wrong.push(format!("{down} degrees down at {fov_degrees} holding {held}: {:.1}% of the frame against {:.1}% in a field, {deep:.3} into the wall", back * 100.0, open * 100.0));
                }
            }
        }
    }
    println!("{}", table.join("\n"));
    assert!(wrong.is_empty(), "{} looks against a wall show more body than a field, or body inside the wall:\n{}", wrong.len(), wrong.join("\n"));
}

/// **A blow and a dig move the arms and never the body -- at a wall too**:
/// "иногда при ломании тело будто вперёд отодвигается". The digging rhythm
/// and blows struck one after another, with a pick and an axe, from a level
/// look to straight down, in the open and with the back to a wall: on every
/// frame of them the torso is where it stood before the first.
///
/// Red at the wall on the rule before it (`stand_clear`): it measured the
/// figure's stance with the blow's own rig, whose trunk leans and twists into
/// every stroke and swings the pack back, so the first stroke cut the room
/// behind by 0.13 of a block, the body was pulled in at once and let out at
/// two blocks a second -- forward under the eye on every blow, and only
/// where something behind or beside the player limited the room at all,
/// which is the "иногда". In the open it was already still
/// (`a_blow_moves_the_arms_and_never_the_body_under_the_eye`).
#[test]
fn a_blow_at_a_wall_moves_the_arms_and_never_the_body() {
    use primitive_shared::protocol::Action;
    use primitive_shared::types::{BLOCK_STONE_AXE, BLOCK_STONE_PICKAXE};
    let mut wrong = Vec::new();
    for walled in [false, true] {
        for down in [0.0f32, 45.0, 60.0, 75.0, 89.0] {
            let pitch = -down.to_radians();
            for held in [BLOCK_STONE_PICKAXE, BLOCK_STONE_AXE] {
                for striking in [false, true] {
                    let mut own = me(Posture::Standing, dressed_with(held));
                    let mut body = OwnBody::new();
                    let step = |body: &mut OwnBody, own: &PlayerState| {
                        body.step(FRAME, &Moment { feet: FEET, look_yaw: 0.0, pitch, on_ground: true, own: Some(own), horse_yaw: None, oars_yaw: None, free_look: None, fov_y: 95f32.to_radians() });
                        if walled {
                            against_the_wall(body);
                        }
                    };
                    for _ in 0..90 {
                        step(&mut body, &own);
                    }
                    let before = body.drawn_torso().expect("a body");
                    own.gesture.digging = !striking;
                    let mut moved = 0.0f32;
                    let mut when = 0;
                    for frame in 0..150 {
                        if striking && frame % 30 == 0 {
                            own.gesture.last = Action::Strike;
                            own.gesture.count = own.gesture.count.wrapping_add(1);
                        }
                        step(&mut body, &own);
                        let now = body.drawn_torso().expect("a body");
                        let m = before.iter().zip(&now).map(|(a, b)| a.distance(*b)).fold(0.0, f32::max);
                        if m > moved {
                            moved = m;
                            when = frame;
                        }
                    }
                    if moved > 1e-3 {
                        let work = if striking { "blows" } else { "digging" };
                        let place = if walled { "at a wall" } else { "in a field" };
                        wrong.push(format!("{work} {place} with {held}, {down} degrees down: the torso moved {moved:.3} (frame {when})"));
                    }
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{} moved the body:\n{}", wrong.len(), wrong.join("\n"));
}

/// **With the back to a wall the figure keeps its arms and what it holds**:
/// looking sixty degrees down, with a pick, in the open and backed to a
/// wall whose stone the figure's back and pack are in, the figure's own
/// arms are the ones drawn and its fist holds the pick, exactly where they
/// are in the open -- and they are drawn by `build_arms_into`, with the
/// screen's over the world, never by `build_into` with the trunk.
///
/// The rule before gave the arms back to the screen while the figure's
/// were in something, and the pick travelled up the frame to the screen's
/// fist and back as a stride swung a hand into the wall behind.
#[test]
fn with_the_back_to_a_wall_the_figure_keeps_its_arms_and_what_it_holds() {
    use primitive_shared::types::BLOCK_STONE_PICKAXE;
    let own = me(Posture::Standing, dressed_with(BLOCK_STONE_PICKAXE));
    let pitch = -60f32.to_radians();
    let layers = crate::engine::texture::FaceLayers::empty_for_test();
    let settle = |walled: bool| {
        let mut body = OwnBody::new();
        for _ in 0..90 {
            body.step(FRAME, &Moment { feet: FEET, look_yaw: 0.0, pitch, on_ground: true, own: Some(&own), horse_yaw: None, oars_yaw: None, free_look: None, fov_y: FOV });
            if walled {
                against_the_wall(&mut body);
            } else {
                body.leave_out_the_buried(FRAME, |_| false);
            }
        }
        body
    };
    let drawn = |body: &OwnBody| {
        let (mut arms, mut arm_indices) = (Vec::new(), Vec::new());
        body.build_arms_into(Vec3::ZERO, &LightMap::new(), &mut arms, &mut arm_indices);
        let (mut held, mut held_indices, mut items, mut item_indices) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        body.build_held_into(Vec3::ZERO, &layers, &LightMap::new(), None, &mut held, &mut held_indices, &mut items, &mut item_indices);
        let arms: Vec<Vec3> = arms.iter().map(|v| Vec3::from(v.position)).collect();
        let held: Vec<Vec3> = held.iter().map(|v| Vec3::from(v.position)).chain(items.iter().map(|v| Vec3::from(v.position))).collect();
        (arms, held)
    };
    let (open, walled) = (settle(false), settle(true));
    assert!(walled.left_out_for_test() != 0, "nothing of the figure is in the wall: the test stands it in none");
    for (place, body) in [("in the open", &open), ("at the wall", &walled)] {
        assert!(body.figure_arms() && !body.screen_hands(), "{place}: the figure's arms are not the ones drawn sixty degrees down");
        // The trunk alone in the world's mesh: as many vertices as the
        // figure drawn with no arms.
        let (mut trunk, mut trunk_indices) = (Vec::new(), Vec::new());
        body.build_into(Vec3::ZERO, &LightMap::new(), &mut trunk, &mut trunk_indices);
        let (pose, rig, feet) = (body.pose().expect("a body"), body.drawn_rig(), body.drawn_feet().expect("a body").as_vec3());
        let (mut bare, mut bare_indices) = (Vec::new(), Vec::new());
        crate::logic::player_model::append_first_person(pose, &rig, feet, false, body.left_out_for_test(), &mut bare, &mut bare_indices);
        assert_eq!(trunk.len(), bare.len(), "{place}: `build_into` draws an arm into the world");
    }
    let ((open_arms, open_held), (wall_arms, wall_held)) = (drawn(&open), drawn(&walled));
    assert!(!open_held.is_empty(), "the figure's fist holds nothing to measure");
    assert_eq!(open_arms.len(), wall_arms.len(), "the wall took an arm away");
    assert_eq!(open_held.len(), wall_held.len(), "the wall took the pick away");
    let moved = open_arms.iter().zip(&wall_arms).chain(open_held.iter().zip(&wall_held)).map(|(a, b)| a.distance(*b)).fold(0.0, f32::max);
    assert!(moved < 1e-5, "at the wall the arms or the pick moved {moved:.4}");
}

// ---- an axe swung at grass, into air and at a trunk ----

/// What the hand is swinging at on a frame, and whether the button is
/// digging it -- given whether a blow's head has come down yet.
type Aim = fn(bool) -> (Option<primitive_shared::blocks::Work>, bool);

/// One frame of `an_axe_at_work`: what the eye saw of the axe, and the blow.
type AxeFrame = (HeldSeen, Option<crate::logic::hand::Stroke>);

/// **An axe at work under the eye, a frame at a time, as the game runs it**:
/// the look `down` degrees under the level and swept round at `turn` radians
/// a second; the hand told what the crosshair is on and whether it is
/// digging (`aimed`) and stepped as `frame::hands` steps it, its blows fitted
/// to a bite of `pace` seconds; the player's own line saying they dig a tenth
/// of a second after the hand does and stop a tenth of a second after it
/// stops -- the server's echo of `ClientMessage::Digging`, which is what the
/// figure under the eye works by -- unless `figure_works` is false; and what
/// the eye sees of the axe each frame (`OwnBody::what_the_eye_sees_held`), at
/// the owner's field of ninety-five. The first second is the body settling
/// into the look, and is not returned.
fn an_axe_at_work(down: f32, turn: f32, frames: usize, aimed: Aim, pace: f32, figure_works: bool) -> Vec<AxeFrame> {
    a_tool_at_work(primitive_shared::types::BLOCK_WEDGED_AXE, Some(0.8), down, turn, frames, aimed, pace, figure_works, false)
}

/// `an_axe_at_work` with `held` in the hand -- and the echo saying it digs
/// from the start whatever the hand does, if `echo_always` -- held by a haft `haft` blocks
/// long or, with `None`, as a block or an empty fist (`what_the_eye_sees_held`);
/// the hand's blow handed to the figure after every step of the hand, as
/// the frame hands it (`OwnBody::follow_hand`).
#[allow(clippy::too_many_arguments)]
fn a_tool_at_work(held: primitive_shared::types::BlockId, haft: Option<f32>, down: f32, turn: f32, frames: usize, aimed: Aim, pace: f32, figure_works: bool, echo_always: bool) -> Vec<AxeFrame> {
    let fov = 95f32.to_radians();
    let settle = 60;
    let echo = 6;
    let pitch = -down.to_radians();
    let mut body = OwnBody::new();
    let mut hand = crate::logic::hand::Hand::new();
    let mut struck = false;
    let mut said: Vec<bool> = Vec::new();
    let mut out = Vec::new();
    for frame in 0..settle + frames {
        let working = frame >= settle;
        let (target, digging) = if working { aimed(struck) } else { (None, false) };
        said.push(digging);
        let mut own = me(Posture::Standing, Outfit { holding: held, ..Outfit::BARE });
        own.gesture.digging = echo_always || (figure_works && frame >= echo && said[frame - echo]);
        let look_yaw = if working { turn * (frame - settle) as f32 * FRAME } else { 0.0 };
        body.step(FRAME, &Moment { feet: FEET, look_yaw, pitch, on_ground: true, own: Some(&own), horse_yaw: None, oars_yaw: None, free_look: None, fov_y: fov });
        hand.aim(target);
        hand.set_dig_pace(digging.then_some(pace));
        hand.update(FRAME, digging, 0.0, true, Some(held));
        struck |= hand.struck_now();
        body.follow_hand(hand.body_motion(Some(held)).stroke);
        let eye = eye_over(Posture::Standing, FEET, 0.0).as_vec3();
        let look = Vec3::new(look_yaw.cos() * pitch.cos(), pitch.sin(), look_yaw.sin() * pitch.cos());
        let to_world = Mat4::look_to_rh(eye, look, Vec3::Y).inverse();
        let motion = hand.body_motion(Some(held));
        let seen = body.what_the_eye_sees_held(FRAME, Vec3::ZERO, to_world, fov, motion, held, haft);
        if working {
            out.push((seen, motion.stroke));
        }
    }
    out
}

/// The frames a run changed which fists hold the axe on -- the screen's
/// arm or the figure's.
fn hand_overs(run: &[AxeFrame]) -> Vec<usize> {
    run.windows(2).enumerate().filter(|(_, pair)| pair[0].0.screen != pair[1].0.screen).map(|(i, _)| i + 1).collect()
}

/// **"Топор при взмахе иногда резко отбрасывает влево. При ударе по дереву
/// такого нет"** -- at grass and into air, first person, on a PC. A blow at
/// the turf at the feet, at a tuft and on into air after it, is struck with
/// the look ten to sixty degrees down, where the screen's arm hands what it
/// holds to the figure's fist (`HANDOFF`) and the figure's fist takes it
/// where it shows (`figure_shows_it`); a trunk is chopped at a level look,
/// where neither happens. And the figure under the eye works too -- the
/// server's echo of the dig sets its own arm swinging (`Drive::working`), on
/// its own clock, a different blow of a different length.
///
/// That arm leaked into the eye's in two ways, and both were what the
/// owner saw. **Inside the hand-over** the screen's axe was carried towards
/// the figure's fist *as the figure's own blow had it that frame* -- at
/// thirty-five degrees down nine tenths of the way -- so every blow at the
/// turf was the eye's blow plus most of the figure's, out of step: the axe
/// came down on the turf and was then flung up to the left past the eye
/// and back, on one blow and not the next, by where the two clocks happened
/// to be. **Past it** which fist held the axe was decided by where the
/// figure's working fist had it: the figure's blow took it under the floor
/// and back, the axe jumped between the two fists in the middle of a blow,
/// and the left arm -- the figure's, drawn only while the figure holds --
/// blinked with it. A trunk at eye level hands nothing over, which is why a
/// tree never did it.
///
/// So: at a steady look the axe stays in one pair of fists for the whole of
/// the work, every blow at the turf draws the same path as the one before
/// it, and the blow that cuts a tuft and carries on into air is drawn
/// exactly as it is with the figure idle.
#[test]
fn an_axe_swung_at_grass_and_into_air_is_held_by_one_pair_of_fists_and_every_blow_draws_the_same_path() {
    use primitive_shared::blocks::Work;
    let turf: Aim = |_| (Some(Work::Any), true);
    let trunk: Aim = |_| (Some(Work::Wood), true);
    let tuft_then_air: Aim = |struck| if struck { (None, false) } else { (Some(Work::Plant), true) };
    let mut wrong = Vec::new();
    for (name, down, aimed, pace) in [("a trunk", 5.0, trunk, 1.0), ("the turf", 20.0, turf, 0.5), ("the turf", 30.0, turf, 0.5), ("the turf", 45.0, turf, 0.5), ("the turf", 60.0, turf, 0.5)] {
        let run = an_axe_at_work(down, 0.0, 240, aimed, pace, true);
        let overs = hand_overs(&run);
        if !overs.is_empty() {
            wrong.push(format!("{name} at {down} degrees down: the axe changed fists at frames {overs:?}"));
        }
        // The blows, by where each began: the first comes up from the arms
        // let down, and every other is held to it.
        let starts: Vec<usize> = (1..run.len())
            .filter(|&i| match (run[i - 1].1, run[i].1) {
                (Some(before), Some(now)) => now.phase < before.phase,
                (None, Some(_)) => true,
                _ => false,
            })
            .collect();
        let length = starts.windows(2).map(|w| w[1] - w[0]).min().unwrap_or(0);
        let (mut worst, mut at) = (0.0f32, (0, 0));
        for &start in starts.iter().skip(2) {
            for i in 0..length.min(run.len() - start) {
                if let (Some(first), Some(this)) = (run[starts[1] + i].0.middle, run[start + i].0.middle) {
                    let off = first.distance(this);
                    if off > worst {
                        (worst, at) = (off, (start, i));
                    }
                }
            }
        }
        if starts.len() < 3 || worst > 0.03 {
            wrong.push(format!(
                "{name} at {down} degrees down: of {} blows, the one from frame {} was {worst:.3} of the frame's half-height off the path of the one before, {} frames into it",
                starts.len(),
                at.0,
                at.1
            ));
        }
    }
    for down in [20.0, 45.0] {
        let worked = an_axe_at_work(down, 0.0, 90, tuft_then_air, 0.5, true);
        let idle = an_axe_at_work(down, 0.0, 90, tuft_then_air, 0.5, false);
        let overs = hand_overs(&worked);
        if !overs.is_empty() {
            wrong.push(format!("a tuft and on into air at {down} degrees down: the axe changed fists at frames {overs:?}"));
        }
        let worst = worked
            .iter()
            .zip(&idle)
            .enumerate()
            .filter_map(|(i, (w, s))| Some((w.0.middle?.distance(s.0.middle?), i)))
            .fold((0.0f32, 0), |a, b| if b.0 > a.0 { b } else { a });
        if worst.0 > 0.03 {
            wrong.push(format!(
                "a tuft and on into air at {down} degrees down: at frame {} the axe was {:.3} of the frame's half-height from where it is with the figure idle",
                worst.1, worst.0
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// **"Левая рука исчезает при повороте камеры с предметом в руке"**: a look
/// swept slowly round at thirty, forty-five and sixty degrees down, an axe
/// in hand, idle and at work, never moves the axe from one pair of fists to
/// the other -- the left arm is drawn only while the figure's are, so every
/// change was the left arm blinking out or in and the axe jumping between
/// two places. The figure's body comes round after the look a moment late
/// (`Animator`), and its fist with it, so whether the figure's fist showed
/// the axe was a question of how far behind the turn the body was.
#[test]
fn a_slow_turn_looking_down_never_moves_the_axe_from_one_pair_of_fists_to_the_other() {
    use primitive_shared::blocks::Work;
    let idle: Aim = |_| (None, false);
    let turf: Aim = |_| (Some(Work::Any), true);
    let mut wrong = Vec::new();
    for down in [30.0, 45.0, 60.0] {
        for (what, aimed) in [("idle", idle), ("at the turf", turf)] {
            for turn in [0.6f32, -0.6, 1.5] {
                let run = an_axe_at_work(down, turn, 240, aimed, 0.5, true);
                let overs = hand_overs(&run);
                if !overs.is_empty() {
                    wrong.push(format!("{what} at {down} degrees down, turning {turn} a second: the axe changed fists at frames {overs:?}"));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// How far off the path of the blow before it the worst frame of any later
/// blow of a run is, in half-heights of the frame, and how many blows there
/// were: the blows found by where each began, the first -- which comes up
/// from the arms let down -- left out, every other held to the second.
fn blows_off_each_other(run: &[AxeFrame]) -> (f32, usize) {
    let starts: Vec<usize> = (1..run.len())
        .filter(|&i| match (run[i - 1].1, run[i].1) {
            (Some(before), Some(now)) => now.phase < before.phase,
            (None, Some(_)) => true,
            _ => false,
        })
        .collect();
    let length = starts.windows(2).map(|w| w[1] - w[0]).min().unwrap_or(0);
    let mut worst = 0.0f32;
    for &start in starts.iter().skip(2) {
        for i in 0..length.min(run.len() - start) {
            if let (Some(first), Some(this)) = (run[starts[1] + i].0.middle, run[start + i].0.middle) {
                worst = worst.max(first.distance(this));
            }
        }
    }
    (worst, starts.len())
}

/// **The figure under the eye swings on the hand's clock and keeps what it
/// swings out of the eye** -- an axe, a pick, a hoe, a knife and a bare fist,
/// digging with the look twenty to eighty degrees down, the server echoing
/// the dig a round trip late.
///
/// Past forty degrees down the figure's own fist holds what is held, and
/// its blow is the one the eye sees. It was the blow everybody else sees,
/// on the clock the echo starts (`Gesture::digging`, `hand::dig_seconds`):
/// at the turf an axe chopped every second and a fifth while the hand's
/// blows, the knock and the turf giving came every half second, so no two
/// blows looked alike; and the haft went up over the shoulder the eye is in,
/// the axe head sweeping through the camera at the top of every wind-up --
/// five hundredths of a block from the eye, covering the whole frame.
///
/// So, at every look and with everything, while the figure's fist holds it:
/// what is swung -- or the fist, empty -- comes no nearer the eye than
/// `BLOW_CLEARS_THE_EYE`, nor covers more of the frame than
/// `BLOW_FILLS_AT_MOST`, unless it is that near and that big held still
/// with the figure crouched over the same work (the hold the hand-over
/// brings it to, which is not the blow's doing); and every blow draws the
/// path of the blow before it, which is a blow as long as the hand's. The
/// screen's own arm is a view model built for the frame, and is held to
/// the second of these only.
#[test]
fn the_figure_s_own_blow_is_the_hand_s_and_keeps_what_it_swings_out_of_the_eye() {
    use primitive_shared::blocks::Work;
    use primitive_shared::types::{BLOCK_AIR, BLOCK_FLINT_KNIFE, BLOCK_HOE, BLOCK_STONE_PICKAXE, BLOCK_WEDGED_AXE};
    let turf: Aim = |_| (Some(Work::Any), true);
    let stone: Aim = |_| (Some(Work::Stone), true);
    let ground: Aim = |_| (Some(Work::Ground), true);
    let plant: Aim = |_| (Some(Work::Plant), true);
    let idle: Aim = |_| (None, false);
    let tools = [
        ("an axe", BLOCK_WEDGED_AXE, Some(0.8), turf),
        ("a pick", BLOCK_STONE_PICKAXE, Some(0.8), stone),
        ("a hoe", BLOCK_HOE, Some(0.8), ground),
        ("a knife", BLOCK_FLINT_KNIFE, Some(0.4), plant),
        ("a bare fist", BLOCK_AIR, None, turf),
    ];
    let figure_held = |run: &[AxeFrame]| -> (f32, f32, usize) {
        let held: Vec<&HeldSeen> = run.iter().filter(|f| !f.0.screen).map(|f| &f.0).collect();
        (held.iter().map(|s| s.nearest).fold(f32::INFINITY, f32::min), held.iter().map(|s| s.cover).fold(0.0f32, f32::max), held.len())
    };
    let mut wrong = Vec::new();
    for (name, held, haft, aimed) in tools {
        for down in [20.0, 35.0, 50.0, 60.0, 80.0] {
            let run = a_tool_at_work(held, haft, down, 0.0, 240, aimed, 0.5, true, false);
            // The same look and the same crouch, the hand at rest.
            let still = a_tool_at_work(held, haft, down, 0.0, 240, idle, 0.5, true, true);
            let (nearest, cover, frames) = figure_held(&run);
            let (nearest_still, cover_still, _) = figure_held(&still);
            let (off, blows) = blows_off_each_other(&run);
            println!(
                "{name} at {down}: figure's fist {frames} of {} frames, nearest {nearest:.3} (still {nearest_still:.3}), cover {cover:.3} (still {cover_still:.3}), {blows} blows {off:.3} off each other",
                run.len()
            );
            if nearest < BLOW_CLEARS_THE_EYE.min(nearest_still) - 0.01 {
                wrong.push(format!("{name} at {down} degrees down came {nearest:.3} of a block from the eye, held still {nearest_still:.3}"));
            }
            if cover > BLOW_FILLS_AT_MOST.max(cover_still) + 0.01 {
                wrong.push(format!("{name} at {down} degrees down covered {cover:.3} of the frame, held still {cover_still:.3}"));
            }
            if blows < 3 || off > 0.03 {
                wrong.push(format!("{name} at {down} degrees down: of {blows} blows, one was {off:.3} of the frame's half-height off the path of the blow before"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// What `build_into` draws of the figure for a body holding `held`, stood a
/// second looking `down` degrees under the level and turned `turn` degrees
/// off the way it faces (less than a standing body follows) through the
/// owner's field of ninety-five: whether its left arm and its right are
/// among the corners drawn, and whether the screen's arms are drawn.
fn arms_past_the_hand_over(held: primitive_shared::types::BlockId, down: f32, turn: f32) -> (bool, bool, bool) {
    use crate::logic::player_model as model;
    let own = me(Posture::Standing, Outfit { holding: held, ..Outfit::BARE });
    let fov = 95f32.to_radians();
    let layers = crate::engine::texture::FaceLayers::empty_for_test();
    let mut body = OwnBody::new();
    for frame in 0..60 {
        let look_yaw = if frame < 20 { 0.0 } else { turn.to_radians() };
        body.step(FRAME, &Moment { feet: FEET, look_yaw, pitch: -down.to_radians(), on_ground: true, own: Some(&own), horse_yaw: None, oars_yaw: None, free_look: None, fov_y: fov });
        body.step_hands_holding(FRAME, Some(held), EyeHold::Block, None);
        let (mut figure, mut figure_indices, mut items, mut item_indices) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        body.build_held_into(Vec3::ZERO, &layers, &LightMap::new(), None, &mut figure, &mut figure_indices, &mut items, &mut item_indices);
    }
    let (mut vertices, mut indices) = (Vec::new(), Vec::new());
    body.build_into(Vec3::ZERO, &LightMap::new(), &mut vertices, &mut indices);
    body.build_arms_into(Vec3::ZERO, &LightMap::new(), &mut vertices, &mut indices);
    // The same figure drawn with both arms, with the left alone, and with
    // none, by the corners each draws.
    let (pose, rig, feet) = (body.pose().expect("a body"), body.drawn_rig(), body.drawn_feet().expect("a body").as_vec3());
    let count = |arms: bool, left_out: u32| {
        let (mut vertices, mut indices) = (Vec::new(), Vec::new());
        model::append_first_person(pose, &rig, feet, arms, left_out, &mut vertices, &mut indices);
        vertices.len()
    };
    let (both, left_alone) = (count(true, 0), count(true, 1 << model::ARM_RIGHT | 1 << model::FOREARM_RIGHT));
    assert!(both > left_alone && left_alone > count(false, 0), "the figure's arms draw nothing to tell them apart by");
    (vertices.len() == both || vertices.len() == left_alone, vertices.len() == both, body.screen_hands())
}

/// **"Левая рука пропадает при переключении предметов под каким-то
/// углом"**: past the hand-over, where the screen's fist keeps what is held
/// because the figure's would hold it under the frame (`figure_shows_it`),
/// the hand-back took both of the figure's arms away and the screen draws a
/// right one only -- the left shoulder, a third of the bottom of a look
/// fifty degrees down with the head turned a little left, went with a
/// change of slot to fibre or bread. The figure's left arm stays, beside
/// the screen's right (`left_beside_the_screen`), and its right is never
/// drawn with the screen's.
#[test]
fn past_the_hand_over_the_figure_s_left_arm_is_drawn_whichever_fist_holds_the_thing() {
    use primitive_shared::types::{BLOCK_BREAD, BLOCK_FIBER};
    let mut held_by_the_screen = 0;
    for held in [BLOCK_FIBER, BLOCK_BREAD] {
        for down in [45.0f32, 50.0, 55.0, 60.0, 65.0, 70.0] {
            for turn in [0.0f32, -40.0, 40.0] {
                let (left, right, screen) = arms_past_the_hand_over(held, down, turn);
                assert!(left, "holding {held} {down} degrees down, turned {turn}: the figure's left arm is not drawn (the screen's arms: {screen})");
                assert_eq!(right, !screen, "holding {held} {down} degrees down, turned {turn}: the figure's right arm drawn {right} with the screen's {screen}");
                held_by_the_screen += usize::from(screen);
            }
        }
    }
    assert!(held_by_the_screen > 0, "no look past the hand-over left the thing in the screen's fist, so nothing here was asked");
}

/// What is wrong with one frame of `looking_at_the_feet_and_back`, if
/// anything, `down` degrees under the level.
#[allow(clippy::too_many_arguments)]
fn feet_frame_faults(body: &OwnBody, eye: Vec3, pitch: f32, fov: f32, held: primitive_shared::types::BlockId, hold: EyeHold, down: f32) -> Vec<String> {
    use crate::logic::player_model as model;
    let mut faults = Vec::new();
    let look = Vec3::new(pitch.cos(), pitch.sin(), 0.0);
    // **A haft in the figure's fist never stands back up at the eye**: from
    // the fist it goes away from the eye, or across the line to it -- never
    // up it, which is an axe's head a third of the frame across in front of
    // the eye and a knife's blade up the middle of the frame.
    let haft = model::Grip::of(held, true) == model::Grip::Haft;
    if body.figure_arms() && haft && down >= 80.0 {
        if let (Some(pose), Some(feet)) = (body.pose(), body.drawn_feet()) {
            let rig = body.drawn_rig();
            let fist = model::fist_of(&model::Figure::new(pose, &rig, feet.as_vec3()), crate::logic::player_pose::Side::Right);
            let angle = crate::logic::player_pose::haft_angle(&rig);
            let facing = Vec3::new(pose.yaw.cos(), 0.0, pose.yaw.sin());
            let along = facing * angle.sin() - Vec3::Y * angle.cos();
            let toward = along.dot((eye - fist).normalize());
            if toward > 0.3 {
                faults.push(format!("{down:.1} down: the haft points back up at the eye ({toward:.2})"));
            }
        }
    }
    // **The screen's arm never hangs straight down from the eye**: built as
    // the frame builds it, its length -- the farthest two of its corners --
    // is never more than thirty degrees under the level, and nothing of it
    // or of what it holds is nearer the eye than a fifth of a block.
    if body.screen_hands() {
        let mut hands = FirstPersonHands::default();
        let layers = crate::engine::texture::FaceLayers::empty_for_test();
        let to_world = Mat4::look_to_rh(eye, look, Vec3::Y).inverse();
        let shown = (held != primitive_shared::types::BLOCK_AIR).then_some(held);
        body.build_hands_holding(Vec3::ZERO, &LightMap::new(), to_world, fov, crate::logic::hand::BodyMotion::default(), shown, hold, &layers, None, &mut hands);
        let corners: Vec<Vec3> = hands.arms.0.iter().map(|v| Vec3::from(v.position)).collect();
        // A box has four equally long diagonals. Their slopes differ;
        // averaging the forward diagonals measures the arm's actual axis
        // instead of selecting one by platform-specific rounding.
        let mut far = (0.0f32, Vec3::ZERO);
        for a in &corners {
            for b in &corners {
                let length = a.distance(*b);
                if length > far.0 + 1e-5 {
                    far = (length, Vec3::ZERO);
                }
                if (length - far.0).abs() <= 1e-5 {
                    // Looking straight down, the look can split a single
                    // end cap. Align the diagonals before orienting the axis.
                    let diagonal = *b - *a;
                    far.1 += if diagonal.dot(far.1) < 0.0 { -diagonal } else { diagonal };
                }
            }
        }
        // ...as the arm is held, not as it is drawn: the view model is
        // widened on the screen's two axes to stand for the hand's own
        // seventy-degree lens (`view_model_to_world`), which at a field of
        // ninety-five steepens every slope across the look by half again.
        let wide = widen(fov) + (1.0 - widen(fov)) * body.handed_over();
        let view = to_world.inverse();
        assert!(far.1.length_squared() > 0.0, "missing screen arm");
        if far.1.dot(look) < 0.0 {
            far.1 = -far.1;
        }
        let seen = view.transform_vector3(far.1.normalize());
        let held_as = to_world.transform_vector3(Vec3::new(seen.x / wide, seen.y / wide, seen.z)).normalize();
        let steep = (-held_as.y).asin().to_degrees();
        // Thirty degrees is a line drawn by hand, and the walking look at 44.5
        // down sits on it: Windows reads 30.0 and under, Linux's libm a
        // hair over (the release build of 2026-11-04 failed on that alone,
        // printing "30 degrees"). A pillar is far past it, so half a degree
        // of slack keeps the property and stops the platforms' last bits of
        // `asin` from deciding a release.
        if steep > 30.5 {
            faults.push(format!("{down:.1} down: the screen's arm points {steep:.0} degrees under the level"));
        }
        let fist_end = corners.iter().copied().max_by(|a, b| (*a - eye).dot(look).total_cmp(&(*b - eye).dot(look)));
        let held_points = hands.held.0.iter().map(|v| Vec3::from(v.position));
        let nearest = fist_end.into_iter().chain(held_points).map(|p| p.distance(eye)).fold(f32::MAX, f32::min);
        if nearest < 0.2 {
            faults.push(format!("{down:.1} down: the screen's fist or what it holds is {nearest:.2} from the eye"));
        }
    }
    faults
}

/// **"Предметы и анимации не адаптированы к взгляду на свои ноги"**: a slow
/// look from level to 89 degrees down and back up, at thirty degrees a
/// second and sixty frames, at fields of seventy and ninety-five; standing
/// and walking, in the open and with the back to a wall -- the figure's arms
/// in it, so the screen's hold what is held -- empty handed, with a knife,
/// an axe, a block and a flower. On every frame nothing is a pillar: the
/// figure's forearm holding a thing does not rise up the look, and the
/// screen's arm does not hang straight down from the eye.
///
/// Both did. The figure carried a thing with its forearm forward and the
/// haft cocked up, and from its eye, stood back behind the eye, that
/// forearm ran up the line of sight to the fist (`FEET_HOLD`); and the
/// screen's arm, turned with the look as a whole, pointed down into the
/// ground at a look straight down -- the owner's photograph against a block
/// (`VIEW_MODEL_LOOK`).
#[test]
fn looking_at_the_feet_and_back_no_arm_stands_up_the_frame() {
    use primitive_shared::types::{BLOCK_AIR, BLOCK_COBBLESTONE, BLOCK_FLINT_KNIFE, BLOCK_FLOWER, BLOCK_STONE_AXE};
    let things = [(BLOCK_AIR, EyeHold::Empty), (BLOCK_FLINT_KNIFE, EyeHold::Haft(0.5)), (BLOCK_STONE_AXE, EyeHold::Haft(0.8)), (BLOCK_COBBLESTONE, EyeHold::Block), (BLOCK_FLOWER, EyeHold::Block)];
    let mut downs: Vec<f32> = (0..=178).map(|f| f as f32 * 0.5).collect();
    downs.extend(std::iter::repeat_n(89.0, 20));
    downs.extend((0..=178).rev().map(|f| f as f32 * 0.5));
    let mut faults = Vec::new();
    for fov_degrees in [70.0f32, 95.0] {
        let fov = fov_degrees.to_radians();
        for (held, hold) in things {
            for walking in [false, true] {
                for walled in [false, true] {
                    let own = me(Posture::Standing, Outfit { holding: held, ..Outfit::BARE });
                    let mut body = OwnBody::new();
                    let mut feet = FEET;
                    for (frame, &down) in downs.iter().enumerate() {
                        if walking {
                            feet = FEET + DVec3::X * f64::from(crate::logic::player_pose::WALKING * frame as f32 * FRAME);
                        }
                        let pitch = -down.to_radians();
                        body.step(FRAME, &Moment { feet, look_yaw: 0.0, pitch, on_ground: true, own: Some(&own), horse_yaw: None, oars_yaw: None, free_look: None, fov_y: fov });
                        body.leave_out_the_buried(FRAME, |_| walled);
                        body.step_hands_holding(FRAME, (held != BLOCK_AIR).then_some(held), hold, None);
                        let eye = eye_over(Posture::Standing, feet, 0.0).as_vec3();
                        for fault in feet_frame_faults(&body, eye, pitch, fov, held, hold, down) {
                            faults.push(format!("{} at {fov_degrees}, {}, {}, frame {frame}: {fault}", primitive_shared::types::block_name(held), if walking { "walking" } else { "standing" }, if walled { "back to a wall" } else { "in the open" }));
                        }
                    }
                }
            }
        }
    }
    assert!(faults.is_empty(), "{} frames have a pillar in them:\n{}", faults.len(), faults.join("\n"));
}

/// **Seated and astride the screen's arms hold at every look**, and looking
/// down from the saddle or the stool they stay in front of the body: never
/// hanging straight down from the eye.
#[test]
fn seated_or_astride_looking_down_the_screen_s_arm_does_not_hang_from_the_eye() {
    use primitive_shared::types::BLOCK_STONE_AXE;
    let mut faults = Vec::new();
    for posture in [Posture::Sitting, Posture::Mounted] {
        for down in [60.0f32, 75.0, 89.0] {
            let own = me(posture, Outfit { holding: BLOCK_STONE_AXE, ..Outfit::BARE });
            let mut body = OwnBody::new();
            let pitch = -down.to_radians();
            for _ in 0..90 {
                body.step(FRAME, &Moment { feet: FEET, look_yaw: 0.0, pitch, on_ground: true, own: Some(&own), horse_yaw: (posture == Posture::Mounted).then_some(0.0), oars_yaw: None, free_look: None, fov_y: FOV });
                body.step_hands_holding(FRAME, Some(BLOCK_STONE_AXE), EyeHold::Haft(0.8), None);
            }
            let eye = eye_over(posture, FEET, 0.0).as_vec3();
            faults.extend(feet_frame_faults(&body, eye, pitch, FOV, BLOCK_STONE_AXE, EyeHold::Haft(0.8), down).into_iter().map(|f| format!("{posture:?}: {f}")));
        }
    }
    assert!(faults.is_empty(), "{}", faults.join("\n"));
}

// ---- Minecraft's hand: nothing moves for a wall ----

/// Everything of the body that the frame draws, as points from the world's
/// nought: the trunk (`build_into`), the figure's arms and what its fist
/// holds (`build_arms_into`, `build_held_into`), and the screen's arms and
/// what they hold (`build_hands_holding`) seen from `eye` along `pitch`
/// through a field `fov` high -- four lists, so a test can say which moved.
fn everything_drawn(body: &OwnBody, eye: Vec3, pitch: f32, fov: f32, held: primitive_shared::types::BlockId, hold: EyeHold) -> [Vec<Vec3>; 4] {
    let layers = crate::engine::texture::FaceLayers::empty_for_test();
    let light = LightMap::new();
    let points = |v: &[ActorVertex]| v.iter().map(|v| Vec3::from(v.position)).collect::<Vec<_>>();
    let (mut trunk, mut trunk_indices) = (Vec::new(), Vec::new());
    body.build_into(Vec3::ZERO, &light, &mut trunk, &mut trunk_indices);
    let (mut arms, mut arm_indices) = (Vec::new(), Vec::new());
    body.build_arms_into(Vec3::ZERO, &light, &mut arms, &mut arm_indices);
    let (mut fist, mut fist_indices, mut items, mut item_indices) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    body.build_held_into(Vec3::ZERO, &layers, &light, None, &mut fist, &mut fist_indices, &mut items, &mut item_indices);
    let figure: Vec<Vec3> = points(&arms).into_iter().chain(fist.iter().map(|v| Vec3::from(v.position))).chain(items.iter().map(|v| Vec3::from(v.position))).collect();
    let mut hands = FirstPersonHands::default();
    if body.screen_hands() {
        let look = Vec3::new(pitch.cos(), pitch.sin(), 0.0);
        let to_world = Mat4::look_to_rh(eye, look, Vec3::Y).inverse();
        let shown = (held != primitive_shared::types::BLOCK_AIR).then_some(held);
        body.build_hands_holding(Vec3::ZERO, &light, to_world, fov, crate::logic::hand::BodyMotion::default(), shown, hold, &layers, None, &mut hands);
    }
    let screen: Vec<Vec3> = points(&hands.arms.0).into_iter().chain(hands.held.0.iter().map(|v| Vec3::from(v.position))).chain(hands.items.0.iter().map(|v| Vec3::from(v.position))).collect();
    [points(&trunk), figure, screen, body.drawn_torso().map_or_else(Vec::new, |t| t.to_vec())]
}

/// How far apart two of `everything_drawn`'s lists are, by the point; or
/// infinity if they are not the same shape.
fn apart(a: &[Vec3], b: &[Vec3]) -> f32 {
    if a.len() != b.len() {
        return f32::INFINITY;
    }
    a.iter().zip(b).map(|(a, b)| a.distance(*b)).fold(0.0, f32::max)
}

/// **The figure is where it stands in a field, whatever is round it, and
/// so are the hands** -- "почему камера отходит от тела рядом со стеной?
/// Почему нельзя сделать как в Майнкрафте?" Facing a wall three tenths of a
/// block from the eye, beside one, with the back to one and under a roof
/// as low as the collider allows; looking from level to straight down and
/// up; empty handed, with an axe and with a torch; at seventy and ninety-
/// five: the torso, the figure's arms and what its fist holds, and the
/// screen's arms and what they hold are where they are in a field, to a
/// hundred-thousandth of a block. Only what of the trunk is in the stone
/// may be left out, and a wall in front, beside or overhead leaves nothing
/// out at all.
///
/// Red on the rule before (`keep_out_of_the_walls`): the figure stepped
/// forward off a wall behind and aside off one beside, its knees bent and
/// its pack pressed flat, and the screen's arms were drawn in to the chest
/// and down out of the frame from a wall in front.
#[test]
fn the_body_and_the_hands_stand_at_a_wall_as_in_a_field() {
    use primitive_shared::geometry::PLAYER_HALF_WIDTH;
    use primitive_shared::types::{BLOCK_AIR, BLOCK_STONE_AXE, BLOCK_TORCH};
    type Solid = fn(&[Vec3; 8]) -> bool;
    let walls: [(&str, Solid, bool); 4] = [
        ("a wall in front at three tenths", |c| c.iter().any(|c| c.x > PLAYER_HALF_WIDTH + 0.01) && c.iter().any(|c| c.y > 0.02), false),
        ("a wall beside", |c| c.iter().any(|c| c.z > PLAYER_HALF_WIDTH + 0.01) && c.iter().any(|c| c.y > 0.02), false),
        ("a wall behind", |c| c.iter().any(|c| c.x < WALL_AT - 0.003) && c.iter().any(|c| c.y > 0.02), true),
        ("a roof overhead", |c| c.iter().any(|c| c.y > primitive_shared::geometry::PLAYER_HEIGHT + 0.01), false),
    ];
    let things = [(BLOCK_AIR, EyeHold::Empty), (BLOCK_STONE_AXE, EyeHold::Haft(0.8)), (BLOCK_TORCH, EyeHold::Haft(0.5))];
    let mut wrong = Vec::new();
    for fov_degrees in [70.0f32, 95.0] {
        let fov = fov_degrees.to_radians();
        for down in [0.0f32, 30.0, 45.0, 60.0, 75.0, 89.0, -45.0] {
            let pitch = -down.to_radians();
            let eye = eye_over(Posture::Standing, FEET, 0.0).as_vec3();
            for (held, hold) in things {
                let own = me(Posture::Standing, dressed_with(held));
                let settle = |solid: Option<Solid>| {
                    let mut body = OwnBody::new();
                    for _ in 0..60 {
                        body.step(FRAME, &Moment { feet: FEET, look_yaw: 0.0, pitch, on_ground: true, own: Some(&own), horse_yaw: None, oars_yaw: None, free_look: None, fov_y: fov });
                        body.leave_out_the_buried(FRAME, |corners| solid.is_some_and(|solid| solid(corners)));
                        body.step_hands_holding(FRAME, (held != BLOCK_AIR).then_some(held), hold, None);
                        let _ = everything_drawn(&body, eye, pitch, fov, held, hold);
                    }
                    body
                };
                let field = everything_drawn(&settle(None), eye, pitch, fov, held, hold);
                for (name, solid, may_leave_out) in walls {
                    let body = settle(Some(solid));
                    let walled = everything_drawn(&body, eye, pitch, fov, held, hold);
                    let what = format!("{name}, {down} degrees down at {fov_degrees}, holding {}", primitive_shared::types::block_name(held));
                    for (k, part) in ["the figure's arms and what they hold", "the screen's arms and what they hold", "the torso"].iter().enumerate() {
                        let off = apart(&field[k + 1], &walled[k + 1]);
                        if off > 1e-5 {
                            wrong.push(format!("{what}: {part} moved {off:.4}"));
                        }
                    }
                    if !may_leave_out && body.left_out_for_test() != 0 {
                        wrong.push(format!("{what}: something was left out ({:#b})", body.left_out_for_test()));
                    }
                    if !may_leave_out && apart(&field[0], &walled[0]) > 1e-5 {
                        wrong.push(format!("{what}: the trunk drawn is not the field's"));
                    }
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{} looks at a wall are not the field's:\n{}", wrong.len(), wrong.join("\n"));
}

/// **Walking up to a wall and away, nothing pops**: at half a walk from a
/// block and a half off a wall in front until the collider is against it, a
/// second there, and back, looking level, forty-five and seventy degrees
/// down, with an axe, at ninety-five. On every frame everything the frame
/// draws of the body -- the trunk, the figure's arms and the axe in its
/// fist, the screen's arms and the axe in theirs -- is exactly what the
/// same walk across a field draws, and nothing is left out: there is
/// nothing for it to pop from.
///
/// Red on the rule before (`keep_out_of_the_walls`): the screen's arm was
/// drawn in to the chest on a spring as the wall came and let down out of
/// the frame, a quarter of a second each way.
#[test]
fn walking_up_to_a_wall_and_away_nothing_pops() {
    use primitive_shared::geometry::PLAYER_HALF_WIDTH;
    use primitive_shared::types::BLOCK_STONE_AXE;
    let fov = 95f32.to_radians();
    let hold = EyeHold::Haft(0.8);
    let own = me(Posture::Standing, dressed_with(BLOCK_STONE_AXE));
    let wall = FEET.x + 1.5 + f64::from(PLAYER_HALF_WIDTH) + 0.01;
    let pace = f64::from(crate::logic::player_pose::WALKING * 0.5 * FRAME);
    let mut wrong = Vec::new();
    for down in [0.0f32, 45.0, 70.0] {
        let pitch = -down.to_radians();
        let (mut walled, mut field) = (OwnBody::new(), OwnBody::new());
        let mut x = FEET.x;
        for frame in 0..330 {
            let going = if frame < 30 { 0.0 } else if frame < 150 { 1.0 } else if frame < 210 { 0.0 } else { -1.0 };
            x = (x + going * pace).min(wall - f64::from(PLAYER_HALF_WIDTH) - 0.01);
            let feet = DVec3::new(x, FEET.y, FEET.z);
            let eye = eye_over(Posture::Standing, feet, 0.0).as_vec3();
            let mut drawn = Vec::new();
            for (body, walls) in [(&mut walled, true), (&mut field, false)] {
                body.step(FRAME, &Moment { feet, look_yaw: 0.0, pitch, on_ground: true, own: Some(&own), horse_yaw: None, oars_yaw: None, free_look: None, fov_y: fov });
                body.leave_out_the_buried(FRAME, |corners| walls && corners.iter().any(|c| x + f64::from(c.x) > wall) && corners.iter().any(|c| c.y > 0.02));
                body.step_hands_holding(FRAME, Some(BLOCK_STONE_AXE), hold, None);
                drawn.push(everything_drawn(body, eye, pitch, fov, BLOCK_STONE_AXE, hold));
            }
            let off = (0..4).map(|k| apart(&drawn[0][k], &drawn[1][k])).fold(0.0, f32::max);
            if off > 1e-5 || walled.left_out_for_test() != 0 {
                wrong.push(format!("{down} degrees down, frame {frame}, {:.2} off the wall: {off:.4} from the field's, left out {:#b}", wall - x, walled.left_out_for_test()));
            }
        }
    }
    assert!(wrong.is_empty(), "{} frames of the walk differ from the field's:\n{}", wrong.len(), wrong.join("\n"));
}

/// How far the butt of a held model is behind its grip, along its diagonal,
/// in the model's own units.
fn butt_behind_grip(model: &crate::engine::item_model::ItemModel) -> f32 {
    let along = |c: [f32; 3]| (c[0] + c[1]) * std::f32::consts::FRAC_1_SQRT_2;
    let grip = along(model.grip.expect("a spear has a grip"));
    let butt = model.quads.iter().flat_map(|q| q.corners.iter()).map(|c| along(*c)).fold(f32::MAX, f32::min);
    grip - butt
}

/// **"Длинное древко не должно проходить сквозь камеру"**: a spear two blocks
/// long (`throwing::SPEAR_LENGTH`) in the eye's fist, carried, drawn back
/// and driven out by a thrust and drawn back to be thrown, slid out of the
/// forearm as the frame slides it (`seat_out_of_the_arm`) -- no corner of it
/// within a fifth of a block of the eye, and none inside the forearm holding
/// it. Within a fifth of a block a haft is a brown wall across the frame.
/// Behind the eye's plane is allowed, as it is for the arm itself
/// (`RIGHT_ARM_FROM`): a butt half a block to the right of the cheek and
/// behind it is not in the frame at all.
#[test]
fn the_eye_s_spear_never_comes_near_the_eye_carried_thrust_or_wound_back() {
    use crate::logic::hand::BodyMotion;
    use crate::logic::player_model::{eye_arm_box, eye_held_transform, fist_of, Grip, SPEAR_AIMED, SPEAR_CARRIED, SPEAR_DRIVEN};
    use crate::logic::player_pose::Side;
    let (figure, level, eye) = resting_right_arm();
    let arm = eye_arm_box(&figure, Side::Right);
    let rest = fist_of(&figure, Side::Right);
    for name in ["flint_spear", "bone_spear", "copper_spear", "bronze_spear", "iron_spear"] {
        let model = crate::logic::models::item(name).and_then(|item| item.build(|_| Some(0), |_| true).ok()).unwrap_or_else(|| panic!("{name}: no model"));
        let moments = [
            ("carried", BodyMotion::default()),
            ("drawn back for a thrust", BodyMotion { thrust: -1.0, ..BodyMotion::default() }),
            ("thrust home", BodyMotion { thrust: 1.0, ..BodyMotion::default() }),
            ("a quarter wound", BodyMotion { wound: 0.25, ..BodyMotion::default() }),
            ("half wound", BodyMotion { wound: 0.5, ..BodyMotion::default() }),
            ("three quarters wound", BodyMotion { wound: 0.75, ..BodyMotion::default() }),
            ("wound back", BodyMotion { wound: 1.0, ..BodyMotion::default() }),
        ];
        for (moment, motion) in moments {
            // The fist where the moment has it, the spear laid as the frame
            // lays it (`spear_level`), in the eye's level frame.
            let keys = [key(-1.0, THRUST.scaled(-1.0), Ease::Linear), key(0.0, Reach::REST, Ease::Linear), key(1.0, THRUST, Ease::Linear)];
            let reach = sample(&keys, motion.thrust).add(throw_reach(&motion));
            let fist = rest + level * reach.fist;
            let laid = if motion.thrust != 0.0 { SPEAR_DRIVEN } else { SPEAR_AIMED };
            let along = level * SPEAR_CARRIED.normalize().lerp(laid.normalize(), spear_level(&motion));
            let transform = eye_held_transform(&model, Grip::Spear, fist, along, level * Vec3::Y);
            let corners: Vec<Vec3> = model.quads.iter().flat_map(|q| q.corners.map(|c| transform.transform_point3(Vec3::from(c)))).collect();
            let slide = along.normalize() * seat_out_of_the_arm(corners.iter().copied(), along, arm);
            let nearest = corners.iter().map(|p| (*p + slide - eye).length()).fold(f32::MAX, f32::min);
            assert!(nearest > 0.2, "{name} {moment}: a corner {nearest} blocks from the eye");
            if moment == "carried" {
                let sunk = corners.iter().filter(|p| inside_the_forearm(arm, **p + slide)).count();
                assert_eq!(sunk, 0, "{name} {moment}: {sunk} corners inside the forearm");
            }
        }
    }
}

/// **Thrown, the spear is out of the eye's hand from the first frame**, and
/// the arm whips through empty (`spear_let_go`): the flight is drawn from where
/// the held spear's point was (`hand::spear_let_go_from`), and a held spear
/// kept to the fist's pass of the shoulder was two spears on the screen.
#[test]
fn a_thrown_spear_leaves_the_eye_s_hand_on_the_frame_it_is_let_go() {
    use crate::logic::hand::BodyMotion;
    assert!(!spear_let_go(&BodyMotion { wound: 1.0, ..BodyMotion::default() }), "a spear wound back is out of the hand");
    for t in [0.0, 0.1, 0.5, 0.99] {
        assert!(spear_let_go(&BodyMotion { wound: 1.0, hurl: Some(t), ..BodyMotion::default() }), "a spear {t} through its throw is still in the hand");
    }
    // ...and the arm goes forward through the throw and comes home.
    let at = |t: f32| throw_reach(&BodyMotion { wound: 1.0, hurl: Some(t), ..BodyMotion::default() }).fist;
    assert!(at(0.0).z > 0.5, "the throw does not start from the wind-up");
    assert!(at(crate::logic::hand::HURL_RELEASE).z < 0.0, "the fist has not come forward past rest at the release");
    assert!(at(1.0).length() < 1e-3, "the arm does not come home");
}

/// **With the back to a wall no box of the body goes undrawn**: what of the
/// torso, the legs and the pack is in the wall, and so out of the world's
/// draw (`leave_out_the_buried`), is drawn over the world with the arms
/// (`build_buried_into`) -- every box once, in one draw or the other.
///
/// "А возле стены части тела исчезают": a look down with the back to a wall
/// saw two arms and no body under them, the boots, the legs and the chest
/// left out because their heels and backs were in the stone.
#[test]
fn with_the_back_to_a_wall_no_box_of_the_body_goes_undrawn() {
    use primitive_shared::types::{BLOCK_AIR, BLOCK_STONE_AXE};
    let fov = 100.0f32.to_radians();
    for held in [BLOCK_AIR, BLOCK_STONE_AXE] {
        for down in [0.0f32, 45.0, 70.0, 89.0] {
            let pitch = -down.to_radians();
            let own = me(Posture::Standing, dressed_with(held));
            let mut body = OwnBody::new();
            for _ in 0..90 {
                body.step(FRAME, &Moment { feet: FEET, look_yaw: 0.0, pitch, on_ground: true, own: Some(&own), horse_yaw: None, oars_yaw: None, free_look: None, fov_y: fov });
                against_the_wall(&mut body);
            }
            assert!(body.left_out_for_test() != 0, "{down} down holding {held}: nothing of the body in the wall, so nothing asked");
            let drawn = |body: &OwnBody| {
                let (mut world, mut over) = ((Vec::new(), Vec::new()), (Vec::new(), Vec::new()));
                body.build_into(Vec3::ZERO, &LightMap::new(), &mut world.0, &mut world.1);
                body.build_buried_into(Vec3::ZERO, &LightMap::new(), &mut over.0, &mut over.1);
                (world.0.len(), over.0.len())
            };
            let (world, over) = drawn(&body);
            // The same body with nothing left out of the world: the whole of
            // it there, and nothing over it.
            body.draw_the_buried = true;
            let (whole, none) = drawn(&body);
            assert_eq!(none, 0, "nothing is buried, and something was drawn over the world");
            assert!(world < whole, "{down} down holding {held}: the wall took nothing out of the world's draw");
            assert_eq!(world + over, whole, "{down} down holding {held}: a box of the body left out of both draws");
        }
    }
}

/// **The eye's spear for a moment of the hand**, laid as
/// `build_hands_holding` lays it: the arm carried off its rest by
/// `right_hand`, the spear along its carry levelled by `spear_level` and
/// turned with the arm as far as it is not levelled, slid out of the forearm
/// (`seat_out_of_the_arm`). Its corners' middle in the eye's level frame,
/// looking along +x, with the fist resting at `rest`.
fn eye_spear_middle(model: &crate::engine::item_model::ItemModel, motion: &crate::logic::hand::BodyMotion, rest: Vec3) -> Vec3 {
    use crate::logic::player_model::{eye_arm_box, eye_held_transform, first_person_arm_figure_rolled, first_person_shoulders, fist_of, Grip, ARM_RIGHT};
    use crate::logic::player_pose::Side;
    let pose = Pose { posture: Posture::Standing, ..Pose::default() };
    let rig = Rig::default();
    let eye = Vec3::new(0.0, primitive_shared::geometry::EYE_HEIGHT, 0.0);
    let level = Mat3::from_cols(Vec3::Z, Vec3::Y, Vec3::NEG_X);
    let shoulders = first_person_shoulders(&pose, &rig, Vec3::ZERO);
    let arm = |reach: Reach| {
        let shift = eye + level * (view_shoulder(Side::Right, rest, RIGHT_ARM_FROM) + reach.shoulder) - shoulders[0];
        first_person_arm_figure_rolled(&pose, &rig, shift, [Some(eye + level * (rest + reach.fist)), None], [reach.roll, 0.0])
    };
    let right = arm(right_hand(EyeHold::Spear, motion, None, rest));
    let resting = arm(Reach::REST);
    let lay = spear_level(motion);
    let laid = if motion.thrust != 0.0 { SPEAR_DRIVEN } else { SPEAR_AIMED };
    let turned = (right.orientation(ARM_RIGHT) * resting.orientation(ARM_RIGHT).inverse()).slerp(glam::Quat::IDENTITY, lay);
    let along = turned * (level * SPEAR_CARRIED.normalize().lerp(laid.normalize(), lay));
    let across = turned * (level * Vec3::Y);
    let transform = eye_held_transform(model, Grip::Spear, fist_of(&right, Side::Right), along, across);
    let corners: Vec<Vec3> = model.quads.iter().flat_map(|q| q.corners.map(|c| transform.transform_point3(Vec3::from(c)))).collect();
    let slide = along.normalize() * seat_out_of_the_arm(corners.iter().copied(), along, eye_arm_box(&right, Side::Right));
    corners.iter().map(|p| *p + slide).sum::<Vec3>() / corners.len() as f32
}

/// The frame lengths a wind-up is run at: sixty a second, and a rate that
/// goes a sixtieth, a thirtieth, a sixtieth -- a game that cannot hold sixty.
fn steady_and_stumbling() -> [(&'static str, Vec<f32>); 2] {
    [("at sixty", vec![1.0 / 60.0; 100]), ("stumbling", (0..100).map(|i| if i % 2 == 0 { 1.0 / 60.0 } else { 1.0 / 30.0 }).collect())]
}

/// **"При замахе копья оно немного дёргается"**, the throw: a spear drawn
/// back over a second's hold of the throw key, at sixty frames a second and
/// at a stumbling rate, moves through every frame as a hand moves -- its
/// middle never faster than six blocks a second, a tenth of a block in a
/// frame at sixty -- with the hand's own clocks (`Hand::wind_throw`) driving
/// it as the frame does.
///
/// It went seven tenths of a block along its own haft in one frame -- forty
/// blocks a second -- eight tenths of a second into the hold, and back a
/// seventh of a second later: the line from
/// its butt began to clip the sleeve, and every corner whose line crossed
/// the forearm at all was slid the whole way past it (`seat_out_of_the_arm`,
/// `SEAT_GRAZE`).
#[test]
fn a_spear_drawn_back_to_be_thrown_never_jumps_up_its_haft() {
    use crate::logic::hand::Hand;
    let model = crate::logic::models::item("flint_spear").and_then(|item| item.build(|_| Some(0), |_| true).ok()).expect("a spear model");
    let spear = Some(primitive_shared::types::BLOCK_FLINT_SPEAR);
    for (rate, dts) in steady_and_stumbling() {
        for rest in [HELD_AT, HELD_DOWN] {
            let mut hand = Hand::new();
            let (mut held, mut last): (f32, Option<Vec3>) = (0.0, None);
            let mut fastest: (f32, usize) = (0.0, 0);
            for (frame, &dt) in dts.iter().enumerate() {
                held += dt;
                hand.wind_throw(Some(primitive_shared::throwing::charge(held)), dt);
                hand.update(dt, false, 0.0, true, spear);
                let middle = eye_spear_middle(&model, &hand.body_motion(spear), rest);
                if let Some(last) = last {
                    let pace = (middle - last).length() / dt;
                    if pace > fastest.0 {
                        fastest = (pace, frame);
                    }
                }
                last = Some(middle);
            }
            assert!(fastest.0 < 6.0, "{rate}, resting at {rest}: the spear's middle went {:.1} blocks a second on frame {} of the wind-up", fastest.0, fastest.1);
        }
    }
}

/// **The thrust's half of the same complaint**: from the click to the point
/// at full reach (`hand::LUNGE_HIT`), a spear is only ever brought further
/// level along the look (`spear_level`), never back up -- at sixty frames a
/// second and stumbling.
///
/// It was levelled by the draw as well as the drive, so where the thrust
/// passes back through rest two frames into the strike it went back up to
/// its carry and down again: the point flicked five degrees up and down at
/// the start of every thrust.
#[test]
fn a_thrust_brings_the_spear_level_without_flicking_its_point_back_up() {
    use crate::logic::hand::Hand;
    let spear = Some(primitive_shared::types::BLOCK_FLINT_SPEAR);
    for (rate, dts) in steady_and_stumbling() {
        let mut hand = Hand::new();
        hand.strike(spear);
        let (mut last, mut levelled, mut t) = (0.0f32, false, 0.0f32);
        for &dt in &dts {
            hand.update(dt, false, 0.0, true, spear);
            t += dt;
            let motion = hand.body_motion(spear);
            let lay = spear_level(&motion);
            // Up to the point at full reach, where the thrust is out
            // furthest and the way home begins.
            levelled |= last > 0.9 && lay < last;
            if !levelled {
                assert!(lay >= last - 1e-5, "{rate}: {t:.3} s into the thrust the spear went back up from {last:.3} of level to {lay:.3}");
            }
            last = lay;
        }
        assert!(levelled, "{rate}: the thrust never laid the spear level");
    }
}

/// **The slide out of the forearm grows from nothing as the haft turns into
/// the sleeve** (`seat_out_of_the_arm`): the real spear swept through every
/// lay from under the look to its carry and past, and from left to right, in
/// steps of a quarter of a degree against the resting forearm, never slides
/// a twentieth of a block further or less for a quarter of a degree's turn.
#[test]
fn a_spear_turned_against_the_forearm_slides_up_its_haft_a_little_at_a_time() {
    use crate::logic::player_model::{eye_arm_box, eye_held_transform, fist_of, Grip};
    use crate::logic::player_pose::Side;
    let model = crate::logic::models::item("flint_spear").and_then(|item| item.build(|_| Some(0), |_| true).ok()).expect("a spear model");
    let (figure, level, _) = resting_right_arm();
    let arm = eye_arm_box(&figure, Side::Right);
    let fist = fist_of(&figure, Side::Right);
    let slide_at = |up: f32, side: f32| {
        // Up off the look and across it, in degrees, in the eye's level frame.
        let (up, side) = (up.to_radians(), side.to_radians());
        let along = level * Vec3::new(side.sin() * up.cos(), up.sin(), -side.cos() * up.cos());
        let transform = eye_held_transform(&model, Grip::Spear, fist, along, level * Vec3::Y);
        let corners = model.quads.iter().flat_map(|q| q.corners.map(|c| transform.transform_point3(Vec3::from(c))));
        seat_out_of_the_arm(corners, along, arm)
    };
    let mut worst = (0.0f32, 0.0, 0.0);
    for side in (-40..=40).map(|k| k as f32 * 1.5) {
        let mut last = slide_at(-10.0, side);
        for k in 1..=(70 * 4) {
            let up = -10.0 + k as f32 * 0.25;
            let slide = slide_at(up, side);
            if (slide - last).abs() > worst.0 {
                worst = ((slide - last).abs(), up, side);
            }
            last = slide;
        }
    }
    assert!(worst.0 < 0.05, "a quarter of a degree's turn to {:.2} up and {:.1} across slid the spear {:.3} blocks", worst.1, worst.2, worst.0);
}

