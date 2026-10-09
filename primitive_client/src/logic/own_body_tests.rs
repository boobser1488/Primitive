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
            &Moment { feet: FEET, eye, look_yaw, pitch, on_ground: true, own: Some(&own), horse_yaw: Some(0.4), ground: None, free_look: None },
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
    // `player_model::FIRST_PERSON_CHEST_DEPTH`) -- the toes out past its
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
                free_look: None,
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
        body.step(FRAME, &Moment { feet, eye, look_yaw, pitch: 0.0, on_ground: true, own: Some(&own), horse_yaw: None, ground: None, free_look: None });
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
        &Moment { feet: FEET, eye: FEET, look_yaw: -2.0, pitch: 0.0, on_ground: true, own: Some(&sleeper), horse_yaw: None, ground: None, free_look: None },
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
        body.step(FRAME, &Moment { feet: FEET, eye, look_yaw: 0.0, pitch: -1.3, on_ground: true, own: Some(&own), horse_yaw: None, ground: None, free_look: None });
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
    let moment = |own| Moment { feet: FEET, eye: FEET, look_yaw: 0.0, pitch: 0.0, on_ground: true, own, horse_yaw: None, ground: None, free_look: None };
    body.step(FRAME, &moment(None));
    assert!(body.pose().is_none());
    let dead = me(Posture::Fallen, Outfit::BARE);
    body.step(FRAME, &moment(Some(&dead)));
    assert!(body.pose().is_none());
    let (mut vertices, mut indices) = (Vec::new(), Vec::new());
    body.build_into(Vec3::ZERO, &LightMap::new(), &mut vertices, &mut indices);
    assert!(vertices.is_empty());
}
