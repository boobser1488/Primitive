//! **The player's own body, seen from inside it.**
//!
//! "Сделай так, чтобы было видно тело от первого лица": a look down used to
//! find the grass under an eye with nothing beneath it -- no legs, no
//! boots, the iron greaves just bought nowhere to be seen. Now it finds the
//! figure everybody else sees: the same boxes (`player_model`), the same
//! clocks (`player_pose::Animator`), the same skin and clothes, walking,
//! crouching to a dig, sitting, astride, swimming, lying in bed, crawling --
//! the legs, and the chest over them while upright
//! (`player_model::drawn_in_first_person` says why and how).
//!
//! ## Three ways it could have been done
//!
//! * *A model of its own for the first person*, legs and a belly built for
//!   the view. Rejected: a second figure is a second answer to "what am I
//!   wearing", and the first garment added to one and not the other is a
//!   body that disagrees with itself.
//! * *The whole figure, head and arms and all.* Rejected: the eye is in the
//!   head. The arms are drawn, but not as the others' hang: held out, with
//!   what is held in the right fist (`OwnBody::build_hands_into`) and moved
//!   by the hand's clocks, so there is one pair and it holds the tool. See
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

use glam::{DVec3, Mat3, Mat4, Vec2, Vec3};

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
#[derive(Clone, Copy)]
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
    /// **The world under the feet**: the top of the highest floor in a box,
    /// min and max corners (`physics::ground_under`), or nothing where
    /// nobody can say -- a test, a photograph of open grass.
    pub ground: Option<&'a dyn Fn(DVec3, DVec3) -> Option<f64>>,
    /// **Whether a box of the world has nothing solid in it**, min and max
    /// corners (`physics::clear_of_solids`), or nothing where nobody can
    /// say: what lets the body the eye sees stand off the collider, and
    /// only into air (`SETBACK`).
    pub clear: Option<&'a dyn Fn(DVec3, DVec3) -> bool>,
    /// Looking about without turning (`logic::free_look`), and the way the
    /// keys steer meanwhile: the body turns to that, not to the look.
    pub free_look: Option<f32>,
    /// **How high the frame is**, in radians: the player's own field, whose
    /// bottom edge the top of the chest is kept under
    /// (`lid_out_of_the_frame`).
    pub fov_y: f32,
}

/// How far the chest the sun sees bows from the hips looking straight
/// down, in radians (`build_shadow_into`).
const BOW: f32 = 0.35;

// **The chest the eye sees stands upright on the hips, whatever the look.**
// It used to lean back from them by a third of a right angle as the look
// went down (`RECLINE`, 0.6 rad), so that a box's front -- the lacing, the
// belt -- faced an eye over it rather than a plate of its top. The owner
// saw what that cost: "корпус неестественно выгибается назад и проходит
// сквозь блоки". A chest twelve units tall leaned that far puts its top
// four tenths of a block behind the hips, which is past the collider's
// back -- through the wall a player stands against, into the bank behind
// a player looking down into a pit -- and a person looking at their feet
// bows, they never arch. Upright, the chest is the figure everybody else
// sees, it stands over the hips the collider holds
// (`the_first_person_chest_never_leaves_the_collider`), and what the eye
// finds looking down is the top of a chest and the boots ahead of it, the
// way a look down at one's own front finds it.

/// **How far forward of the hips the legs stand under a look down**, in
/// radians at the hip, for the first-person body on its feet.
///
/// Straight legs straight under the eye are two squares looking down -- the
/// tops of the thighs, the boots hidden under them -- and set ahead of the
/// eye, two slabs of their own backs. A person sees the fronts of their
/// shins and the toes of their boots, because their feet are a little ahead
/// of their hips. A fifth of a radian was enough while the hips stood under
/// the eye; set back behind it for the chest (`player_model::EYE_OVER_CHEST`),
/// the knees and the boots' toes show past the belt at a third, and every
/// sole is still over the collider (the toes end 0.23 ahead of its middle,
/// against its 0.3).
///
/// **And a third was two boxes standing out in front of the body** ("ноги
/// тоже неправильные"): the legs of somebody bracing, not standing. With the
/// body the eye sees thinned (`player_model::FIRST_PERSON_DEPTH`) the
/// boots' toes and the knees show past its front with the legs nearly under the hips, as the figure
/// everybody else sees stands.
const STANCE: f32 = 0.12;

/// **How far the body the eye sees stands back from where the collider
/// holds it**, in blocks along the look across the ground, by how far the
/// look is under the level, in degrees. Negative is forward. Only ever into
/// air (`OwnBody::setback_room`), and eased (`SETBACK_RATE`).
///
/// "Грудь при взгляде вниз уходит за нижний край кадра": the first answer
/// asked for was to let the body further *back* off the collider, and the
/// arithmetic says that is the wrong way for a look at 45 to 60 degrees. The
/// bottom edge of the frame is a ray `pitch + fov / 2 - 90` degrees past the
/// plumb line -- at the owner's hundred degrees, five past it looking down
/// 45 and twenty past it looking down 60 -- and a point a depth `d` under
/// the eye and `b` behind its plumb line is in the frame only while
/// `atan(b / d)` is under that. The chest's front stood an eighth of a block
/// behind the plumb line, a third of a block under the eye: 21 degrees, out
/// of the frame at 60 and nowhere near it at 45. Set back further it is
/// further out. So the body comes *forward* through the middle looks, until
/// the belly and the chest's front are in the bottom of the frame -- and
/// goes back only under a look nearly straight down, where every ray is in
/// the frame and further back is more of the chest's front and less of its
/// top: the lid the owner called a box.
///
/// Level to thirty degrees down it stands where it always did: nothing of
/// it is in the frame there (`looking_ahead_the_body_stays_out_of_the_view`).
const SETBACK: [(f32, f32); 5] = [(30.0, 0.0), (45.0, -0.11), (60.0, -0.09), (75.0, 0.02), (90.0, 0.08)];

/// How quickly the setback follows the look, a second: a few frames, so a
/// look swept down slides the body rather than snapping it. A wall that
/// takes the room away is obeyed at once, not eased into.
const SETBACK_RATE: f32 = 12.0;

/// How far under the floor the ground under a body set off the collider is
/// looked for, in blocks: a body is never stood out over a drop.
const SETBACK_FLOOR: f64 = 0.1;

