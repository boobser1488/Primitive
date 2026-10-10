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

/// **Where the right fist holds what it holds**, in the view model's space:
/// in the bottom right quarter of the frame, three quarters of a block out
/// -- where the owner's picture of a first-person arm has its fist, the
/// arm's straight box a fifth of the frame wide.
const HELD_AT: Vec3 = Vec3::new(0.33, -0.17, -0.75);

/// Where the left fist rests with nothing to do: the right one's mirror,
/// a little lower, as the picture has it.
const REST_LEFT: Vec3 = Vec3::new(-0.38, -0.27, -0.75);

/// **Which way each arm comes into the frame from**, in the view model's
/// space: the arm's one straight box is stood off where its fist rests,
/// this way, by the whole of its reach -- the right one with the tool, the
/// left one at rest, the left one holding a bow out, the right one drawing
/// it (from `DRAWING_ARM_NOCKING` at the start of a draw to
/// `DRAWING_ARM_FROM` at its end). Mostly from the side and a little from
/// below and behind, so each arm runs in from its bottom corner up towards
/// the middle and its free end, the top of the box past the shoulder, is
/// off the frame's edge
/// (`the_arms_come_into_the_frame_whole_from_off_its_edges`).
///
/// What this replaced, each photographed: the fists put in front of the
/// body's own shoulders, which under a look down were under the eye and
/// spread the upper arms across the frame's sides like wings ("крылья");
/// the forearms alone stood off their fists, which ended in the frame in a
/// flat cut at the elbow ("обрубки"); whole jointed arms, grown half again
/// and stood off their fists from under the frame towards the eye, which
/// were a heap of four boxes as wide as the frame ("руки огромные,
/// смятые"). Coming in from the side and not from behind the eye, a
/// straight arm is seen along its length, as the picture has it, and not
/// end on.
///
/// **More from below than from the side.** At (0.80, -0.35, 0.50) the arms
/// lay across the bottom of the frame and read as hands on the hips, bent
/// at the waist: "руки будто стоят на поясе, они подогнуты". From below and
/// behind, as in the owner's picture, they reach forward to the fists.
const RIGHT_ARM_FROM: Vec3 = Vec3::new(0.45, -0.60, 0.65);
const LEFT_ARM_FROM: Vec3 = Vec3::new(-0.45, -0.60, 0.65);
const BOW_ARM_FROM: Vec3 = Vec3::new(-0.65, -0.55, 0.50);
const DRAWING_ARM_FROM: Vec3 = Vec3::new(0.50, -0.60, 0.60);
/// The drawing arm at the start of a draw, its fist out at the bow: steeper
/// from below, because from the grip, three quarters of a block out, an arm
/// coming in from the side as it does at full draw ends inside the frame.
const DRAWING_ARM_NOCKING: Vec3 = Vec3::new(0.17, -0.85, 0.50);

/// **How far a swung blow tips the tool in the fist**, in radians at the
/// blow's full reach, and about which axis of the view model's space: the
/// head goes over from upright towards the middle of the frame and away
/// from the eye -- the axis is up crossed with that way -- and comes back
/// as the blow does. The arm's own arc is the fist carried
/// (`BodyMotion::swing`) with the straight arm turning after it from the
/// shoulder; this is the wrist. Without it a blow slid an upright tool
/// about the frame.
const BLOW_TIP: f32 = 0.8;
const BLOW_TIP_AXIS: Vec3 = Vec3::new(-1.0, 0.0, 0.5);

