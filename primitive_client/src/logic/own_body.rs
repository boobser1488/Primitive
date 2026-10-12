//! **The player's own body, seen from inside it** -- drawn the way the
//! Minecraft mod the owner held up draws it (tr7zw/FirstPersonModel,
//! `LogicHandler::updatePositionOffset`): the figure everybody else sees,
//! less its head, stood a constant distance back from the eye along the way
//! the body faces. "У тебя сломана вся логика первого лица. Вот тут мод на
//! аналогичное, но для другой игры воксельной."
//!
//! ## The scheme
//!
//! * **The same figure, in the same pose.** `player_model`'s boxes, posed by
//!   the same `player_pose::Animator` from the player's own line as the
//!   others are sent it (`ServerMessage::YourFigure`,
//!   `RemotePlayers::own_state`) -- the same skin and clothes, the same
//!   stride, crouch, blow and draw -- moved by the client's own prediction,
//!   which is where the eye is. Only the head is left out, with what is worn
//!   on it (`player_model::append_first_person`).
//! * **Stood back along the body's facing until the top of its chest is
//!   just inside the bottom edge of a look straight down**
//!   (`SHOULDERS_INSIDE_THE_FRAME`): the mod's picture on this figure, where
//!   the mod's own quarter of a block was a slab of shoulders. By the
//!   figure's pose and the field of view, never by the look or the ground.
//!   The camera is where the collider holds the eye, and nothing here moves
//!   it.
//! * **The body turns as everybody else's does**: behind the head, catching
//!   up once the neck has turned as far as it goes (`Animator`); astride, the
//!   horse's way; on a seat, the seat's (`fixed_facing`). With Alt held the
//!   body keeps its own look (`LookingAbout`) and the head alone goes round.
//! * **One pair of arms, never two** -- the mod's "dynamic hands". Looking
//!   ahead, the eye's own arms are on the screen (`build_hands_into`, the
//!   mod's "vanilla hands"): they carry the blow, the chop and the draw,
//!   and the figure's arms are not drawn. From fifteen degrees down they
//!   sink out of the frame, gone by thirty-five; past thirty, or with Alt
//!   held, the figure's own are drawn, holding what is held the way another
//!   player's do, swung in from behind (`screen_hands`, `figure_arms`,
//!   `build_held_into`). On a seat or a horse the screen's
//!   at every look, for the reason `screen_hands` gives.
//!
//! ## What it replaced, and why
//!
//! Two weeks of patches, each answering one picture and breaking another:
//! the body set back off the collider only into air (`setback_room`) and
//! never nearer than kept the eye in front of the chest
//! (`CHEST_FRONT_CLEAR`); the top of the chest cut along a plane through the
//! eye (`chest_cut`) and run up under the chin (`raise_the_chest`); the body
//! thinned to the collider's width and three fifths of its depth; the head
//! bowed -- the *camera* moved -- a fifth of a block out over a look down
//! (`bowed_head`); each sole looked for on the ground and the hips held on
//! the collider's floor (`ground_under_soles`, `Pose::hip_ground`); boots of
//! their own; the arms' shoulders carried over to the body's under Alt and
//! each arm drawn out to its fist (`reach_arm_to`). Every one of them was a
//! dependence -- on the look, the field, the ground, the room behind -- and
//! every dependence was a way for the body to move while the player stood
//! still: it walked back under a look down, shook on a lip at a wide field,
//! bent at the hips, lost its shoulders. The mod has one number and a hidden
//! head. Three ways were weighed:
//!
//! * *Patch the patches*: rejected -- they were the fault.
//! * *No body at all*: rejected -- "сделай так, чтобы было видно тело от
//!   первого лица" is where this started.
//! * **The mod's scheme** (chosen), with what it costs taken as the mod
//!   takes it: looking straight down, a sliver of the tops of the shoulders
//!   along the bottom of the frame -- the top of a closed box, never an
//!   opening, because the torso is a whole box and only the head is left
//!   out; and with the back to a wall the heels of a body stood behind the
//!   collider are in the wall, hidden by its faces.
//!
//! ## What it is not drawn for
//!
//! A camera that is not the player's: the menu's backdrop, a death, a
//! placed eye (`PRIMITIVE_EYE`) -- and the switch, «ТЕЛО ОТ ПЕРВОГО ЛИЦА»
//! (`ClientSettings::first_person_body`), with
//! `PRIMITIVE_FIRST_PERSON_BODY=0/1` over it for a before-and-after taken
//! without a menu. **Nor in bed**, as the mod draws none asleep: the eye is
//! on the pillow, and the figure lying under it has its chest as high as
//! the eye a sixth of a block down the bed -- a wall of shirt across the
//! view, whatever it is stood back by. The game has no third-person camera,
//! so there is no view in which this and a whole figure of the same player
//! could both be drawn.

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
    /// Where the physics has the feet, less the view's trail over a step
    /// (`Player::view_step_lag`), so the body goes up a lip with the eye.
    pub feet: DVec3,
    /// Where the eye looks.
    pub look_yaw: f32,
    pub pitch: f32,
    pub on_ground: bool,
    /// The player's own line as the others are sent it
    /// (`ServerMessage::YourFigure`), or nothing before the first.
    pub own: Option<&'a PlayerState>,
    /// The horse under them as this client predicts it, if any: its yaw.
    pub horse_yaw: Option<f32>,
    /// Looking about without turning (`logic::free_look`): the body's own
    /// look meanwhile, which it turns to, not the eye's.
    pub free_look: Option<LookingAbout>,
    /// How high the frame the eye looks through is, in radians -- the
    /// player's slider (`Camera::fov_y_radians`): how far back the body is
    /// stood depends on it (`OwnBody::drawn_feet`), and on nothing the look
    /// does.
    pub fov_y: f32,
}

/// **The body's own look while the head looks about on its own**
/// (`logic::free_look`): the way the keys steer, which the body turns to,
/// and the look up or down there was when the key went down -- the look the
/// figure is driven by meanwhile, its arms held along it (`OwnBody::step`).
/// `held` is the key: let go, the view comes back to the body over a fifth
/// of a second (`free_look::RETURN_SECONDS`), and the screen's arms come
/// back once it has (`OwnBody::screen_hands`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LookingAbout {
    pub yaw: f32,
    pub pitch: f32,
    pub held: bool,
}