// **The arms and what they hold are a view model** ("руки странные"): built
// in a space of the eye's own, levelled -- x to the right, y up, z back, in
// blocks -- then turned with the look as a whole, the way a chest turns
// with a head, and drawn as if through the hand's fixed seventy-degree field
// whatever the player's slider says (`renderer::HAND_FOV_Y`).
//
// Three ways were weighed:
//
// * *The fists placed on the body*, ahead of its shoulders, lowered as the
//   look went down -- what this replaced. Under a look straight down the
//   shoulders are under the eye and the upper arms filled the frame's
//   edges like two wings ("крылья"); at a hundred degrees every arm was
//   stretched to the frame's corners.
// * *A second camera and a pass of its own* for the arms. Rejected: the
//   hand already has its own slice of the depth range
//   (`renderer::HAND_DEPTH_SLICE`), and the field is one scale on two axes
//   of the eye's space -- the same picture for no pass at all.
// * **The view-model figure's arms, posed at a level look, then carried by
//   one matrix** (chosen): the turn of the look, and a widening of the
//   eye's two screen axes by `tan(fov / 2) / tan(HAND_FOV_Y / 2)`, which is
//   exactly the projection at seventy degrees drawn through the player's.
//   The figure is the one everybody else is drawn as -- the same skin, the
//   same sleeves -- and what is held is in its right fist.

/// **Where the right fist rests**, in the view model's space: low in the
/// bottom right quarter of the frame, seven tenths of a block out.
///
/// "Руки всегда подняты": it was a fifth of the frame higher, held up at the
/// height of something being looked at, and the left the same on the other
/// side -- two arms raised to the middle of the frame whatever the player
/// did. The owner's picture of a first-person arm has the right fist low on
/// the right and the left arm no more than its end at the bottom left
/// corner, at rest: arms let down, not presented.
const HELD_AT: Vec3 = Vec3::new(0.30, -0.28, -0.70);

/// Where the left fist rests with nothing to do: low at the bottom left,
/// most of the arm under the frame (see `HELD_AT`).
const REST_LEFT: Vec3 = Vec3::new(-0.42, -0.42, -0.64);

/// Where the left fist carries a bow it is not drawing: low and in front,
/// the stave standing in the frame's bottom left.
const BOW_CARRIED: Vec3 = Vec3::new(-0.36, -0.28, -0.66);

/// **Which way each arm comes into the frame from**, in the view model's
/// space: the arm's one straight box is stood off where its fist rests,
/// this way, by the whole of its reach -- the right one with the tool, the
/// left one at rest, the left one holding a bow out, the right one drawing
/// it (from `DRAWING_ARM_NOCKING` at the start of a draw to
/// `DRAWING_ARM_FROM` at its end). Mostly from below and behind, so each
/// arm runs in from its bottom corner up towards the middle and its free
/// end, the top of the box past the shoulder, is off the frame's edge
/// (`the_arms_come_into_the_frame_whole_from_off_its_edges`).
///
/// What this replaced, each photographed: the fists put in front of the
/// body's own shoulders, which under a look down were under the eye and
/// spread the upper arms across the frame's sides like wings ("крылья");
/// the forearms alone stood off their fists, which ended in the frame in a
/// flat cut at the elbow ("обрубки"); whole jointed arms, which were a heap
/// of four boxes as wide as the frame ("руки огромные, смятые"); arms from
/// the side, which lay across the bottom of the frame like hands on the hips
/// ("руки будто стоят на поясе").
const RIGHT_ARM_FROM: Vec3 = Vec3::new(0.45, -0.60, 0.65);
const LEFT_ARM_FROM: Vec3 = Vec3::new(-0.45, -0.60, 0.65);
const BOW_ARM_FROM: Vec3 = Vec3::new(-0.65, -0.55, 0.50);
/// The arm carrying a bow comes in more from the side than a resting one,
/// so the stave's lower limb hangs below the fist and not down the arm.
const BOW_CARRIED_FROM: Vec3 = Vec3::new(-0.65, -0.62, 0.45);
const DRAWING_ARM_FROM: Vec3 = Vec3::new(0.55, -0.75, 0.35);
/// The drawing arm at the start of a draw, its fist out at the bow: steeper
/// from below, because from the grip, three quarters of a block out, an arm
/// coming in from the side as it does at full draw ends inside the frame.
const DRAWING_ARM_NOCKING: Vec3 = Vec3::new(0.17, -0.85, 0.50);

// **What is held is laid in the eye's own terms**, not in the arm's: which
// way the haft stands out of the fist and which way the head points, in the
// view model's space (`player_model::eye_held_transform`). Laid in the arm's
// frame, a tool leaned wherever the arm happened to -- down it, away from
// the eye, half of it inside the arm ("предметы тонут").

/// **A haft stands up out of the fist**, a little to the left and a little
/// away, as the sword in the owner's picture does: its length is seen, not
/// foreshortened down the line of sight.
const HAFT_UP: Vec3 = Vec3::new(-0.22, 1.0, -0.30);
/// ...and its head points forward and a little left, away from the eye, the
/// eye seeing the flat of the blade: "остриём чуть влево".
const HEAD_WAY: Vec3 = Vec3::new(-0.45, 0.0, -1.0);
/// **A spear is carried pointing forward and up**, and driven level along
/// the look (`SPEAR_DRIVEN`) as the thrust goes out.
const SPEAR_CARRIED: Vec3 = Vec3::new(-0.22, 0.65, -1.0);
const SPEAR_DRIVEN: Vec3 = Vec3::new(-0.24, 0.20, -1.0);
/// A thing in the palm stands upright over the knuckles, a little back
/// towards the eye, its face to it.
const PALM_UP: Vec3 = Vec3::new(0.0, 1.0, 0.25);
const PALM_ACROSS: Vec3 = Vec3::new(1.0, 0.0, 0.35);

// **A blow is decided by what is swung** ("анимации не учитывают предмет"):
// the clocks are the hand's (`hand::BodyMotion`), the movement is the
// body's, and it was one nudge for everything -- the corner view model's
// offset, a knife and a pick alike.

/// **Where a swung blow carries the fist**, at the head's arrival, for a
/// haft of `REACH_OF` length: forward, down and in towards the crosshair; and
/// how high it arcs on the way.
const BLOW_FIST: Vec3 = Vec3::new(-0.10, -0.07, -0.10);
const BLOW_ARC: f32 = 0.06;
/// **How far a swung blow tips the tool in the fist**, in radians at the
/// head's arrival, about which axis: the head goes over forward and in
/// towards the middle of the frame, as a chop goes.
const BLOW_TIP: f32 = 0.95;
const BLOW_TIP_AXIS: Vec3 = Vec3::new(-1.0, 0.0, 0.45);
/// **A longer thing swings a wider arc**: the blow's reach and tip are this
/// length's, in blocks, times the held thing's length over it -- a pick or a
/// club further than a knife -- within `REACH_SPAN`.
const REACH_OF: f32 = 0.7;
const REACH_SPAN: (f32, f32) = (0.8, 1.45);
/// **A thrust drives the fist along the look**, at full reach; drawn back it
/// comes the other way by the clock's own share.
const THRUST_FIST: Vec3 = Vec3::new(-0.05, 0.03, -0.30);
/// **A block is pushed, not swung**: where a blow or setting one down takes
/// the fist, and how far the block tips forward as it is set.
const PUSH_FIST: Vec3 = Vec3::new(-0.05, 0.02, -0.17);
const PLACE_FIST: Vec3 = Vec3::new(-0.06, -0.06, -0.18);
const PLACE_TIP: f32 = 0.35;
/// **An empty fist or a thing in the palm punches**, straight in.
const PUNCH_FIST: Vec3 = Vec3::new(-0.08, 0.04, -0.16);
/// **A mouthful is brought to the mouth**: under the middle of the frame and
/// near the eye, the food turned to it and bobbing as it is chewed.
const MOUTH: Vec3 = Vec3::new(0.04, -0.17, -0.40);
const TO_MOUTH_TURN: f32 = 0.8;
const CHEW: f32 = 0.015;

