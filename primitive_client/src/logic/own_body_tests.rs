use super::*;
use crate::logic::player_model::{drawn_in_first_person, FIRST_PERSON_CLEAR, PARTS, TORSO_CLEAR};
use primitive_shared::equipment::Slot;
use primitive_shared::protocol::Outfit;
use primitive_shared::types::BLOCK_LEATHER_CAP;

const FEET: DVec3 = DVec3::new(10.5, 64.0, -3.5);
const FRAME: f32 = 1.0 / 60.0;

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

/// A body stepped for half a second in one posture, looking `look_yaw`
/// and `pitch`, and the vertices it draws, in world blocks.
fn settled(posture: Posture, outfit: Outfit, look_yaw: f32, pitch: f32) -> (OwnBody, Vec<Vec3>, DVec3) {
    let own = me(posture, outfit);
    let eye = eye_over(posture, FEET, own.yaw);
    let mut body = OwnBody::new();
    for _ in 0..30 {
        body.step(
            FRAME,
            &Moment { feet: FEET, eye, look_yaw, pitch, on_ground: true, own: Some(&own), horse_yaw: Some(0.4), ground: None, clear: None, free_look: None, fov_y: crate::engine::renderer::HAND_FOV_Y },
        );
    }
    let (mut vertices, mut indices) = (Vec::new(), Vec::new());
    body.build_into(Vec3::ZERO, &LightMap::new(), &mut vertices, &mut indices);
    (body, vertices.iter().map(|v| Vec3::from(v.position)).collect(), eye)
}

const POSTURES: [Posture; 6] =
    [Posture::Standing, Posture::Sitting, Posture::Mounted, Posture::Swimming, Posture::Crawling, Posture::Lying];

fn helmeted() -> Outfit {
    let mut outfit = Outfit::BARE;
    outfit.worn[Slot::Head.index()] = BLOCK_LEATHER_CAP;
    outfit
}

#[test]
fn the_first_person_body_is_the_legs_and_the_upright_chest_and_never_the_head_or_the_arms() {
    // "Видно только ноги, туловища нету": the chest over the legs while the
    // body is upright; on the belly or the back it lies along the look under
    // the face, and the legs are what is drawn (`drawn_in_first_person`).
    let left_out = |posture: Posture| -> Vec<&str> {
        PARTS.iter().enumerate().filter(|&(i, _)| !drawn_in_first_person(i, posture)).map(|(_, p)| p.name).collect()
    };
    let limbs = ["head", "arm right", "forearm right", "arm left", "forearm left"];
    for posture in [Posture::Standing, Posture::Sitting, Posture::Mounted] {
        assert_eq!(left_out(posture), limbs, "{posture:?}");
    }
    for posture in [Posture::Swimming, Posture::Crawling, Posture::Lying] {
        assert_eq!(left_out(posture), ["head", "torso", "arm right", "forearm right", "arm left", "forearm left"], "{posture:?}");
    }
    // ...and a helmet, which is drawn on the head and nowhere else, adds
    // nothing to it in any posture: a band of it would be the head.
    for posture in POSTURES {
        let (_, bare, _) = settled(posture, Outfit::BARE, 0.0, 0.0);
        let (_, capped, _) = settled(posture, helmeted(), 0.0, 0.0);
        assert!(!bare.is_empty(), "{posture:?}: no body drawn at all");
        assert_eq!(bare.len(), capped.len(), "{posture:?}: a helmet put something on the first-person body");
        // Twenty-four corners a box: the four halves of the legs, the torso
        // while upright, and no rucksack, which rides on the back.
        let boxes = if matches!(posture, Posture::Standing | Posture::Sitting | Posture::Mounted) { 5 } else { 4 };
        assert_eq!(bare.len(), boxes * 24, "{posture:?}: the body is not the legs and the chest");
    }
}