/// **How far behind the eye the body is stood: by the top of its chest,
/// put on the bottom edge of a look straight down** (`OwnBody::drawn_feet`).
/// On the feet, crouched, on a seat and in the saddle; lying along the look
/// it is `PRONE_BACK`.
///
/// The mod stands its figure back by a constant -- a quarter of a block on
/// the feet (`bodyOffset = 0.25f`), three tenths sneaking, a fifth in a
/// vehicle -- and those were carried over as they were. They are numbers
/// for Minecraft's figure at Minecraft's seventy degrees: its shoulders are
/// 0.21 under the eye and its chest 0.23 deep, so a quarter back puts the
/// chest's top front edge 0.13 behind the eye's plumb line, 32 degrees off
/// it -- where the bottom edge of a seventy-degree frame looking straight
/// down is (35). The mod's whole picture is that coincidence: the shoulders
/// just under the frame, the belt and the boots in it.
///
/// This figure is not that one. Measured off `player.bbmodel`: the chest's
/// top is 21 sixteenths up, 0.31 under the eye at 1.62 (a third further
/// down); the chest is a quarter deep, six sixteenths wide, and an arm three
/// more each side, its top level with the chest's; the head the eye is in
/// is seven sixteenths tall over that, so the eye is near its brow. A
/// quarter back put the same edge 0.125 behind a plumb line 0.31 long, 22
/// degrees off it -- a slab of shoulders over the bottom third of every
/// look down, at every field ("на фото всё сломано буквально"); and a run
/// leans the chest a tenth forward, which put the edge under the eye.
///
/// So what is carried over is the mod's *picture*, not its number: the
/// edge is put just inside the bottom of a straight-down frame -- as far
/// behind the plumb line as it is under the eye times
/// `tan(fov / 2 - SHOULDERS_INSIDE_THE_FRAME)` -- from the figure as posed
/// this frame, so a run's lean and a crouch's drop are taken in. Not from
/// the look: a look down moves none of it. On the feet the body stands 0.41
/// back up to ninety degrees (`NARROWEST_FIELD`), 0.43 at the owner's
/// ninety-five, 0.61 at a hundred and twenty. Weighed:
///
/// * *One constant for every field*: rejected. The shoulders out of a
///   hundred-and-twenty-degree frame want 0.5 or more; the boots in a
///   ninety-degree one at 55 degrees down want 0.41 or less.
/// * *The figure raised until its shoulders are where Minecraft's are*:
///   rejected -- its boots would stand a tenth of a block off the ground
///   the look finds them on.
/// * *The figure's own proportions changed for the eye*: rejected -- the
///   figure the eye sees is everybody else's (the mod's idea), and a
///   shorter neck only moves the same edge a few degrees.
/// * **The edge pinned to the frame by the field** (chosen): one rule in
///   every upright posture, and the same rule is what the mod's constant is
///   at its own field.
///
/// What it costs: the further back the wider the field, so with the back to
/// a wall at a hundred and twenty the whole figure is behind the wall's
/// face and a look down finds none of it, where at ninety the boots stand
/// out of it. And on a seat the eye is lower in this figure than standing
/// (`posture::SEATED_EYE` is the seat's number: the chest's top is 0.13
/// under it, the eye at the figure's mouth), so a look straight down from a
/// seat has the front of the shirt in its bottom fifth.
///
/// `SHOULDERS_INSIDE_THE_FRAME` is how far inside that edge the chest's top
/// front edge is put, in radians of the look -- near the mod's own,
/// measured. Minecraft draws its figure at fifteen sixteenths, so the top
/// of its chest is 0.214 under the eye and its front 0.133 behind it a
/// quarter back: 31.9 degrees off the plumb line, three inside the 35 of
/// its seventy-degree frame. So the mod's look straight down has a sliver
/// of shoulder along the bottom, and so does this one -- that sliver is
/// what lets the boots into a look 55 degrees down at ninety (the toes'
/// front 9.9 degrees behind the plumb line, the frame's edge at 10), where
/// on the edge itself they were not. Two and a half, not three: three left
/// the chest's corner, turned forward by a walk's twist, over a twentieth
/// of the frame at a look straight down.
///
/// `NARROWEST_FIELD`: under ninety degrees the body stands as far back as at
/// ninety. A narrower frame magnifies what is near it, and with Alt held
/// and the head turned over a shoulder what is near is the chest's side: at
/// seventy, 0.32 back, it was 27% of a look 75 degrees down; 0.41 back, 23%.
/// Nothing is lost by it at seventy -- the bottom edge of a look 55 degrees
/// down is the plumb line itself there, so no foot was ever in it.
const SHOULDERS_INSIDE_THE_FRAME: f32 = 2.5 * PI / 180.0;
const NARROWEST_FIELD: f32 = 90.0 * PI / 180.0;

/// **...swimming or crawling**, lying along the look: this figure's neck is
/// 0.56 ahead of its feet face down, and this puts it 0.14 behind the eye,
/// with the back a hand under it. The mod lies its own figure 0.5 to 0.6
/// back (`SWIM_UP_BODY_OFFSET`, `SWIM_DOWN_BODY_OFFSET`).
const PRONE_BACK: f32 = 0.7;

/// **How the arms pass from the screen to the figure as the look goes
/// down**, on the feet, in radians under the level -- the mod's dynamic
/// hands, number for number (`HeldItemRendererMixin`,
/// `LivingEntityRendererMixin`, `LogicHandler::lookingDown`):
///
/// * the screen's arms start to sink out of the bottom of the frame at
///   fifteen degrees and are under it at thirty-five
///   (`SCREEN_HANDS_SINK`; the mod's `inverseArmHeight`), and are not drawn
///   past it;
/// * the figure's arms are drawn past thirty (`FIGURE_ARMS_DOWN`; the mod's
///   `xRot > 30`), swung back at the shoulder by as much as
///   `FIGURE_ARMS_BACK` and coming forward to where everybody else sees
///   them by forty degrees (the mod's `clamp(-xRot / 20 + 2, 0, 0.7)`).
///
/// So the screen's arm is all but gone when the figure's come in, and the
/// figure's come in from behind, under the edge of the frame -- one pair of
/// arms at a glance, and nothing popping. A switch at one angle, as this
/// first was, put the figure's arms in the middle of the frame in the
/// frame the screen's vanished.
const SCREEN_HANDS_SINK: (f32, f32) = (15.0 * PI / 180.0, 35.0 * PI / 180.0);
const FIGURE_ARMS_DOWN: f32 = 30.0 * PI / 180.0;
/// How far the figure's arms are swung back at a level look, radians, and
/// over how many degrees of look down that goes, to nothing at forty.
const FIGURE_ARMS_BACK: f32 = 0.7;
const FIGURE_ARMS_BACK_DEGREES: f32 = 20.0;

/// **How far the screen's arms sink at the end of `SCREEN_HANDS_SINK`**, in
/// blocks down the view model's levelled space: from the hand's
/// seventy-degree field the frame's bottom edge at the fist's distance is
/// under half a block below the eye, and an axe's head stands half a block
/// over that. Three quarters of a block left the head of the axe in the
/// bottom of the frame at thirty degrees, beside the figure's own coming in.
const SCREEN_HANDS_DROP: f32 = 1.0;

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

// **One arm on the screen, the right one**, as a first-person hand is
// everywhere ("ещё руки сломаны"): the left fist with nothing in it stood
// at the bottom left corner, a wedge of skin with no arm behind it at
// every look, which read as something stuck to the frame. It comes in for
// the bow it holds, and otherwise is not drawn -- the figure's own left arm
// is there to be seen past thirty degrees down (`OwnBody::screen_hands`).