/// **A drawn bow, laid out on the frame** ("лук натянутый"): where the
/// left fist holds the grip, left of the crosshair and a little under it,
/// the arm straight to it from the bottom left; where the right fist has
/// the string at a full draw, low on the right and near the eye. The arrow
/// runs from that fist forward along the look to the stave; the stave
/// stands nearly upright, its top a little to the left (`BOW_LEAN`); the
/// string from its tips to the right fist is to the right of the stave and
/// nearer the eye; and the arms come in from below it, so neither fist
/// stands in front of the bow. How tall the stave is, nock to nock, raised
/// or not, drawn or not -- one size; where the arrow rests, over the middle
/// of the bow fist and to its right.
///
/// **The belly away from the eye, the string towards it** ("лук повёрнут
/// не той стороной"): with the nock right of the grip and near the eye, the
/// eye sees the stave's curve away from it and the string on its right.
///
/// **One bow, one size** ("лук в руке тонет, а при стрельбе
/// увеличивается"): carried, it was a haft -- stretched to a tool's length
/// along the forearm and laid inside it -- and drawn, this picture at this
/// height. Now it is this picture whether drawn or not, carried low in the
/// left fist (`BOW_CARRIED`) and raised to `BOW_GRIP`.
const BOW_GRIP: Vec3 = Vec3::new(-0.22, -0.19, -0.78);
const BOW_NOCK: Vec3 = Vec3::new(0.10, -0.26, -0.40);
const BOW_HEIGHT: f32 = 0.66;
/// How far the stave's top leans to the left of upright, in radians: "лук
/// наклонён непонятно куда" -- it is a bow stood nearly upright in a left
/// fist, as it is held.
const BOW_LEAN: f32 = 0.32;
/// How far up the stave stands from the left fist: the fist holds it below
/// its middle, where a bow's grip is, and not at the very centre of the
/// stave -- "лук чуть выше в левой руке".
const STAVE_LIFT: f32 = 0.06;
const ARROW_REST: f32 = 0.13;
const ARROW_SIDE: f32 = 0.03;

/// What `OwnBody::build_hands_into` builds: the arms, in the figures'
/// format; what the fist holds in the terrain's (a block, a model, a torch);
/// and in the dropped items' (a tool, a bow). All three are drawn in the
/// hand's slice of the depth range.
#[derive(Default)]
pub struct FirstPersonHands {
    pub arms: (Vec<ActorVertex>, Vec<u32>),
    pub held: (Vec<crate::engine::mesh::Vertex>, Vec<u32>),
    pub items: (Vec<crate::engine::item_model::ItemVertex>, Vec<u32>),
}

impl FirstPersonHands {
    pub fn clear(&mut self) {
        self.arms.0.clear();
        self.arms.1.clear();
        self.held.0.clear();
        self.held.1.clear();
        self.items.0.clear();
        self.items.1.clear();
    }
}

// **The arms move with the body under them** ("руки статичные, всегда
// подняты"): they were carried by the camera, and the camera's own bob
// carried them with it, so on the screen they stood still through a walk, a
// run, a jump and a turn -- two boxes painted on the glass. `Sway` is what
// the body does to them relative to the view, stepped with the body's own
// clocks (`OwnBody::step`) and applied to the whole view model, arms and
// what they hold together (`Sway::carried`).

/// **The stride**: radians of the swing a block walked -- the camera's own
/// rate (`shake::RUN_PHASE_PER_BLOCK`), so the arms dip in step with the
/// view's bob and not against it -- and how far the fists sway across and
/// dip at a walk, and how far they roll.
const STRIDE_PER_BLOCK: f32 = 0.90;
const STRIDE_SWAY: f32 = 0.032;
const STRIDE_DIP: f32 = 0.028;
const STRIDE_ROLL: f32 = 0.05;
/// How quickly the stride comes and goes, a second.
const STRIDE_EASE: f32 = 6.0;
/// **A run carries the arms lower**, tipped down about the eye, the stride
/// half again as big: where the fists go and how far they tip, at a sprint.
const RUN_LOWER: Vec3 = Vec3::new(0.02, -0.06, 0.03);
const RUN_TIP: f32 = 0.10;
const RUN_SWAY: f32 = 1.5;
/// **Off the ground the arms come up a little**, for balance.
const AIR_LIFT: Vec3 = Vec3::new(0.0, 0.035, 0.0);
/// **The arms lag a look swept round** and come back after it: how quickly
/// the arms' own look follows the eye's, a second; how much of the gap they
/// trail by; and the most of a gap that counts, in radians.
const LAG_RATE: f32 = 9.0;
const LAG_SHARE: f32 = 0.3;
const LAG_MOST: f32 = 0.5;
/// **The arms have weight**: a spring under them, how stiff and how damped,
/// and how far a change of the body's upward speed throws them (blocks a
/// second of the spring per block a second of the change) -- a jump's push
/// leaves them behind, a fall lifts them, a landing drops them and they
/// settle. The most they move, down and up; a step this sudden is a respawn
/// or a teleport, not a landing.
const SPRING_STIFF: f32 = 140.0;
const SPRING_DAMP: f32 = 13.0;
const SPRING_THROW: f32 = 0.16;
const SPRING_RANGE: (f32, f32) = (-0.09, 0.07);
const SPRING_SUDDEN: f32 = 20.0;

/// The view model's own movement: see above `STRIDE_PER_BLOCK`.
#[derive(Debug, Default, Clone, Copy)]
struct Sway {
    /// The arms' own look, yaw and pitch, trailing the eye's; nothing before
    /// the first frame.
    look: Option<Vec2>,
    /// The eye's look this frame.
    eye: Vec2,
    /// Where in the stride, radians, and how much of it shows, 0..1.
    phase: f32,
    stride: f32,
    /// How much of a run, 0..1, eased; how much off the ground.
    run: f32,
    air: f32,
    /// The spring: how far it is out, up, and how fast it is going.
    lift: f32,
    lift_speed: f32,
    /// The body's upward speed last frame.
    rise: Option<f32>,
}

