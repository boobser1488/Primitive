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
    /// Where the physics has the feet, and where the eye is -- without the
    /// head's bow (`bowed_head`), which the body is stood under.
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
    /// Looking about without turning (`logic::free_look`): the body's own
    /// look meanwhile, which it turns to and holds its arms along, not the
    /// eye's.
    pub free_look: Option<LookingAbout>,
}

/// **The body's own look while the head looks about on its own**
/// (`logic::free_look`): the way the keys steer, which the body turns to,
/// and the look up or down there was when the key went down -- the two the
/// arms are held along (`OwnBody::build_hands_into`). `held` is the key:
/// let go, the view comes back to the body over a fifth of a second
/// (`free_look::RETURN_SECONDS`), and the arms wait for it where they are
/// rather than jumping to it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LookingAbout {
    pub yaw: f32,
    pub pitch: f32,
    pub held: bool,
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

// **The legs the eye sees hang plumb from the hips**, as the chest stands
// over them. They were turned forward at the hip under a look down
// (`STANCE`, a ninth of a radian) and then sheared further forward
// (`player_model::first_person_reach`), so the boots stood ahead of the
// belly where a look down found them -- and the owner saw the body bend:
// "ноги и тело изгибаются как \\ или ))". A standing body is one straight
// line from the shoulders to the soles; the legs come into a look down by
// the head bowed over them (`bowed_head`), not by their shape.

/// **How far the body the eye sees stands back from where the collider
/// holds it**, in blocks along the way the body faces, at every look:
/// nothing. Only what keeps the eye in front of the chest
/// (`CHEST_FRONT_CLEAR`) still stands it back, room or none, and that is a
/// matter of the body and the eye, not of the look.
///
/// **Never by the look.** It was a table of the look under the level --
/// nothing to sixty degrees, 0.14 at seventy-five, 0.16 straight down --
/// eased after it, and the owner watched the body walk backwards under a
/// head bowing to look at it: "почему-то ноги и тело двигаются назад, когда
/// смотрю вниз". A person looking down at their feet does not step back
/// from them. What brings the legs into a look down now is the head bowing
/// over them (`bowed_head`) -- the camera moving, never the body.
///
/// Three ways were weighed:
///
/// * *The table, as it was*: the legs a little bigger straight down, and a
///   body sliding back a sixth of a block under every look down.
/// * *Stood back by the table's most, 0.16, at every look*: still, but a
///   sixth of a block further from the eye at sixty degrees down, where the
///   front of the chest then went out under the frame's bottom edge -- the
///   "грудь при взгляде вниз на 45-60 уходит за нижний край кадра" that
///   `looking_sixty_degrees_down_in_the_open_the_front_of_the_chest_is_in_the_frame`
///   was written for -- and a body always off the collider, its shadow and
///   its soles with it, turning round a point in front of its own hips.
/// * **None** (chosen): the body is where the collider is at every look,
///   the chest in a look at sixty degrees, and straight down the head bowed
///   over the boots puts them in the frame wall or none
///   (`looking_down_the_boots_are_in_the_frame_under_the_chest_at_every_field`),
///   which against a wall it always had to do without the table anyway.
///
/// **Nor by the field.** It used to be pushed further back by whatever
/// kept the top of the chest under the bottom of the frame, which at a
/// hundred and twenty degrees was a fifth of a block more than at seventy
/// and changed with every change of the ground under the feet: the body
/// shook up a lip, more the wider the field ("на большом fov плавные
/// переходы дают тряску тела ног"). The chest is cut along a plane through
/// the eye now (`player_model::chest_cut`), so there is no lid to keep out
/// of the picture and nothing here asks how wide the picture is.
///
/// **Never forward.** It used to come a tenth of a block forward at
/// forty-five to sixty degrees down, to put the belly at the bottom edge of
/// a seventy-degree frame; but the eye has to stay well in front of the
/// chest's front for the cut across its top to be out of sight
/// (`CHEST_FRONT_CLEAR`).
///
/// Kept as a constant, and the room it would need still asked
/// (`OwnBody::setback_room`), because the legs have been brought into a
/// look down three ways and this is the one that bends no joint: turned
/// forward at the hips (`STANCE`) a body thinned after it is posed lifts
/// its soles; sheared forward under the hip line it is a body bent at the
/// hips, which the owner refused; stood back whole, it is straight.
const SETBACK: f32 = 0.0;

