//! **The player's own body, seen from inside it.**
//!
//! "Сделай так, чтобы было видно тело от первого лица": a look down used to
//! find the grass under an eye with nothing beneath it -- no legs, no
//! boots, the iron greaves just bought nowhere to be seen. Now it finds the
//! figure everybody else sees: the same boxes (`player_model`), the same
//! clocks (`player_pose::Animator`), the same skin and clothes, walking,
//! crouching to a dig, sitting, astride, swimming, lying in bed, crawling.
//!
//! ## Three ways it could have been done
//!
//! * *A model of its own for the first person*, legs and a belly built for
//!   the view. Rejected: a second figure is a second answer to "what am I
//!   wearing", and the first garment added to one and not the other is a
//!   body that disagrees with itself.
//! * *The whole figure, head and arms and all.* Rejected: the eye is in the
//!   head, and the arms are `logic::hand`'s, drawn in view space at a size
//!   chosen against the frame -- a second pair off the shoulders would be
//!   two right hands, one a frame late. See
//!   `player_model::drawn_in_first_person`.
//! * **The other players' figure, less the head and the arms, put under the
//!   eye (chosen).** Dressed and postured from the player's own line as the
//!   others are sent it (`ServerMessage::YourFigure`,
//!   `RemotePlayers::own_state`) -- the skin is the server's to give, and
//!   nothing else on the client knows it; moved by the client's own
//!   prediction, which is where the eye is. Placed by `player_model::first_person_feet`, which says why it
//!   is a little behind the eye and never above it.
//!
//! ## What it is not drawn for
//!
//! A camera that is not the player's: the menu's backdrop, a death, a
//! placed eye (`PRIMITIVE_EYE`) -- and the switch, «ТЕЛО ОТ ПЕРВОГО ЛИЦА»
//! (`ClientSettings::first_person_body`), with
//! `PRIMITIVE_FIRST_PERSON_BODY=0/1` over it for a before-and-after taken
//! without a menu. The game has no third-person camera, so there is no view
//! in which this and a whole figure of the same player could both be drawn.

use std::f32::consts::PI;
use std::sync::OnceLock;

use glam::{DVec3, Vec2, Vec3};

use primitive_shared::lighting::LightMap;
use primitive_shared::protocol::{PlayerState, Posture};

use crate::logic::player_pose::{Animator, Drive, Pose, Rig};
use crate::net::remote_players::ActorVertex;

/// **A step this long in one frame is a jump of the body, not a walk**, in
/// blocks a second: a respawn, a teleport, the server putting a sleeper in
/// a bed. Ten times a sprint. Read as a walk it would be a stride clock
/// spun a dozen times in one frame.
const NOT_A_WALK: f64 = 60.0;

/// How far above the feet the body is lit from: the chest, as another
/// player is (`remote_players::CHEST`).
const CHEST: f64 = 0.9;

/// What one frame tells the body.
#[derive(Debug, Clone, Copy)]
pub struct Moment<'a> {
    /// Where the physics has the feet, and where the eye is drawn from.
    pub feet: DVec3,
    pub eye: DVec3,
    /// Where the eye looks.
    pub look_yaw: f32,
    pub pitch: f32,
    pub on_ground: bool,
    /// The player's own line as the others are sent it
    /// (`ServerMessage::YourFigure`), or nothing before the first.
    pub own: Option<&'a PlayerState>,
    /// The horse under them as this client predicts it, if any: its yaw.
    pub horse_yaw: Option<f32>,
}

/// The body's clocks, and the moment they were last stepped to.
#[derive(Debug, Default)]
pub struct OwnBody {
    animator: Animator,
    rig: Rig,
    /// The pose to draw, or nothing: before the server has said who this
    /// player is, and while they lie dead.
    pose: Option<Pose>,
    last_feet: Option<DVec3>,
    feet: DVec3,
    eye: DVec3,
    look_yaw: f32,
    pitch: f32,
}

/// The setting, or what `PRIMITIVE_FIRST_PERSON_BODY` (`0` or `1`) says
/// over it -- a phone cannot be driven through a menu, and a measurement
/// with the body and without it has to differ in this one thing.
pub fn wanted(setting: bool) -> bool {
    static FORCED: OnceLock<Option<bool>> = OnceLock::new();
    FORCED
        .get_or_init(|| match std::env::var("PRIMITIVE_FIRST_PERSON_BODY").as_deref() {
            Ok("0") => Some(false),
            Ok("1") => Some(true),
            _ => None,
        })
        .unwrap_or(setting)
}