impl Sway {
    fn step(&mut self, dt: f32, look: Vec2, velocity: Vec3, on_ground: bool) {
        let ease = |rate: f32| 1.0 - (-dt * rate).exp();
        let across = Vec2::new(velocity.x, velocity.z).length();
        let walking = crate::logic::player_pose::WALKING;
        self.phase = (self.phase + across * dt * STRIDE_PER_BLOCK).rem_euclid(std::f32::consts::TAU);
        let striding = if on_ground && across > 0.5 { (across / walking).min(1.0) } else { 0.0 };
        self.stride += (striding - self.stride) * ease(STRIDE_EASE);
        let running = if on_ground { ((across - walking) / (walking * 0.4)).clamp(0.0, 1.0) } else { self.run };
        self.run += (running - self.run) * ease(STRIDE_EASE);
        self.air += (if on_ground { 0.0 } else { 1.0 } - self.air) * ease(STRIDE_EASE);
        // The look the arms follow, a moment late; a turn under a frame long
        // enough to be a stall is caught up, not swung through.
        let lagged = self.look.unwrap_or(look);
        let gap = Vec2::new(wrap(look.x - lagged.x), look.y - lagged.y);
        let gap = gap.clamp(Vec2::splat(-LAG_MOST), Vec2::splat(LAG_MOST));
        self.look = Some(look - gap + gap * ease(LAG_RATE));
        self.eye = look;
        // The spring, thrown by the change of the body's upward speed: the
        // eye accelerated up, the arms are left behind, and the other way.
        let change = self.rise.map_or(0.0, |rise| velocity.y - rise);
        self.rise = Some(velocity.y);
        if change.abs() < SPRING_SUDDEN {
            self.lift_speed -= change * SPRING_THROW;
        }
        let dt = dt.min(0.05);
        self.lift_speed += (-SPRING_STIFF * self.lift - SPRING_DAMP * self.lift_speed) * dt;
        self.lift = (self.lift + self.lift_speed * dt).clamp(SPRING_RANGE.0, SPRING_RANGE.1);
    }

    /// **The view model carried by the body's movement**, in its own space
    /// (x right, y up, z back, about the eye): the stride's sway, dip and
    /// roll, a run's lowering, the lift off the ground and the spring, and the
    /// whole turned back by how far the arms' look trails the eye's.
    fn carried(&self) -> Mat4 {
        let size = self.stride * (1.0 + (RUN_SWAY - 1.0) * self.run);
        let bob = Vec3::new(self.phase.sin() * STRIDE_SWAY, -self.phase.cos().abs() * STRIDE_DIP, 0.0) * size;
        let offset = bob + RUN_LOWER * self.run + AIR_LIFT * self.air + Vec3::Y * self.lift;
        let gap = self.look.map_or(Vec2::ZERO, |lagged| Vec2::new(wrap(self.eye.x - lagged.x), self.eye.y - lagged.y));
        // Turned right, the arms are left behind on the left: a turn about
        // the eye's up by the yaw it trails; looked up, they are left below.
        Mat4::from_rotation_y(gap.x * LAG_SHARE)
            * Mat4::from_rotation_x(-gap.y * LAG_SHARE - RUN_TIP * self.run)
            * Mat4::from_rotation_z(-self.phase.sin() * STRIDE_ROLL * size)
            * Mat4::from_translation(offset)
    }
}

/// An angle brought into -pi..pi.
fn wrap(angle: f32) -> f32 {
    (angle + PI).rem_euclid(std::f32::consts::TAU) - PI
}

/// **How far past the bottom of the frame the top of the chest is kept**,
/// in radians: the camera's own bob, its landing drop and its shake move the
/// view a few degrees off the look the body was placed for.
const LID_MARGIN: f32 = 0.07;

/// **The least setback that keeps the top of the chest out of the frame**,
/// in blocks along the look, for `corners` of it (`player_model::
/// first_person_chest_top`) stood from the physics' feet, an eye `eye`
/// over them looking `look_yaw` and `pitch` through a field `fov_y` high.
///
/// "Увидеть срез своих ног можно, увеличив FOV": the chest the eye sees is
/// a box with nothing on it -- no neck, no shoulders, the arms drawn apart
/// -- and its top is a lid that ends. A frame whose bottom edge looks back
/// past the plumb line (a hundred and ten degrees high, looking down more
/// than thirty-five) saw the whole lid and the grass past its back edge: a
/// slab of body cut off in the air. Under the frame's bottom plane the lid
/// is never in the picture; the chest's front face, further down and
/// further forward, still is, so a look down finds the belly and the legs
/// and never the cut. The bottom plane holds the eye's level right, so the
/// test is in the look's own upright plane: a corner `u` under the eye and
/// `f` ahead of it is out while `atan2(u, f)` is past the plane's angle
/// under the level.
pub(crate) fn lid_out_of_the_frame(corners: &[Vec3], eye: Vec3, look_yaw: f32, pitch: f32, fov_y: f32) -> f32 {
    let bottom = -pitch + fov_y * 0.5 + LID_MARGIN;
    if bottom <= 0.0 {
        return f32::MIN;
    }
    let ahead = Vec3::new(look_yaw.cos(), 0.0, look_yaw.sin());
    let slope = bottom.cos() / bottom.sin().max(1e-3);
    corners
        .iter()
        .map(|corner| {
            let d = *corner - eye;
            let under = -d.y;
            if under <= 0.0 {
                f32::MIN
            } else {
                d.dot(ahead) - under * slope
            }
        })
        .fold(f32::MIN, f32::max)
}

/// How far round a sole the ground is looked for, in blocks: half a foot's
/// length, so a foot half over the edge of a slab still stands on it.
const SOLE: f64 = 2.0 / 16.0;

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
    /// Where the soles were drawn last frame, right then left, in the world:
    /// where the ground under each foot is looked for this one.
    soles: Option<[DVec3; 2]>,
    /// How far down the look is, eased, 0..1: what bows the shadow's chest
    /// and sets the legs forward.
    down: f32,
    /// How far the body the eye sees stands back off the collider along
    /// the look, in blocks, eased (`SETBACK`).
    setback: f32,
    /// What the body's movement does to the arms (`Sway`).
    sway: Sway,
}

/// What `SETBACK` asks for at this look, between its rows.
fn wanted_setback(pitch: f32) -> f32 {
    let down = (-pitch).to_degrees();
    let mut last = SETBACK[0];
    if down <= last.0 {
        return last.1;
    }
    for row in SETBACK.iter().skip(1) {
        if down <= row.0 {
            let t = ((down - last.0) / (row.0 - last.0)).clamp(0.0, 1.0);
            let t = t * t * (3.0 - 2.0 * t);
            return last.1 + (row.1 - last.1) * t;
        }
        last = *row;
    }
    last.1
}

/// **The eye's own bow's belly and string**, for the view model's levelled
/// space `level`, raised `raised` of the way: the belly from a full draw's
/// `nock` through the `grip` when raised, straight ahead when carried; the
/// string's line the view's upright leaned `BOW_LEAN` to the left, square to
/// the belly; and how far behind the grip a full draw takes the nock.
fn eye_bow_axes(level: Mat3, grip: Vec3, nock: Vec3, raised: f32) -> (Vec3, Vec3, f32) {
    let drawn = (grip - nock).normalize();
    let belly = (level * Vec3::NEG_Z).lerp(drawn, raised).normalize();
    let upright = level * Vec3::new(-BOW_LEAN.sin(), BOW_LEAN.cos(), 0.0);
    (belly, (upright - belly * belly.dot(upright)).normalize(), (grip - nock).length())
}