/// **Looking down, the chest stands upright behind the boots**: on the hips
/// and not leaned back off them (`OwnBody::seen_by_the_eye`); behind the
/// toes, so it never hides the feet; and on a seat cut under the eye rather
/// than through it.
#[test]
fn looking_down_the_chest_stands_upright_and_behind_the_boots() {
    let (_, vertices, _) = settled(Posture::Standing, Outfit::BARE, 0.0, -1.5);
    // The torso is drawn first, its faces in the mesher's order: -Z, the
    // figure's front, last.
    let torso = &vertices[..24];
    let middle = torso.iter().sum::<Vec3>() / 24.0;
    let front = torso[20..24].iter().sum::<Vec3>() / 4.0;
    let out = (front - middle).normalize();
    assert!(out.y.abs() < 0.05, "the chest's front is tipped {:.0} degrees off upright", out.y.asin().to_degrees());
    // Facing +x: the toes are the legs' furthest corners along it.
    let toes = vertices[24..].iter().map(|v| v.x).fold(f32::MIN, f32::max);
    let chest = torso.iter().map(|v| v.x).fold(f32::MIN, f32::max);
    // Ahead by a little: the legs stand nearly under the hips now, and the
    // chest the eye sees is half as deep (`STANCE`,
    // `player_model::FIRST_PERSON_DEPTH`) -- the toes out past its
    // front, not two boxes out in front of the body.
    assert!(toes > chest + 0.05, "the chest reaches {chest}, past the toes at {toes}");
    for posture in [Posture::Standing, Posture::Sitting, Posture::Mounted] {
        for pitch in [-1.5f32, -1.0, 0.0] {
            let (_, vertices, eye) = settled(posture, Outfit::BARE, 0.0, pitch);
            let top = vertices[..24].iter().map(|v| v.y).fold(f32::MIN, f32::max);
            assert!(
                top <= eye.y as f32 - TORSO_CLEAR + 1e-4,
                "{posture:?} at {pitch}: the chest is {} under the eye",
                eye.y as f32 - top
            );
        }
    }
}

#[test]
fn no_posture_puts_the_body_within_the_near_plane_of_the_eye_or_above_it() {
    for posture in POSTURES {
        for pitch in [-1.5f32, -0.6, 0.0, 0.8] {
            let (_, vertices, eye) = settled(posture, helmeted(), 0.0, pitch);
            let eye = eye.as_vec3();
            for v in &vertices {
                assert!(
                    v.y <= eye.y - FIRST_PERSON_CLEAR + 1e-4,
                    "{posture:?}: a corner at {v} is {} under the eye",
                    eye.y - v.y
                );
            }
        }
    }
}

/// The angle, in degrees, between where the eye looks and the nearest
/// corner of the body to that line.
fn clearance(vertices: &[Vec3], eye: Vec3, look_yaw: f32, pitch: f32) -> f32 {
    let look = Vec3::new(look_yaw.cos() * pitch.cos(), pitch.sin(), look_yaw.sin() * pitch.cos());
    vertices.iter().map(|v| (*v - eye).normalize().dot(look).clamp(-1.0, 1.0).acos().to_degrees()).fold(180.0, f32::min)
}

#[test]
fn looking_ahead_the_body_stays_out_of_the_view() {
    // On the feet, in the water or on the belly: further under the look
    // than half the widest vertical field the settings allow (120
    // degrees), whichever way the body has turned under it. On a seat
    // the knees are in front of the eye, as a seated person's are, and
    // looking the way the seat faces they stay out of the default
    // seventy-degree view; a look turned well aside from a chair finds
    // the near knee at the bottom of it, which is where it is.
    for (posture, half) in [
        (Posture::Standing, 60.0),
        (Posture::Swimming, 60.0),
        (Posture::Crawling, 60.0),
        (Posture::Sitting, 40.0),
        (Posture::Mounted, 40.0),
    ] {
        let looks: &[f32] = if posture == Posture::Sitting { &[0.0] } else { &[-1.1, 0.0, 1.1] };
        for &look_yaw in looks {
            let (_, vertices, eye) = settled(posture, Outfit::BARE, look_yaw, 0.0);
            let angle = clearance(&vertices, eye.as_vec3(), look_yaw, 0.0);
            assert!(angle > half, "{posture:?} looking {look_yaw}: the body is {angle} degrees under the look");
        }
    }
}

/// "Корпус неестественно выгибается назад и проходит сквозь блоки": the
/// chest leaned back a third of a right angle as the look went down, and
/// its top stood four tenths of a block behind the hips -- through the
/// wall at the player's back. Every look, up to straight down and straight
/// up, keeps every corner of the chest over what the collider covers.
#[test]
fn the_first_person_chest_never_leaves_the_collider() {
    let half = primitive_shared::geometry::PLAYER_HALF_WIDTH + 1e-3;
    for look_yaw in [0.0f32, 0.8, 2.4, -1.9] {
        for pitch in [-std::f32::consts::FRAC_PI_2, -1.2, -0.6, 0.0, 0.7, 1.5] {
            let (_, vertices, _) = settled(Posture::Standing, Outfit::BARE, look_yaw, pitch);
            for corner in &vertices[..24] {
                let off = *corner - FEET.as_vec3();
                assert!(
                    off.x.abs() <= half && off.z.abs() <= half,
                    "looking {look_yaw} at {pitch}, a corner of the chest stands at {off} from the collider's middle"
                );
            }
        }
    }
}