/// **Which way the body faces when that is not the look's to say**, as the
/// others are shown it: astride, the horse's way, at once -- a body easing
/// round behind a turning horse is legs through its flanks; in bed, along
/// the bed with the head on the pillow (the snapshot's yaw is the head's
/// way, `RemotePlayer::follow`), however the sleeper looks about.
fn fixed_facing(own: &PlayerState, horse_yaw: Option<f32>) -> Option<f32> {
    match own.posture {
        Posture::Mounted => Some(horse_yaw.unwrap_or(own.yaw)),
        Posture::Lying => Some(own.yaw + PI),
        _ => None,
    }
}

impl OwnBody {
    pub fn new() -> Self {
        Self::default()
    }

    /// One frame of the body's clocks. Stepped whether it is drawn or not,
    /// so switching it on mid-walk shows a walk and not a figure starting
    /// from rest.
    pub fn step(&mut self, dt: f32, moment: &Moment) {
        let dt = dt.max(0.0);
        let Some(own) = moment.own.filter(|own| own.posture != Posture::Fallen) else {
            // Dead or not yet anybody: nothing drawn, and the clocks start
            // over, so the body that gets up is not easing out of a death.
            *self = OwnBody::default();
            return;
        };
        // How fast the feet are going, out of where they were: the
        // physics zeroes a rider's own velocity and a deck carries a
        // standing one, and the stride is what the ground covered says.
        let moved = self.last_feet.map_or(DVec3::ZERO, |last| moment.feet - last);
        let velocity = if dt > 0.0 && moved.length() < NOT_A_WALK * f64::from(dt) {
            (moved / f64::from(dt)).as_vec3()
        } else {
            Vec3::ZERO
        };
        self.last_feet = Some(moment.feet);
        let facing = fixed_facing(own, moment.horse_yaw);
        let arms = primitive_shared::protocol::Arms::from_wire(own.arms);
        let look_yaw = match own.posture {
            // A seat faces its own way (`players::snapshot`'s
            // `seat_facing`), and the body sits facing it whatever the eye
            // turns to.
            Posture::Sitting => own.yaw,
            _ => facing.unwrap_or(moment.look_yaw),
        };
        let drive = Drive {
            look_yaw,
            pitch: moment.pitch,
            velocity: Vec2::new(velocity.x, velocity.z),
            rise: velocity.y,
            on_ground: moment.on_ground,
            posture: own.posture,
            outfit: own.outfit,
            working: own.gesture.digging,
            guard: arms.guard,
            shield: arms.shield(),
            draw: arms.draw,
            limp: f32::from(own.limp) / 255.0,
            limp_left: own.limp_left,
            // The one crouch the game has, by the rule another player's is
            // drawn by (`RemotePlayer::follow`): down at work at the feet.
            crouch: own.gesture.digging && moment.pitch < -0.95,
            skin: own.skin,
        };
        self.animator.step(dt, &drive);
        self.rig = self.animator.shown(dt);
        let mut pose = Pose {
            outfit: own.outfit,
            posture: own.posture,
            skin: own.skin,
            limp: drive.limp,
            limp_left: own.limp_left,
            ..self.animator.pose()
        };
        if let Some(yaw) = facing {
            pose.yaw = yaw;
        }
        self.pose = Some(pose);
        self.feet = moment.feet;
        self.eye = moment.eye;
        self.look_yaw = moment.look_yaw;
        self.pitch = moment.pitch;
    }

    /// The pose last stepped to, if there is a body to draw: what the tests
    /// and the scenarios ask; the frame only draws it.
    #[cfg(test)]
    pub fn pose(&self) -> Option<&Pose> {
        self.pose.as_ref()
    }