/// **How far in front of the top edge of the chest's front the eye is
/// kept**, at the least, in blocks across the ground: the setback is never
/// less than keeps it there, room behind or none.
///
/// The top of the chest is cut along a plane through the eye and that edge
/// (`player_model::chest_cut`), which hides the cut from the eye only while
/// the eye is in front of the edge: from over it the eye looks down onto
/// the top, however it is cut. And not only just in front: the plane falls
/// away behind that edge as steeply as the edge is near the eye, and once
/// it falls under the bottom of the chest's back the top is no longer in
/// it -- a sliver along the bottom of the frame, running, where a run
/// lowers the chest. An eighth of a block, which is where the body stands
/// anyway at every facing -- the chest is held in the collider as the body
/// faces (`player_model::first_person_feet`), not in the world's square,
/// which off the axes held its middle under the eye; a stride or a crouch that brings the chest further
/// forward under the eye stands the body back for it at once. It is a
/// matter of the body and the eye alone -- not of the field, nor of the
/// ground under the feet -- so it does not shake on a lip the way the lid
/// kept under the frame's edge did.
const CHEST_FRONT_CLEAR: f32 = 0.13;

/// How quickly the setback comes back out as room opens behind the body, a
/// second: a few frames, so a step away from a wall slides the body rather
/// than snapping it. A wall that takes the room away is obeyed at once, not
/// eased into.
const SETBACK_RATE: f32 = 12.0;

/// How far under the floor the ground under a body set off the collider is
/// looked for, in blocks: a body is never stood out over a drop.
const SETBACK_FLOOR: f64 = 0.1;

/// **How far the eye leans out over its own body looking straight down**,
/// in blocks across the ground along the look: the head bowed
/// (`bowed_head`).
///
/// "Туловище + ноги как в Minecraft" -- looking down, a trapezoid of shirt
/// and nothing under it, the body read as a plate. The mechanism is the
/// projection, not the model. The body stands plumb under the eye, so the
/// fronts of the chest and the legs are one upright plane `b` behind the
/// eye's plumb line, and looked at straight down a point of it `d` under
/// the eye is drawn `b / d` from the middle of the frame: the chest's front,
/// 0.31 to 0.87 under the eye, comes out four times the height of the legs,
/// 0.87 to 1.62, and all of it in proportion to `b`. In the open the setback
/// made `b` 0.29, and the legs were a dark lip on the far edge of the
/// shirt; with a log, a bank or a wall behind, `b` was the 0.13 that keeps
/// the eye in front of the chest (`CHEST_FRONT_CLEAR`), and the legs were
/// four degrees of the look. With the head bowed they are nine and a half
/// standing, wall or none
/// (`looking_down_the_boots_are_in_the_frame_under_the_chest_at_every_field`).
/// The owner's forest had a second cause on top of this one, the body let
/// down half a block over a lip (`OwnBody::ground_under_soles`).
///
/// Four ways were weighed to make `b` bigger, or the legs more of it:
///
/// * *The body stood further back*: only into air (`setback_room`), and a
///   wall, a bank or a log behind leaves none; through what is behind is
///   the "проходит сквозь блоки" the setback was written to end.
/// * *The chest cut low, keeping the belly*: tried and photographed. It
///   fixes the proportion, not the size -- at 0.13 the whole body was a
///   small band in the middle of the frame, floating with ground round it.
/// * *The view alone moved, as the bob moves it*: the crosshair is the
///   middle of the view and the ray is cast from `camera.position`, so a
///   look at one's own boots would have outlined a block a fifth of a block
///   from the one under the crosshair.
/// * **The eye itself moved, as a head bows** (chosen): a head turns about a
///   neck behind and under the eyes, and a person looking at their feet
///   has their eyes over their toes. The camera moves, ray and all, so what
///   is picked is still what the crosshair is over; reach is the server's
///   to measure from where the player stands, with a block and a half of
///   slack (`combat::BLOCK_REACH_SLACK`), so a fifth is nothing to it.
///
/// **A fifth of a block, because the near plane stays inside the
/// collider.** The collider is 0.3 from its middle to its sides, and
/// looking straight down at a hundred and twenty degrees -- the widest the
/// settings go -- the near plane reaches `z_near · tan 60°` = 0.087 further
/// along the look's heading: 0.287 from the middle, so nothing the collider
/// stands against is ever cut open by the near plane. The bob moves the
/// view across the look and up, never along it.
const BOWED_HEAD: f32 = 0.2;