#[test]
fn looking_straight_down_the_boots_are_in_the_middle_and_inside_the_collider() {
    let (_, vertices, eye) = settled(Posture::Standing, Outfit::BARE, 0.0, -std::f32::consts::FRAC_PI_2);
    let eye = eye.as_vec3();
    // Degrees behind the plumb line, toward the bottom of the view.
    let behind = |v: &Vec3| ((eye.x - v.x).atan2(eye.y - v.y)).to_degrees();
    // The boots' undersides, a little off the level: the legs stand a third
    // of a radian forward of the hips (`own_body::STANCE`), which lifts each
    // toe a twelfth of a block over its heel.
    let soles: Vec<Vec3> = vertices.iter().copied().filter(|v| v.y < FEET.y as f32 + 0.12).collect();
    // Ahead of the eye's plumb line (`own_body::STANCE`), and near the
    // middle of the view.
    let nearest = soles.iter().map(|v| behind(v).abs()).fold(f32::MAX, f32::min);
    assert!(nearest < 15.0, "the boots are {nearest} degrees from the middle of a look straight down");
    // **...and every sole over what the collider stands on**: the body
    // set back under a look straight down used to carry the boots a third
    // of a block off the collider, onto ground it was not on.
    let half = primitive_shared::geometry::PLAYER_HALF_WIDTH + 1e-4;
    for sole in &soles {
        let off = *sole - FEET.as_vec3();
        assert!(off.x.abs() <= half && off.z.abs() <= half, "a boot stands at {off} from the collider's middle");
    }
    // **The feet stand ahead of the hips**: a look straight down finds the
    // shins' fronts and the boots' toes, not the tops of two thighs standing
    // over two hidden boots (`own_body::STANCE`) -- and only just: further
    // forward they were two boxes out in front of the body.
    let front = |low: f32, high: f32| {
        vertices.iter().filter(|v| v.y >= FEET.y as f32 + low && v.y <= FEET.y as f32 + high).map(|v| v.x).fold(f32::MIN, f32::max)
    };
    let (toes, hips) = (front(-0.01, 0.12), front(0.7, 0.8));
    assert!(toes > hips + 0.05, "the boots' toes at {toes} are not ahead of the hips at {hips}");
    assert!(toes < hips + 0.2, "the boots' toes at {toes} stand out in front of the hips at {hips}");
}

/// **Each boot on the ground under it**: the collider on the edge of a
/// slab, one boot over the slab and the other over the grass half a
/// block below -- and each sole is drawn on its own floor, not both on
/// the slab's top with one standing on air.
#[test]
fn across_a_slab_s_edge_each_boot_stands_on_the_ground_under_it() {
    let own = me(Posture::Standing, Outfit::BARE);
    let eye = eye_over(Posture::Standing, FEET, 0.0);
    // A slab under everything on the -z side of the collider's middle,
    // its top where the collider stands; grass half a block lower beyond.
    let ground = |low: DVec3, high: DVec3| {
        let top = if (low.z + high.z) * 0.5 < FEET.z { FEET.y } else { FEET.y - 0.5 };
        (top >= low.y && top <= high.y).then_some(top)
    };
    let mut body = OwnBody::new();
    for _ in 0..60 {
        body.step(
            FRAME,
            &Moment {
                feet: FEET,
                eye,
                look_yaw: 0.0,
                pitch: -1.2,
                on_ground: true,
                own: Some(&own),
                horse_yaw: None,
                ground: Some(&ground),
                clear: None,
                free_look: None,
                fov_y: crate::engine::renderer::HAND_FOV_Y,
            },
        );
    }
    let (mut vertices, mut indices) = (Vec::new(), Vec::new());
    body.build_into(Vec3::ZERO, &LightMap::new(), &mut vertices, &mut indices);
    let points: Vec<Vec3> = vertices.iter().map(|v| Vec3::from(v.position)).collect();
    // Facing +x, the figure's left is -z: over the slab.
    let lowest = |on_slab: bool| {
        points
            .iter()
            .filter(|p| (p.z < FEET.z as f32) == on_slab && (p.z - FEET.z as f32).abs() > 0.06)
            .map(|p| p.y)
            .fold(f32::MAX, f32::min)
    };
    let (slab, grass) = (lowest(true), lowest(false));
    assert!((slab - FEET.y as f32).abs() < 0.1, "the boot over the slab is at {slab}, the slab at {}", FEET.y);
    assert!((grass - (FEET.y as f32 - 0.5)).abs() < 0.1, "the boot over the grass is at {grass}, the grass at {}", FEET.y - 0.5);
}