    /// The body, appended to the actor mesh, measured from `origin` and lit
    /// where it stands -- `build_actor_mesh_into`'s terms for everybody else.
    pub fn build_into(&self, origin: Vec3, light: &LightMap, vertices: &mut Vec<ActorVertex>, indices: &mut Vec<u32>) {
        let Some(pose) = self.pose.as_ref() else {
            return;
        };
        let first = vertices.len();
        let origin = origin.as_dvec3();
        crate::logic::player_model::append_first_person(
            pose,
            &self.rig,
            (self.feet - origin).as_vec3(),
            (self.eye - origin).as_vec3(),
            self.look_yaw,
            self.pitch,
            vertices,
            indices,
        );
        let (sky, block) = crate::logic::entities::sampled_light(self.feet + DVec3::Y * CHEST, light);
        let word = crate::engine::mesh::pack_light(sky, block, 3, 0);
        for vertex in &mut vertices[first..] {
            vertex.light = word | (vertex.light & crate::net::remote_players::SKIN_BITS);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logic::player_model::{drawn_in_first_person, FIRST_PERSON_CLEAR, PARTS};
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
                &Moment { feet: FEET, eye, look_yaw, pitch, on_ground: true, own: Some(&own), horse_yaw: Some(0.4) },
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
    fn the_head_and_the_arms_are_never_part_of_the_first_person_body() {
        let left_out: Vec<&str> =
            PARTS.iter().enumerate().filter(|&(i, _)| !drawn_in_first_person(i)).map(|(_, p)| p.name).collect();
        assert_eq!(left_out, ["head", "arm right", "forearm right", "arm left", "forearm left"]);
        // ...and a helmet, which is drawn on the head and nowhere else, adds
        // nothing to it in any posture: a band of it would be the head.
        for posture in POSTURES {
            let (_, bare, _) = settled(posture, Outfit::BARE, 0.0, 0.0);
            let (_, capped, _) = settled(posture, helmeted(), 0.0, 0.0);
            assert!(!bare.is_empty(), "{posture:?}: no body drawn at all");
            assert_eq!(bare.len(), capped.len(), "{posture:?}: a helmet put something on the first-person body");
            // Five boxes of twenty-four corners: a torso and four halves of
            // legs -- less the open top of a seated chest
            // (`player_model::append_first_person`).
            let open = if matches!(posture, Posture::Sitting | Posture::Mounted) { 4 } else { 0 };
            assert_eq!(bare.len(), 5 * 24 - open, "{posture:?}: the body is not the torso and the legs");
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

    #[test]
    fn looking_straight_down_the_boots_are_near_the_middle_and_the_belly_below_them() {
        let (_, vertices, eye) = settled(Posture::Standing, Outfit::BARE, 0.0, -std::f32::consts::FRAC_PI_2);
        let eye = eye.as_vec3();
        // Degrees behind the plumb line, toward the bottom of the view.
        let behind = |v: &Vec3| ((eye.x - v.x).atan2(eye.y - v.y)).to_degrees();
        let soles: Vec<f32> = vertices.iter().filter(|v| v.y < FEET.y as f32 + 0.01).map(behind).collect();
        let nearest = soles.iter().copied().fold(f32::MAX, f32::min);
        assert!((3.0..15.0).contains(&nearest), "the boots are {nearest} degrees from the middle of a look straight down");
        // The front of the body all in front of the eye's plumb line... and
        // inside half the default view (thirty-five degrees) for the belly.
        let belly = vertices.iter().filter(|v| (eye.y - v.y) > 0.5 && (eye.y - v.y) < 0.9).map(behind).fold(f32::MAX, f32::min);
        assert!(belly < 35.0, "the belly is {belly} degrees down a look straight down, out of the view");
        assert!(vertices.iter().all(|v| behind(v) > 0.0), "a corner of the body is ahead of the eye looking straight down");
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
            body.step(FRAME, &Moment { feet, eye, look_yaw, pitch: 0.0, on_ground: true, own: Some(&own), horse_yaw: None });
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
            &Moment { feet: FEET, eye: FEET, look_yaw: -2.0, pitch: 0.0, on_ground: true, own: Some(&sleeper), horse_yaw: None },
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
            body.step(FRAME, &Moment { feet: FEET, eye, look_yaw: 0.0, pitch: -1.3, on_ground: true, own: Some(&own), horse_yaw: None });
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
        let moment = |own| Moment { feet: FEET, eye: FEET, look_yaw: 0.0, pitch: 0.0, on_ground: true, own, horse_yaw: None };
        body.step(FRAME, &moment(None));
        assert!(body.pose().is_none());
        let dead = me(Posture::Fallen, Outfit::BARE);
        body.step(FRAME, &moment(Some(&dead)));
        assert!(body.pose().is_none());
        let (mut vertices, mut indices) = (Vec::new(), Vec::new());
        body.build_into(Vec3::ZERO, &LightMap::new(), &mut vertices, &mut indices);
        assert!(vertices.is_empty());
    }
}