/// **Where the right fist is let down to when the hands have nothing to
/// do** (`hand::BodyMotion::ready` at nought): low on the right, in the
/// bottom fifth of the frame, with what it holds standing up out of it.
///
/// It was at the very bottom edge, and all the eye saw of the arm was its
/// end -- a fist and an axe, an empty hand a corner of skin ("руки
/// сломаны"). A little higher and nearer, the forearm runs up out of the
/// frame's bottom edge to the fist, as a first-person arm does.
///
/// "Руки в покое должны быть опущены": `HELD_AT` is where work is done,
/// and the fists stood there whatever the player did -- two arms presented
/// to a meadow nobody was working. They come up to it for a blow, a
/// mouthful, a bow or a shield, and go down again after
/// (`hand::READY_LINGER`).
const HELD_DOWN: Vec3 = Vec3::new(0.34, -0.38, -0.66);

/// **A run swings the arms**, each against its own side's leg, the right
/// back as the right foot comes forward: where a whole swing forward takes a
/// fist off its place -- forward and up, back and down the other half of
/// the stride -- at a sprint, and how much of that a walk has.
///
/// "При беге -- анимация бега с руками": the run carried the arms lower and
/// rocked them with the view, both together, which is somebody running with
/// their hands in their pockets.
const PUMP_FIST: Vec3 = Vec3::new(0.0, 0.075, -0.15);
const PUMP_WALK: f32 = 0.3;
/// How much of the swing is left with the hands at work: a blow struck on
/// the run is struck, not swung through.
const PUMP_AT_WORK: f32 = 0.3;

/// Where the left fist carries a bow it is not drawing: let down at the
/// side, the stave standing up out of it in the bottom left of the frame,
/// as a bow is carried -- not presented in front of the chest with its
/// lower limb in the forearm ("лук в руке лежит неправильно"). In from the
/// frame's side a little from where it was (-0.36 across, 0.56 out), so the
/// line the eye sees it along, which the bow is pointed by
/// (`BOW_CARRIED_AIM`), is nearer the look.
const BOW_CARRIED: Vec3 = Vec3::new(-0.28, -0.45, -0.62);
/// How far the carried stave's top leans left, in radians: a bow hanging
/// from a let-down hand stands nearly upright. Its top goes forward away
/// from the eye by itself, square to a belly pointing forward and down.
const BOW_CARRIED_LEAN: f32 = 0.08;

/// **Which way each arm comes into the frame from**, in the view model's
/// space: the arm's one straight box is stood off where its fist rests,
/// this way, by the whole of its reach -- the right one with the tool, the
/// left one holding a bow out, the right one drawing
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
/// ("руки будто стоят на поясе"). And from behind the eye as much as from
/// below -- the arm seen end on, nothing of it in the frame but the fist
/// ("руки сломаны"): from below and only a little behind, the forearm
/// stands up the frame from its bottom edge to the fist, its length seen.
const RIGHT_ARM_FROM: Vec3 = Vec3::new(0.35, -0.90, 0.25);
/// The bow arm held out comes in **from the side**, nearly level, the way
/// an archer's arm is straight out to the bow: from below, as it did, the
/// forearm stood in front of the stave's lower limb and the bow looked
/// pushed into the fist ("кибить утоплена в кулак").
const BOW_ARM_FROM: Vec3 = Vec3::new(-0.85, -0.28, 0.45);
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

/// **A blow is swung by the arm, and the tool goes where the fist takes it**
/// ("игрок чуть двигает рукой, а топор получает сильный импульс"): the fist
/// used to go a tenth of a block while the tool tipped over through most of
/// a right angle in it -- a flick of the wrist throwing an axe. Now each
/// blow is three places of the fist and three tilts of the tool in it,
/// from where the fist is at work (`HELD_AT`): the wind-up at the top, the
/// head's arrival, and either the rebound off what it met or the follow
/// through into air; the tool's own weight is on top of that
/// (`HeldWeight`).
///
/// Offsets in the view model's space; tilts in radians, about its x (the
/// head back towards the eye, positive) and its z (the head to the left).
#[derive(Clone, Copy)]
struct Keys {
    wind: (Vec3, Vec2),
    hit: (Vec3, Vec2),
    through: (Vec3, Vec2),
    rebound: (Vec3, Vec2),
}

