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
            &Moment { feet: FEET, eye, look_yaw, pitch, on_ground: true, own: Some(&own), horse_yaw: Some(0.4), ground: None, clear: None, free_look: None },
        );
    }
    let (mut vertices, mut indices) = (Vec::new(), Vec::new());
    body.build_into(Vec3::ZERO, &LightMap::new(), &mut vertices, &mut indices);
    (body, vertices.iter().map(|v| Vec3::from(v.position)).collect(), eye)
}

/// How many corners the two feet of a body on its feet are: the last two
/// boxes it draws (`player_model::append_first_person_feet`).
const FEET_CORNERS: usize = 2 * 24;

/// A standing body's corners without its feet: the legs' own boxes, what
/// a test of how a leg hangs is about.
fn without_the_feet(vertices: &[Vec3]) -> &[Vec3] {
    &vertices[..vertices.len() - FEET_CORNERS]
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
        // while upright, and no rucksack, which rides on the back -- and
        // on its feet, the two feet the eye looks down at.
        let boxes = match posture {
            Posture::Standing => 5 + FEET_CORNERS / 24,
            Posture::Sitting | Posture::Mounted => 5,
            _ => 4,
        };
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
    // The front's own normal: its top is cut on a slant (`player_model::
    // over_the_cut_at`), so its corners' middle says nothing about a lean.
    let front = &torso[20..24];
    let out = (front[1] - front[0]).cross(front[2] - front[0]).normalize();
    assert!(out.y.abs() < 0.05, "the chest's front is tipped {:.0} degrees off upright", out.y.asin().to_degrees());
    // Facing +x: the toes are the legs' furthest corners along it -- under
    // the chest's front, which is theirs too: never behind it, so it never
    // hides the feet.
    let toes = vertices[24..].iter().map(|v| v.x).fold(f32::MIN, f32::max);
    let chest = torso.iter().map(|v| v.x).fold(f32::MIN, f32::max);
    assert!(toes > chest - 1e-3, "the chest reaches {chest}, past the toes at {toes}");
    for posture in [Posture::Standing, Posture::Sitting, Posture::Mounted] {
        for pitch in [-1.5f32, -1.0, 0.0] {
            let (_, vertices, eye) = settled(posture, Outfit::BARE, 0.0, pitch);
            let top = vertices[..24].iter().map(|v| v.y).fold(f32::MIN, f32::max);
            // On a seat it is cut level under the eye; on the feet, along a
            // plane through the eye, and never nearer than the clear the
            // near plane wants.
            let clear = if posture == Posture::Standing { FIRST_PERSON_CLEAR } else { TORSO_CLEAR };
            assert!(top <= eye.y as f32 - clear + 1e-4, "{posture:?} at {pitch}: the chest is {} under the eye", eye.y as f32 - top);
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
/// up, keeps every corner of the chest over what the collider covers -- the
/// collider's breadth and depth as the body faces: held in the world's
/// square, a chest as wide as the collider turned off the axes stood under
/// the eye (`player_model::first_person_feet`).
#[test]
fn the_first_person_chest_never_leaves_the_collider() {
    let half = primitive_shared::geometry::PLAYER_HALF_WIDTH + 1e-3;
    for look_yaw in [0.0f32, 0.8, 2.4, -1.9] {
        for pitch in [-std::f32::consts::FRAC_PI_2, -1.2, -0.6, 0.0, 0.7, 1.5] {
            let (body, vertices, _) = settled(Posture::Standing, Outfit::BARE, look_yaw, pitch);
            let (along, across) = (Vec3::new(body.facing.cos(), 0.0, body.facing.sin()), Vec3::new(-body.facing.sin(), 0.0, body.facing.cos()));
            for corner in &vertices[..24] {
                let off = *corner - FEET.as_vec3();
                assert!(
                    off.dot(along).abs() <= half && off.dot(across).abs() <= half,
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
    // The boots, to a little over their soles.
    let soles: Vec<Vec3> = vertices.iter().copied().filter(|v| v.y < FEET.y as f32 + 0.12).collect();
    // Near the middle of the view.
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
    // **The feet stand under the hips**, as a standing body's do: turned
    // forward at the hip (`STANCE`) and then sheared forward under it, they
    // were a body bent at the hips ("ноги и тело изгибаются"). The shins,
    // not the feet in front of them.
    let front = |low: f32, high: f32| {
        without_the_feet(&vertices).iter().filter(|v| v.y >= FEET.y as f32 + low && v.y <= FEET.y as f32 + high).map(|v| v.x).fold(f32::MIN, f32::max)
    };
    let (toes, hips) = (front(-0.01, 0.12), front(0.7, 0.8));
    assert!((toes - hips).abs() < 1e-3, "the boots' toes at {toes} are not under the hips at {hips}");
}

/// **Across a slab's edge the body stands on the slab the collider stands
/// on**: one boot over the slab and the other over the grass half a block
/// below, and the whole figure at the height it has on flat ground -- the
/// boot over the grass hanging level with the slab, not the hips let down
/// until it reached the grass.
///
/// This test said the opposite once ("each boot stands on the ground under
/// it"), and the hips came down half a block for the boot over the grass.
/// But the eye does not come down, and a body sunk half a block under it
/// is a chest whose top is 0.81 under the eye instead of 0.31: from above,
/// a small flat trapezoid with the legs in the step below -- the owner's
/// "тело читается как плита", in a forest of half-block lips
/// (`OwnBody::ground_under_soles`). The gap under the hanging boot is seen
/// only from the side, and the eye is never at the side.
#[test]
fn across_a_slab_s_edge_the_body_stands_on_the_slab_the_collider_does() {
    let own = me(Posture::Standing, Outfit::BARE);
    let eye = eye_over(Posture::Standing, FEET, 0.0);
    // A slab under everything on the -z side of the collider's middle,
    // its top where the collider stands; grass half a block lower beyond.
    // The highest top in the box, as `physics::ground_under` answers: a
    // box reaching over the slab's edge finds the slab.
    let ground = |low: DVec3, high: DVec3| {
        let top = if low.z < FEET.z { FEET.y } else { FEET.y - 0.5 };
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
    assert!((slab - FEET.y as f32).abs() < 0.02, "the boot over the slab is at {slab}, the slab at {}", FEET.y);
    assert!((grass - FEET.y as f32).abs() < 0.02, "the boot over the grass is at {grass}, the slab at {}", FEET.y);
    // The chest's top where it is on flat ground, 1.3125 over the feet --
    // less a sixteenth at most, for the breath and the knees.
    let top = points[..24].iter().map(|p| p.y).fold(f32::MIN, f32::max) - FEET.y as f32;
    assert!(top > 1.25, "the top of the chest is {top} over the slab");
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
        body.step(FRAME, &Moment { feet, eye, look_yaw, pitch: 0.0, on_ground: true, own: Some(&own), horse_yaw: None, ground: None, clear: None, free_look: None });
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
        &Moment { feet: FEET, eye: FEET, look_yaw: -2.0, pitch: 0.0, on_ground: true, own: Some(&sleeper), horse_yaw: None, ground: None, clear: None, free_look: None },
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
        body.step(FRAME, &Moment { feet: FEET, eye, look_yaw: 0.0, pitch: -1.3, on_ground: true, own: Some(&own), horse_yaw: None, ground: None, clear: None, free_look: None });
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
    let moment = |own| Moment { feet: FEET, eye: FEET, look_yaw: 0.0, pitch: 0.0, on_ground: true, own, horse_yaw: None, ground: None, clear: None, free_look: None };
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
/// it, no corner of a face of the body the eye sees is inside the wall.
/// (It used to check, too, that in the open the same look stood the body
/// back -- the wall being what stopped it. Nothing stands it back by the
/// look any more (`SETBACK`), so the open and the wall agree.)
///
/// **Of the faces the eye sees**, and not of every corner: turned across the
/// wall, the back corners of a chest as wide as the collider and held in it
/// as the body faces stand a tenth of a block into the wall
/// (`player_model::first_person_feet`), and every face they belong to is
/// one the eye does not see -- the back and the outer sides face away from
/// an eye inside the body's width, the top is cut edge on through the eye.
/// Inside the wall they are under the wall's own face. Kept out of it by
/// the world's square instead, the chest stood under the eye and its top was
/// a plate across the frame. The front's outer edge reaches the wall's face
/// turned half a right angle, as a shoulder does: a hundredth of a block.
#[test]
fn back_to_a_wall_no_corner_of_the_body_the_eye_sees_is_inside_it() {
    // The collider's back a thousandth off the wall's face, where the
    // physics stops it.
    let feet = DVec3::new(10.0 + f64::from(primitive_shared::geometry::PLAYER_HALF_WIDTH) + 0.001, 64.0, -3.5);
    let mut fronts = 0;
    for look_yaw in [0.0f32, 0.5, -0.7, std::f32::consts::FRAC_PI_4, 2.4] {
        for degrees in [0.0f32, 30.0, 45.0, 60.0, 75.0, 89.0] {
            let pitch = -degrees.to_radians();
            let (vertices, eye) = settled_against(feet, look_yaw, pitch, &walled_clear);
            let eye = eye.as_vec3();
            for (index, face) in vertices.chunks(4).enumerate() {
                // Turned to the eye the way the actor pipeline culls: wound
                // counter-clockwise from outside.
                let normal = (face[1] - face[0]).cross(face[2] - face[0]).normalize_or_zero();
                let toward = normal.dot(eye - face[0]);
                // Past the chest's own six, a face turned up is a joint --
                // the top of a thigh on the chest's bottom
                // (`player_model::pin_the_hips`), of a shin under its thigh --
                // turned to the eye and never seen past the part over it.
                if toward <= 2e-3 || (index >= 6 && normal.y > 0.9) {
                    continue;
                }
                fronts += usize::from(index == 5);
                for v in face {
                    assert!(
                        v.x >= 10.0 - 0.01 || v.y >= 67.0 || v.y < 64.0,
                        "looking {look_yaw} at {degrees} degrees down, a corner of a face the eye sees is at {v}, inside the wall"
                    );
                }
            }
        }
    }
    // The winding read the right way round: the chest's front, the last of
    // its six faces, is seen looking down.
    assert!(fronts > 0, "the front of the chest is never a face the eye sees");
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
    // The face's own normal: the top of the chest is cut on a slant
    // (`player_model::chest_cut`), so the corners' middles say nothing.
    let outward = (front[1] - front[0]).cross(front[2] - front[0]).normalize();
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
            &Moment { feet: FEET, eye, look_yaw: 0.0, pitch, on_ground: true, own: Some(&own), horse_yaw: None, ground: None, clear: None, free_look: None },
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
        &Moment { feet: FEET, eye, look_yaw: 0.0, pitch, on_ground: true, own: Some(&own), horse_yaw: None, ground: None, clear: None, free_look: None },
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
    for pitch in [0.0f32, -1.0, -1.5] {
        let own = PlayerState { outfit: Outfit { holding: primitive_shared::types::BLOCK_STONE_AXE, ..helmeted() }, ..me(Posture::Standing, helmeted()) };
        let eye = eye_over(Posture::Standing, FEET, 0.0);
        let mut body = OwnBody::new();
        body.step(
            FRAME,
            &Moment { feet: FEET, eye, look_yaw: 0.0, pitch, on_ground: true, own: Some(&own), horse_yaw: None, ground: None, clear: None, free_look: None },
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
            &Moment { feet, eye, look_yaw, pitch, on_ground, own: Some(&own), horse_yaw: None, ground: Some(&floor), clear: Some(&open_clear), free_look: None },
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

/// Whether the face with `corners`, seen from `eye` looking `look_yaw` and
/// `pitch` through a field `fov` high, can be seen at all: not if it lies
/// in a plane through the eye (edge on), nor if no corner of it is in the
/// frame.
fn seen(corners: &[Vec3], eye: Vec3, look_yaw: f32, pitch: f32, fov: f32) -> bool {
    let normal = (corners[1] - corners[0]).cross(corners[2] - corners[0]).normalize_or_zero();
    let edge_on = corners.iter().all(|c| normal.dot(*c - eye).abs() < 2e-3);    !edge_on && corners.iter().any(|c| in_frame(into_view(*c, eye, look_yaw, pitch), fov))
}

/// "Увидеть срез своих ног всё ещё можно, увеличив FOV или просто бегая,
/// прыгая и крутя камерой": the chest the eye sees is a box with nothing on
/// it, and its top is where the body is cut off. At every field the
/// settings allow, every look and every way of moving, the top of the
/// chest is either out of the frame or edge on to the eye -- in a plane
/// through it (`player_model::over_the_cut_at`) -- and looking down, the
/// chest's front is in the frame.
#[test]
fn the_top_of_the_chest_is_never_seen_at_any_field_of_view() {
    let mut fronts = 0;
    for degrees in [70.0f32, 90.0, 110.0, 120.0] {
        let fov = degrees.to_radians();
        for pitch_deg in [0.0f32, -30.0, -45.0, -60.0, -75.0, -89.0] {
            let pitch = pitch_deg.to_radians();
            for going in GOINGS {
                let (body, eye, look_yaw) = moving(going, pitch, 60);
                let vertices = drawn(&body);
                // The torso is drawn first: its top face, then its bottom,
                // and its front last.
                assert!(
                    !seen(&vertices[..4], eye, look_yaw, pitch, fov),
                    "{going:?} at {degrees} degrees looking {pitch_deg}: the top of the chest is seen, at {:?}",
                    vertices[..4].iter().map(|v| on_screen(into_view(*v, eye, look_yaw, pitch), fov)).collect::<Vec<_>>(),
                );
                let mut front = vertices[20..24].iter().map(|v| into_view(*v, eye, look_yaw, pitch));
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
        let (body, _, _) = moving(Going::Running, -1.0, frames);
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
    let (body, eye, look_yaw) = moving(going, pitch, 40);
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

/// **The boots the eye sees stand where the collider does** ("ноги меньше
/// коллизии игрока"): the figure's legs were 0.41 of a block across the
/// outsides on a collider 0.6 wide, so a boot that seemed to be over a drop
/// was on the edge. Looking down, the soles are on the floor and the two
/// boots together are as wide as the collider, and no wider.
#[test]
fn the_boots_the_eye_sees_stand_on_the_floor_as_wide_as_the_collider() {
    let half = primitive_shared::geometry::PLAYER_HALF_WIDTH;
    for pitch in [-1.0f32, -1.5] {
        let (_, vertices, _) = settled(Posture::Standing, Outfit::BARE, 0.0, pitch);
        // Facing +x: across the body is z. The boots, the bottom sixteenth.
        let lowest = vertices.iter().map(|v| v.y).fold(f32::MAX, f32::min);
        assert!((lowest - FEET.y as f32).abs() < 0.02, "looking {pitch}, the soles are at {lowest}, the floor at {}", FEET.y);
        let boots: Vec<&Vec3> = vertices.iter().filter(|v| v.y < FEET.y as f32 + 1.0 / 16.0).collect();
        let (low, high) = boots.iter().fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(v.z), b.max(v.z)));
        let width = high - low;
        assert!(width > 2.0 * half - 0.05 && width <= 2.0 * half + 1e-3, "looking {pitch}, the boots are {width} across, the collider {}", 2.0 * half);
        let middle = (low + high) * 0.5 - FEET.z as f32;
        assert!(middle.abs() < 0.01, "the boots stand {middle} off the collider's middle");
    }
}

/// **Walking up onto a slab, the legs go up with the view and not ahead of
/// it** ("при ходьбе на плавных переходах сильно подбрасывает модель ног
/// и видно срез тела"). The collider rises half a block in one frame, the
/// view eases after it (`physics::StepEase`), and the body is drawn under
/// the view; the soles found the slab at once, and the hips were raised by
/// what they found -- the legs thrown up under the eye a quarter of a block
/// in four frames, the chest coming at it. Measured against the same walk
/// on the flat, frame by frame: the top of the chest is where it is on the
/// flat and moves against the view by no more than 0.035 between two
/// frames. Thrown up by the soles it was 0.05 to 0.06 a frame, the wrong
/// way, four frames running (`first_person_body_repro`'s lip trace).
///
/// **The lowest sole is held in the world, not against the view**: it is
/// the foot left on the grass behind, planted there while the view rises
/// away from it at up to 0.08 a frame, and then stepping up onto the slab.
/// It used to be held to 0.035 a frame against the view, which only a boot
/// hanging level with the slab -- carried up with the view, half a block
/// over the grass -- could pass; that boot was the leg cut off in mid-air
/// the owner saw looking down from the edge of a lip
/// (`player_pose::Rig::reach`). Now it never goes under the grass, and is
/// never nearer the eye than on the flat -- the legs thrown up ahead of the
/// view is what this test was written against.
#[test]
fn walking_up_onto_a_slab_the_body_moves_with_the_view_and_does_not_jolt() {
    use crate::logic::physics::StepEase;
    let own = PlayerState { outfit: Outfit { holding: primitive_shared::types::BLOCK_STONE_AXE, ..Outfit::BARE }, ..me(Posture::Standing, Outfit::BARE) };
    let edge = FEET.x + 1.0;
    let half = f64::from(primitive_shared::geometry::PLAYER_HALF_WIDTH);
    let speed = f64::from(crate::logic::player_pose::WALKING);
    // The highest top in the box, as `physics::ground_under` answers: the
    // slab's half a block up past `edge`, the floor everywhere.
    let lip = move |low: DVec3, high: DVec3| {
        let slab = FEET.y + 0.5;
        if high.x > edge && slab >= low.y && slab <= high.y {
            Some(slab)
        } else {
            (FEET.y >= low.y && FEET.y <= high.y).then_some(FEET.y)
        }
    };
    let walk = |up: bool| {
        let mut body = OwnBody::new();
        let mut trail = StepEase::default();
        let mut stood = FEET.y;
        let mut seen = Vec::new();
        for frame in 0..90 {
            let x = FEET.x - 1.2 + speed * f64::from(FRAME) * frame as f64;
            let under = if up && x + half > edge { FEET.y + 0.5 } else { FEET.y };
            trail.feet_moved((under - stood) as f32);
            stood = under;
            trail.settle(FRAME);
            let feet = DVec3::new(x, under - f64::from(trail.lag()), FEET.z);
            let eye = eye_over(Posture::Standing, feet, 0.0);
            let ground: &dyn Fn(DVec3, DVec3) -> Option<f64> = if up { &lip } else { &floor };
            body.step(
                FRAME,
                &Moment { feet, eye, look_yaw: 0.0, pitch: -1.1, on_ground: true, own: Some(&own), horse_yaw: None, ground: Some(ground), clear: None, free_look: None },
            );
            let (mut vertices, mut indices) = (Vec::new(), Vec::new());
            body.build_into(Vec3::ZERO, &LightMap::new(), &mut vertices, &mut indices);
            let ys = vertices.iter().map(|v| v.position[1]);
            let (low, high) = ys.fold((f32::MAX, f32::MIN), |(a, b), y| (a.min(y), b.max(y)));
            seen.push((low, eye.y as f32 - high, eye.y as f32 - low));
        }
        seen
    };
    let (flat, lip_walk) = (walk(false), walk(true));
    let mut last: Option<f32> = None;
    for (frame, (f, l)) in flat.iter().zip(&lip_walk).enumerate().skip(10) {
        // The chest rides with the view.
        let chest = l.1 - f.1;
        assert!(chest.abs() < 0.04, "frame {frame}: the chest's top is {chest} further under the eye than on the flat");
        // The lowest sole stands on the grass or the slab, in the world:
        // no deeper than a stride's heel dips on the flat.
        assert!(l.0 > f.0 - 0.02, "frame {frame}: a sole is {} under where the flat walk's is", f.0 - l.0);
        // ...and is never thrown up under the eye ahead of the view: never
        // nearer it than on the flat.
        assert!(l.2 > f.2 - 0.02, "frame {frame}: a sole is {} nearer the eye than on the flat", f.2 - l.2);
        if let Some(was_chest) = last {
            let jolt = (chest - was_chest).abs();
            assert!(jolt < 0.035, "frame {frame}: the chest jumped {jolt} against the view in one frame");
        }
        last = Some(chest);
    }
}

/// **At rest the fists are let down** ("руки в покое должны быть
/// опущены"): with nothing to do, each fist is in the bottom of the frame,
/// lower than the middle of its bottom third -- or under the frame -- and
/// at work the right one comes up above that, where a blow starts from.
#[test]
fn at_rest_the_fists_are_low_in_the_frame_and_come_up_for_work() {
    let (body, _, _) = moving(Going::Still, -0.3, 60);
    let fov = crate::engine::renderer::HAND_FOV_Y;
    for (side, fist) in [("right", body.right_rest(0.0)), ("left", body.left_rest(0.0))] {
        let y = on_screen(fist, fov).y;
        assert!(y < -2.0 / 3.0, "at rest the {side} fist is {y} up the frame");
    }
    let working = on_screen(body.right_rest(1.0), fov).y;
    assert!(working > -2.0 / 3.0 && working > on_screen(body.right_rest(0.0), fov).y + 0.2, "at work the right fist is only at {working}");
}

/// **A run swings the arms against each other** ("при беге -- анимация бега
/// с руками"): through a sprint the right fist goes forward as the left
/// goes back and the other way, by a good part of a forearm, and not both
/// at once.
#[test]
fn running_the_two_fists_swing_forward_and_back_against_each_other() {
    let mut reach = 0.0f32;
    for frames in (40..80).step_by(3) {
        let (body, _, _) = moving(Going::Running, -0.3, frames);
        let (right, left) = (body.pump(0, 0.0), body.pump(1, 0.0));
        assert!(right.z * left.z <= 1e-6, "at frame {frames} both fists swing the same way: {} and {}", right.z, left.z);
        reach = reach.max(right.z.abs()).max(left.z.abs());
    }
    assert!(reach > 0.1, "a sprint swings a fist no more than {reach} forward or back");
    let (still, _, _) = moving(Going::Still, -0.3, 60);
    assert!(still.pump(0, 0.0).length() < 1e-3, "standing still the arms swing");
}

/// **What is held has weight** ("вес предмета не чувствуется, инерции
/// нет"): a fist set moving and stopped leaves a heavy thing further
/// behind than a light one, and the heavy one is still swinging when the
/// light one has settled; a still fist holds a still tool; and a head that
/// bit into wood is stopped there, not swung on through the trunk.
#[test]
fn a_heavy_thing_trails_the_fist_further_and_settles_later_than_a_light_one() {
    let swing = |mass: f32| {
        let mut weight = HeldWeight::default();
        let mut peak = 0.0f32;
        let mut late = 0.0f32;
        for frame in 0..90 {
            // A quarter of a block to the right in a tenth of a second, then still.
            let t = (frame as f32 * FRAME / 0.1).min(1.0);
            let fist = Vec3::new(0.25 * t * t * (3.0 - 2.0 * t), 0.0, -0.6);
            weight.step(FRAME, fist, mass, 0.6, false);
            peak = peak.max(weight.lag.length());
            if frame == 30 {
                late = weight.lag.length();
            }
        }
        (peak, late, weight.lag.length())
    };
    let (light, heavy) = (swing(0.15), swing(1.1));
    assert!(heavy.0 > light.0 * 2.0, "a heavy head trails {} and a light one {}", heavy.0, light.0);
    assert!(heavy.1 > light.1 * 3.0, "a third of a second after the fist stopped, a heavy head is at {} and a light one {}", heavy.1, light.1);
    assert!(heavy.2 < 0.01 && light.2 < 0.01, "a second and a half later the tool is still off by {} / {}", heavy.2, light.2);
    let mut still = HeldWeight::default();
    for _ in 0..30 {
        still.step(FRAME, Vec3::new(0.3, -0.4, -0.6), 1.0, 0.6, false);
    }
    assert!(still.lag.length() < 1e-6, "a still fist swings its tool by {}", still.lag.length());
    let mut bit = HeldWeight { lag: Vec2::new(0.3, 0.0), spin: Vec2::new(-4.0, 0.0), ..HeldWeight::default() };
    bit.step(FRAME, Vec3::ZERO, 1.0, 0.6, true);
    assert!(bit.spin == Vec2::ZERO && bit.lag.length() < 0.1, "a head that bit into wood carries on at {:?}", bit.spin);
}

/// **A chop is an axe swung at a trunk** ("рубка как в The Forest"): the
/// wind-up takes the fist up and back to the right with the head back over
/// the shoulder; the arrival is down and across to the left with the head
/// forward; off wood it jolts back up, into air it carries on down. And the
/// fist does the travelling -- a tenth of a block of it no longer throws the
/// tool through a right angle.
#[test]
fn a_chop_winds_up_over_the_shoulder_comes_down_across_and_rebounds_off_wood() {
    use crate::logic::hand::Stroke;
    use primitive_shared::blocks::Work;
    let impact = 0.4;
    let at = |phase: f32, target: Option<Work>| stroke_at(CHOP, 1.0, &Stroke { phase, impact, heft: 0.5, target });
    let (wind, wind_tilt) = at(WIND_SHARE * impact, Some(Work::Wood));
    assert!(wind.x > 0.1 && wind.y > 0.2 && wind_tilt.x > 0.8, "the wind-up is at {wind}, tilted {wind_tilt}");
    let (hit, hit_tilt) = at(impact, Some(Work::Wood));
    assert!(hit.x < -0.1 && hit.y < 0.0 && hit_tilt.x < -0.5, "the arrival is at {hit}, tilted {hit_tilt}");
    let after = impact + REBOUND_SHARE * (1.0 - impact);
    let (rebound, _) = at(after, Some(Work::Wood));
    let (through, _) = at(after, None);
    assert!(rebound.y > hit.y + 0.02, "off the wood the fist is at {rebound}, from {hit}");
    assert!(through.y < hit.y - 0.02, "into air the fist is at {through}, from {hit}");
    // The arm does the travelling: from the wind-up to the arrival the
    // fist crosses half a block, not the tenth the wrist flick had.
    let travel = (wind - hit).length();
    assert!(travel > 0.4, "the fist travels {travel} from the wind-up to the arrival");
}

/// Every corner the body the eye sees draws, in world blocks, four to a
/// face in the order they are drawn.
fn drawn(body: &OwnBody) -> Vec<Vec3> {
    let (mut vertices, mut indices) = (Vec::new(), Vec::new());
    body.build_into(Vec3::ZERO, &LightMap::new(), &mut vertices, &mut indices);
    vertices.iter().map(|v| Vec3::from(v.position)).collect()
}

/// A walk up onto a slab half a block high, a block ahead, looking `pitch`
/// down, with the world to ask and the view's own trail over the step:
/// `each` is handed every frame -- how many after the collider rose onto
/// the slab, the body, the feet and the eye.
fn walk_up_a_lip(pitch: f32, mut each: impl FnMut(i64, &OwnBody, DVec3, DVec3)) {
    use crate::logic::physics::StepEase;
    let own = PlayerState { outfit: Outfit { holding: primitive_shared::types::BLOCK_STONE_AXE, ..Outfit::BARE }, ..me(Posture::Standing, Outfit::BARE) };
    let edge = FEET.x + 1.0;
    let slab = FEET.y + 0.5;
    let half = f64::from(primitive_shared::geometry::PLAYER_HALF_WIDTH);
    let speed = f64::from(crate::logic::player_pose::WALKING);
    let ground = move |low: DVec3, high: DVec3| {
        if high.x > edge && slab >= low.y && slab <= high.y {
            Some(slab)
        } else {
            (FEET.y >= low.y && FEET.y <= high.y).then_some(FEET.y)
        }
    };
    let clear = move |low: DVec3, high: DVec3| low.y >= FEET.y - 1e-6 && !(high.x > edge && low.y < slab);
    let mut body = OwnBody::new();
    let mut trail = StepEase::default();
    let (mut stood, mut rose) = (FEET.y, None);
    for frame in 0..120i64 {
        let x = FEET.x - 1.2 + speed * f64::from(FRAME) * frame as f64;
        let under = if x + half > edge { slab } else { FEET.y };
        if under > stood && rose.is_none() {
            rose = Some(frame);
        }
        trail.feet_moved((under - stood) as f32);
        stood = under;
        trail.settle(FRAME);
        let feet = DVec3::new(x, under - f64::from(trail.lag()), FEET.z);
        let eye = eye_over(Posture::Standing, feet, 0.0);
        body.step(FRAME, &Moment { feet, eye, look_yaw: 0.0, pitch, on_ground: true, own: Some(&own), horse_yaw: None, ground: Some(&ground), clear: Some(&clear), free_look: None });
        each(rose.map_or(i64::MIN, |rose| frame - rose), &body, feet, eye);
    }
}

/// What the body draws and where the eye is three and nine frames after the
/// collider rose onto a slab (`walk_up_a_lip`) -- where the owner saw "ноги
/// обрезаны" (`first_person_body_repro`'s lip rows).
fn up_a_lip(pitch: f32) -> Vec<(Vec<Vec3>, Vec3)> {
    let mut seen = Vec::new();
    walk_up_a_lip(pitch, |after, body, _, eye| {
        if after == 3 || after == 9 {
            seen.push((drawn(body), eye.as_vec3()));
        }
    });
    assert_eq!(seen.len(), 2, "the walk never rose onto the slab");
    seen
}

/// Whether a face drawn with `corners`, seen from an eye at the origin
/// looking along -z through a field `fov` high, is cut by the near plane
/// inside the frame: an edge from in front of the plane to behind it
/// crosses the plane somewhere on the screen.
fn cut_by_the_near_plane(corners: &[Vec3], fov: f32) -> bool {
    let near = 0.05;
    let half = (fov * 0.5).tan();
    (0..corners.len()).any(|i| {
        let (a, b) = (corners[i], corners[(i + 1) % corners.len()]);
        if (-a.z > near) == (-b.z > near) {
            return false;
        }
        let t = (-near - a.z) / (b.z - a.z);
        let p = a + (b - a) * t;
        p.x.abs() <= near * half * 16.0 / 9.0 && p.y.abs() <= near * half
    })
}

/// **Looked down on at any field, the legs are legs: straight, from under
/// the chest to the boots** ("на FOV 110 видно, что ноги обрезаны", and
/// then "ноги и тело изгибаются как \\ или ))"). At seventy, ninety, a
/// hundred and ten and the settings' most, looking from fifty-five degrees
/// down to straight down, standing, walking, running and stepping up a
/// lip:
///
/// * no face of the body is cut by the near plane inside the frame, and the
///   top of the chest is never seen (`seen`);
/// * the top of each thigh is on the bottom of the chest and inside it --
///   never an open end of a leg (`pin_the_hips`);
/// * looking at the feet, seventy-five degrees down and more, the toes are
///   in the frame and the legs' fronts run at least eight degrees of the
///   look from the chest's front edge to them -- the body stood back
///   (`SETBACK`), where plumb under the eye they were four, end on.
#[test]
fn looked_down_on_at_any_field_the_legs_run_straight_from_under_the_chest_to_boots_in_the_frame() {
    let mut toes_seen = 0;
    for degrees in [70.0f32, 90.0, 110.0, widest_field()] {
        let fov = degrees.to_radians();
        for down in [55.0f32, 62.0, 75.0, 89.0] {
            let pitch = -down.to_radians();
            let mut scenes: Vec<(String, Vec<Vec3>, Vec3, f32)> = Vec::new();
            for going in [Going::Still, Going::Walking, Going::Running] {
                let (body, eye, look_yaw) = moving(going, pitch, 60);
                scenes.push((format!("{going:?}"), drawn(&body), eye, look_yaw));
            }
            for (n, (vertices, eye)) in up_a_lip(pitch).into_iter().enumerate() {
                scenes.push((format!("up a lip, shot {n}"), vertices, eye, 0.0));
            }
            for (what, vertices, eye, look_yaw) in scenes {
                let at = format!("{what} at {degrees} degrees looking {down} down");
                for face in vertices.chunks(4) {
                    let seen_face: Vec<Vec3> = face.iter().map(|v| into_view(*v, eye, look_yaw, pitch)).collect();
                    assert!(!cut_by_the_near_plane(&seen_face, fov), "{at}: a face is cut by the near plane on the screen");
                }
                assert!(!seen(&vertices[..4], eye, look_yaw, pitch, fov), "{at}: the top of the chest is seen");
                // The chest is drawn first, then each leg's thigh and shin
                // (bare, one box each); its bottom face is its second.
                let bottom = &vertices[4..8];
                let normal = (bottom[1] - bottom[0]).cross(bottom[2] - bottom[0]).normalize();
                let (u, v) = ((bottom[1] - bottom[0]).normalize(), (bottom[3] - bottom[0]).normalize());
                let span = |a: Vec3| {
                    let d = bottom.iter().map(|b| (*b - bottom[0]).dot(a));
                    (d.clone().fold(f32::MAX, f32::min), d.fold(f32::MIN, f32::max))
                };
                for thigh in [24usize, 72] {
                    for p in &vertices[thigh..thigh + 4] {
                        let d = *p - bottom[0];
                        assert!(d.dot(normal).abs() < 1e-4, "{at}: a thigh's top is {} off the bottom of the chest", d.dot(normal));
                        for axis in [u, v] {
                            let (low, high) = span(axis);
                            assert!(d.dot(axis) > low - 1e-4 && d.dot(axis) < high + 1e-4, "{at}: a thigh's top stands out of the bottom of the chest");
                        }
                    }
                }
                if down < 75.0 {
                    continue;
                }
                let ahead = Vec3::new(look_yaw.cos(), 0.0, look_yaw.sin());
                let behind = |p: &Vec3| (-(*p - eye).dot(ahead)).atan2(eye.y - p.y).to_degrees();
                let toe = vertices[24..].iter().max_by(|a, b| (**a - eye).dot(ahead).total_cmp(&(**b - eye).dot(ahead))).copied().unwrap();
                let chest_front = bottom.iter().map(behind).fold(f32::MAX, f32::min);
                assert!(in_frame(into_view(toe, eye, look_yaw, pitch), fov), "{at}: the toes are out of the frame");
                let run = chest_front - behind(&toe);
                assert!(run > 8.0, "{at}: the legs run {run} degrees of the look from the chest's edge to the toes, end on");
                toes_seen += 1;
            }
        }
    }
    assert!(toes_seen > 0);
}

/// **The legs the eye sees hang plumb from the hips at every look**: the
/// front of each thigh and shin straight over the boot, as a standing
/// body's are -- not turned forward at the hip (`STANCE`) nor sheared
/// forward under it (`first_person_reach`), which the owner saw as a body
/// bent at the hips ("ноги и тело изгибаются как \\ или ))").
#[test]
fn standing_the_legs_the_eye_sees_hang_plumb_from_the_hips_at_every_look() {
    for down in [0.0f32, 30.0, 55.0, 62.0, 75.0, 89.0] {
        let (body, _, _) = moving(Going::Still, -down.to_radians(), 60);
        let vertices = drawn(&body);
        // Bare: the chest, then each leg's thigh and shin, one box each.
        // The front of a box is its last face; facing +x, a front's corners
        // all stand at one x if the box is upright.
        for (part, start) in [("right thigh", 24usize), ("right shin", 48), ("left thigh", 72), ("left shin", 96)] {
            let front = &vertices[start + 20..start + 24];
            let (low, high) = front.iter().fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(v.x), b.max(v.x)));
            assert!(high - low < 1e-3, "looking {down} down the {part}'s front leans {} across its height", high - low);
        }
        let chest = vertices[..24].iter().map(|v| v.x).fold(f32::MIN, f32::max);
        let toes = without_the_feet(&vertices)[24..].iter().map(|v| v.x).fold(f32::MIN, f32::max);
        assert!((toes - chest).abs() < 1e-3, "looking {down} down the toes at {toes} are not under the chest's front at {chest}");
    }
}

/// **A look round with Alt held turns the head and nothing else** ("тело
/// крутится даже когда зажимаю alt (должна только голова)"), and so does
/// a look round on the spot inside the neck's reach: every corner of the
/// legs and of the chest's bottom stays where it stood, because the body
/// is stood behind the eye along its own facing and not the look's
/// (`player_model::first_person_feet`), and its shoulders do not turn
/// under the eye (`OwnBody::seen_by_the_eye`).
#[test]
fn a_look_round_on_a_still_body_moves_none_of_it() {
    let own = PlayerState { outfit: Outfit { holding: primitive_shared::types::BLOCK_STONE_AXE, ..Outfit::BARE }, ..me(Posture::Standing, Outfit::BARE) };
    for (free, turned) in [(true, crate::logic::player_pose::FREE_LOOK - 0.05), (false, 0.6)] {
        for down in [30.0f32, 55.0, 75.0] {
            let pitch = -down.to_radians();
            let free_look = free.then_some(LookingAbout { yaw: 0.0, pitch, held: true });
            let mut body = OwnBody::new();
            let mut before = Vec::new();
            for frame in 0..=90 {
                // Still for half a second, then the look swept round over a
                // third of a second and held there.
                let look_yaw = turned * ((frame as f32 - 30.0) / 20.0).clamp(0.0, 1.0);
                let eye = eye_over(Posture::Standing, FEET, 0.0);
                body.step(FRAME, &Moment { feet: FEET, eye, look_yaw, pitch, on_ground: true, own: Some(&own), horse_yaw: None, ground: Some(&floor), clear: Some(&open_clear), free_look });
                if frame == 29 {
                    before = drawn(&body);
                }
            }
            let after = drawn(&body);
            assert_eq!(before.len(), after.len());
            // The legs, and the bottom of the chest the thighs hang from.
            for (k, (a, b)) in before.iter().zip(&after).enumerate().filter(|&(k, _)| k >= 24 || (4..8).contains(&k)) {
                assert!(
                    a.distance(*b) < 1e-3,
                    "with the free look {free_look:?} turned {turned} looking {down} down, corner {k} of the body moved {} from {a} to {b}",
                    a.distance(*b)
                );
            }
        }
    }
}

/// **A look down on a still body moves none of it either** ("почему-то ноги
/// и тело двигаются назад, когда смотрю вниз"): every corner of the legs
/// and of the chest's bottom stands where it stood looking level, at
/// forty-five, seventy-five and eighty-nine degrees down. The body used to
/// be stood back off the collider by a table of the look (`SETBACK`), and
/// a head bowing to look at the boots watched them walk away from it by a
/// sixth of a block; what brings them into a look down now is the head
/// bowing over them (`bowed_head`), which moves the camera and not the
/// body.
#[test]
fn a_look_down_on_a_still_body_moves_none_of_it() {
    let own = PlayerState { outfit: Outfit { holding: primitive_shared::types::BLOCK_STONE_AXE, ..Outfit::BARE }, ..me(Posture::Standing, Outfit::BARE) };
    for down in [45.0f32, 75.0, 89.0] {
        let mut body = OwnBody::new();
        let mut before = Vec::new();
        for frame in 0..=150 {
            // Level for a second, then the look taken down over a third of
            // a second and held there.
            let pitch = -down.to_radians() * ((frame as f32 - 60.0) / 20.0).clamp(0.0, 1.0);
            let eye = eye_over(Posture::Standing, FEET, 0.0);
            body.step(FRAME, &Moment { feet: FEET, eye, look_yaw: 0.0, pitch, on_ground: true, own: Some(&own), horse_yaw: None, ground: Some(&floor), clear: Some(&open_clear), free_look: None });
            if frame == 59 {
                before = drawn(&body);
            }
        }
        let after = drawn(&body);
        assert_eq!(before.len(), after.len());
        for (k, (a, b)) in before.iter().zip(&after).enumerate().filter(|&(k, _)| k >= 24 || (4..8).contains(&k)) {
            assert!(a.distance(*b) < 1e-3, "looking {down} down, corner {k} of the body moved {} from {a} to {b}", a.distance(*b));
        }
    }
}

/// The arms, and what the right fist holds, in the world, for a body that
/// faced +x looking `from` degrees down and then looked round to `yaw` and
/// `to` degrees down -- with the free look held, or (`free` false) turning
/// with it -- and the chest the eye sees.
fn hands_after_a_look(free: bool, from: f32, yaw: f32, to: f32) -> (Vec<Vec3>, Vec<Vec3>, Vec<Vec3>) {
    let held = primitive_shared::types::BLOCK_STONE_AXE;
    let own = PlayerState { outfit: Outfit { holding: held, ..Outfit::BARE }, ..me(Posture::Standing, Outfit::BARE) };
    let eye = eye_over(Posture::Standing, FEET, 0.0);
    let (from, to) = (-from.to_radians(), -to.to_radians());
    let mut body = OwnBody::new();
    let (mut look_yaw, mut pitch) = (0.0, from);
    for frame in 0..=90 {
        let k = ((frame as f32 - 30.0) / 20.0).clamp(0.0, 1.0);
        (look_yaw, pitch) = (yaw * k, from + (to - from) * k);
        let free_look = free.then_some(LookingAbout { yaw: 0.0, pitch: from, held: true });
        body.step(FRAME, &Moment { feet: FEET, eye, look_yaw, pitch, on_ground: true, own: Some(&own), horse_yaw: None, ground: None, clear: None, free_look });
        body.step_hands(FRAME, crate::logic::hand::BodyMotion::default(), Some(held), None);
    }
    let look = Vec3::new(look_yaw.cos() * pitch.cos(), pitch.sin(), look_yaw.sin() * pitch.cos());
    let to_world = Mat4::look_to_rh(eye.as_vec3(), look, Vec3::Y).inverse();
    let mut hands = FirstPersonHands::default();
    body.build_hands_into(
        Vec3::ZERO,
        &LightMap::new(),
        to_world,
        95f32.to_radians(),
        crate::logic::hand::BodyMotion::default(),
        Some(held),
        &crate::engine::texture::FaceLayers::empty_for_test(),
        None,
        &mut hands,
    );
    let corners = |v: &[[f32; 3]]| v.iter().map(|&p| Vec3::from(p)).collect::<Vec<_>>();
    let arms = corners(&hands.arms.0.iter().map(|v| v.position).collect::<Vec<_>>());
    let tool = corners(&hands.held.0.iter().map(|v| v.position).collect::<Vec<_>>());
    (arms, tool, drawn(&body)[..24].to_vec())
}

/// **With Alt held the fists and what they hold stay where the body holds
/// them** ("руки двигаются с камерой, а не остаются на месте"): looked
/// round thirty, sixty, ninety degrees and as far as the free look goes, up
/// and down from where the key went down, every corner of the axe in the
/// right fist stands in the world where it stood before the head turned.
/// The arms were a view model turned with the camera whatever the body did,
/// so a head turned over the shoulder found them still held out in front
/// of it.
#[test]
fn with_alt_held_the_tool_in_the_fist_stays_where_the_body_holds_it() {
    let (_, before, _) = hands_after_a_look(false, 25.0, 0.0, 25.0);
    assert!(before.len() >= 24, "no axe was drawn");
    let reach = crate::logic::player_pose::FREE_LOOK;
    for (yaw, to) in [(30f32.to_radians(), 25.0), (60f32.to_radians(), 25.0), (90f32.to_radians(), 25.0), (-reach, 25.0), (0.0, -35.0), (0.0, 75.0), (1.0, 70.0)] {
        let (_, after, _) = hands_after_a_look(true, 25.0, yaw, to);
        assert_eq!(before.len(), after.len());
        let worst = before.iter().zip(&after).map(|(a, b)| a.distance(*b)).fold(0.0f32, f32::max);
        assert!(worst < 1e-3, "looked round {} degrees and {to} down with Alt held, a corner of the axe moved {worst}", yaw.to_degrees());
    }
}

/// **...and a head turned off them finds each arm coming out of the body**:
/// the end of an arm away from its fist is on the chest the eye sees, not
/// in the air. Held where the body holds them, the view model's arms ran
/// from their fists to shoulders stood off the frame's corner
/// (`view_shoulder`) -- a block under the eye and most of one out to the
/// side, nowhere on the body -- and from sixty degrees round that end was
/// in the frame, square across it ("тело ломается"). Each arm is told by
/// which side of the body it is on, and its ends are the two extremes of
/// its corners along its own length.
#[test]
fn with_alt_held_and_the_head_turned_each_arm_comes_out_of_the_body() {
    let reach = crate::logic::player_pose::FREE_LOOK;
    for (yaw, to) in [(60f32.to_radians(), 25.0), (90f32.to_radians(), 25.0), (-60f32.to_radians(), 25.0), (-reach, 25.0), (0.0, 75.0), (1.0, 70.0)] {
        let (arms, _, chest) = hands_after_a_look(true, 25.0, yaw, to);
        let (low, high) = chest.iter().fold((Vec3::MAX, Vec3::MIN), |(a, b), v| (a.min(*v), b.max(*v)));
        // Facing +x, the body's right is +z.
        for (name, side) in [("right", 1.0f32), ("left", -1.0)] {
            let arm: Vec<Vec3> = arms.iter().copied().filter(|v| (v.z - FEET.z as f32) * side > 0.0).collect();
            assert!(arm.len() >= 8, "no {name} arm");
            let (a, b) = arm
                .iter()
                .flat_map(|a| arm.iter().map(move |b| (*a, *b)))
                .max_by(|p, q| p.0.distance(p.1).total_cmp(&q.0.distance(q.1)))
                .expect("corners");
            let along = (b - a).normalize();
            let ends = [a, b].map(|end| {
                let near: Vec<Vec3> = arm.iter().copied().filter(|v| (*v - end).dot(along).abs() < 0.04).collect();
                near.iter().sum::<Vec3>() / near.len() as f32
            });
            // The end nearer the middle of the body is the shoulder's.
            let middle = Vec2::new(FEET.x as f32, FEET.z as f32);
            let shoulder = ends.into_iter().min_by(|p, q| (Vec2::new(p.x, p.z) - middle).length().total_cmp(&(Vec2::new(q.x, q.z) - middle).length())).expect("two ends");
            let margin = Vec3::splat(0.12);
            assert!(
                shoulder.cmpge(low - margin).all() && shoulder.cmple(high + margin).all(),
                "with Alt held, looked round {} degrees and {to} down, the {name} arm ends at {shoulder}, off the chest from {low} to {high}",
                yaw.to_degrees()
            );
        }
    }
}

/// **Up a lip the body the eye sees stays under it, frame by frame**, and
/// the field of view has no say in where it stands ("на большом fov плавные
/// переходы дают тряску тела ног"). The body used to be stood back far
/// enough to keep the top of the chest under the frame's bottom edge -- a
/// fifth of a block more at a hundred and twenty degrees than at seventy --
/// and every change of the ground under the feet changed that at once:
/// up a lip the body slid a tenth of a block under the eye in nine frames
/// at the widest field (`first_person_body_repro`'s `lip-*` rows print
/// it). The chest is cut through the eye now, `Moment` carries no field,
/// and for twenty frames from the rise the hips'
/// place along the walk, against the feet, moves less than three
/// thousandths of a block a frame -- where it moved a hundredth.
#[test]
fn up_a_lip_the_body_the_eye_sees_keeps_its_place_under_the_eye_frame_by_frame() {
    for down in [55.0f32, 62.0, 75.0, 89.0] {
        let mut last: Option<f32> = None;
        let mut most = 0.0f32;
        walk_up_a_lip(-down.to_radians(), |after, body, feet, _| {
            if !(0..=20).contains(&after) {
                return;
            }
            // Where the bottom of the chest stands along the walk, against
            // the feet: the hips, which the stride does not swing.
            let legs = drawn(body)[4..8].iter().map(|v| v.x).sum::<f32>() / 4.0 - feet.x as f32;
            if let Some(last) = last {
                most = most.max((legs - last).abs());
            }
            last = Some(legs);
        });
        assert!(last.is_some(), "the walk never rose onto the slab");
        assert!(most < 0.003, "looking {down} down the hips jumped {most} along the walk in one frame up a lip");
    }
}

/// What is behind and round a player who looks down: the open, a wall three
/// blocks high at the back, the ground a smooth layer higher behind, a drop
/// of a block behind, and a pit a block deep -- a wall a block high on all
/// four sides. The places the owner stood in: a savanna of smooth layers and
/// the hole dug in it.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Round {
    Open,
    Wall,
    Rise,
    Drop,
    Step,
    Pit,
}

const ROUNDS: [Round; 6] = [Round::Open, Round::Wall, Round::Rise, Round::Drop, Round::Step, Round::Pit];

/// `Moment::clear` and `Moment::ground` for a collider at `feet` in `round`,
/// its back to -x; the walls a thousandth off the collider's sides.
fn round_about(round: Round, feet: DVec3) -> (impl Fn(DVec3, DVec3) -> bool, impl Fn(DVec3, DVec3) -> Option<f64>) {
    let half = f64::from(primitive_shared::geometry::PLAYER_HALF_WIDTH) + 0.001;
    let behind = move |x: f64| x < feet.x - half;
    let outside = move |p: DVec3| (p.x - feet.x).abs() > half || (p.z - feet.z).abs() > half;
    let clear = move |low: DVec3, high: DVec3| match round {
        Round::Wall => !(behind(low.x) && low.y < feet.y + 3.0),
        Round::Rise => !(behind(low.x) && low.y < feet.y + 0.125),
        Round::Pit => !((outside(low) || outside(high)) && low.y < feet.y + 1.0),
        Round::Open | Round::Drop | Round::Step => true,
    };
    let ground = move |low: DVec3, high: DVec3| {
        let at = match round {
            Round::Drop if high.x < feet.x - half => feet.y - 1.0,
            Round::Step if high.x < feet.x - half => feet.y - 0.5,
            Round::Rise if high.x < feet.x - half => feet.y + 0.125,
            _ => feet.y,
        };
        (low.y <= at && high.y >= at).then_some(at)
    };
    (clear, ground)
}

/// A body stepped for a second in `round`, facing `yaw` and looking `pitch`
/// down, doing `going` -- crouched at a dig with `digging`, and with `free`
/// looking round with the free look held: the body, the eye and the look it
/// ended on.
fn stepped_in(round: Round, going: Going, yaw: f32, pitch: f32, digging: bool, free: bool) -> (OwnBody, Vec3, f32) {
    let mut own = PlayerState { outfit: Outfit { holding: primitive_shared::types::BLOCK_STONE_AXE, ..Outfit::BARE }, ..me(Posture::Standing, Outfit::BARE) };
    own.gesture.digging = digging;
    let mut body = OwnBody::new();
    let (mut eye, mut look_yaw) = (DVec3::ZERO, yaw);
    let frames = 60;
    let ahead = DVec3::new(f64::from(yaw.cos()), 0.0, f64::from(yaw.sin()));
    for frame in 0..=frames {
        let t = frame as f64 * f64::from(FRAME);
        let mut feet = FEET;
        let mut on_ground = true;
        match going {
            Going::Walking => feet += ahead * (t - 1.0) * f64::from(crate::logic::player_pose::WALKING),
            Going::Running => feet += ahead * (t - 1.0) * f64::from(crate::logic::player_pose::WALKING) * 1.5,
            Going::Jumping => {
                let up = (frames - frame) as f64 * f64::from(FRAME);
                if up < 0.3 {
                    let air = 0.3 - up;
                    feet.y += 8.0 * air - 11.0 * air * air;
                    on_ground = false;
                }
            }
            Going::Turning => look_yaw = yaw + ((t - 1.0) * 4.0) as f32,
            Going::Still => {}
        }
        if free {
            look_yaw = yaw + 1.7 * t as f32;
        }
        // The world stands round the collider where it now is: wherever a
        // walk has taken it, there is no more room behind it.
        let (clear, ground) = round_about(round, DVec3::new(feet.x, FEET.y, feet.z));
        eye = eye_over(Posture::Standing, feet, 0.0);
        body.step(
            FRAME,
            &Moment {
                feet,
                eye,
                look_yaw,
                pitch,
                on_ground,
                own: Some(&own),
                horse_yaw: None,
                ground: Some(&ground),
                clear: Some(&clear),
                free_look: free.then_some(LookingAbout { yaw, pitch, held: true }),
            },
        );
    }
    (body, eye.as_vec3(), look_yaw)
}

/// **The mechanism under "с телом проблема ... на плавных переходах да и не
/// только"**: looking down, the eye stands in front of the top edge of the
/// chest's front by `CHEST_FRONT_CLEAR` -- the one place a cut through the
/// eye hides the top of the chest from (`player_model::chest_cut`) -- at
/// every facing, with room behind or none. Measured off the drawn front
/// face, along the way the body faces.
///
/// The chest was held in the world's square, and a box as wide as the
/// collider fits that square turned off the four axes only with its middle
/// on the square's: the eye stood over the middle of the chest, and only
/// standing the body back off the collider put it in front again. With a
/// wall, a pit, a rise or a drop behind there was no room for that, and the
/// whole top of the chest was drawn -- or, where the room stepped the body
/// forward to clear a corner, a slope of it.
#[test]
fn the_eye_stands_in_front_of_the_chest_at_every_facing_room_behind_or_none() {
    for round in ROUNDS {
        for step in 0..72 {
            let yaw = (step as f32 * 5.0).to_radians();
            for degrees in [45.0f32, 75.0, 89.0] {
                let (body, eye, _) = stepped_in(round, Going::Still, yaw, -degrees.to_radians(), false, false);
                let vertices = drawn(&body);
                let ahead = Vec3::new(body.facing.cos(), 0.0, body.facing.sin());
                // The front face's top edge: its two highest corners.
                let top = vertices[20..24].iter().map(|v| v.y).fold(f32::MIN, f32::max);
                let front = vertices[20..24].iter().filter(|v| v.y > top - 1e-3).map(|v| (eye - *v).dot(ahead)).fold(f32::MAX, f32::min);
                assert!(
                    front >= CHEST_FRONT_CLEAR - 2e-3,
                    "{round:?}, facing {} degrees, looking {degrees} down: the eye is {front} in front of the chest's front",
                    step * 5
                );
            }
        }
    }
}

/// Whether any face of the chest (`vertices[..24]`, six faces of four) that
/// looks up is seen from `eye`: turned to it, not edge on, in a frame `fov`
/// high at sixteen by nine. A lid, whatever cut it.
fn lid_seen(vertices: &[Vec3], eye: Vec3, look_yaw: f32, pitch: f32, fov: f32) -> bool {
    let middle_of = |face: &[Vec3]| face.iter().copied().sum::<Vec3>() * 0.25;
    let chest = vertices[..24].iter().copied().sum::<Vec3>() / 24.0;
    vertices[..24].chunks(4).any(|face| {
        let normal = (face[1] - face[0]).cross(face[2] - face[0]).normalize_or_zero();
        let middle = middle_of(face);
        // Outward, whichever way the face is wound.
        let normal = if normal.dot(middle - chest) < 0.0 { -normal } else { normal };
        normal.y > 0.2 && normal.dot(eye - middle) > 0.0 && seen(face, eye, look_yaw, pitch, fov)
    })
}

/// "По центру плоская синяя плита": the owner's look down, at sixteen by
/// nine, at the fields the settings offer -- standing, walking, running, at
/// the top of a jump, turning, crouched at a dig and looking round with the
/// free look, at facings on and off the axes, in the open and with a wall, a
/// rise, a drop or a pit round them. No face of the chest that looks up is
/// seen, and the chest's front still is.
#[test]
fn looking_down_with_no_room_behind_no_top_of_the_chest_is_seen() {
    let mut fronts = 0;
    for round in ROUNDS {
        for yaw_deg in [0.0f32, 20.0, 30.0, 45.0, 70.0, 135.0, 250.0] {
            let yaw = yaw_deg.to_radians();
            for degrees in [60.0f32, 75.0, 89.0] {
                let pitch = -degrees.to_radians();
                let ways = GOINGS.iter().map(|&going| (going, false, false)).chain([(Going::Still, true, false), (Going::Still, false, true)]);
                for (going, digging, free) in ways {
                    let (body, eye, look_yaw) = stepped_in(round, going, yaw, pitch, digging, free);
                    let vertices = drawn(&body);
                    for fov in [70.0f32, 90.0, 120.0] {
                        assert!(
                            !lid_seen(&vertices, eye, look_yaw, pitch, fov.to_radians()),
                            "{round:?}, facing {yaw_deg}, {going:?}{}{}, looking {degrees} down at {fov} degrees: the top of the chest is seen",
                            if digging { " at a dig" } else { "" },
                            if free { " looking round" } else { "" },
                        );
                        fronts += usize::from(vertices[20..24].iter().any(|v| in_frame(into_view(*v, eye, look_yaw, pitch), fov.to_radians())));
                    }
                }
            }
        }
    }
    assert!(fronts > 0, "looking down, the chest's front is never in the frame");
}

/// Every corner the body draws as the game's camera sees it: from the eye
/// bowed over the body (`bowed_head`), the cut through that eye -- and the
/// eye it is seen from.
fn seen_from_the_bowed_head(body: &OwnBody, eye: Vec3, look_yaw: f32, pitch: f32) -> (Vec<Vec3>, Vec3) {
    let view = eye + bowed_head(look_yaw, pitch).as_vec3();
    let (mut vertices, mut indices) = (Vec::new(), Vec::new());
    body.build_seen_from(Vec3::ZERO, view, &LightMap::new(), &mut vertices, &mut indices);
    (vertices.iter().map(|v| Vec3::from(v.position)).collect(), view)
}

/// **"Туловище + ноги как в Minecraft"**: looking down, the boots are in
/// the frame under the chest at every field the settings offer, and the
/// legs from the hips to the toes are a body's legs and not a strip --
/// standing, walking, running, at the top of a jump, turning, crouched at a
/// dig and looking round with the free look, at facings on and off the
/// axes, in the open and with a wall, a rise, a drop, a step or a pit round
/// them. And still, from the eye the picture is drawn from, no top of the
/// chest.
///
/// The body stands plumb under the eye, so the fronts of the chest and the
/// legs are one upright plane, and how much of the look the legs are is
/// that plane's distance behind the eye's plumb line over the depths of the
/// hips and the soles (`BOWED_HEAD` has the arithmetic). Kept to the
/// collider by something behind, the plane stood an eighth of a block back
/// and the legs, from the hips to the leading toe, were four degrees of the
/// look standing and as little as two and a half moving, under a chest four times
/// their height: a trapezoid of shirt with nothing under it, what the
/// owner saw in his forest. With the head bowed over them they are nine
/// and a half standing anywhere and six crouched at a dig, the least of
/// them; five and a half is asked.
///
/// Where the boots are asked for: seventy-five and eighty-nine degrees down
/// at every field, sixty at ninety and over -- both of them, but of a
/// sprint only the leading one. Fifty-five at seventy has the bottom of the
/// frame on the plumb line, and the boots are behind it however the body
/// stands: nothing of a body under the eye can be in that frame, and
/// nothing is asked of it.
#[test]
fn looking_down_the_boots_are_in_the_frame_under_the_chest_at_every_field() {
    let looks: [(f32, &[f32]); 3] = [(60.0, &[90.0, 120.0]), (75.0, &[70.0, 90.0, 120.0]), (89.0, &[70.0, 90.0, 120.0])];
    let (mut least, mut standing) = (f32::MAX, f32::MAX);
    let mut failures = Vec::new();
    for round in ROUNDS {
        for yaw_deg in [0.0f32, 20.0, 45.0, 135.0, 250.0] {
            let yaw = yaw_deg.to_radians();
            for &(degrees, fields) in &looks {
                let pitch = -degrees.to_radians();
                let ways = GOINGS.iter().map(|&going| (going, false, false)).chain([(Going::Still, true, false), (Going::Still, false, true)]);
                for (going, digging, free) in ways {
                    let (body, eye, look_yaw) = stepped_in(round, going, yaw, pitch, digging, free);
                    let (vertices, view) = seen_from_the_bowed_head(&body, eye, look_yaw, pitch);
                    let what = format!(
                        "{round:?}, facing {yaw_deg}, {going:?}{}{}, looking {degrees} down",
                        if digging { " at a dig" } else { "" },
                        if free { " looking round" } else { "" },
                    );
                    // The soles: of each leg the lowest corners -- a
                    // stride lifts one -- and of those the one furthest
                    // along the way the body faces, the toe.
                    let legs = &vertices[24..];
                    let ahead = Vec3::new(body.facing.cos(), 0.0, body.facing.sin());
                    let across = Vec3::new(-ahead.z, 0.0, ahead.x);
                    let middle = legs.iter().copied().sum::<Vec3>() / legs.len() as f32;
                    let toes = [1.0f32, -1.0].map(|side| {
                        let leg: Vec<Vec3> = legs.iter().copied().filter(|v| (*v - middle).dot(across) * side > 0.0).collect();
                        let floor = leg.iter().map(|v| v.y).fold(f32::MAX, f32::min);
                        leg.iter()
                            .copied()
                            .filter(|v| v.y < floor + 0.02)
                            .max_by(|a, b| a.dot(ahead).total_cmp(&b.dot(ahead)))
                            .expect("a boot on each side")
                    });
                    // A sprint throws the trailing foot a quarter of a
                    // block behind the hips, and from under a look down
                    // it goes out under the bottom of the frame as a
                    // runner's does: of a run, the leading boot.
                    let leading = if toes[0].dot(ahead) > toes[1].dot(ahead) { toes[0] } else { toes[1] };
                    let asked: &[Vec3] = if matches!(going, Going::Running) { &[leading] } else { &toes };
                    for &fov in fields {
                        for &toe in asked {
                            if !in_frame(into_view(toe, view, look_yaw, pitch), fov.to_radians()) {
                                let p = into_view(toe, view, look_yaw, pitch);
                                failures.push(format!("{what} at {fov} degrees: a boot is out of the frame at {:?}", on_screen(p, fov.to_radians())));
                            }
                        }
                        assert!(
                            !lid_seen(&vertices, view, look_yaw, pitch, fov.to_radians()),
                            "{what} at {fov} degrees: the top of the chest is seen from the bowed head"
                        );
                    }
                    if degrees > 85.0 {
                        // The hips: the bottom edge of the chest's front.
                        let mut front = vertices[20..24].to_vec();
                        front.sort_by(|a, b| a.y.total_cmp(&b.y));
                        let hips = (front[0] + front[1]) * 0.5;
                        let legs_seen = toes.iter().map(|toe| (hips - view).angle_between(*toe - view).to_degrees()).fold(0.0, f32::max);
                        least = least.min(legs_seen);
                        if matches!(going, Going::Still) && !digging && !free {
                            standing = standing.min(legs_seen);
                        }
                        if legs_seen < 5.5 {
                            failures.push(format!("{what}: the legs are {legs_seen} degrees of the look"));
                        }
                    }
                }
            }
        }
    }
    println!("looking straight down, the legs are at least {least} degrees of the look, standing {standing}");
    assert!(failures.is_empty(), "{} looks down without the legs:
{}", failures.len(), failures.join("
"));
}

/// **A body standing still on the edge of a block, with the half-block lip
/// behind it, stands on the floor the collider stands on**, at every look
/// down -- not half a block under it on the lip.
///
/// The owner's forest, measured in the game: the collider on the edge of a
/// block, its middle already a seventh of a block past the edge over the
/// generator's half-block lip, held up by the strip of it still over the
/// block, and both soles -- the body stands behind the eye, and back off
/// the collider -- over the lip. The hips came down for a foot over lower
/// ground, and the whole figure went half a block under an eye that did
/// not: a look down found the top of the chest 0.81 under the eye instead
/// of 0.31 and the legs in the ferns of the step, a small flat trapezoid
/// with nothing under it (`ground_under_soles`).
#[test]
fn a_still_body_on_the_edge_of_a_step_stands_on_the_floor_the_collider_does() {
    let own = me(Posture::Standing, Outfit::BARE);
    // Facing +x; the block it stands on runs out a seventh of a block
    // ahead of the collider's middle, and behind that is the lip.
    let edge = FEET.x + 0.15;
    let ground = move |low: DVec3, high: DVec3| {
        let at = if high.x > edge { FEET.y } else { FEET.y - 0.5 };
        (low.y <= at && high.y >= at).then_some(at)
    };
    let clear = |_: DVec3, _: DVec3| true;
    for degrees in [60.0f32, 75.0, 89.0] {
        let mut body = OwnBody::new();
        for _ in 0..60 {
            body.step(
                FRAME,
                &Moment {
                    feet: FEET,
                    eye: eye_over(Posture::Standing, FEET, 0.0),
                    look_yaw: 0.0,
                    pitch: -degrees.to_radians(),
                    on_ground: true,
                    own: Some(&own),
                    horse_yaw: None,
                    ground: Some(&ground),
                    clear: Some(&clear),
                    free_look: None,
                },
            );
        }
        let vertices = drawn(&body);
        let soles = vertices[24..].iter().map(|v| v.y).fold(f32::MAX, f32::min);
        let floor = FEET.y as f32;
        assert!(
            (soles - floor).abs() < 0.02,
            "looking {degrees} down: the soles are {} off the floor the collider stands on",
            soles - floor
        );
    }
}

/// **Looked down at, each leg ends in a foot standing on the ground under
/// it**: a toe a tenth of a block and more out in front of the shin, its
/// top facing up at the bowed head and in the frame at every field, its
/// sole on whatever is under the heel -- in the open, against a wall, at
/// the top of a rise or a drop, over a step and in a pit, on and off the
/// axes.
///
/// "Всё ещё видно срез ног": a shin is a box to the ground, and from the
/// eye -- in front of the legs and over them -- the end of a leg is the
/// bottom edge of its front, a column stopping square, with the ground
/// further on. A foot is what says a leg stands on something
/// (`player_model::FOOT_AHEAD`); a sole on its ground is what makes it so
/// (`player_pose::Rig::reach`).
#[test]
fn looked_down_at_each_leg_ends_in_a_foot_on_the_ground_under_it() {
    let mut failures = Vec::new();
    for round in ROUNDS {
        let (_, ground) = round_about(round, FEET);
        for yaw_deg in [0.0f32, 30.0, 180.0] {
            let yaw = yaw_deg.to_radians();
            for degrees in [75.0f32, 89.0] {
                let pitch = -degrees.to_radians();
                let (body, eye, look_yaw) = stepped_in(round, Going::Still, yaw, pitch, false, false);
                let (vertices, view) = seen_from_the_bowed_head(&body, eye, look_yaw, pitch);
                let what = format!("{round:?}, facing {yaw_deg}, looking {degrees} down");
                let ahead = Vec3::new(body.facing.cos(), 0.0, body.facing.sin());
                let across = Vec3::new(-ahead.z, 0.0, ahead.x);
                let legs = &without_the_feet(&vertices)[24..];
                let middle = legs.iter().copied().sum::<Vec3>() / legs.len() as f32;
                for foot in vertices[vertices.len() - FEET_CORNERS..].chunks(24) {
                    let centre = foot.iter().copied().sum::<Vec3>() / 24.0;
                    let side = (centre - middle).dot(across).signum();
                    // The front of the shin over it.
                    let shin = legs.iter().filter(|v| (**v - middle).dot(across) * side > 0.0).map(|v| v.dot(ahead)).fold(f32::MIN, f32::max);
                    let toe = foot.iter().map(|v| v.dot(ahead)).fold(f32::MIN, f32::max);
                    if toe - shin < 0.1 {
                        failures.push(format!("{what}: a toe stands {} out of its shin", toe - shin));
                    }
                    // The top: the four highest corners, level, facing the
                    // bowed head, and in the frame.
                    let mut by_height = foot.to_vec();
                    by_height.sort_by(|a, b| b.y.total_cmp(&a.y));
                    let top = &by_height[..4];
                    let level = top.iter().map(|v| v.y).fold(f32::MIN, f32::max) - top.iter().map(|v| v.y).fold(f32::MAX, f32::min);
                    if level > 1e-3 || top.iter().all(|v| v.y >= view.y) {
                        failures.push(format!("{what}: a foot's top is not a level face under the eye"));
                    }
                    for fov in [70.0f32, 90.0, 120.0] {
                        let seen = top.iter().any(|v| in_frame(into_view(*v, view, look_yaw, pitch), fov.to_radians()));
                        if !seen {
                            failures.push(format!("{what} at {fov} degrees: a foot's top is out of the frame"));
                        }
                    }
                    // The sole on the ground under the heel, which is in
                    // the shin.
                    let heel = foot.iter().copied().filter(|v| v.dot(ahead) < foot.iter().map(|v| v.dot(ahead)).fold(f32::MAX, f32::min) + 1e-3).sum::<Vec3>() / 4.0;
                    let sole = foot.iter().map(|v| v.y).fold(f32::MAX, f32::min);
                    let under = ground(DVec3::new(f64::from(heel.x) - 0.01, FEET.y - 1.0, f64::from(heel.z) - 0.01), DVec3::new(f64::from(heel.x) + 0.01, FEET.y + 0.6, f64::from(heel.z) + 0.01));
                    match under {
                        Some(under) if (f64::from(sole) - under).abs() < 0.02 => {}
                        _ => failures.push(format!("{what}: a sole is at {sole}, the ground under its heel at {under:?}")),
                    }
                }
            }
        }
    }
    assert!(failures.is_empty(), "{} feet not standing:\n{}", failures.len(), failures.join("\n"));
}

/// **Looking down, the front of the chest runs on out of the bottom of the
/// frame**: its top edge is never in the picture, at any field the settings
/// offer, standing, walking, running, jumping and at a dig, in the open and
/// with a wall, a rise, a drop, a step or a pit about.
///
/// "Всё ещё видно срез тела": the top edge of the chest's front was 0.31
/// under the eye, and at a field of a hundred and twenty a look straight
/// down -- or one of sixty degrees with a wall behind -- had it across the
/// bottom of the frame, the body ending square and the grass going on past
/// it (`player_model::CHEST_UNDER_EYE`). Its top is cut away along a plane
/// through the eye and is never seen (`the_top_of_the_chest_is_never_seen_at_any_field_of_view`);
/// this is the edge where the front stops.
#[test]
fn looking_down_the_front_of_the_chest_runs_out_of_the_bottom_of_the_frame() {
    let mut failures = Vec::new();
    let mut nearest = f32::MAX;
    for round in ROUNDS {
        for yaw_deg in [0.0f32, 20.0, 45.0, 135.0, 250.0] {
            let yaw = yaw_deg.to_radians();
            for degrees in [45.0f32, 60.0, 75.0, 89.0] {
                let pitch = -degrees.to_radians();
                // Not a head turned on a still body: looking over the
                // shoulder, the frame looks across the chest from its side,
                // where the top of its front is the line of the shoulders.
                let ways = GOINGS.iter().filter(|going| !matches!(going, Going::Turning)).map(|&going| (going, false, false)).chain([(Going::Still, true, false)]);
                for (going, digging, free) in ways {
                    let (body, eye, look_yaw) = stepped_in(round, going, yaw, pitch, digging, free);
                    let (vertices, view) = seen_from_the_bowed_head(&body, eye, look_yaw, pitch);
                    // The chest's front (its last face), and of it the top
                    // edge, walked along.
                    let mut front = vertices[20..24].to_vec();
                    front.sort_by(|a, b| b.y.total_cmp(&a.y));
                    let (a, b) = (front[0], front[1]);
                    for fov in [70.0f32, 90.0, 120.0] {
                        let fov = fov.to_radians();
                        let edge_in = (0..=8).map(|i| a.lerp(b, i as f32 / 8.0)).any(|p| in_frame(into_view(p, view, look_yaw, pitch), fov));
                        if edge_in {
                            failures.push(format!(
                                "{round:?}, facing {yaw_deg}, {going:?}{}{}, looking {degrees} down at {}: the top of the chest's front is in the frame",
                                if digging { " at a dig" } else { "" },
                                if free { " looking round" } else { "" },
                                fov.to_degrees()
                            ));
                        }
                    }
                    // How far past the plumb line the edge is, straight down.
                    if degrees > 85.0 {
                        let middle = (a + b) * 0.5 - view;
                        nearest = nearest.min(Vec2::new(middle.x, middle.z).length().atan2(-middle.y).to_degrees());
                    }
                }
            }
        }
    }
    println!("looking straight down, the top of the chest's front is at least {nearest} degrees past the plumb line");
    assert!(failures.is_empty(), "{} looks see the chest end:\n{}", failures.len(), failures.join("\n"));
}