/// **Where the tip of the arrow on the eye's own bow is at a full draw**, in
/// the eye's view space (x right, y up, z back) for a frame `fov_y` high:
/// where a loosed arrow is first drawn (`arms::Predicted::drawn_at`). Just
/// past the stave over the bow fist -- `player_model::EYE_ARROW_PAST` along
/// the arrow from where it rests -- and widened as the view model is.
///
/// "Стрелы летят из центра": the loosed arrow started from where the old
/// corner view model held its bow, right of the crosshair, while the bow the
/// eye saw was in the body's left fist: it left from nowhere near it.
pub fn eye_arrow_tip(fov_y: f32) -> Vec3 {
    let rest = BOW_GRIP + Vec3::new(ARROW_SIDE, ARROW_REST, 0.0);
    let tip = rest + (rest - BOW_NOCK).normalize() * crate::logic::player_model::EYE_ARROW_PAST;
    let widen = (fov_y * 0.5).tan() / (crate::engine::renderer::HAND_FOV_Y * 0.5).tan();
    Vec3::new(tip.x * widen, tip.y * widen, tip.z)
}

/// **How the eye's fist holds a thing**, by what it is: a haft (and how
/// long it is drawn, in blocks), a spear, a small thing in the palm, a block
/// or a carried model, or nothing.
#[derive(Debug, Clone, Copy, PartialEq)]
enum EyeHold {
    Haft(f32),
    Spear,
    Palm,
    Block,
    Empty,
}

fn eye_hold(held: Option<primitive_shared::types::BlockId>, models: Option<&crate::engine::texture::TextureManager>) -> EyeHold {
    use crate::logic::player_model::{Grip, EYE_ITEM_SCALE};
    let Some(block) = held.filter(|&block| block != primitive_shared::types::BLOCK_AIR) else {
        return EyeHold::Empty;
    };
    match models.and_then(|m| m.item_model(block)) {
        Some(model) => match Grip::of(block, true) {
            Grip::Block => EyeHold::Block,
            Grip::Spear => EyeHold::Spear,
            Grip::Palm => EyeHold::Palm,
            Grip::Haft | Grip::Rod => {
                let (low, high) = model.drawn_box();
                EyeHold::Haft(Vec2::new(high[0] - low[0], high[1] - low[1]).length() * EYE_ITEM_SCALE)
            }
        },
        None => EyeHold::Block,
    }
}

/// **Where the right fist goes and how what it holds turns**, by what it
/// holds and what the hand is doing: the fist's way off `HELD_AT` and a turn
/// about the fist, in the view model's space; and how far a spear is driven
/// level, 0..1. See above `BLOW_FIST`.
fn right_hand(hold: EyeHold, motion: &crate::logic::hand::BodyMotion) -> (Vec3, Mat3, f32) {
    use primitive_shared::protocol::Action;
    let s = motion.blow;
    let (mut offset, mut turn, mut drive) = (Vec3::ZERO, Mat3::IDENTITY, 0.0);
    match hold {
        EyeHold::Haft(length) => {
            let reach = (length / REACH_OF).clamp(REACH_SPAN.0, REACH_SPAN.1);
            offset += (BLOW_FIST * s + Vec3::Y * BLOW_ARC * (PI * s.min(1.0)).sin()) * reach;
            turn = Mat3::from_axis_angle(BLOW_TIP_AXIS.normalize(), BLOW_TIP * s * reach);
        }
        EyeHold::Spear => {
            offset += THRUST_FIST * motion.thrust;
            drive = (motion.thrust.abs() * 2.5).min(1.0);
        }
        EyeHold::Block => offset += PUSH_FIST * s,
        EyeHold::Palm | EyeHold::Empty => offset += PUNCH_FIST * s,
    }
    match motion.act {
        Some((Action::Place, t)) => {
            let k = (PI * t).sin();
            offset += PLACE_FIST * k;
            turn = Mat3::from_rotation_x(-PLACE_TIP * k) * turn;
        }
        Some((Action::Eat | Action::Drink, t)) => {
            let k = crate::logic::player_model::held_up(t);
            offset += (MOUTH - HELD_AT) * k + Vec3::Y * CHEW * k * (t * 4.0 * std::f32::consts::TAU).sin();
            turn = Mat3::from_rotation_y(TO_MOUTH_TURN * k) * turn;
        }
        _ => {}
    }
    (offset, turn, drive)
}