/// **A chop, as an axe is swung at a trunk** ("рубка как в The Forest"):
/// back and up over the right shoulder, the head going to the top right of
/// the frame; then down across to the left into the crosshair, fast; a
/// short jump back off the wood (`rebound`, relative to the arrival) or,
/// into air, on down and across by its own weight.
const CHOP: Keys = Keys {
    wind: (Vec3::new(0.16, 0.30, 0.12), Vec2::new(1.1, -0.35)),
    hit: (Vec3::new(-0.20, -0.12, -0.18), Vec2::new(-0.85, 0.30)),
    through: (Vec3::new(-0.30, -0.25, -0.15), Vec2::new(-1.3, 0.45)),
    rebound: (Vec3::new(0.03, 0.05, 0.04), Vec2::new(0.30, -0.08)),
};
/// **A pick comes down from over the head**, straight, into the face.
const OVERHEAD: Keys = Keys {
    wind: (Vec3::new(0.02, 0.32, 0.10), Vec2::new(1.2, 0.0)),
    hit: (Vec3::new(-0.08, -0.14, -0.20), Vec2::new(-1.0, 0.10)),
    through: (Vec3::new(-0.08, -0.27, -0.13), Vec2::new(-1.4, 0.10)),
    rebound: (Vec3::new(0.0, 0.05, 0.04), Vec2::new(0.30, 0.0)),
};
/// **A spade is driven in low and forward** and levered, not swung over.
const SCOOP: Keys = Keys {
    wind: (Vec3::new(0.02, 0.10, 0.10), Vec2::new(0.45, 0.0)),
    hit: (Vec3::new(-0.06, -0.18, -0.22), Vec2::new(-0.9, 0.05)),
    through: (Vec3::new(-0.06, -0.24, -0.18), Vec2::new(-1.1, 0.05)),
    rebound: (Vec3::new(0.0, 0.04, 0.03), Vec2::new(0.20, 0.0)),
};
/// **How much of a chop anything else makes**: a tool that is not an axe
/// at a trunk, and anything else with a haft -- a knife, a stick, a club --
/// at anything, more of it the heavier the head.
const CHOP_OTHER: f32 = 0.6;
const CHOP_LIGHT: (f32, f32) = (0.45, 0.85);
/// Where in the run-up to the head's arrival the wind-up ends: the rest
/// is the blow itself, gathering speed. And how much of the recovery the
/// rebound off wood takes, and the follow-through into air.
const WIND_SHARE: f32 = 0.55;
const REBOUND_SHARE: f32 = 0.15;
const THROUGH_SHARE: f32 = 0.3;
/// **A longer thing swings a wider arc**: the blow's places are for this
/// length, in blocks, and scaled by the held thing's length over it --
/// within `REACH_SPAN`.
const REACH_OF: f32 = 0.7;
const REACH_SPAN: (f32, f32) = (0.85, 1.2);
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
/// the string at a full draw, straight behind it, low and near the eye.
/// The arrow runs from that fist forward along the look to the stave; the
/// stave stands nearly upright, square across the look, its top a little to
/// the left (`BOW_LEAN`); the string from its tips to the right fist is
/// nearer the eye; and the arms come in from the sides and below, so
/// neither fist stands in front of the bow. How tall the stave is, nock to
/// nock, raised or not, drawn or not -- one size; where the arrow rests,
/// over the bow fist and to its right.
///
/// **The belly away from the eye, the string towards it** ("лук повёрнут
/// не той стороной"): with the nock behind the grip and near the eye, the
/// eye sees the stave's curve away from it and the string nearer.
///
/// **One bow, one size** ("лук в руке тонет, а при стрельбе
/// увеличивается"): carried, it was a haft -- stretched to a tool's length
/// along the forearm and laid inside it -- and drawn, this picture at this
/// height. Now it is this picture whether drawn or not, carried low in the
/// left fist (`BOW_CARRIED`) and raised to `BOW_GRIP`.
///
/// **The arrow runs along the look** ("лук в сторону смотрит"): the nock
/// was put right of the grip and nearer the eye, so the arrow from the one
/// to the other crossed the frame forty degrees off the look -- and the
/// view model's widening at a wide field (`build_hands_into`) doubles every
/// sideways run, so at a hundred and ten it pointed sixty degrees to the
/// left. A line along the look is the one direction the widening leaves
/// alone, so the nock is straight behind the arrow's rest over the bow
/// fist (`BOW_NOCK`): at every field the shaft runs from the drawing fist
/// into the frame towards the crosshair, the stave square across it, the
/// string between it and the eye.
const BOW_GRIP: Vec3 = Vec3::new(-0.23, -0.38, -0.80);
/// How far behind the bow fist a full draw takes the string, in blocks.
const BOW_DRAW: f32 = 0.65;
/// Where the drawing fist holds the string at a full draw: behind the
/// arrow's rest by `BOW_DRAW`, so the arrow from it to the rest is along
/// the look (`BOW_GRIP`).
const BOW_NOCK: Vec3 = Vec3::new(BOW_GRIP.x + ARROW_SIDE, BOW_GRIP.y + ARROW_REST, BOW_GRIP.z + BOW_DRAW);
const BOW_HEIGHT: f32 = 0.66;
/// How far a shot throws the bow fist forward, in blocks, and how far over
/// it rolls the stave's top (a share of the belly added to its upright):
/// the spring arriving in the hand (`hand::Hand::bow_kick`).
const BOW_JUMP: f32 = 0.06;
const BOW_ROLL: f32 = 0.35;
/// How far the stave's top leans to the left of upright, in radians: "лук
/// наклонён непонятно куда" -- it is a bow stood nearly upright in a left
/// fist, as it is held. It was 0.32, and with the arm from below that read
/// as a bow lying across the frame ("лук почти вертикально").
const BOW_LEAN: f32 = 0.14;
/// **How far up the stave's middle stands from the left fist, raised**: as
/// far as the arrow rests over it (`ARROW_REST`). The string is drawn from
/// its middle, so with the stave's middle in the fist and the arrow resting
/// over the knuckles, the shaft ran from the string up to the rest -- a
/// tilt of seventeen degrees off the look that no placing of the nock could
/// take out without tilting the stave as much. A real bow is held so: the
/// hand under the arrow, the riser's middle at the arrow. Carried, none --
/// with the arm let down, a lifted stave stood its lower limb inside the
/// forearm.
const STAVE_LIFT: f32 = ARROW_REST;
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

/// **What is held has weight** ("вес предмета не чувствуется, инерции
/// нет"): the tool in the fist is not bolted to it. It hangs on a damped
/// spring about the fist, thrown by the fist's own acceleration -- the head
/// left behind as the fist sets off, carried on as it stops -- so a light
/// thing follows the hand closely and quickly and a heavy one trails
/// further and swings back slower.
///
/// Three ways were weighed:
///
/// * *The tool's tilt itself eased towards the blow's* -- every turn of it
///   late by the same lag, a knife as an axe, and a blow's arrival smeared
///   into a wave.
/// * *A pendulum hung from the fist under gravity* -- an axe held up is not
///   a pendulum; the wrist holds it up, and only what the arm does to it
///   moves it.
/// * **A spring the wrist is, driven by the fist's acceleration** (chosen):
///   at rest it is nothing, a still hand holds a still tool; the blow's own
///   places stay where they are put (`Keys`), and the weight is what is
///   added to them -- a wind-up that leaves the head behind for a moment,
///   a follow-through into air that carries on. A head that met wood is
///   stopped by it: the spring is let go there, not swung through the trunk.
///
/// In radians about the view model's x and z, as `Keys`' tilts.
#[derive(Debug, Default, Clone, Copy)]
struct HeldWeight {
    lag: Vec2,
    spin: Vec2,
    /// The fist, and how fast it was going, last frame, in the eye's frame.
    fist: Option<Vec3>,
    speed: Option<Vec3>,
    /// How far through the blow under way the hand was last frame.
    stroke: Option<f32>,
}

/// **The spring by the weight of what is held**, from the lightest thing
/// (`HELD_MASS.0`) to the heaviest (`.1`): how stiff -- a knife at four
/// swings a second, an iron axe at two -- how damped, a knife settling at
/// once and an axe swinging a little before it does, and how far the
/// fist's acceleration throws it, in radians a second squared per block a
/// second squared per block of haft.
const HELD_MASS: (f32, f32) = (0.1, 1.2);
const HELD_STIFF: (f32, f32) = (620.0, 150.0);
const HELD_DAMPING: (f32, f32) = (0.7, 0.32);
const HELD_THROW: (f32, f32) = (0.5, 2.0);
/// The most the weight turns the tool off where the arm puts it, radians;
/// and the most of an acceleration that counts, blocks a second squared --
/// a frame that teleported the view is not a throw.
const HELD_MOST: f32 = 0.55;
const HELD_ACCEL_MOST: f32 = 150.0;

impl HeldWeight {
    /// One frame of the spring, the fist at `fist` in the eye's frame,
    /// holding a thing `mass` heavy (`HELD_MASS`) on a haft `length` long.
    /// `bit` is a head that has just met what it was swung at.
    fn step(&mut self, dt: f32, fist: Vec3, mass: f32, length: f32, bit: bool) {
        let dt = dt.clamp(0.0, 0.05);
        if dt <= 0.0 {
            return;
        }
        let speed = self.fist.map_or(Vec3::ZERO, |was| (fist - was) / dt);
        let accel = self.speed.map_or(Vec3::ZERO, |was| (speed - was) / dt).clamp_length_max(HELD_ACCEL_MOST);
        self.fist = Some(fist);
        self.speed = Some(speed);
        if bit {
            // The wood stopped the head: whatever it was carrying is spent.
            self.spin = Vec2::ZERO;
            self.lag *= 0.3;
            return;
        }
        let t = ((mass - HELD_MASS.0) / (HELD_MASS.1 - HELD_MASS.0)).clamp(0.0, 1.0);
        let stiff = HELD_STIFF.0 + (HELD_STIFF.1 - HELD_STIFF.0) * t;
        let damping = 2.0 * (HELD_DAMPING.0 + (HELD_DAMPING.1 - HELD_DAMPING.0) * t) * stiff.sqrt();
        let throw = (HELD_THROW.0 + (HELD_THROW.1 - HELD_THROW.0) * t) / length.max(0.3);
        // The head left behind: a fist going forward (-z) tips it back
        // towards the eye (+x turn), a fist going right tips it left (+z).
        let pushed = Vec2::new(-accel.z, accel.x) * throw;
        // Small steps: the stiffest spring is past where one step of a long
        // frame stays stable.
        let steps = 4;
        let h = dt / steps as f32;
        for _ in 0..steps {
            self.spin += (pushed - self.lag * stiff - self.spin * damping) * h;
            self.lag = (self.lag + self.spin * h).clamp(Vec2::splat(-HELD_MOST), Vec2::splat(HELD_MOST));
        }
    }