/// **Two legs under the eye, not one box**: half a sixteenth of daylight
/// between them (`player_model::PARTS`), so a look down finds two legs.
/// It was a whole sixteenth, held at 0.05 of a block; the owner moved the
/// legs a quarter in each in Blockbench (88f9ab2) and kept them there, so
/// the gap is 0.034 now and the floor under it 0.02 -- still well clear of
/// the nothing two flush legs measure.
#[test]
fn looking_down_the_two_legs_stand_apart_with_daylight_between_them() {
    let (_, vertices, _) = settled(Posture::Standing, Outfit::BARE, 0.0, -1.2);
    // Facing +x: across the body is z. The shins, below the knee.
    let shins: Vec<Vec3> = vertices.into_iter().filter(|v| v.y < FEET.y as f32 + 0.3).collect();
    let middle = shins.iter().map(|v| v.z).sum::<f32>() / shins.len() as f32;
    let inner = |right: bool| {
        shins
            .iter()
            .filter(|v| (v.z > middle) == right)
            .map(|v| (v.z - middle).abs())
            .fold(f32::MAX, f32::min)
    };
    let gap = inner(true) + inner(false);
    assert!(gap > 0.02, "the legs are {gap} apart under the eye: one rectangle");
}

#[test]
fn in_bed_the_look_down_the_bed_is_over_the_body_not_into_it() {
    // The view from the pillow is down the bed, and the feet at the end
    // of it are what it is meant to show -- low in the frame, never
    // across the middle of it.
    let own = me(Posture::Lying, Outfit::BARE);
    let look = own.yaw + PI;
    let (_, vertices, eye) = settled(Posture::Lying, Outfit::BARE, look, crate::logic::posture::LYING_PITCH);
    let angle = clearance(&vertices, eye.as_vec3(), look, crate::logic::posture::LYING_PITCH);
    assert!(angle > 15.0, "the body is {angle} degrees from the look down the bed");
}