/// **Between which looks under the level the head bows**, in degrees: not
/// at all to the first, the whole of `BOWED_HEAD` at the second, eased
/// between. The boots are behind the eye's plumb line however the body
/// stands, and a frame whose bottom edge looks only a few degrees past
/// plumb -- sixty down at ninety degrees of field, seventy-five at seventy
/// -- has them in it only while the body is close under the eye. Bowed
/// from fifty-five, the head leaned the eye out over a walk's trailing boot
/// at seventy-five and seventy, and the boot went out under the frame; from
/// sixty-five, only a sprint's does, as a runner's own does. Straight down,
/// where all of the body is in any frame, the whole bow.
const BOWED_FROM: f32 = 65.0;
const BOWED_BY: f32 = 90.0;

/// **Where the eye goes when the head bows to look down**, from where the
/// body holds it, in blocks: `BOWED_HEAD` along the look's own heading --
/// the head's, so a free look (`logic::free_look`) bows the head the way it
/// is turned and the body stays where it stands -- eased in by
/// `BOWED_FROM` and `BOWED_BY`.
///
/// By the look alone, never by the field nor by the ground: the bow cannot
/// shake on a lip the way a setback that asked how wide the picture was
/// did. Only for a body on its feet with its body drawn
/// (`ClientSettings::first_person_body`): a seated eye is over its chest
/// already, a lying or swimming body lies along the look, and with no body
/// to look at there is nothing to lean out over.
///
/// `Moment::eye` is the eye *without* the bow: the body is stood under the
/// eye the collider holds, and the bow is the head leaning out over it --
/// handed the bowed eye, the body would have stood forward with it and the
/// legs would have been as small as before.
pub fn bowed_head(look_yaw: f32, pitch: f32) -> DVec3 {
    let down = (-pitch).to_degrees();
    let t = ((down - BOWED_FROM) / (BOWED_BY - BOWED_FROM)).clamp(0.0, 1.0);
    let lean = BOWED_HEAD * t * t * (3.0 - 2.0 * t);
    DVec3::new(f64::from(look_yaw.cos()), 0.0, f64::from(look_yaw.sin())) * f64::from(lean)
}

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

/// Where the left fist is while the hands work: low at the bottom left,
/// most of the arm under the frame (see `HELD_AT`).
const REST_LEFT: Vec3 = Vec3::new(-0.42, -0.42, -0.64);

/// **Where the fists are let down to when the hands have nothing to do**
/// (`hand::BodyMotion::ready` at nought), right then left: the right one at
/// the bottom edge of the frame with what it holds standing up out of it,
/// the left one just under the edge.
///
/// "Руки в покое должны быть опущены": `HELD_AT` is where work is done,
/// and the fists stood there whatever the player did -- two arms presented
/// to a meadow nobody was working. They come up to it for a blow, a
/// mouthful, a bow or a shield, and go down again after
/// (`hand::READY_LINGER`).
const HELD_DOWN: Vec3 = Vec3::new(0.33, -0.43, -0.62);
const LEFT_DOWN: Vec3 = Vec3::new(-0.42, -0.50, -0.58);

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
/// **Over how much of a free look's turn the arms' shoulders go over to the
/// body's**, radians between where the arms are held and where the eye
/// looks: none of it to the first, all of it from the second
/// (`OwnBody::build_hands_into`). From under a tenth of a right angle, so
/// the key going down moves nothing; done by forty degrees, past which the
/// view model's own shoulder, off the frame's corner, came into the frame
/// in mid-air.
const ARMS_ONTO_THE_BODY: (f32, f32) = (0.15, 0.7);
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

/// How far round a sole the ground is looked for, in blocks: half a foot's
/// length, so a foot half over the edge of a slab still stands on it.
const SOLE: f64 = 2.0 / 16.0;

/// How far over and under the drawn floor the collider's own floor is
/// looked for, in blocks: the view trails the collider by at most two
/// steps (`physics::STEP_LAG_MAX`), and a little more.
const TRAIL_REACH: f64 = 1.05;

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
    /// How far down the look is, eased, 0..1: what bows the shadow's chest.
    down: f32,
    /// How far the body the eye sees stands back off the collider along
    /// the way it faces, in blocks, eased (`SETBACK`).
    setback: f32,
    /// The way the body faces (`Pose::yaw`), which the setback is taken
    /// along.
    facing: f32,
    /// What the body's movement does to the arms (`Sway`).
    sway: Sway,
    /// The ground under each sole, eased over a change as the view is over
    /// a step (`ground_under_soles`).
    soles_ground: [Eased; 2],
    /// What the right fist holds, swinging on the wrist (`HeldWeight`).
    weight: HeldWeight,
    /// **The look the arms are held along**, yaw and pitch, where it is not
    /// the eye's: the body's own during a free look (`LookingAbout`).
    arms_look: Option<(f32, f32)>,
}