    /// The weight's turn of the tool about the fist.
    fn turn(&self) -> Mat3 {
        Mat3::from_rotation_z(self.lag.y) * Mat3::from_rotation_x(self.lag.x)
    }
}

/// **How heavy what is held is**, for `HeldWeight`: the head's heft
/// (`hand::heft`) and how far it is from the fist -- a long haft is a
/// heavier swing than a short one with the same head.
fn held_mass(held: Option<primitive_shared::types::BlockId>, length: f32) -> f32 {
    (crate::logic::hand::heft(held) + 0.4 * (length - 0.5)).clamp(HELD_MASS.0, HELD_MASS.1)
}

/// An angle brought into -pi..pi.
fn wrap(angle: f32) -> f32 {
    (angle + PI).rem_euclid(std::f32::consts::TAU) - PI
}

/// The body's clocks, and the moment they were last stepped to.
#[derive(Debug, Default)]
pub struct OwnBody {
    animator: Animator,
    rig: Rig,
    /// The pose to draw, or nothing: before the server has said who this
    /// player is, while they lie dead, and in bed.
    pose: Option<Pose>,
    last_feet: Option<DVec3>,
    /// Where the physics has the feet: the body is stood back from here
    /// (`drawn_feet`).
    feet: DVec3,
    look_yaw: f32,
    pitch: f32,
    /// The frame's height, radians (`Moment::fov_y`).
    fov_y: f32,
    /// The eye looking about on its own (`logic::free_look`), held or still
    /// coming back.
    looking_about: bool,
    /// The one-off count of the player's own line last seen: a new one is
    /// a blow, a mouthful, a block set down, begun on the figure as it is
    /// on everybody else's (`RemotePlayers::apply`).
    gesture: Option<u8>,
    /// What the body's movement does to the screen's arms (`Sway`).
    sway: Sway,
    /// What the right fist holds, swinging on the wrist (`HeldWeight`).
    weight: HeldWeight,
}

/// **The eye's own bow's belly and string**, for the view model's levelled
/// space `level`, raised `raised` of the way: the belly from a full draw's
/// `nock` through the `grip` when raised, and carried, forward and down
/// (`BOW_CARRIED_AIM`); the string's line the view's upright leaned to the
/// left, square to the belly; and how far behind the grip a full draw takes
/// the nock.
fn eye_bow_axes(level: Mat3, grip: Vec3, nock: Vec3, raised: f32) -> (Vec3, Vec3, f32) {
    let drawn = (grip - nock).normalize();
    let carried = level * BOW_CARRIED_AIM.normalize();
    let lean = BOW_CARRIED_LEAN + (BOW_LEAN - BOW_CARRIED_LEAN) * raised;
    let belly = carried.lerp(drawn, raised).normalize();
    let upright = level * Vec3::new(-lean.sin(), lean.cos(), 0.0);
    (belly, (upright - belly * belly.dot(upright)).normalize(), (grip - nock).length())
}

/// **Which way a carried bow points**, in the view model's space: forward
/// and down, and a little to the left: the eye's own line down to the fist
/// (`BOW_CARRIED`), with half of its turn to the left taken out.
///
/// "Лук в руке смотрит в сторону": it pointed straight ahead and a little
/// down, which is forward to the body -- and from an eye up and to the right
/// of a fist at the bottom left of the frame, that is the bow's whole flat
/// side, the string on the left and the curve bulging right: a bow aimed
/// across the frame. Along the eye's line to the fist it is seen from
/// behind, the string over the stave, and reads as a stick. Half of the
/// way there, the limbs go away into the frame and a sliver of the curve
/// shows past the string.
const BOW_CARRIED_AIM: Vec3 = Vec3::new(BOW_CARRIED.x * 0.5, BOW_CARRIED.y, BOW_CARRIED.z);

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

/// **Which blow a haft makes**: the keys, and how much of them -- by what
/// is swung and what it meets (`hand::Stroke::target`).
fn stroke_keys(held: Option<primitive_shared::types::BlockId>, stroke: &crate::logic::hand::Stroke) -> (Keys, f32) {
    use primitive_shared::blocks::Work;
    let def = held.map(|block| primitive_shared::blocks::definition(primitive_shared::types::block_kind(block)));
    let tool = def.filter(|def| def.tool.is_some()).map(|def| def.work);
    match (tool, stroke.target) {
        (Some(Work::Wood), _) => (CHOP, 1.0),
        (Some(Work::Stone), _) => (OVERHEAD, 1.0),
        (Some(Work::Ground), _) => (SCOOP, 1.0),
        (_, Some(Work::Wood)) => (CHOP, CHOP_OTHER),
        _ => (CHOP, CHOP_LIGHT.0 + (CHOP_LIGHT.1 - CHOP_LIGHT.0) * stroke.heft),
    }
}