#[test]
fn the_body_comes_round_after_the_look_and_a_walk_moves_its_legs() {
    let own = me(Posture::Standing, Outfit::BARE);
    let mut body = OwnBody::new();
    let mut feet = FEET;
    let step = |body: &mut OwnBody, feet: DVec3, look_yaw: f32| {
        let eye = eye_over(Posture::Standing, feet, 0.0);
        body.step(FRAME, &Moment { feet, eye, look_yaw, pitch: 0.0, on_ground: true, own: Some(&own), horse_yaw: None, ground: None, clear: None, free_look: None, fov_y: crate::engine::renderer::HAND_FOV_Y });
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
fn a_rider_faces_the_horse_however_the_eye_looks_and_a_sleeper_lies_along_the_bed() {
    let (rider, ..) = settled(Posture::Mounted, Outfit::BARE, 2.0, 0.0);
    assert!((rider.pose().expect("a rider").yaw - 0.4).abs() < 1e-5, "the rider sat a different way from the horse");
    let mut sleeper = me(Posture::Lying, Outfit::BARE);
    sleeper.yaw = 1.0;
    let mut body = OwnBody::new();
    body.step(
        FRAME,
        &Moment { feet: FEET, eye: FEET, look_yaw: -2.0, pitch: 0.0, on_ground: true, own: Some(&sleeper), horse_yaw: None, ground: None, clear: None, free_look: None, fov_y: crate::engine::renderer::HAND_FOV_Y },
    );
    assert!((body.pose().expect("a sleeper").yaw - (1.0 + PI)).abs() < 1e-5, "the sleeper turned with the eye");
}

#[test]
fn a_dig_at_the_feet_crouches_the_body_and_keeps_its_feet_on_the_ground() {
    let mut own = me(Posture::Standing, Outfit::BARE);
    own.gesture.digging = true;
    let eye = eye_over(Posture::Standing, FEET, 0.0);
    let mut body = OwnBody::new();
    for _ in 0..60 {
        body.step(FRAME, &Moment { feet: FEET, eye, look_yaw: 0.0, pitch: -1.3, on_ground: true, own: Some(&own), horse_yaw: None, ground: None, clear: None, free_look: None, fov_y: crate::engine::renderer::HAND_FOV_Y });
    }
    assert!(body.pose().expect("a body").crouch > 0.6, "digging at the feet did not crouch");
    let (mut vertices, mut indices) = (Vec::new(), Vec::new());
    body.build_into(Vec3::ZERO, &LightMap::new(), &mut vertices, &mut indices);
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
    let moment = |own| Moment { feet: FEET, eye: FEET, look_yaw: 0.0, pitch: 0.0, on_ground: true, own, horse_yaw: None, ground: None, clear: None, free_look: None, fov_y: crate::engine::renderer::HAND_FOV_Y };
    body.step(FRAME, &moment(None));
    assert!(body.pose().is_none());
    let dead = me(Posture::Fallen, Outfit::BARE);
    body.step(FRAME, &moment(Some(&dead)));
    assert!(body.pose().is_none());
    let (mut vertices, mut indices) = (Vec::new(), Vec::new());
    body.build_into(Vec3::ZERO, &LightMap::new(), &mut vertices, &mut indices);
    assert!(vertices.is_empty());
}

/// A wall of blocks at x 9..10, three high, and the floor at y 64
/// everywhere: what `Moment::clear` and `Moment::ground` answer for a
/// player with their back to it.
fn walled_clear(low: DVec3, high: DVec3) -> bool {
    !(low.x < 10.0 && high.x > 9.0 && low.y < 67.0 && high.y > 64.0)
}
fn open_clear(_: DVec3, _: DVec3) -> bool {
    true
}
fn floor(low: DVec3, high: DVec3) -> Option<f64> {
    (low.y <= 64.0 && high.y >= 64.0).then_some(64.0)
}

/// `settled`, on the feet, at `feet`, with a world to ask: the vertices of
/// the body the eye sees.
fn settled_against(feet: DVec3, look_yaw: f32, pitch: f32, clear: &dyn Fn(DVec3, DVec3) -> bool) -> (Vec<Vec3>, DVec3) {
    let own = me(Posture::Standing, Outfit::BARE);
    let eye = eye_over(Posture::Standing, feet, own.yaw);
    let mut body = OwnBody::new();
    for _ in 0..60 {
        body.step(
            FRAME,
            &Moment {
                feet,
                eye,
                look_yaw,
                pitch,
                on_ground: true,
                own: Some(&own),
                horse_yaw: None,
                ground: Some(&floor),
                clear: Some(clear),
                free_look: None,
                fov_y: crate::engine::renderer::HAND_FOV_Y,
            },
        );
    }
    let (mut vertices, mut indices) = (Vec::new(), Vec::new());
    body.build_into(Vec3::ZERO, &LightMap::new(), &mut vertices, &mut indices);
    (vertices.iter().map(|v| Vec3::from(v.position)).collect(), eye)
}

/// "Корпус проходит сквозь блоки", and the answer to "грудь уходит за край
/// кадра" must not bring it back: the body the eye sees stands off the
/// collider only into air. Back to a wall, at every look and turned across
/// it, no corner of the body is inside the wall -- while in the open the
/// same look does stand it off the collider, so the wall is what stopped it.
#[test]
fn back_to_a_wall_no_corner_of_the_body_the_eye_sees_is_inside_it() {
    // The collider's back a thousandth off the wall's face, where the
    // physics stops it.
    let feet = DVec3::new(10.0 + f64::from(primitive_shared::geometry::PLAYER_HALF_WIDTH) + 0.001, 64.0, -3.5);
    for look_yaw in [0.0f32, 0.5, -0.7] {
        for degrees in [0.0f32, 30.0, 45.0, 60.0, 75.0, 89.0] {
            let pitch = -degrees.to_radians();
            let (vertices, _) = settled_against(feet, look_yaw, pitch, &walled_clear);
            for v in &vertices {
                assert!(
                    v.x >= 10.0 - 1e-4 || v.y >= 67.0 || v.y < 64.0,
                    "looking {look_yaw} at {degrees} degrees down, a corner of the body is at {v}, inside the wall"
                );
            }
        }
    }
    let (open, _) = settled_against(feet, 0.0, -89f32.to_radians(), &open_clear);
    let back = open.iter().map(|v| v.x).fold(f32::MAX, f32::min);
    assert!(back < 10.0 - 0.02, "in the open, looking straight down, the body stands no further back than {back}");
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

/// "Грудь при взгляде вниз на 45-60 уходит за нижний край кадра": at sixty
/// degrees down, at the owner's hundred-degree field and in the open, the
/// front of the chest is in the frame and faces the eye -- seen, not
/// edge on and not cut off by the frame's bottom edge.
#[test]
fn looking_sixty_degrees_down_in_the_open_the_front_of_the_chest_is_in_the_frame() {
    let pitch = -60f32.to_radians();
    let (vertices, eye) = settled_against(FEET, 0.0, pitch, &open_clear);
    let eye = eye.as_vec3();
    // The torso first, its faces in the mesher's order: the figure's front
    // last.
    let front = &vertices[20..24];
    let middle = front.iter().sum::<Vec3>() / 4.0;
    let outward = (middle - vertices[..24].iter().sum::<Vec3>() / 24.0).normalize();
    assert!(outward.x > 0.9, "the torso's last face points {outward}, not forward");
    assert!((eye - middle).dot(outward) > 0.0, "the chest's front faces away from the eye");
    let half = 50f32.to_radians().tan();
    let seen = front.iter().filter(|v| {
        let p = in_view(**v, eye, pitch);
        p.z < 0.0 && p.y / -p.z >= -half
    });
    assert!(seen.count() >= 2, "no more than one corner of the chest's front is above the frame's bottom edge");
    let p = in_view(middle, eye, pitch);
    assert!(p.y / -p.z >= -half, "the middle of the chest's front is under the frame's bottom edge");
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
            &Moment { feet: FEET, eye, look_yaw: 0.0, pitch, on_ground: true, own: Some(&own), horse_yaw: None, ground: None, clear: None, free_look: None, fov_y: crate::engine::renderer::HAND_FOV_Y },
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
    let pitch = -20f32.to_radians();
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

/// "Руки торчат в стороны крыльями", and then "не убирай руки при взгляде
/// вниз": the arms were the body's, from shoulders that a look down puts
/// under the eye, and spread to the frame's sides. The view model turns with
/// the look, so a look straight down has the arms exactly where a level look
/// has them -- in the bottom of the frame, over the body and the boots.
#[test]
fn looking_straight_down_the_arms_are_where_a_level_look_has_them_in_the_bottom_of_the_frame() {
    let fov = 100f32.to_radians();
    let (level, down) = (arms_in_view(0.0, fov), arms_in_view(-89.9f32.to_radians(), fov));
    assert!(!level.is_empty() && level.len() == down.len(), "the arms are not drawn looking straight down");
    for (p, q) in level.iter().zip(&down) {
        assert!((*p - *q).length() < 1e-3, "a corner of an arm is at {p} looking level and {q} looking down");
    }
    let shown: Vec<Vec2> =
        down.iter().filter(|p| p.z < -0.06).map(|p| on_screen(*p, fov)).filter(|s| s.x.abs() <= 1.0 && s.y.abs() <= 1.0).collect();
    assert!(!shown.is_empty(), "nothing of the arms is in the frame looking straight down");
    let highest = shown.iter().map(|s| s.y).fold(f32::MIN, f32::max);
    assert!(highest < 0.2, "an arm reaches {highest} up the frame looking straight down");
}

/// `arms_in_view`, with the triangles: three indices each.
fn arm_triangles(pitch: f32, fov: f32) -> (Vec<Vec3>, Vec<u32>) {
    let own = PlayerState { outfit: Outfit { holding: primitive_shared::types::BLOCK_STONE_AXE, ..Outfit::BARE }, ..me(Posture::Standing, Outfit::BARE) };
    let eye = eye_over(Posture::Standing, FEET, 0.0);
    let mut body = OwnBody::new();
    body.step(
        FRAME,
        &Moment { feet: FEET, eye, look_yaw: 0.0, pitch, on_ground: true, own: Some(&own), horse_yaw: None, ground: None, clear: None, free_look: None, fov_y: crate::engine::renderer::HAND_FOV_Y },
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
        (Side::Left, REST_LEFT, LEFT_ARM_FROM),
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

/// "Лук повёрнут не той стороной": the eye's own drawn bow is its belly
/// away from the eye and its string between them -- the string nearer the
/// eye than the middle of the stave -- and on the screen the string is to
/// the right of the stave, where an archer sees it: drawn edge on, the
/// string nearer the eye came out further left than the stave, a bow that
/// read as strung on its far side.
#[test]
fn the_eye_s_own_drawn_bow_bulges_away_with_its_string_between_it_and_the_eye() {
    let bytes = crate::embedded::texture("arms/bow.png").expect("a picture this build ships");
    let image = image::load_from_memory(bytes).expect("a PNG").to_rgba8();
    let parts = crate::engine::item_model::BowParts::from_image(&image).expect("a bow with a string");
    // The view model's own space: the eye at the origin, looking along -z.
    let (belly, up, _) = eye_bow_axes(Mat3::IDENTITY, BOW_GRIP, BOW_NOCK, 1.0);
    let (frame, _) = crate::logic::player_model::bow_at_the_eye_frame(&parts, BOW_GRIP, belly, up, BOW_HEIGHT);
    let string = frame.transform_point3(parts.string_middle());
    let stave: Vec<Vec3> = parts.stave.quads.iter().flat_map(|q| q.corners.map(|c| frame.transform_point3(Vec3::from(c)))).collect();
    let middle = stave.iter().sum::<Vec3>() / stave.len() as f32;
    assert!(string.length() < middle.length() - 0.02, "the string at {string} is not nearer the eye than the stave at {middle}");
    assert!(string.x / -string.z > middle.x / -middle.z, "on the screen the string at {string} is left of the stave at {middle}");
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
    let (across, deep) = (section[0] * SCALE, section[2] * SCALE);
    for pitch in [0.0f32, -1.0, -1.5] {
        let own = PlayerState { outfit: Outfit { holding: primitive_shared::types::BLOCK_STONE_AXE, ..helmeted() }, ..me(Posture::Standing, helmeted()) };
        let eye = eye_over(Posture::Standing, FEET, 0.0);
        let mut body = OwnBody::new();
        body.step(
            FRAME,
            &Moment { feet: FEET, eye, look_yaw: 0.0, pitch, on_ground: true, own: Some(&own), horse_yaw: None, ground: None, clear: None, free_look: None, fov_y: crate::engine::renderer::HAND_FOV_Y },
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
        for right in [true, false] {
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
fn moving(going: Going, pitch: f32, fov: f32, frames: usize) -> (OwnBody, Vec3, f32) {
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
            &Moment { feet, eye, look_yaw, pitch, on_ground, own: Some(&own), horse_yaw: None, ground: Some(&floor), clear: Some(&open_clear), free_look: None, fov_y: fov },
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

/// "Увидеть срез своих ног всё ещё можно, увеличив FOV или просто бегая,
/// прыгая и крутя камерой": the chest the eye sees is a box with nothing on
/// it, and its top is where the body is cut off -- a frame whose bottom edge
/// looks back past the plumb line saw the whole lid and the grass past its
/// back edge. At every field the settings allow, every look and every way
/// of moving, no corner of the top of the chest is in the frame
/// (`lid_out_of_the_frame`) -- and looking down, the chest's front still is.
#[test]
fn the_top_of_the_chest_never_comes_into_the_frame_at_any_field_of_view() {
    let mut fronts = 0;
    for degrees in [70.0f32, 90.0, 110.0, 120.0] {
        let fov = degrees.to_radians();
        for pitch_deg in [0.0f32, -30.0, -45.0, -60.0, -75.0, -89.0] {
            let pitch = pitch_deg.to_radians();
            for going in GOINGS {
                let (body, eye, look_yaw) = moving(going, pitch, fov, 60);
                let (mut vertices, mut indices) = (Vec::new(), Vec::new());
                body.build_into(Vec3::ZERO, &LightMap::new(), &mut vertices, &mut indices);
                // The torso is drawn first: its top face, then its bottom,
                // and its front last.
                let top: Vec<Vec3> = vertices[..4].iter().map(|v| into_view(Vec3::from(v.position), eye, look_yaw, pitch)).collect();
                for p in &top {
                    assert!(
                        !in_frame(*p, fov),
                        "{going:?} at {degrees} degrees looking {pitch_deg}: a corner of the top of the chest is on the screen at {}",
                        on_screen(*p, fov)
                    );
                }
                let mut front = vertices[20..24].iter().map(|v| into_view(Vec3::from(v.position), eye, look_yaw, pitch));
                fronts += usize::from(front.any(|p| in_frame(p, fov)) && pitch_deg <= -60.0);
            }
        }
    }
    assert!(fronts > 0, "looking down, the chest's front is never in the frame");
}

/// "Срез ног" under a stride: a thigh turned about the middle of its top
/// dropped the front of that top under the chest, and the eye in front of
/// the belly saw down into the leg's top face. Through a sprint, every
/// corner of the top of each thigh is on the bottom of the chest and inside
/// it (`player_model::pin_the_hips`).
#[test]
fn the_top_of_each_thigh_stays_on_the_bottom_of_the_chest_through_a_run() {
    for frames in (20..80).step_by(7) {
        let (body, _, _) = moving(Going::Running, -1.0, 110f32.to_radians(), frames);
        let (mut vertices, mut indices) = (Vec::new(), Vec::new());
        body.build_into(Vec3::ZERO, &LightMap::new(), &mut vertices, &mut indices);
        let corner = |i: usize| Vec3::from(vertices[i].position);
        // The chest's bottom face, and each thigh's top (boxes 1 and 3).
        let bottom: Vec<Vec3> = (4..8).map(corner).collect();
        let normal = (bottom[1] - bottom[0]).cross(bottom[2] - bottom[0]).normalize();
        let (u, v) = ((bottom[1] - bottom[0]).normalize(), (bottom[3] - bottom[0]).normalize());
        let span = |a: Vec3| {
            let d = bottom.iter().map(|b| (*b - bottom[0]).dot(a));
            (d.clone().fold(f32::MAX, f32::min), d.fold(f32::MIN, f32::max))
        };
        for thigh in [24usize, 72] {
            for p in (thigh..thigh + 4).map(corner) {
                let d = p - bottom[0];
                assert!(d.dot(normal).abs() < 1e-4, "a thigh's top is {} off the bottom of the chest", d.dot(normal));
                for axis in [u, v] {
                    let (low, high) = span(axis);
                    assert!(d.dot(axis) > low - 1e-4 && d.dot(axis) < high + 1e-4, "a thigh's top stands out of the bottom of the chest");
                }
            }
        }
    }
}

/// The arms' quads in view space, built as the frame builds them for an eye
/// moving `going` and a hand doing `motion`.
fn arms_moving(going: Going, pitch: f32, fov: f32, motion: crate::logic::hand::BodyMotion, held: Option<primitive_shared::types::BlockId>) -> Vec<[Vec3; 4]> {
    let (body, eye, look_yaw) = moving(going, pitch, fov, 40);
    let look = Vec3::new(look_yaw.cos() * pitch.cos(), pitch.sin(), look_yaw.sin() * pitch.cos());
    let mut hands = FirstPersonHands::default();
    body.build_hands_into(
        Vec3::ZERO,
        &LightMap::new(),
        Mat4::look_to_rh(eye, look, Vec3::Y).inverse(),
        fov,
        motion,
        held,
        &crate::engine::texture::FaceLayers::empty_for_test(),
        None,
        &mut hands,
    );
    hands.arms.0.chunks_exact(4).map(|q| std::array::from_fn(|i| into_view(Vec3::from(q[i].position), eye, look_yaw, pitch))).collect()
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
        BodyMotion { blow: 0.5, ..BodyMotion::default() },
        BodyMotion { blow: 1.15, ..BodyMotion::default() },
        BodyMotion { act: Some((Action::Eat, 0.5)), ..BodyMotion::default() },
        BodyMotion { act: Some((Action::Place, 0.5)), ..BodyMotion::default() },
    ];
    for degrees in [70.0f32, 120.0] {
        let fov = degrees.to_radians();
        for pitch in [0.0f32, -0.8, -1.5] {
            for going in GOINGS {
                for motion in motions {
                    let quads = arms_moving(going, pitch, fov, motion, Some(primitive_shared::types::BLOCK_STONE_AXE));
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
                    // once; the shoulder's is the lower on the screen, and
                    // none of it is in the frame.
                    for right in [true, false] {
                        let arm: Vec<&[Vec3; 4]> = quads.iter().filter(|q| (q.iter().map(|p| p.x).sum::<f32>() > 0.0) == right).collect();
                        let normal = |q: &[Vec3; 4]| (q[1] - q[0]).cross(q[2] - q[0]).normalize();
                        let caps: Vec<&[Vec3; 4]> = arm.iter().copied().filter(|q| arm.iter().filter(|o| normal(o).dot(normal(q)) > 0.999).count() == 1).collect();
                        assert_eq!(caps.len(), 2, "{going:?} {motion:?}: an arm has {} ends", caps.len());
                        let height = |q: &[Vec3; 4]| q.iter().map(|p| if p.z < 0.0 { p.y / -p.z } else { f32::MIN }).fold(f32::MAX, f32::min);
                        let shoulder = if height(caps[0]) < height(caps[1]) { caps[0] } else { caps[1] };
                        assert!(
                            shoulder.iter().all(|p| !in_frame(*p, fov)),
                            "{going:?} {motion:?} at {degrees} looking {pitch}: the shoulder end of an arm is in the frame"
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
        let (body, eye, look_yaw) = moving(going, pitch, fov, frames);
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
        right.iter().sum::<Vec2>() / right.len() as f32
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
        assert!((3.0..25.0).contains(&lean), "raised {raised}, the stave's top leans {lean} degrees to the left on the screen");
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
    let shoulders = crate::logic::player_model::first_person_shoulders(&pose, &rig, feet, eye, 0.0);
    let shift = shoulder - shoulders[0];
    let figure = first_person_arm_figure(&pose, &rig, feet + shift, eye + shift, 0.0, 0.0, [Some(eye + level * HELD_AT), None]).expect("an arm");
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