/// **A height that eases over a change the way the view does over a
/// step** -- the camera's own critically damped spring
/// (`physics::StepEase`), in blocks: a change of the wanted height is a
/// trail the spring closes, never a step in a frame.
///
/// In whatever frame the height is given in -- the world's, for a sole,
/// whose ground does not move when the drawn floor does.
#[derive(Debug, Default, Clone, Copy)]
struct Eased {
    wanted: Option<f64>,
    trail: crate::logic::physics::StepEase,
}

impl Eased {
    fn follow(&mut self, wanted: f64, dt: f32) -> f64 {
        if let Some(last) = self.wanted {
            self.trail.feet_moved((wanted - last) as f32);
        }
        self.wanted = Some(wanted);
        self.trail.settle(dt);
        wanted - f64::from(self.trail.lag())
    }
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
        let soles = self.ground_under_soles(dt, moment, own.posture);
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
            ground: soles,
            // The hips on the floor the collider stands on, whatever is
            // under the soles (`ground_under_soles`): nothing, and not
            // `None`, which would carry them by the soles.
            hip_ground: Some([0.0; 2]),
            free_look: moment.free_look.is_some_and(|about| about.held) && facing.is_none(),
            steer: moment.free_look.filter(|about| about.held).map(|about| about.yaw),
        };
        self.animator.step(dt, &drive);
        // **The arms are the body's, and a free look is the head's alone**
        // ("руки двигаются с камерой, а не остаются на месте"): held along
        // the body's own look, they stay where they were while the head
        // turns -- and the sway is stepped by that look too, or the arms
        // would trail a turn of the head as if the body had made it. Where
        // the body faces the horse's way or the bed's it is no free look's
        // to say, as for the body (`fixed_facing`).
        self.arms_look = moment.free_look.filter(|_| facing.is_none()).map(|about| (about.yaw, about.pitch));
        let (arms_yaw, arms_pitch) = self.arms_look.unwrap_or((moment.look_yaw, moment.pitch));
        self.sway.step(dt, Vec2::new(arms_yaw, arms_pitch), velocity, moment.on_ground);
        self.rig = self.animator.shown(dt);
        let down = ((-moment.pitch - 0.5) / 0.9).clamp(0.0, 1.0);
        self.down = down * down * (3.0 - 2.0 * down);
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
        // The way the body faces, which the setback is taken along: not the
        // look, or a head turned on a still body would carry the body round
        // the eye (`player_model::first_person_feet`).
        self.facing = pose.yaw;
        // **The setback, eased towards what the look wants and never past
        // the room there is for it**: a wall that comes up behind is obeyed
        // in the frame it does, a look swept down slides the body.
        let rig = self.seen_by_the_eye();
        let table = if own.posture == Posture::Standing && !drive.crouch { SETBACK } else { 0.0 };
        // **...and never less than keeps the eye in front of the chest's
        // front** (`CHEST_FRONT_CLEAR`), obeyed at once rather than eased:
        // over it, no cut through the eye hides the top of the chest.
        let front = match self.pose.as_ref() {
            Some(pose) if own.posture == Posture::Standing => {
                let eye = (moment.eye - moment.feet).as_vec3();
                CHEST_FRONT_CLEAR - crate::logic::player_model::first_person_chest_front(pose, &rig, Vec3::ZERO, eye, moment.look_yaw, moment.pitch)
            }
            _ => f32::MIN,
        };
        let wanted = table.max(front);
        let none = ((Vec3::ZERO, Vec3::ZERO), (Vec3::ZERO, Vec3::ZERO));
        let bounds = self.pose.as_ref().map_or(none, |pose| {
            let eye = (moment.eye - moment.feet).as_vec3();
            (
                crate::logic::player_model::first_person_bounds(pose, &rig, Vec3::ZERO, eye, moment.look_yaw, moment.pitch),
                crate::logic::player_model::first_person_footprint(pose, &rig, Vec3::ZERO, eye, moment.look_yaw, moment.pitch),
            )
        });
        let target = Self::setback_room(moment, self.facing, wanted, bounds.0, bounds.1);
        let eased = (self.setback + (target - self.setback) * (1.0 - (-dt * SETBACK_RATE).exp())).max(front.min(target));
        // Off the feet the body is placed by the seat, the saddle or the
        // water, and a setback left easing out would carry a rider off it.
        //
        // **On them, never less than `front`, room or none.** Where a wall
        // or a rise of the ground took the room for a corner of the body
        // turned across a diagonal, `setback_room` stepped the body *forward*
        // by up to a twelfth of a block to clear it -- under the eye, until
        // the plane through the eye and the front of the chest fell under
        // the chest's back and its top came back into the frame, a slope of
        // shirt across a look down. Behind the eye, what that step would
        // have cleared is the back of the chest, which the eye never sees.
        self.setback = if own.posture == Posture::Standing { Self::setback_room(moment, self.facing, eased, bounds.0, bounds.1).max(front) } else { 0.0 };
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
    /// back along the way the body faces by `setback`.
    fn drawn_feet(&self) -> DVec3 {
        self.feet - self.setback_offset()
    }

    /// The setback as a step across the ground, the way the body faces.
    fn setback_offset(&self) -> DVec3 {
        DVec3::new(f64::from(self.facing.cos()), 0.0, f64::from(self.facing.sin())) * f64::from(self.setback)
    }

    /// **The furthest setback towards `wanted` there is room for**, from
    /// nought: `wanted` itself if the body stood off by that much is in
    /// air and over ground, and where the room ends if it is not.
    ///
    /// Asked of the box every drawn corner of the body is in
    /// (`player_model::first_person_bounds`, `bounds`, from the physics'
    /// feet), moved by the setback, from just over the floor to the top of
    /// the chest; whatever of the soles' square (`footprint`,
    /// `player_model::first_person_footprint`) is off the collider must also
    /// have a floor under it -- a body stood out over a ledge would be boots
    /// in the air. The soles' and not the whole body's: up a lip the chest's
    /// back stood over the step below, the body could not stand back at all,
    /// and the top of the chest was in the frame at every field.
    /// Where even the body where it stands is in a block -- a thigh turned
    /// across a corner the collider is touching -- the least step away from
    /// it that clears is taken. Nobody to ask is no setback at all, which is
    /// the body where it always stood.
    fn setback_room(moment: &Moment, facing: f32, wanted: f32, bounds: (Vec3, Vec3), footprint: (Vec3, Vec3)) -> f32 {
        let Some(clear) = moment.clear else {
            return 0.0;
        };
        let half = f64::from(primitive_shared::geometry::PLAYER_HALF_WIDTH);
        let ahead = DVec3::new(f64::from(facing.cos()), 0.0, f64::from(facing.sin()));
        let top = moment.eye.y - f64::from(crate::logic::player_model::TORSO_CLEAR);
        let (low_at, high_at) = (moment.feet + bounds.0.as_dvec3(), moment.feet + bounds.1.as_dvec3());
        let (sole_low, sole_high) = (moment.feet + footprint.0.as_dvec3(), moment.feet + footprint.1.as_dvec3());
        // **The floor the collider stands on, not the feet handed in**: those
        // trail the collider up a step (`lib.rs`), so for the tenth of a
        // second after it rose onto a slab they were inside the slab, every
        // box from them was in a block, and the body could not stand back
        // at all -- the top of the chest in the bottom of the frame at the
        // top of every lip (`first_person_body_repro`'s lip rows). Looked
        // for a sliver inside the collider's square, as `ground_under_soles`
        // looks, so a wall it touches is not taken for its floor.
        let feet = moment.feet;
        let inside = half - 0.01;
        let floor = moment
            .ground
            .filter(|_| moment.on_ground)
            .and_then(|ground| ground(DVec3::new(feet.x - inside, feet.y - SETBACK_FLOOR, feet.z - inside), DVec3::new(feet.x + inside, feet.y + TRAIL_REACH, feet.z + inside)))
            .map_or(feet.y, |floor| floor.max(feet.y));
        // A sole stood back off the collider stands on what a sole finds
        // (`ground_under_soles`): the floor, or a step down as far as a
        // foot reaches for one -- the step a walk up a lip has just left.
        // Further down is a drop, and the body is not stood out over it.
        let step_down = (f64::from(crate::logic::player_pose::GROUND_REACH) / 16.0).max(SETBACK_FLOOR);
        let fits = |setback: f32| {
            let off = -ahead * f64::from(setback);
            let low = DVec3::new(low_at.x + off.x, floor + 0.02, low_at.z + off.z);
            let high = DVec3::new(high_at.x + off.x, top.min(high_at.y).max(floor + 0.04), high_at.z + off.z);
            if !clear(low, high) {
                return false;
            }
            // In the air there is no floor to stand out over: a jump's body
            // kept to the collider showed the top of its chest at the top
            // of every jump looked down from.
            let Some(ground) = moment.ground.filter(|_| moment.on_ground) else {
                return true;
            };
            let (low, high) = (sole_low + off, sole_high + off);
            [(low.x, low.z, 1.0, 1.0), (high.x, low.z, -1.0, 1.0), (low.x, high.z, 1.0, -1.0), (high.x, high.z, -1.0, -1.0)].iter().all(
                |&(x, z, in_x, in_z)| {
                    let off_collider = (x - moment.feet.x).abs() > half + 1e-3 || (z - moment.feet.z).abs() > half + 1e-3;
                    // A sliver in from the corner, so the floor found is
                    // the one under the body and not the block beside it.
                    let (x, z) = (x + in_x * 0.02, z + in_z * 0.02);
                    let low = DVec3::new(x - 0.01, floor - step_down, z - 0.01);
                    let high = DVec3::new(x + 0.01, floor + 0.02, z + 0.01);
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

    /// **The ground under each foot**, in model units over the feet the
    /// body is drawn from, for `Pose::ground`.
    ///
    /// Looked for round where each sole was drawn last frame, from a half
    /// block over the drawn floor to a half block under it. Nothing there --
    /// the foot is over a ledge, or nobody handed over a world -- is nought,
    /// the drawn floor: a body on the edge of a drop stands on the edge.
    ///
    /// **The hips are carried by the view, never by the soles**
    /// (`Pose::hip_ground` is nought: see `step`). Raised by a sole on a
    /// slab the collider had just stepped onto, the body was thrown up under
    /// the eye and settled back at every lip of a slope ("сильно
    /// подбрасывает модель ног", `what_the_eye_sees_of_its_own_body`'s lip
    /// trace); a foot on higher ground bends its knee instead. And lowered
    /// for a sole over lower ground -- a body still across a slab's edge, its
    /// hips let down until that leg reached the grass -- the whole figure
    /// went down half a block under an eye that does not go down. That is
    /// the owner's forest, where the generator's half-block lips are
    /// everywhere: a collider on the edge of one, the body behind the eye
    /// over the step, and a look down found the top of the chest 0.81 under
    /// the eye instead of 0.31 and the legs in the ferns of the step below --
    /// a small flat trapezoid, "тело читается как плита". The collider is
    /// held up by the floor it stands on, and so are the hips drawn under
    /// its eye; the leg over the step reaches down to it
    /// (`player_pose::Rig::reach`). It used to hang level with the floor, on
    /// the word that nobody sees the gap under a boot but from the side --
    /// but a look down past the end of a leg sees the ground half a block
    /// further on, and the owner saw his legs cut off square in mid-air
    /// ("всё ещё видно срез ног").
    ///
    /// **Eased as the view is over a step** (`Eased`), because a swinging
    /// foot crossing a lip is a one-frame step of half a block -- in the
    /// world, where the ground is: eased under the drawn floor, which itself
    /// rises with the view, the soles trailed it and stood a sixth of a
    /// block inside the slab they had just stepped onto.
    fn ground_under_soles(&mut self, dt: f32, moment: &Moment, posture: Posture) -> [f32; 2] {
        let measured = (|| {
            let (ground, soles) = (moment.ground?, self.soles?);
            if !moment.on_ground || posture != Posture::Standing {
                return None;
            }
            let reach = f64::from(crate::logic::player_pose::GROUND_REACH) / 16.0;
            Some(soles.map(|sole| {
                let low = DVec3::new(sole.x - SOLE, moment.feet.y - reach, sole.z - SOLE);
                let high = DVec3::new(sole.x + SOLE, moment.feet.y + reach, sole.z + SOLE);
                ground(low, high).map_or(0.0, |top| top - moment.feet.y)
            }))
        })();
        let soles = measured.unwrap_or([0.0; 2]);
        let mut out = [0.0; 2];
        for (side, &under) in soles.iter().enumerate() {
            let sole = self.soles_ground[side].follow(moment.feet.y + under, dt) - moment.feet.y;
            out[side] = (sole * 16.0) as f32;
        }
        out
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
    /// neither bowed nor leaned back, nor twisted on them.
    ///
    /// **Not even the lean the animator gives it.** A bow forward carried
    /// the chest out ahead of the boots in a crouch at a dig, a trough of
    /// tunic floating in the view; a lean back -- a blow's recoil, a swing's
    /// follow-through -- swung its top behind the collider and into the
    /// block there. The eye's view jolts with a blow on its own
    /// (`logic::arms`), so nothing the eye needs is lost with it.
    ///
    /// **Nor the shoulders' turn under a look over the shoulder**
    /// (`player_pose::SHOULDERS`): everybody else sees a head turned past
    /// the neck's reach carry the shoulders round, but from inside it the
    /// chest under the eye turning with the look was the body turning with
    /// a free look ("тело крутится даже когда зажимаю alt (должна только
    /// голова)"). The arms the eye sees are its own view model, so the
    /// shoulders' turn has nothing of its own to carry.
    fn seen_by_the_eye(&self) -> Rig {
        Rig { lean: 0.0, twist: 0.0, ..self.rig }
    }

    /// **A run's swing of one arm** (`PUMP_FIST`), right (0) or left (1),
    /// in the view model's space, with the hands `ready` for work: against
    /// its own side's leg -- the body's stride clock (`Pose::phase`) has the
    /// right foot coming down in front at nought.
    fn pump(&self, side: usize, ready: f32) -> Vec3 {
        let Some(pose) = self.pose.as_ref() else {
            return Vec3::ZERO;
        };
        let size = self.sway.stride * (PUMP_WALK + (1.0 - PUMP_WALK) * self.sway.run) * (1.0 - (1.0 - PUMP_AT_WORK) * ready);
        let forward = -(pose.phase * std::f32::consts::TAU).cos() * if side == 0 { 1.0 } else { -1.0 };
        PUMP_FIST * forward * size
    }

    /// **Where the right fist is held this frame** before anything is done
    /// with it: let down or up at work (`HELD_DOWN`, `HELD_AT`), swung by a
    /// run.
    fn right_rest(&self, ready: f32) -> Vec3 {
        HELD_DOWN.lerp(HELD_AT, ready) + self.pump(0, ready)
    }

    /// ...and the left.
    fn left_rest(&self, ready: f32) -> Vec3 {
        LEFT_DOWN.lerp(REST_LEFT, ready) + self.pump(1, ready)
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
    /// where it stands -- `build_actor_mesh_into`'s terms for everybody else.
    ///
    /// Seen from the eye the body was placed by: the tests' and the repros'
    /// picture, which has no bob. The game draws through `build_seen_from`.
    #[cfg(test)]
    pub fn build_into(&self, origin: Vec3, light: &LightMap, vertices: &mut Vec<ActorVertex>, indices: &mut Vec<u32>) {
        let view = (self.eye - origin.as_dvec3()).as_vec3();
        self.build_seen_from(origin, view, light, vertices, indices);
    }

    /// `build_into` for a picture drawn from `view`, measured from `origin`:
    /// the camera's own eye, bob and shake and all, which the top of the
    /// chest is cut through (`player_model::append_first_person`) so the
    /// cut is edge on from where the picture really is taken.
    pub fn build_seen_from(&self, origin: Vec3, view: Vec3, light: &LightMap, vertices: &mut Vec<ActorVertex>, indices: &mut Vec<u32>) {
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
            view,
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
        let body_pose = *pose;
        let eye = to_world.transform_point3(Vec3::ZERO);
        // The view model's space, levelled: the look's yaw and none of its
        // pitch, so the fists are placed the same whatever the look.
        let (yaw, _) = self.arms_look.unwrap_or((self.look_yaw, self.pitch));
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
        let shoulders = model::first_person_shoulders(&pose, &rig, feet, eye, yaw);
        let sides = [Side::Right, Side::Left];
        let into_eye = self.view_model_to_world(to_world, fov_y, level, eye);
        // **A head turned off the arms finds them on the body's shoulders.**
        // The view model's shoulder is stood off the frame's bottom corner
        // (`view_shoulder`), a block below the eye and most of one out to
        // the side -- which is nowhere on the body, and seen from a head
        // turned past thirty degrees the arm ended there in mid-air, its
        // end square across the frame. So as the look leaves the arms'
        // (`arms_look`), each arm's shoulder goes over to the shoulder of
        // the body the eye sees (`player_model::first_person_body_shoulders`)
        // and the arm reaches from it to the fist, drawn out to it
        // (`player_model::reach_arm_to`): the fist and what it holds stay
        // where they were, and the arm comes out of the chest beside the
        // eye, as an arm does. Eased over the first `ARMS_ONTO_THE_BODY` of
        // the turn, so pressing the key moves nothing.
        let onto_body = self.arms_look.and_then(|_| {
            let arms_ahead = into_eye.transform_vector3(ahead).normalize_or_zero();
            let camera_ahead = to_world.transform_vector3(Vec3::NEG_Z).normalize_or_zero();
            let turned = arms_ahead.dot(camera_ahead).clamp(-1.0, 1.0).acos();
            let t = ((turned - ARMS_ONTO_THE_BODY.0) / (ARMS_ONTO_THE_BODY.1 - ARMS_ONTO_THE_BODY.0)).clamp(0.0, 1.0);
            let t = t * t * (3.0 - 2.0 * t);
            (t > 0.0).then(|| {
                let origin = origin.as_dvec3();
                let worn = model::first_person_body_shoulders(
                    &body_pose,
                    &self.seen_by_the_eye(),
                    (self.drawn_feet() - origin).as_vec3(),
                    (self.eye - self.setback_offset() - origin).as_vec3(),
                    self.look_yaw,
                    self.pitch,
                );
                let from_world = into_eye.inverse();
                (t, worn.map(|at| from_world.transform_point3(at)))
            })
        });
        let arm = |side: usize, rest: Vec3, from: Vec3, wanted: Vec3| {
            let mut shoulder = at(view_shoulder(sides[side], rest, from));
            if let Some((t, worn)) = onto_body {
                shoulder = shoulder.lerp(worn[side], t);
            }
            let shift = shoulder - shoulders[side];
            let mut fists = [None, None];
            fists[side] = Some(at(wanted));
            let mut figure = model::first_person_arm_figure(&pose, &rig, feet + shift, eye + shift, yaw, 0.0, fists);
            if let (Some(figure), Some(_)) = (figure.as_mut(), onto_body) {
                // ...no thicker than the body's own arm: the widening
                // (`view_model_to_world`) is for a view model seen from
                // behind it, and an arm a block from its fist widened
                // across was a log.
                let section = widen(fov_y).powf(-onto_body.map_or(0.0, |(t, _)| t));
                model::reach_arm_to(figure, sides[side], at(wanted), section);
            }
            figure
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
            if !motion.shield {
                let rest = self.left_rest(motion.ready);
                arms[1] = arm(1, rest, LEFT_ARM_FROM, rest);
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
    /// eye's frame**: carried by the
    /// body's movement, widened to the hand's own field, and through the
    /// look as it is -- its pitch, and the shake with it. A look down
    /// takes the arms down with it, in the bottom of the frame, over the
    /// body and the boots.
    ///
    /// **...or, in a free look, through the body's look**: out of the
    /// levelled space into the view the body has (`arms_look`), and from
    /// that into the camera's -- the camera's own turn taken off as
    /// `to_world` puts it on, so the arms stand in the world where the
    /// body holds them and a head turned past them sees them from the
    /// side, then not at all. The widening is the body's view's, before
    /// the turn: an arm widened in the camera's frame would be a picture
    /// through a seventy-degree lens slid across the frame faster than
    /// the world behind it, and the arms would have come off the body
    /// under the head's turn.
    fn view_model_to_world(&self, to_world: Mat4, fov_y: f32, level: Mat3, eye: Vec3) -> Mat4 {
        let widen = widen(fov_y);
        let turn = self.arms_look.map_or(Mat4::IDENTITY, |(yaw, pitch)| {
            let camera = Mat3::from_mat4(to_world);
            let look = Vec3::new(yaw.cos() * pitch.cos(), pitch.sin(), yaw.sin() * pitch.cos());
            let body = Mat3::from_mat4(Mat4::look_to_rh(Vec3::ZERO, look, Vec3::Y).inverse());
            Mat4::from_mat3(camera.transpose() * body)
        });
        to_world * turn * Mat4::from_scale(Vec3::new(widen, widen, 1.0)) * self.sway.carried() * Mat4::from_mat3(level.transpose()) * Mat4::from_translation(-eye)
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