/// **Where a swung blow has the fist and the tool**, `stroke` of the way
/// through it: the fist's way off where it works and the tool's tilt in it
/// (see above `Keys`). Up to the wind-up eased out -- the arm arriving at
/// the top and pausing -- and from there to the head's arrival eased in,
/// gathering speed all the way to the wood ("замах набирает скорость").
fn stroke_at(keys: Keys, size: f32, stroke: &crate::logic::hand::Stroke) -> (Vec3, Vec2) {
    let lerp = |a: (Vec3, Vec2), b: (Vec3, Vec2), t: f32| (a.0.lerp(b.0, t), a.1.lerp(b.1, t));
    let smooth = |t: f32| {
        let t = t.clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    let rest = (Vec3::ZERO, Vec2::ZERO);
    let impact = stroke.impact.clamp(0.1, 0.9);
    let wound = WIND_SHARE * impact;
    let p = stroke.phase;
    let (at, tilt) = if p <= 0.0 || p >= 1.0 {
        rest
    } else if p < wound {
        let u = p / wound;
        lerp(rest, keys.wind, 1.0 - (1.0 - u) * (1.0 - u))
    } else if p < impact {
        let u = (p - wound) / (impact - wound);
        lerp(keys.wind, keys.hit, u * u)
    } else {
        let q = (p - impact) / (1.0 - impact);
        if stroke.target.is_some() {
            // Off the wood: a jolt back, quick, and home from there.
            let bounced = (keys.hit.0 + keys.rebound.0, keys.hit.1 + keys.rebound.1);
            if q < REBOUND_SHARE {
                lerp(keys.hit, bounced, (q / REBOUND_SHARE * std::f32::consts::FRAC_PI_2).sin())
            } else {
                lerp(bounced, rest, smooth((q - REBOUND_SHARE) / (1.0 - REBOUND_SHARE)))
            }
        } else if q < THROUGH_SHARE {
            // Into air: nothing stops it, and it slows on its own.
            let u = q / THROUGH_SHARE;
            lerp(keys.hit, keys.through, 1.0 - (1.0 - u) * (1.0 - u))
        } else {
            lerp(keys.through, rest, smooth((q - THROUGH_SHARE) / (1.0 - THROUGH_SHARE)))
        }
    };
    (at * size, tilt * size)
}

/// **Where the right fist goes and how what it holds turns**, by what it
/// holds and what the hand is doing: the fist's way off `rest` -- where it
/// is held this frame -- and a turn about the fist, in the view model's
/// space; and how far a spear is driven level, 0..1. See above `Keys`.
fn right_hand(
    hold: EyeHold,
    motion: &crate::logic::hand::BodyMotion,
    held: Option<primitive_shared::types::BlockId>,
    rest: Vec3,
) -> (Vec3, Mat3, f32) {
    use primitive_shared::protocol::Action;
    let s = motion.blow;
    let (mut offset, mut turn, mut drive) = (Vec3::ZERO, Mat3::IDENTITY, 0.0);
    match hold {
        EyeHold::Haft(length) => {
            if let Some(stroke) = motion.stroke.as_ref() {
                let reach = (length / REACH_OF).clamp(REACH_SPAN.0, REACH_SPAN.1);
                let (keys, size) = stroke_keys(held, stroke);
                let (at, tilt) = stroke_at(keys, size * reach, stroke);
                offset += at;
                turn = Mat3::from_rotation_z(tilt.y) * Mat3::from_rotation_x(tilt.x);
            }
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
            offset += (MOUTH - rest) * k + Vec3::Y * CHEW * k * (t * 4.0 * std::f32::consts::TAU).sin();
            turn = Mat3::from_rotation_y(TO_MOUTH_TURN * k) * turn;
        }
        _ => {}
    }
    (offset, turn, drive)
}

/// **How much wider the view model is drawn than it is**, across and up,
/// for a field `fov_y` high: what draws it as if through the hand's own
/// field (`renderer::HAND_FOV_Y`).
fn widen(fov_y: f32) -> f32 {
    (fov_y * 0.5).tan() / (crate::engine::renderer::HAND_FOV_Y * 0.5).tan()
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

/// How high over the feet the game holds the eye in a posture
/// (`Resting::eye`): what the top of the chest is measured under.
fn eye_over_feet(posture: Posture) -> f32 {
    use crate::logic::posture::Resting;
    let resting = match posture {
        Posture::Sitting => Resting::Sitting { facing: None },
        Posture::Mounted => Resting::Astride,
        _ => Resting::Standing,
    };
    resting.eye(DVec3::ZERO).y as f32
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
        let Some(own) = moment.own.filter(|own| !matches!(own.posture, Posture::Fallen | Posture::Lying)) else {
            // Dead, in bed or not yet anybody: nothing drawn, and the clocks
            // start over, so the body that gets up is not easing out of it.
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
        // **With Alt held the figure looks where the body does**
        // (`LookingAbout`): the head that turns is the eye's, and the eye's
        // head is not drawn. So the figure is driven by the body's own look,
        // as if the key had never gone down -- it stands, its arms where they
        // were -- rather than by the eye's with the animator's free look,
        // which past the neck's reach carries the shoulders round with the
        // head ("тело крутится даже когда зажимаю alt").
        let (body_yaw, body_pitch) = moment.free_look.map_or((moment.look_yaw, moment.pitch), |about| (about.yaw, about.pitch));
        let look_yaw = match own.posture {
            // A seat faces its own way (`players::snapshot`'s
            // `seat_facing`), and the body sits facing it whatever the eye
            // turns to.
            Posture::Sitting => own.yaw,
            // Astride, the look is the look -- the hips are the horse's
            // (`Drive::seat`) and the shoulders turn on them after it, as
            // everybody else is shown them turn.
            Posture::Mounted => body_yaw,
            _ => facing.unwrap_or(body_yaw),
        };
        let seat = match own.posture {
            Posture::Mounted => facing.map(|yaw| crate::logic::player_pose::Seat { yaw, stride: None }),
            _ => None,
        };
        let drive = Drive {
            look_yaw,
            pitch: body_pitch,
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
            crouch: own.gesture.digging && body_pitch < -0.95,
            skin: own.skin,
            free_look: false,
            steer: None,
            seat,
        };
        // A new one-off, from its beginning, as another player's is begun --
        // not the one already standing in the first line seen.
        if self.gesture.is_some_and(|count| count != own.gesture.count) && own.gesture.last != primitive_shared::protocol::Action::Nothing {
            let held = (own.outfit.holding != primitive_shared::types::BLOCK_AIR).then_some(own.outfit.holding);
            self.animator.begin(own.gesture.last, held);
        }
        self.gesture = Some(own.gesture.count);
        self.animator.step(dt, &drive);
        // The screen's arms sway with the eye's look: they are the eye's.
        self.sway.step(dt, Vec2::new(moment.look_yaw, moment.pitch), velocity, moment.on_ground);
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
        self.look_yaw = moment.look_yaw;
        self.pitch = moment.pitch;
        self.fov_y = moment.fov_y;
        self.looking_about = moment.free_look.is_some();
    }

    /// **Where the figure is drawn from**: the physics' feet, stood back
    /// along the way the body faces until the top of its chest is on the
    /// bottom edge of a look straight down (`SHOULDERS_INSIDE_THE_FRAME`).
    /// Never by the look -- a person looking at their feet does not step
    /// back from them.
    fn drawn_feet(&self) -> Option<DVec3> {
        let pose = self.pose.as_ref()?;
        let facing = Vec3::new(pose.yaw.cos(), 0.0, pose.yaw.sin());
        let back = match pose.posture {
            Posture::Standing | Posture::Sitting | Posture::Mounted => {
                let neck = crate::logic::player_model::neck_front(pose, &self.rig, Vec3::ZERO);
                let under = (eye_over_feet(pose.posture) - neck.y).max(0.0);
                neck.dot(facing) + under * (self.fov_y.max(NARROWEST_FIELD) * 0.5 - SHOULDERS_INSIDE_THE_FRAME).tan()
            }
            _ => PRONE_BACK,
        };
        Some(self.feet - facing.as_dvec3() * f64::from(back))
    }

    /// **Whether the eye's own arms are on the screen this frame**
    /// (`build_hands_into`): on the feet until the look is
    /// `SCREEN_HANDS_SINK` down, sinking out of the frame on the way
    /// (`screen_hands_sunk`); on a seat or in the saddle at every look; and
    /// never while looking about with Alt -- the screen's arms are the
    /// eye's, and a head turned off the body would carry them round with it
    /// ("руки двигаются с камерой, а не остаются на месте").
    ///
    /// **Seated, the screen's at every look**, which is where this parts
    /// from the mod: a seated or riding figure holds its fists in front of
    /// its chest, and the eye is over that chest -- the figure's arms and
    /// the axe in them stood a third of a block from the eye, two slabs of
    /// sleeve and a haft across the middle of a look down from the saddle
    /// (`riding_repro`). The screen's arms are at the bottom of the frame
    /// there as anywhere.
    ///
    /// With nobody to draw yet, the screen's: there is no figure to hold
    /// anything.
    pub fn screen_hands(&self) -> bool {
        let Some(pose) = self.pose.as_ref() else {
            return true;
        };
        !self.looking_about
            && match pose.posture {
                Posture::Standing => self.pitch >= -SCREEN_HANDS_SINK.1,
                Posture::Sitting | Posture::Mounted => true,
                _ => false,
            }
    }

    /// **How far the screen's arms have sunk**, 0..1 (`SCREEN_HANDS_SINK`):
    /// on the feet only, eased.
    fn screen_hands_sunk(&self) -> f32 {
        if self.pose.as_ref().is_none_or(|pose| pose.posture != Posture::Standing) {
            return 0.0;
        }
        let (from, to) = SCREEN_HANDS_SINK;
        let t = ((-self.pitch - from) / (to - from)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    }

    /// **Whether the figure's own arms are drawn**: whenever the screen's
    /// are not, and on the feet past `FIGURE_ARMS_DOWN` already -- while the
    /// screen's are the last of the way under the frame.
    pub fn figure_arms(&self) -> bool {
        !self.screen_hands() || self.pose.as_ref().is_some_and(|pose| pose.posture == Posture::Standing && self.pitch < -FIGURE_ARMS_DOWN)
    }

    /// **The rig the figure the eye sees is drawn in**: everybody else's,
    /// with its arms swung back by `FIGURE_ARMS_BACK` at a level look and
    /// coming forward to where everybody else sees them by forty degrees
    /// down, as the mod swings them -- in from behind, under the frame, as
    /// they take over from the screen's, rather than appearing hung in the
    /// middle of the look.
    fn seen_rig(&self) -> Rig {
        let down = (-self.pitch).to_degrees();
        let back = (2.0 - down / FIGURE_ARMS_BACK_DEGREES).clamp(0.0, FIGURE_ARMS_BACK);
        let mut rig = self.rig;
        for shoulder in &mut rig.shoulder {
            shoulder[0] -= back;
        }
        rig
    }

    /// Whether the figure's own fist has something to draw this frame: what
    /// the frame rebuilds the carried things for on every frame rather than
    /// on its clock, or the tool would step behind the arm holding it.
    pub fn figure_holds(&self) -> bool {
        self.figure_arms() && self.pose.as_ref().is_some_and(|pose| pose.outfit.holding != primitive_shared::types::BLOCK_AIR || pose.shield.is_some())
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

    /// **A run's swing of the right arm** (`PUMP_FIST`), in the view
    /// model's space, with the hands `ready` for work: against its own
    /// side's leg -- the body's stride clock (`Pose::phase`) has the right
    /// foot coming down in front at nought.
    fn pump(&self, ready: f32) -> Vec3 {
        let Some(pose) = self.pose.as_ref() else {
            return Vec3::ZERO;
        };
        let size = self.sway.stride * (PUMP_WALK + (1.0 - PUMP_WALK) * self.sway.run) * (1.0 - (1.0 - PUMP_AT_WORK) * ready);
        let forward = -(pose.phase * std::f32::consts::TAU).cos();
        PUMP_FIST * forward * size
    }

    /// **Where the right fist is held this frame** before anything is done
    /// with it: let down or up at work (`HELD_DOWN`, `HELD_AT`), swung by a
    /// run.
    fn right_rest(&self, ready: f32) -> Vec3 {
        HELD_DOWN.lerp(HELD_AT, ready) + self.pump(ready)
    }

    /// **The weight of what the right fist holds**, a frame of it: where
    /// the fist goes this frame, as `build_hands_into` will put it, carried
    /// by the body's movement, and the spring on the wrist stepped by how
    /// it got there (`HeldWeight`). Called once a frame after the hand's
    /// clocks (`Hand::update`) and before the arms are built, with what
    /// they will be built from.
    pub fn step_hands(
        &mut self,
        dt: f32,
        motion: crate::logic::hand::BodyMotion,
        held: Option<primitive_shared::types::BlockId>,
        models: Option<&crate::engine::texture::TextureManager>,
    ) {
        let hold = eye_hold(held, models);
        let bow = held.is_some_and(primitive_shared::arms::is_bow);
        let length = match hold {
            EyeHold::Haft(length) => length,
            EyeHold::Spear => 1.0,
            _ => 0.0,
        };
        if self.pose.is_none() || bow || length <= 0.0 {
            self.weight = HeldWeight::default();
            return;
        }
        let rest = self.right_rest(motion.ready);
        let (offset, _, _) = right_hand(hold, &motion, held, rest);
        let fist = self.sway.carried().transform_point3(rest + offset);
        // The head arrived this frame at something that stopped it.
        let phase = motion.stroke.map(|stroke| stroke.phase);
        let bit = match (self.weight.stroke, motion.stroke) {
            (Some(was), Some(stroke)) => stroke.target.is_some() && was < stroke.impact && stroke.phase >= stroke.impact,
            _ => false,
        };
        self.weight.stroke = phase;
        self.weight.step(dt, fist, held_mass(held, length), length, bit);
    }

    /// The body, appended to the actor mesh, measured from `origin` and lit
    /// where it stands -- `build_actor_mesh_into`'s terms for everybody else:
    /// the figure less its head, and less its arms while the screen's are
    /// drawn (`screen_hands`).
    pub fn build_into(&self, origin: Vec3, light: &LightMap, vertices: &mut Vec<ActorVertex>, indices: &mut Vec<u32>) {
        let (Some(pose), Some(feet)) = (self.pose.as_ref(), self.drawn_feet()) else {
            return;
        };
        let first = vertices.len();
        crate::logic::player_model::append_first_person(pose, &self.seen_rig(), (feet - origin.as_dvec3()).as_vec3(), self.figure_arms(), vertices, indices);
        let (sky, block) = crate::logic::entities::sampled_light(self.feet + DVec3::Y * CHEST, light);
        let word = crate::engine::mesh::pack_light(sky, block, 3, 0);
        for vertex in &mut vertices[first..] {
            vertex.light = word | (vertex.light & crate::net::remote_players::SKIN_BITS);
        }
    }

    /// **What the figure's own fists hold**, while its arms are the ones
    /// drawn (`screen_hands`): the tool, the block, the drawn bow and the
    /// raised shield, exactly as another player's are
    /// (`remote_players::build_held_items_into`), into the same two meshes.
    #[allow(clippy::too_many_arguments)]
    pub fn build_held_into(
        &self,
        origin: Vec3,
        layers: &crate::engine::texture::FaceLayers,
        light: &LightMap,
        models: Option<&crate::engine::texture::TextureManager>,
        vertices: &mut Vec<crate::engine::mesh::Vertex>,
        indices: &mut Vec<u32>,
        item_vertices: &mut Vec<crate::engine::item_model::ItemVertex>,
        item_indices: &mut Vec<u32>,
    ) {
        if !self.figure_arms() {
            return;
        }
        let (Some(pose), Some(feet)) = (self.pose.as_ref(), self.drawn_feet()) else {
            return;
        };
        use crate::logic::player_model as model;
        let rig = self.seen_rig();
        model::append_held_rigged(pose, &rig, feet, origin, layers, light, models, vertices, indices, item_vertices, item_indices);
        model::append_shield(pose, &rig, feet, origin, layers, light, models, item_vertices, item_indices);
    }

    /// **The arms, and what the right hand holds in its fist**, as a view
    /// model (see above `HELD_AT`), into meshes of their own: the frame
    /// draws them in the hand's slice of the depth range
    /// (`renderer::HAND_DEPTH_SLICE`), so a wall the player stands against
    /// cuts neither the arm nor the tool in it.
    ///
    /// The right fist is placed in the view model's space with what it
    /// holds (`HELD_AT`, `HELD_DOWN`) -- the left only for a bow -- and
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
        // Arms only on the feet or a seat: on the belly or the back the look
        // runs along the body and there is no "in front" to hold out.
        if !matches!(pose.posture, Posture::Standing | Posture::Sitting | Posture::Mounted) {
            return;
        }
        let eye = to_world.transform_point3(Vec3::ZERO);
        // The view model's space, levelled: the look's yaw and none of its
        // pitch, so the fists are placed the same whatever the look.
        let yaw = self.look_yaw;
        let ahead = Vec3::new(yaw.cos(), 0.0, yaw.sin());
        let level = Mat3::from_cols(ahead.cross(Vec3::Y), Vec3::Y, -ahead);
        let at = |v: Vec3| eye + level * v;
        // The figure the arms are drawn from: on its feet facing the look,
        // still, its neck under the eye however the body under it stands or
        // sits -- the view model is the same on a stool and on a horse.
        let mut pose = Pose {
            posture: Posture::Standing,
            yaw,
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
        let shoulders = model::first_person_shoulders(&pose, &rig, feet);
        let sides = [Side::Right, Side::Left];
        let into_eye = self.view_model_to_world(to_world, fov_y, level, eye);
        let arm = |side: usize, rest: Vec3, from: Vec3, wanted: Vec3| {
            let shift = at(view_shoulder(sides[side], rest, from)) - shoulders[side];
            let mut fists = [None, None];
            fists[side] = Some(at(wanted));
            Some(model::first_person_arm_figure(&pose, &rig, feet + shift, fists))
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
            // ...shaking under a full draw held too long, and jumping
            // forward out of a shot (`Hand::bow_shiver`, `Hand::bow_kick`):
            // the bow's weight, which a fist nailed to its place had none of.
            let grip_at = BOW_CARRIED.lerp(BOW_GRIP, raised) + bow.shiver + Vec3::new(0.0, -0.3, -1.0) * (BOW_JUMP * bow.kick);
            let left = if motion.shield { None } else { arm(1, grip_at, BOW_CARRIED_FROM.lerp(BOW_ARM_FROM, raised), grip_at) };
            if let Some(left) = left {
                let fist = model::fist_of(&left, sides[1]);
                let grip = fist + level * Vec3::new(0.0, STAVE_LIFT * raised, 0.0);
                let (belly, up, full_draw) = eye_bow_axes(level, grip, at(BOW_NOCK), raised);
                // The top limb thrown forward past the fist as it jumps, the
                // way a stave let go rolls over the bow hand.
                let up = (up + belly * (BOW_ROLL * bow.kick)).normalize_or(up);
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
                    let wanted = self.right_rest(motion.ready).lerp(string, on_string);
                    let from = RIGHT_ARM_FROM.lerp(DRAWING_ARM_NOCKING.lerp(DRAWING_ARM_FROM, bow.draw), on_string);
                    arms[0] = arm(0, wanted, from, wanted);
                }
                arms[1] = Some(left);
            }
        } else {
            // The rod is the view model's: its line hangs from that tip.
            if held.is_none_or(crate::logic::hand::body_can_hold) {
                let hold = eye_hold(held, models);
                let rest = self.right_rest(motion.ready);
                let (offset, turn, drive) = right_hand(hold, &motion, held, rest);
                // ...and the weight of it on the wrist (`HeldWeight`).
                let turn = self.weight.turn() * turn;
                arms[0] = arm(0, rest, RIGHT_ARM_FROM, rest + offset);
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
        // Into the eye's frame (`view_model_to_world`), worked out before
        // the arms were stood.
        into_view_model(
            into_eye,
            &mut out.arms.0[first_arm..],
            &mut out.held.0[first_held..],
            &mut out.items.0[first_item..],
        );
    }

    /// **The view model's levelled space (`level`, about `eye`) into the
    /// eye's frame**: carried by the body's movement, widened to the hand's
    /// own field, and through the look as it is -- its pitch, and the shake
    /// with it.
    ///
    /// The widening is `tan(fov / 2) / tan(HAND_FOV_Y / 2)` on the eye's two
    /// screen axes, which is exactly the view model drawn through a
    /// seventy-degree lens whatever the slider says -- what a vanilla hand
    /// is drawn through -- so the arms are the same picture at every field
    /// and nothing of them is stretched across the frame. Sunk down it as
    /// the look goes down past fifteen degrees (`screen_hands_sunk`).
    fn view_model_to_world(&self, to_world: Mat4, fov_y: f32, level: Mat3, eye: Vec3) -> Mat4 {
        let widen = widen(fov_y);
        let sunk = Mat4::from_translation(Vec3::NEG_Y * (SCREEN_HANDS_DROP * self.screen_hands_sunk()));
        to_world * Mat4::from_scale(Vec3::new(widen, widen, 1.0)) * sunk * self.sway.carried() * Mat4::from_mat3(level.transpose()) * Mat4::from_translation(-eye)
    }

    /// **The body the sun sees**: the whole figure, head and arms and pack,
    /// for the shadow map alone, standing where the figure the eye sees
    /// stands (`drawn_feet`), so each boot meets its own shadow. The eye is
    /// in the head, so the head is never drawn to it; the shadow on the
    /// ground has one, as a person's does ("добавь тень от игрока").
    pub fn build_shadow_into(&self, origin: Vec3, vertices: &mut Vec<ActorVertex>, indices: &mut Vec<u32>) {
        let (Some(pose), Some(feet)) = (self.pose.as_ref(), self.drawn_feet()) else {
            return;
        };
        crate::logic::player_model::append_rigged(pose, &self.rig, (feet - origin.as_dvec3()).as_vec3(), [1.0; 3], vertices, indices);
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