/// **Where a view-model arm's shoulder is**, in the view model's space: off
/// where its fist `rest`s, `from` that way, by a straight arm's whole reach.
pub(crate) fn view_shoulder(side: crate::logic::player_pose::Side, rest: Vec3, from: Vec3) -> Vec3 {
    rest + from.normalize() * crate::logic::player_model::arm_reach(side)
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
            ground: self.ground_under_soles(moment, own.posture),
            free_look: moment.free_look.is_some() && facing.is_none(),
            steer: moment.free_look,
        };
        self.animator.step(dt, &drive);
        self.sway.step(dt, Vec2::new(moment.look_yaw, moment.pitch), velocity, moment.on_ground);
        self.rig = self.animator.shown(dt);
        let down = ((-moment.pitch - 0.5) / 0.9).clamp(0.0, 1.0);
        self.down = down * down * (3.0 - 2.0 * down);
        if own.posture == Posture::Standing {
            // **The legs a little forward from the hips** under a look down
            // (`STANCE`); the chest bows for the sun when it is drawn
            // (`build_shadow_into`) and stands upright for the eye.
            for hip in &mut self.rig.hip {
                hip[0] += STANCE * self.down;
            }
        }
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
        // **The setback, eased towards what the look wants and never past
        // the room there is for it**: a wall that comes up behind is obeyed
        // in the frame it does, a look swept down slides the body.
        let rig = self.seen_by_the_eye();
        // **...and never less than keeps the top of the chest under the
        // frame** (`lid_out_of_the_frame`), obeyed at once rather than eased:
        // a look swept down that showed the lid for the few frames the ease
        // takes was the cut the owner saw "крутя камерой".
        let lid = match self.pose.as_ref() {
            Some(pose) if own.posture == Posture::Standing => {
                let eye = (moment.eye - moment.feet).as_vec3();
                let corners = crate::logic::player_model::first_person_chest_top(pose, &rig, Vec3::ZERO, eye, moment.look_yaw, moment.pitch);
                lid_out_of_the_frame(&corners, eye, moment.look_yaw, moment.pitch, moment.fov_y)
            }
            _ => f32::MIN,
        };
        let table = if own.posture == Posture::Standing && !drive.crouch { wanted_setback(moment.pitch) } else { 0.0 };
        let wanted = table.max(lid);
        let bounds = self.pose.as_ref().map_or((Vec3::ZERO, Vec3::ZERO), |pose| {
            crate::logic::player_model::first_person_bounds(
                pose,
                &rig,
                Vec3::ZERO,
                (moment.eye - moment.feet).as_vec3(),
                moment.look_yaw,
                moment.pitch,
            )
        });
        let target = Self::setback_room(moment, wanted, bounds);
        let eased = (self.setback + (target - self.setback) * (1.0 - (-dt * SETBACK_RATE).exp())).max(lid.min(target));
        // Off the feet the body is placed by the seat, the saddle or the
        // water, and a setback left easing out would carry a rider off it.
        self.setback = if own.posture == Posture::Standing { Self::setback_room(moment, eased, bounds) } else { 0.0 };
        let feet = self.drawn_feet();
        self.soles = self.pose.as_ref().map(|pose| {
            let eye = moment.eye.as_vec3();
            let at = crate::logic::player_model::first_person_feet(
                pose,
                &self.rig,
                Vec3::ZERO,
                eye - moment.feet.as_vec3(),
                moment.look_yaw,
                moment.pitch,
            );
            crate::logic::player_model::soles(pose, &self.rig, at).map(|sole| feet + sole.as_dvec3())
        });
    }

    /// Where the body the eye sees is stood from: the physics' feet, set
    /// back along the look by `setback`.
    fn drawn_feet(&self) -> DVec3 {
        self.feet - self.setback_offset()
    }

    /// The setback as a step across the ground, towards the look.
    fn setback_offset(&self) -> DVec3 {
        DVec3::new(f64::from(self.look_yaw.cos()), 0.0, f64::from(self.look_yaw.sin())) * f64::from(self.setback)
    }

    /// **The furthest setback towards `wanted` there is room for**, from
    /// nought: `wanted` itself if the body stood off by that much is in
    /// air and over ground, and where the room ends if it is not.
    ///
    /// Asked of the box every drawn corner of the body is in
    /// (`player_model::first_person_bounds`, `bounds`, from the physics'
    /// feet), moved by the setback, from just over the floor to the top of
    /// the chest; whatever of it is off the collider must also have a floor
    /// under it -- a body stood out over a ledge would be boots in the air.
    /// Where even the body where it stands is in a block -- a thigh turned
    /// across a corner the collider is touching -- the least step away from
    /// it that clears is taken. Nobody to ask is no setback at all, which is
    /// the body where it always stood.
    fn setback_room(moment: &Moment, wanted: f32, bounds: (Vec3, Vec3)) -> f32 {
        let Some(clear) = moment.clear else {
            return 0.0;
        };
        let half = f64::from(primitive_shared::geometry::PLAYER_HALF_WIDTH);
        let ahead = DVec3::new(f64::from(moment.look_yaw.cos()), 0.0, f64::from(moment.look_yaw.sin()));
        let top = moment.eye.y - f64::from(crate::logic::player_model::TORSO_CLEAR);
        let (low_at, high_at) = (moment.feet + bounds.0.as_dvec3(), moment.feet + bounds.1.as_dvec3());
        let fits = |setback: f32| {
            let off = -ahead * f64::from(setback);
            let low = DVec3::new(low_at.x + off.x, moment.feet.y + 0.02, low_at.z + off.z);
            let high = DVec3::new(high_at.x + off.x, top.min(high_at.y).max(moment.feet.y + 0.04), high_at.z + off.z);
            if !clear(low, high) {
                return false;
            }
            // In the air there is no floor to stand out over: a jump's body
            // kept to the collider showed the top of its chest at the top
            // of every jump looked down from.
            let Some(ground) = moment.ground.filter(|_| moment.on_ground) else {
                return true;
            };
            [(low.x, low.z, 1.0, 1.0), (high.x, low.z, -1.0, 1.0), (low.x, high.z, 1.0, -1.0), (high.x, high.z, -1.0, -1.0)].iter().all(
                |&(x, z, in_x, in_z)| {
                    let off_collider = (x - moment.feet.x).abs() > half + 1e-3 || (z - moment.feet.z).abs() > half + 1e-3;
                    // A sliver in from the corner, so the floor found is
                    // the one under the body and not the block beside it.
                    let (x, z) = (x + in_x * 0.02, z + in_z * 0.02);
                    let low = DVec3::new(x - 0.01, moment.feet.y - SETBACK_FLOOR, z - 0.01);
                    let high = DVec3::new(x + 0.01, moment.feet.y + 0.02, z + 0.01);
                    !off_collider || ground(low, high).is_some()
                },
            )
        };
        if fits(wanted) {
            return wanted;
        }
        if !fits(0.0) {
            return (1..=8)
                .flat_map(|step| [-0.01 * step as f32, 0.01 * step as f32])
                .find(|&setback| fits(setback))
                .unwrap_or(0.0);
        }
        // Halved towards nought until it fits: a wall a little way off is
        // stood against, not jumped back from.
        let (mut inside, mut outside) = (0.0f32, wanted);
        for _ in 0..6 {
            let middle = (inside + outside) * 0.5;
            if fits(middle) {
                inside = middle;
            } else {
                outside = middle;
            }
        }
        inside
    }

    /// **The ground under each foot**, in model units over the floor the
    /// collider stands on, for `Pose::ground`: looked for round where each
    /// sole was drawn last frame, from a half block over the collider's floor
    /// to a half block under it. Nothing there -- the foot is over a ledge,
    /// or nobody handed over a world -- is nought, the collider's own floor:
    /// a body on the edge of a drop stands on the edge.
    fn ground_under_soles(&self, moment: &Moment, posture: Posture) -> [f32; 2] {
        let (Some(ground), Some(soles)) = (moment.ground, self.soles) else {
            return [0.0; 2];
        };
        if !moment.on_ground || posture != Posture::Standing {
            return [0.0; 2];
        }
        let reach = f64::from(crate::logic::player_pose::GROUND_REACH) / 16.0;
        soles.map(|sole| {
            let low = DVec3::new(sole.x - SOLE, moment.feet.y - reach, sole.z - SOLE);
            let high = DVec3::new(sole.x + SOLE, moment.feet.y + reach, sole.z + SOLE);
            ground(low, high).map_or(0.0, |top| ((top - moment.feet.y) * 16.0) as f32)
        })
    }

    /// The deck under the feet turned by `turn` this frame: the body turns
    /// with it (`player_pose::Animator::carried_round`).
    pub fn carried_round(&mut self, turn: f32) {
        self.animator.carried_round(turn);
    }

    /// The pose last stepped to, if there is a body to draw: what the tests
    /// and the scenarios ask; the frame only draws it.
    #[cfg(test)]
    pub fn pose(&self) -> Option<&Pose> {
        self.pose.as_ref()
    }

    /// The rig the eye's figure is drawn in: the chest upright on the hips,
    /// neither bowed nor leaned back (see above `STANCE`).
    ///
    /// **Not even the lean the animator gives it.** A bow forward carried
    /// the chest out ahead of the boots in a crouch at a dig, a trough of
    /// tunic floating in the view; a lean back -- a blow's recoil, a swing's
    /// follow-through -- swung its top behind the collider and into the
    /// block there. The eye's view jolts with a blow on its own
    /// (`logic::arms`), so nothing the eye needs is lost with it.
    fn seen_by_the_eye(&self) -> Rig {
        Rig { lean: 0.0, ..self.rig }
    }

    /// The body, appended to the actor mesh, measured from `origin` and lit
    /// where it stands -- `build_actor_mesh_into`'s terms for everybody else.
    pub fn build_into(&self, origin: Vec3, light: &LightMap, vertices: &mut Vec<ActorVertex>, indices: &mut Vec<u32>) {
        let Some(pose) = self.pose.as_ref() else {
            return;
        };
        let first = vertices.len();
        let origin = origin.as_dvec3();
        let rig = self.seen_by_the_eye();
        crate::logic::player_model::append_first_person(
            pose,
            &rig,
            (self.drawn_feet() - origin).as_vec3(),
            (self.eye - self.setback_offset() - origin).as_vec3(),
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

    /// **The arms, and what the right hand holds in its fist**, as a view
    /// model (see above `HELD_AT`), into meshes of their own: the frame
    /// draws them in the hand's slice of the depth range
    /// (`renderer::HAND_DEPTH_SLICE`), so a wall the player stands against
    /// cuts neither the arm nor the tool in it.
    ///
    /// The fists are placed in the view model's space -- the right one with
    /// what it holds (`HELD_AT`), the left at rest (`REST_LEFT`) -- and
    /// carried from there by what the hand is doing, decided by what is held
    /// (`right_hand`): a haft's blow in an arc as wide as it is long, a
    /// spear's thrust along the look, a block pushed, a mouthful brought to
    /// the mouth. Each arm reaches for its fist from its shoulder off the
    /// frame (`view_shoulder`). A bow is in the left fist, carried low
    /// (`BOW_CARRIED`) or held out (`BOW_GRIP`) and drawn by the right
    /// (`BOW_NOCK`), the arrow's tail in its fingers. Then the whole of it is
    /// carried by the body's movement (`Sway`), turned with the look and
    /// widened to the hand's field.
    ///
    /// `to_world` is the camera's view space to the world less `origin`
    /// (`Camera::view_to_world_about`), `fov_y` the field it is drawn
    /// through; `held` what the selected slot holds.
    #[allow(clippy::too_many_arguments)]
    pub fn build_hands_into(
        &self,
        origin: Vec3,
        light: &LightMap,
        to_world: Mat4,
        fov_y: f32,
        motion: crate::logic::hand::BodyMotion,
        held: Option<primitive_shared::types::BlockId>,
        layers: &crate::engine::texture::FaceLayers,
        models: Option<&crate::engine::texture::TextureManager>,
        out: &mut FirstPersonHands,
    ) {
        use crate::logic::player_model as model;
        use crate::logic::player_pose::Side;
        let Some(pose) = self.pose.as_ref() else {
            return;
        };
        // Arms only where the chest is drawn: on the belly or the back the
        // look runs along the body and there is no "in front" to hold out.
        if !model::drawn_in_first_person(model::TORSO, pose.posture) {
            return;
        }
        let eye = to_world.transform_point3(Vec3::ZERO);
        // The view model's space, levelled: the look's yaw and none of its
        // pitch, so the fists are placed the same whatever the look.
        let ahead = Vec3::new(self.look_yaw.cos(), 0.0, self.look_yaw.sin());
        let level = Mat3::from_cols(ahead.cross(Vec3::Y), Vec3::Y, -ahead);
        let at = |v: Vec3| eye + level * v;
        // The figure the arms are drawn from: on its feet facing the look,
        // still, its neck under the eye however the body under it stands or
        // sits -- the view model is the same on a stool and on a horse.
        let mut pose = Pose {
            posture: Posture::Standing,
            yaw: self.look_yaw,
            outfit: primitive_shared::protocol::Outfit { holding: held.unwrap_or(primitive_shared::types::BLOCK_AIR), ..pose.outfit },
            ..*pose
        };
        pose.draw = 0.0;
        pose.nocked = false;
        let rig = Rig::default();
        // **One figure an arm, stood off where its fist rests the way that
        // arm comes in** (`RIGHT_ARM_FROM` and the rest), its arm one
        // straight box from the shoulder to the fist
        // (`player_model::first_person_arm_figure`). A fist carried off its
        // rest turns the arm after it from the shoulder.
        let feet = eye - Vec3::Y * primitive_shared::geometry::EYE_HEIGHT;
        let shoulders = model::first_person_shoulders(&pose, &rig, feet, eye, self.look_yaw);
        let sides = [Side::Right, Side::Left];
        let arm = |side: usize, rest: Vec3, from: Vec3, wanted: Vec3| {
            let shoulder = at(view_shoulder(sides[side], rest, from));
            let shift = shoulder - shoulders[side];
            let mut fists = [None, None];
            fists[side] = Some(at(wanted));
            model::first_person_arm_figure(&pose, &rig, feet + shift, eye + shift, self.look_yaw, 0.0, fists)
        };
        let (first_arm, first_held, first_item) = (out.arms.0.len(), out.held.0.len(), out.items.0.len());
        let mut arms: [Option<model::Figure>; 2] = [None, None];
        let bow = held.filter(|&block| primitive_shared::arms::is_bow(block)).zip(models).filter(|(block, m)| m.bow_parts(*block).is_some());
        if let Some((block, textures)) = bow {
            // **The bow, one picture at one size, in the left fist**: carried
            // low and raised to the eye as it is drawn, the string from its
            // tips to the right fist, which comes up from rest to the string
            // as the bow does.
            let bow = motion.bow.unwrap_or_default();
            let raised = bow.raised;
            let grip_at = BOW_CARRIED.lerp(BOW_GRIP, raised);
            let left = if motion.shield { None } else { arm(1, grip_at, BOW_CARRIED_FROM.lerp(BOW_ARM_FROM, raised), grip_at) };
            if let Some(left) = left {
                let fist = model::fist_of(&left, sides[1]);
                let grip = fist + level * Vec3::new(0.0, STAVE_LIFT, 0.0);
                let (belly, up, full_draw) = eye_bow_axes(level, grip, at(BOW_NOCK), raised);
                let rest = fist + level * Vec3::new(ARROW_SIDE, ARROW_REST, 0.0);
                let nock = model::append_bow_at_the_eye(
                    block,
                    bow.arrow.filter(|_| bow.draw > 0.0),
                    grip,
                    belly,
                    up,
                    rest,
                    BOW_HEIGHT,
                    bow.draw,
                    full_draw,
                    origin,
                    layers,
                    light,
                    textures,
                    &mut out.items.0,
                    &mut out.items.1,
                );
                if let Some(nock) = nock {
                    let string = level.transpose() * (nock - eye);
                    // At the string while it is drawn, and back to rest the
                    // moment it is let go: a fist left on the slack string
                    // after a shot was an arm across the middle of the frame.
                    let on_string = raised * (bow.draw * 4.0).min(1.0);
                    let wanted = HELD_AT.lerp(string, on_string);
                    let from = RIGHT_ARM_FROM.lerp(DRAWING_ARM_NOCKING.lerp(DRAWING_ARM_FROM, bow.draw), on_string);
                    arms[0] = arm(0, wanted, from, wanted);
                }
                arms[1] = Some(left);
            }
        } else {
            // The rod is the view model's: its line hangs from that tip.
            if held.is_none_or(crate::logic::hand::body_can_hold) {
                let hold = eye_hold(held, models);
                let (offset, turn, drive) = right_hand(hold, &motion);
                arms[0] = arm(0, HELD_AT, RIGHT_ARM_FROM, HELD_AT + offset);
                if let (Some(block), Some(right)) = (held, arms[0].as_ref()) {
                    let fist = model::fist_of(right, sides[0]);
                    let (along, across) = match hold {
                        EyeHold::Spear => (SPEAR_CARRIED.normalize().lerp(SPEAR_DRIVEN.normalize(), drive), Vec3::Y),
                        EyeHold::Palm => (PALM_UP, PALM_ACROSS),
                        EyeHold::Block | EyeHold::Empty => (Vec3::Y, Vec3::new(1.0, 0.0, -0.75)),
                        EyeHold::Haft(_) => (HAFT_UP, HEAD_WAY),
                    };
                    model::append_held_at_the_eye(
                        block,
                        fist,
                        level * (turn * along),
                        level * (turn * across),
                        origin,
                        layers,
                        light,
                        models,
                        &mut out.held.0,
                        &mut out.held.1,
                        &mut out.items.0,
                        &mut out.items.1,
                    );
                }
            }
            if !motion.shield {
                arms[1] = arm(1, REST_LEFT, LEFT_ARM_FROM, REST_LEFT);
            }
        }
        // **Each arm one straight box**, shoulder to fist, in the figure's
        // own section and skin -- it runs in from off the frame's edge and
        // nothing of it ends in the frame.
        for (side, arm) in arms.iter().enumerate() {
            let Some(arm) = arm else { continue };
            let shown = if side == 0 { [true, false] } else { [false, true] };
            model::append_straight_arms(arm, &pose, shown, &mut out.arms.0, &mut out.arms.1);
        }
        let (sky, block) = crate::logic::entities::sampled_light(self.feet + DVec3::Y * CHEST, light);
        let word = crate::engine::mesh::pack_light(sky, block, 3, 0);
        for vertex in &mut out.arms.0[first_arm..] {
            vertex.light = word | (vertex.light & crate::net::remote_players::SKIN_BITS);
        }
        // **Into the eye's frame**: out of the levelled space, carried by the
        // body's movement, widened to the hand's own field, and through the
        // look as it is -- its pitch, and the shake with it. A look down
        // takes the arms down with it, in the bottom of the frame, over the
        // body and the boots.
        let widen = (fov_y * 0.5).tan() / (crate::engine::renderer::HAND_FOV_Y * 0.5).tan();
        let into_eye = to_world
            * Mat4::from_scale(Vec3::new(widen, widen, 1.0))
            * self.sway.carried()
            * Mat4::from_mat3(level.transpose())
            * Mat4::from_translation(-eye);
        into_view_model(
            into_eye,
            &mut out.arms.0[first_arm..],
            &mut out.held.0[first_held..],
            &mut out.items.0[first_item..],
        );
    }

    /// **The body the sun sees**: the whole figure, head and arms and pack,
    /// for the shadow map alone. The eye is in the head, so the head is never
    /// drawn to it; the shadow on the ground has one, as a person's does
    /// ("добавь тень от игрока").
    ///
    /// **Standing where `build_into` stands the legs**, not on the physics'
    /// feet: the legs the eye sees are set a little ahead of it
    /// (`player_model::first_person_back`), and a shadow cast from the
    /// physics' feet left each boot a sixth of a block off its own shadow.
    /// The head's shadow moves by as much, which on the ground nobody can
    /// tell from a lean.
    pub fn build_shadow_into(&self, origin: Vec3, vertices: &mut Vec<ActorVertex>, indices: &mut Vec<u32>) {
        let Some(pose) = self.pose.as_ref() else {
            return;
        };
        let origin = origin.as_dvec3();
        let placed = crate::logic::player_model::first_person_feet(
            pose,
            &self.rig,
            (self.drawn_feet() - origin).as_vec3(),
            (self.eye - self.setback_offset() - origin).as_vec3(),
            self.look_yaw,
            self.pitch,
        );
        let bow = if pose.posture == Posture::Standing { BOW * self.down } else { 0.0 };
        let rig = Rig { lean: self.rig.lean + bow, ..self.rig };
        // ...bowed into the look down, as a person's chest is (`BOW`).
        crate::logic::player_model::append_rigged(pose, &rig, placed, [1.0; 3], vertices, indices);
    }
}

/// **The view model carried into the eye's frame by `into_eye`**: every
/// corner, the arms' normals with them, and the face a held block's light
/// is read for turned with its geometry and snapped to the nearest of the
/// six -- the light word has no other directions, and a face index left as
/// it was would light a tool held at a look down as if it were held level.
fn into_view_model(
    into_eye: Mat4,
    arms: &mut [ActorVertex],
    held: &mut [crate::engine::mesh::Vertex],
    items: &mut [crate::engine::item_model::ItemVertex],
) {
    // The widening is not a turn, so a normal goes through the inverse
    // transpose, not the matrix the corners go through.
    let normals = Mat3::from_mat4(into_eye).inverse().transpose();
    for vertex in arms {
        vertex.position = into_eye.transform_point3(Vec3::from(vertex.position)).to_array();
        vertex.normal = (normals * Vec3::from(vertex.normal)).normalize_or_zero().to_array();
    }
    // The mesher's face order (`shader.wgsl`'s `face_normal`).
    const FACES: [Vec3; 6] = [Vec3::Y, Vec3::NEG_Y, Vec3::X, Vec3::NEG_X, Vec3::Z, Vec3::NEG_Z];
    const FACE_BITS: u32 = 0b111 << 10;
    for vertex in held {
        vertex.position = into_eye.transform_point3(Vec3::from(vertex.position)).to_array();
        let face = ((vertex.packed & FACE_BITS) >> 10).min(5) as usize;
        let turned = normals * FACES[face];
        let nearest = (0..6).max_by(|&a, &b| FACES[a].dot(turned).total_cmp(&FACES[b].dot(turned))).unwrap_or(face);
        vertex.packed = (vertex.packed & !FACE_BITS) | ((nearest as u32) << 10);
    }
    for vertex in items {
        vertex.position = into_eye.transform_point3(Vec3::from(vertex.position)).to_array();
    }
}

#[cfg(test)]
#[path = "own_body_tests.rs"]
mod tests;