/// **A drawn bow, laid out on the frame** ("лук натянутый"): where the
/// left fist holds the grip, left of the crosshair and a little under it,
/// the arm straight to it from the bottom left; where the right fist has
/// the string at a full draw, low on the right and near the eye. The arrow
/// runs from that fist forward along the look to the stave; the stave
/// stands nearly upright (its belly runs from the nock through the grip,
/// mostly away from the eye, so the upright left square to it is nearly
/// the view's own); the string from its tips to the right fist is to the
/// right of the stave and nearer the eye; and the arms come in from below
/// it, so neither fist stands in front of the bow. How tall the stave is;
/// where the arrow rests, over the middle of the bow fist and to its right
/// -- level with the fist's middle, the shaft ran inside the fist.
///
/// **The belly away from the eye, the string towards it** ("лук повёрнут
/// не той стороной"): a bow straight ahead of the eye is seen edge on, and
/// the string -- nearer the eye -- came out further from the middle than
/// the stave, left of it: a bow that read as strung on its far side. With
/// the nock right of the grip and near the eye, the eye sees the stave's
/// curve away from it and the string on its right. It used to be laid
/// across the frame from a nock by its bottom right corner, the arrow
/// running sideways and the stave leaning: "стрела вдоль взгляда".
const BOW_GRIP: Vec3 = Vec3::new(-0.22, -0.19, -0.78);
const BOW_NOCK: Vec3 = Vec3::new(0.12, -0.22, -0.42);
const BOW_HEIGHT: f32 = 0.6;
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

/// **The eye's own drawn bow's belly and string**, for the view model's
/// levelled space `level`: the belly from a full draw's `nock` through the
/// `grip`, the string's line the view's upright square to it; and how far
/// behind the grip a full draw takes the nock.
fn eye_bow_axes(level: Mat3, grip: Vec3, nock: Vec3) -> (Vec3, Vec3, f32) {
    let belly = (grip - nock).normalize();
    let upright = level * Vec3::Y;
    (belly, (upright - belly * belly.dot(upright)).normalize(), (grip - nock).length())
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
        let wanted = if own.posture == Posture::Standing && !drive.crouch { wanted_setback(moment.pitch) } else { 0.0 };
        let rig = self.seen_by_the_eye();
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
        let eased = self.setback + (target - self.setback) * (1.0 - (-dt * SETBACK_RATE).exp());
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
            let Some(ground) = moment.ground else {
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
    /// the tool (`HELD_AT`), the left at rest (`REST_LEFT`) -- and carried
    /// from there by what the hand is doing (`Hand::body_motion`): the
    /// blow's arc, the stride's bob; each arm reaches for its fist from its
    /// shoulder off the frame (`view_shoulder`). A drawn bow is held out in
    /// the left fist (`BOW_GRIP`) and its string drawn back by the right
    /// (`BOW_NOCK`), the arrow's tail in its fingers. Then the whole of it is turned with
    /// the look and widened to the hand's field.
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
        // (`player_model::first_person_arm_figure`). A blow carries the fist
        // off its rest and the arm turns after it from the shoulder.
        let feet = eye - Vec3::Y * primitive_shared::geometry::EYE_HEIGHT;
        let shoulders = model::first_person_shoulders(&pose, &rig, feet, eye, self.look_yaw);
        let sides = [crate::logic::player_pose::Side::Right, crate::logic::player_pose::Side::Left];
        let shoulder_of = |side: usize, rest: Vec3, from: Vec3| at(view_shoulder(sides[side], rest, from));
        let figure = |side: usize, shoulder: Vec3, fist: Vec3| {
            let shift = shoulder - shoulders[side];
            let mut fists = [None, None];
            fists[side] = Some(fist);
            model::first_person_arm_figure(&pose, &rig, feet + shift, eye + shift, self.look_yaw, 0.0, fists)
        };
        let swing = level * motion.swing;
        let bow_raised = motion.bow.map_or(0.0, |bow| bow.raised);
        let carries_bow = held.is_some_and(primitive_shared::arms::is_bow);
        // Each arm: its shoulder, and where its fist is this frame. A bow is
        // carried in the left fist, the hand that will hold it out, and
        // brought up to the grip as it is raised; the right one with nothing
        // to hold rests where it holds a tool.
        let mut right = (!held.is_some_and(|block| !crate::logic::hand::body_can_hold(block))).then(|| {
            (shoulder_of(0, HELD_AT, RIGHT_ARM_FROM), at(HELD_AT) + if carries_bow { Vec3::ZERO } else { swing })
        });
        let left = (!motion.shield).then(|| {
            if carries_bow {
                let rest = REST_LEFT.lerp(BOW_GRIP, bow_raised);
                (shoulder_of(1, rest, LEFT_ARM_FROM.lerp(BOW_ARM_FROM, bow_raised)), at(rest) + swing)
            } else {
                (shoulder_of(1, REST_LEFT, LEFT_ARM_FROM), at(REST_LEFT))
            }
        });
        let drawn = motion.bow.filter(|bow| bow.raised > 0.5);
        let left_figure = left.and_then(|(shoulder, fist)| Some((shoulder, figure(1, shoulder, fist)?)));
        let (first_arm, first_held, first_item) = (out.arms.0.len(), out.held.0.len(), out.items.0.len());
        match (drawn, held, models, left_figure.as_ref()) {
            (Some(bow), Some(block), Some(textures), Some((_, left_figure))) => {
                // The stave in the left fist where the arm got to, its belly
                // from the full draw's nock through the grip; the arrow on the
                // knuckles; and the right fist put where the string's nock is
                // drawn back to, so the arrow's tail is in its fingers
                // whatever the draw.
                let fist = model::fist_of(left_figure, sides[1]);
                let grip = fist + level * Vec3::new(0.0, STAVE_LIFT, 0.0);
                let (belly, up, full_draw) = eye_bow_axes(level, grip, at(BOW_NOCK));
                let rest = fist + level * Vec3::new(ARROW_SIDE, ARROW_REST, 0.0);
                let nock = model::append_bow_at_the_eye(
                    block,
                    bow.arrow,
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
                right = nock.map(|nock| (at(view_shoulder(sides[0], level.transpose() * (nock - eye), DRAWING_ARM_NOCKING.lerp(DRAWING_ARM_FROM, bow.draw))), nock));
            }
            _ if held.is_some_and(crate::logic::hand::body_can_hold) => {
                let right_figure = if carries_bow { None } else { right.and_then(|(shoulder, fist)| Some((shoulder, figure(0, shoulder, fist)?))) };
                let holder = if carries_bow { left_figure.as_ref() } else { right_figure.as_ref() };
                if let Some((_, holder)) = holder {
                    let (held_from, items_from) = (out.held.0.len(), out.items.0.len());
                    model::append_held_on(
                        &pose,
                        holder,
                        model::HeldFor::OWN_EYE,
                        origin,
                        layers,
                        light,
                        models,
                        &mut out.held.0,
                        &mut out.held.1,
                        &mut out.items.0,
                        &mut out.items.1,
                    );
                    // **Tipped about the fist by the blow** (`BLOW_TIP`), the
                    // head over towards the middle of the frame and away, as
                    // a chop goes -- a held block's faces turned with it.
                    let side = if carries_bow { sides[1] } else { sides[0] };
                    let fist = model::fist_of(holder, side);
                    let tip = Mat4::from_translation(fist)
                        * Mat4::from_axis_angle(level * BLOW_TIP_AXIS.normalize(), BLOW_TIP * motion.blow)
                        * Mat4::from_translation(-fist);
                    into_view_model(tip, &mut [], &mut out.held.0[held_from..], &mut out.items.0[items_from..]);
                }
            }
            _ => {}
        }
        // **Each arm one straight box**, shoulder to fist, in the figure's
        // own section and skin -- it runs in from off the frame's edge and
        // nothing of it ends in the frame.
        let arms = [right.and_then(|(shoulder, fist)| Some((shoulder, figure(0, shoulder, fist)?))), left_figure];
        for (side, arm) in arms.iter().enumerate() {
            let Some((_, arm)) = arm else { continue };
            let shown = if side == 0 { [true, false] } else { [false, true] };
            model::append_straight_arms(arm, &pose, shown, &mut out.arms.0, &mut out.arms.1);
        }
        let (sky, block) = crate::logic::entities::sampled_light(self.feet + DVec3::Y * CHEST, light);
        let word = crate::engine::mesh::pack_light(sky, block, 3, 0);
        for vertex in &mut out.arms.0[first_arm..] {
            vertex.light = word | (vertex.light & crate::net::remote_players::SKIN_BITS);
        }
        // **Into the eye's frame**: out of the levelled space, widened to
        // the hand's own field, and through the look as it is -- its pitch,
        // and the shake with it. A look down takes the arms down with it,
        // in the bottom of the frame, over the body and the boots.
        let widen = (fov_y * 0.5).tan() / (crate::engine::renderer::HAND_FOV_Y * 0.5).tan();
        let into_eye = to_world
            * Mat4::from_scale(Vec3::new(widen, widen, 1.0))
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
