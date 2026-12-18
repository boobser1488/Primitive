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
//!   and what they hold are carried to the figure's fist, and from forty,
//!   or with Alt held, the figure's own are drawn, holding the same thing
//!   in the same place the way another player's do (`HANDOFF`,
//!   `screen_hands`, `figure_arms`, `build_held_into`). On a seat or a
//!   horse the screen's
//!   at every look, for the reason `screen_hands` gives. Where the screen's
//!   right fist keeps the thing past the hand-over, the figure's left arm
//!   is drawn beside it (`left_beside_the_screen`): one of each.
//! * **Whatever is in the hands is the view model's, at every look** --
//!   Minecraft's hand. The screen's arms, the figure's arms and what either
//!   holds are all drawn in the hand's own slice of the depth range, after
//!   the world (`build_hands_into`, `build_arms_into`, `build_held_into`
//!   into `FirstPersonHands`; `renderer::HAND_DEPTH_SLICE`), so no hand and
//!   no tool is ever cut by a wall, however near; only the torso and the
//!   legs are the world's (`build_into`) -- with their depth laid in the
//!   hand's slice before the arms, so an arm behind the chest stays behind
//!   it (`renderer::own_trunk_depth_pipeline`), and what of them is in a
//!   wall drawn over it with the arms (`build_buried_into`). See
//!   `leave_out_the_buried` for what that settled.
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
//!   out. With the back to a wall the body stood behind the collider used
//!   to have its heels in the wall, hidden by its faces -- written down here
//!   as a price, and then reported as walking backwards into blocks. It was
//!   then brought forward out of the wall, which stood it under the eye
//!   (the shoulders half the frame); then left where it stood with what of
//!   it was in the wall not drawn, and arms and boots went ("части тела
//!   просто пропадают"); then stepped out of the wall, and the body slid
//!   away from under the eye ("почему камера отходит от тела рядом со
//!   стеной? Почему нельзя сделать как в Майнкрафте?"). It stands where it
//!   stands now, wall or not; the hands are Minecraft's, drawn over the
//!   world; and what of the torso and legs is in a wall was left out, which
//!   the eye sees only looking more than fifty-five degrees down with its
//!   back to a wall or in a shaft (`leave_out_the_buried`) -- and saw there
//!   two arms with no body under them ("а возле стены части тела
//!   исчезают"). It is drawn over the wall with the arms now
//!   (`build_buried_into`) -- and the boots with it, up the wall's face
//!   over the floor's seam ("игрок будто висит в воздухе ... у стены или в
//!   углу"). So now the player is kept off the wall instead, and not the
//!   body: the figure's heels and back are part of the collider
//!   (`primitive_shared::heels`, handed over by `OwnBody::heels`), backing
//!   stops where they meet a wall and a turn steps the player out of their
//!   way. At a wall the figure is the field's, under the eye as it is in a
//!   field; nothing of it is moved.
//!
//! ## In bed
//!
//! **Drawn, where the mod draws none**: "лежа на кровати какой либо не
//! видно тело". Laid where the chest is under the eye and the cut of the
//! neck behind it, so no look a sleeper can take finds an open end
//! (`lying_place`).
//!
//! ## What it is not drawn for
//!
//! A camera that is not the player's: the menu's backdrop, a death, a
//! placed eye (`PRIMITIVE_EYE`) -- and the switch, «ТЕЛО ОТ ПЕРВОГО ЛИЦА»
//! (`ClientSettings::first_person_body`), with
//! `PRIMITIVE_FIRST_PERSON_BODY=0/1` over it for a before-and-after taken
//! without a menu.

use std::f32::consts::PI;
use std::sync::OnceLock;

use glam::{DVec3, Mat3, Mat4, Vec2, Vec3};

use primitive_shared::lighting::LightMap;
use primitive_shared::protocol::{PlayerState, Posture};

use crate::logic::keyframes::{key, sample, Ease, Key, Reach};
use crate::logic::player_model::{EYE_BLOCK_ACROSS, EYE_BLOCK_UP, EYE_PALM_ACROSS, EYE_PALM_UP, HAFT_UP, HEAD_WAY, SPEAR_AIMED, SPEAR_CARRIED, SPEAR_DRIVEN};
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
    /// The raft whose oars they hold, as this client predicts it this
    /// frame, if any: its yaw -- the way the rower's seat faces
    /// (`fixed_facing`).
    pub oars_yaw: Option<f32>,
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
/// What it costs: the further back the wider the field -- and with the back
/// to a wall the more of it is in the wall, and left out
/// (`OwnBody::leave_out_the_buried`); at a hundred and twenty the whole
/// figure is behind the wall's face. And on a seat the eye is lower in this
/// figure than standing (`posture::SEATED_EYE` is the seat's number: the
/// chest's top is 0.13 under it, the eye at the figure's mouth), so a look
/// straight down from a seat has the front of the shirt in its bottom fifth.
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

/// **Where a sleeper's own figure is drawn, from where the server laid the
/// feet** (`OwnBody::drawn_feet`), through a frame `fov_y` high: along the
/// bed toward the pillow until the cut of the neck -- the top end of the
/// chest, where the head is left out -- is `NECK_PAST_THE_EYE` beyond the
/// eye, and down until no box of it is nearer the eye than the near plane
/// reaches, by `LYING_CLEAR` (`lying_clear`). The eye is then over the
/// chest, as a sleeper's chin is, looking down along the shirt, the belt,
/// the legs and the boots; and the chest's top end, and the shoulders'
/// beside it, face away from the eye, behind the shirt's front -- no look
/// can find them, however the sleeper turns their head.
///
/// **No lower than that**: a plank bed's pillow and the turn of its
/// blanket stand half a block up, an eighth over its mattress, and the
/// chest laid any deeper under the eye had the pillow over it with the
/// pack's straps and the arms standing up through it.
///
/// "Лежа на кровати какой либо не видно тело." It was not drawn in bed:
/// the figure everybody else sees lies lifted until the back of its *head*
/// is on the mattress (`player_pose::LYING_LIFT`), which puts the chest's
/// front a tenth of a block *over* the eye on the pillow, and the eye a
/// hair inside the top of the chest -- a wall of shirt, seen from inside.
/// Weighed:
///
/// * *No body in bed* (what it was): the owner's report.
/// * *The figure sunk under the eye where it lies* (tried on a branch and
///   rejected, "вид тела сломан"): the cut of the neck stayed level with
///   the eye, and the tops of the arms, swung a little by the breath, stood
///   past it -- a look along the bed had the flat end of the chest and two
///   slab ends of sleeve either side of the eye, big and brown.
/// * *A blanket over the chest to hide the cut*: a thing nobody else sees,
///   and nothing to hang it on -- a straw pallet has no blanket ("на
///   соломенной кровати нету одеяла"), and the body has to be whole on it.
/// * *The shoulders and the arms left out near the eye*: an arm left out
///   leaves the chest's side and the sleeve's cut end beside it, the same
///   slab from another side.
/// * **Laid toward the pillow with the cut behind the eye** (chosen):
///   nothing is left out and nothing is cut. Every face of a box is seen
///   from its front or not at all, and a closed box's end facing away from
///   the eye is behind its own front from wherever the eye is -- so this
///   holds at every look, and the tests sweep them all anyway
///   (`in_bed_no_look_finds_a_cut_end_and_no_box_comes_inside_the_near_plane`).
///
/// What it costs: the figure lies lower than everybody else's, its back a
/// little into the mattress where nothing but the eye could see it, and a
/// hand further up the bed; and through a wider frame it lies a little
/// lower, as the near plane reaches further -- past a hundred and three
/// degrees low enough, with a pack on, for a plank bed's pillow to come
/// over the top of the chest. Bare-chested it clears the pillow at every
/// field the slider gives.
fn lying_place(pose: &Pose, rig: &Rig, fov_y: f32) -> Vec3 {
    let torso = crate::logic::player_model::torso_corners(pose, rig, Vec3::ZERO);
    // Bit 1 of a corner is up the body: toward the head, lying.
    let end = |top: bool| torso.iter().enumerate().filter(|(i, _)| (i & 2 != 0) == top).map(|(_, c)| *c).sum::<Vec3>() * 0.25;
    let head = (end(true) - end(false)).with_y(0.0).normalize_or_zero();
    let eye = head * primitive_shared::geometry::LYING_HEAD_REACH + Vec3::Y * primitive_shared::geometry::LYING_EYE;
    // The nearest corner of the neck's end, along the bed, and the
    // highest of the chest's front.
    let neck = torso.iter().enumerate().filter(|(i, _)| i & 2 != 0).map(|(_, c)| c.dot(head)).fold(f32::MAX, f32::min);
    let top = torso.iter().map(|c| c.y).fold(f32::MIN, f32::max);
    let along = head * (eye.dot(head) + NECK_PAST_THE_EYE - neck);
    let (down, aside) = lying_clear(fov_y);
    // The top of every box the near plane can reach across to -- the
    // chest, and a pack's straps a sixteenth proud of it -- `down` under
    // the eye: the near plane reaches no lower than that at any look.
    let boxes = crate::logic::player_model::first_person_boxes(pose, rig, along);
    let highest = boxes
        .iter()
        .filter(|(_, c)| {
            let (low, high) = c.iter().fold((f32::MAX, f32::MIN), |(low, high), p| (low.min(p.y), high.max(p.y)));
            distance_to_box(c, eye.with_y(eye.y.clamp(low, high))) < aside
        })
        .flat_map(|(_, c)| c.iter().map(|p| p.y))
        .fold(top, f32::max);
    along - Vec3::Y * (highest - (eye.y - down))
}

/// **How far under the eye, and out from it, a sleeper's figure is kept**
/// (`lying_place`), blocks, through a frame `fov_y` high (`VIEW_ASPECT`
/// wide): the near plane reaches no lower than `Camera::near_reach` under
/// the eye at any look, nor further across than its corner; and
/// `LYING_CLEAR` more of each. What is in neither is never cut open by it.
fn lying_clear(fov_y: f32) -> (f32, f32) {
    let half = (fov_y * 0.5).tan();
    let down = NEAR_PLANE / (fov_y * 0.5).cos();
    let across = NEAR_PLANE * (1.0 + half * half * (1.0 + VIEW_ASPECT * VIEW_ASPECT)).sqrt();
    (down + LYING_CLEAR, across + LYING_CLEAR)
}

/// The camera's near plane, blocks (`Camera::z_near`).
const NEAR_PLANE: f32 = 0.05;
/// How much clear of the near plane's reach a sleeper's figure is laid
/// (`lying_clear`), blocks: a hair, so a breath does not bring it in.
const LYING_CLEAR: f32 = 0.012;

/// How far `p` is from a box of the figure given by its eight corners (bit
/// 0 across, 1 up, 2 along, as `player_model::first_person_boxes` gives
/// them), nought inside it. The figure's boxes are square-edged: the
/// nearest point is the clamp along each edge.
fn distance_to_box(c: &[Vec3; 8], p: Vec3) -> f32 {
    let mut nearest = c[0];
    for e in [c[1] - c[0], c[2] - c[0], c[4] - c[0]] {
        let length = e.length().max(1e-6);
        nearest += e / length * (p - c[0]).dot(e / length).clamp(0.0, length);
    }
    (p - nearest).length()
}

/// How far up the bed past the eye the cut of the neck is laid
/// (`lying_place`), blocks: more than the tops of the arms stand off the
/// neck's plane when the breath swings them, and enough that a box end
/// tilted by the arms' spread still faces away from the eye beside it.
const NECK_PAST_THE_EYE: f32 = 0.1;

/// **How the arms pass from the screen to the figure as the look goes
/// down**, on the feet, in radians under the level: from fifteen degrees
/// the screen's arm and what it holds are carried, as one body, from where
/// the eye holds them to where the figure's fist holds the same thing --
/// and from forty they are the figure's (`OwnBody::handed_over`).
///
/// It was the mod's dynamic hands, number for number: the screen's arms
/// sunk out of the bottom of the frame from fifteen degrees to thirty-five
/// (`HeldItemRendererMixin`'s `inverseArmHeight`), the figure's drawn past
/// thirty swung back at the shoulder and coming forward by forty
/// (`LivingEntityRendererMixin`). On this figure that left three frames in
/// four of the way with nothing right: at twenty-five an axe head floating
/// at the bottom of the frame with no arm under it, at twenty-eight and
/// thirty nothing held at all, at thirty-two another axe head coming up
/// somewhere else, and to forty-five a head with no fist -- the figure's
/// fist is at its hip, under the eye, and in the frame only past forty
/// ("проблема с опущенной рукой есть"). Three ways were weighed:
///
/// * *The mod's numbers moved*: any sink leaves a stretch with the screen's
///   thing gone and the figure's not yet there, or both at once.
/// * *A switch at one angle*: an axe in one place on one frame and in
///   another on the next.
/// * **One thing, carried** (chosen): the screen's arm and what it holds go
///   rigidly, eased, from the eye's place to the figure's fist -- the
///   figure's grip on the figure's tool, or the figure's fist for anything
///   else -- and are exactly there when the figure's arms take over, so the
///   thing held never jumps, never doubles and never goes. The arm behind
///   it goes with the fist, keeping its way into the frame (`carried_over`),
///   and is the figure's from the hand-over, its fist under the frame's
///   edge by then.
///
/// **From ten, and by a look that eases rather than the mouse's**
/// (`HAND_FOLLOW`): "опускание предмета слишком резкое". Fifteen to forty
/// carried the thing from the bottom of the frame to the hip in a quarter
/// of a turn of the look, and by the look as the mouse had it that frame --
/// a nod from level to sixty in three tenths of a second took it the whole
/// way in seven frames, 0.57 of the frame's height in one of them.
const HANDOFF: (f32, f32) = (10.0 * PI / 180.0, 40.0 * PI / 180.0);
/// **How quickly the arms follow the look down**, radians a second: the
/// hand-over (`HANDOFF`) and the figure's arms coming forward
/// (`FIGURE_ARMS_BACK`) are read off a look that follows the mouse's on a
/// critically damped spring (`OwnBody::hand_down`), not off the mouse's
/// itself. Twelve settles a nod in about four tenths of a second and trails
/// a steady sweep of sixty degrees a second by ten -- a weight coming down
/// after the look, with no overshoot to swing back from. The thing and the
/// arm holding it are carried by one share of one move (`carried_over`),
/// so the spring is never between the fist and what it holds.
///
/// Rejected: *a rate limit* on the share -- a nod at any speed was then a
/// ramp with a corner at each end, the thing starting and stopping dead.
const HAND_FOLLOW: f32 = 12.0;
/// **How low in the frame the screen's fist lets what it holds go**
/// (`build_hands_into`), of the way from the frame's middle to its bottom
/// edge: a thing a little in from the edge is seen whole enough to be
/// known, and the screen's fist rests most things higher than this
/// (`HELD_DOWN`). Past it the arm and the thing are lifted as one.
const FLOOR: f32 = 0.8;
/// How much lower the figure's fist may take what it holds once it has it
/// (`OwnBody::figure_shows_it`): the swap back to the screen's fist is then
/// a lift of no more than this.
const FLOOR_SLACK: f32 = 0.08;
/// The nearest the eye what is held is let be, in blocks along the look:
/// where the screen's fist rests it is six tenths out (`HELD_DOWN`).
const FLOOR_NEAREST: f32 = 0.3;
/// **The eye's own figure carries what it holds, and does not swing it**
/// (`OwnBody::steady_carry`): the most the holding arm is brought forward
/// to keep the fist where it is seen standing still, radians.
///
/// "Анимация бега с опущенным предметом странная -- предмет дёргается и
/// пропадает". The figure everybody else sees swings its arms through 0.85
/// of a radian at a run and bends the elbow 1.15 more, and its own eye
/// looks at it from above the shoulder, stood back until the chest is on
/// the frame's edge (`drawn_feet`). So on the back swing the fist went
/// behind the eye at the height of the eye -- a haft 0.58 behind it -- and
/// the thing held was out of the frame for twenty frames of every thirty,
/// 45 and 60 degrees down; below forty the hand-over carried it there and
/// back across the bottom of the frame. And with the swing gone, a run
/// still stood the figure 0.3 further back than a stand -- its chest leans
/// 0.24 forward and rides lower -- which left the fist straight under the
/// eye and the thing half under the frame's edge at 30 and 45. Measured
/// by `where_the_held_thing_goes`.
///
/// Three ways were weighed:
///
/// * *Stand the figure less far back at a run*: the leaned chest comes
///   into a look straight down, a slab across the bottom of the frame.
/// * *Swing it less, by half*: the haft still left the frame on the back
///   swing at sixty.
/// * **The holding arm carries** (chosen): what a runner with an axe does.
///   The stride is taken out of that arm alone -- the figure's rig less the
///   same moment's rig standing, so a blow, a dig and the carry itself are
///   all still there -- and the arm is brought forward until the fist is
///   as near as it comes to where it is standing still, from the eye.
///   The other arm swings. Only the eye's own figure: the one everybody
///   else sees, and the shadow, run as before.
const CARRY_FORWARD_MOST: f32 = 1.2;
/// The looks down, in degrees, over which the arm is let back from that
/// to where the body has it: a look straight down sees the hip.
const CARRY_FORWARD_TO: (f32, f32) = (60.0, 85.0);
/// **Looking at one's own feet, a haft is laid forward out of the fist, not
/// stood up at the eye** (`OwnBody::carry_of`): over these looks down,
/// degrees, the wrist lets it down to `FEET_HAFT`.
///
/// "Предметы и анимации не адаптированы к взгляду на свои ноги". The figure
/// carries a haft cocked up and forward out of the fist
/// (`player_pose::haft_carry_wrist`), which from outside is a person
/// carrying an axe. From its own eye, stood back behind the eye
/// (`drawn_feet`), the fist is at the hip under the eye and the haft ran
/// from it back up the line of sight: at eighty-nine degrees down an axe's
/// head was a third of the frame and the nearest thing to the eye in the
/// picture, and a knife's blade stood up the middle of it
/// (`looking_at_one_s_own_feet`). Weighed:
///
/// * *The screen's fist from sixty degrees down*: a second hand-over, and
///   the screen's arm turned with the look points down into the ground --
///   the pillar the owner photographed against a block (`VIEW_MODEL_LOOK`).
/// * *The forearm brought up level, the thing in front of the belly*: not
///   built. Looking straight down, forward is up the frame, so a level
///   forearm from a figure stood behind the eye reaches from the bottom edge
///   to the middle of the frame, over the boots the look is for; and the
///   forearm as it is carried -- a fist either side of the boots -- already
///   reads as a body looked down at (the same pictures).
/// * **The wrist lets the haft down, forward of the fist** (chosen): the
///   head ahead of the boots, away from the eye. A block, a plant, a torch
///   and a rod keep their lay. Only the eye's own figure; everybody else,
///   and the shadow, see the carry as it was.
const FEET_HOLD: (f32, f32) = (60.0, 80.0);
/// The haft at a look at the feet, radians forward from straight down:
/// forward and a little down, the head ahead of the feet.
const FEET_HAFT: f32 = 1.2;
/// **The screen's arm stops turning down with the look past these looks**,
/// degrees (`OwnBody::view_model_to_world`): from the first it lags the
/// look on a curve, and from the second it turns no further -- forty-seven
/// degrees down at the most -- turned back up about the fist at rest, so the
/// fist stays low in the frame's corner and the arm lies across the look.
///
/// The view model is posed at a level look and turned with the look as a
/// whole, which is right for a look ahead and for the hand-over. Where the
/// screen's arms are kept past the hand-over -- on a seat, astride, and
/// once with the figure's own in a wall behind the player -- a look
/// straight down turned the arm to point straight down at the ground, end
/// on from the eye: the owner's photograph with his back to a block, a
/// box of skin standing up the middle of the frame and a block of sleeve
/// in its corner, and no body ("предметы и анимации не адаптированы к
/// взгляду на свои ноги"). A hand does not follow the eyes down to the
/// feet. Weighed:
///
/// * *The whole view model kept where it is at forty-seven degrees, turned
///   about the eye*: the arm lay across the look, but the fist went up the
///   frame with it to the middle -- a forearm a third of the frame long and
///   the haft out of its top edge (photographed: `about-the-eye-wall-89`).
/// * *No arms at all at a wall*: an empty frame for a player whose hand
///   holds a torch.
/// * *The arm and what it holds turned together about the fist*: a pick's
///   haft came round towards the eye with it, its head a third of the frame
///   (`about-the-fist-with-the-thing-wall-89`).
/// * **The arm alone turned about its fist** (chosen): the fist where it
///   was, the arm from the frame's bottom edge up to it seen along its
///   length, and what it holds as the look has it -- standing up the frame
///   out of the fist, which never was the pillar. The wrist is what bends.
const VIEW_MODEL_LOOK: (f32, f32) = (40.0, 55.0);
/// How far the figure's arms are swung back at a level look, radians, and
/// over how many degrees of look down that goes, to nothing at forty --
/// which now only an Alt held at a level look shows: past `HANDOFF` they
/// are already forward.
const FIGURE_ARMS_BACK: f32 = 0.7;
const FIGURE_ARMS_BACK_DEGREES: f32 = 20.0;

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
// is there to be seen past forty degrees down (`OwnBody::screen_hands`).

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
///
/// **Where it was before the mod again** ("рука сейчас идёт снизу под
/// наклоном, это странно"; "старая рука хороша и правильная"): a little
/// lower and nearer, the fist in the bottom right corner, with its arm
/// coming in from behind (`RIGHT_ARM_FROM`).
const HELD_DOWN: Vec3 = Vec3::new(0.33, -0.43, -0.62);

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
///
/// **The right arm comes from behind again, as before the mod** (0.45 out,
/// 0.6 down, 0.65 back): the mod's rewrite stood it up out of the bottom
/// edge (0.35, -0.9, 0.25) so the forearm was seen, and the owner saw an
/// arm "идёт снизу под наклоном, это странно" -- in every state, at rest,
/// walking, at a blow, a dig, a block, a mouthful -- and called the arm
/// before it the right one. From behind, the eye sees the end of the arm
/// and the fist on it, foreshortened along the look, the way a hand held
/// out in front of a face is seen.
const RIGHT_ARM_FROM: Vec3 = Vec3::new(0.45, -0.60, 0.65);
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

// How a haft and a spear stand in the fist at rest is the figure's hold
// too (`player_model::HAFT_UP`, `SPEAR_CARRIED`): one hold for both fists.
// A thing in the palm stands upright over the knuckles, a little back
// towards the eye, its face to it; a block too, turned to show two sides --
// in both fists (`player_model::EYE_PALM_UP`, `EYE_BLOCK_UP`).

// **A blow is decided by what is swung** ("анимации не учитывают предмет"):
// the clocks are the hand's (`hand::BodyMotion`), the movement is the
// body's, and it was one nudge for everything -- the corner view model's
// offset, a knife and a pick alike.

/// **A blow is swung by the arm, and the tool goes where the fist takes it**
/// ("игрок чуть двигает рукой, а топор получает сильный импульс"): the fist
/// used to go a tenth of a block while the tool tipped over through most of
/// a right angle in it -- a flick of the wrist throwing an axe. Each blow is
/// four places of the arm, from where the fist is at work (`HELD_AT`): the
/// wind-up at the top, the head's arrival, the rebound off what it met, and
/// the follow-through into air -- key frames of one system
/// (`keyframes::sample`, see `Swing::keys`), each place the fist's, the
/// shoulder's leaning into the blow, and the forearm's roll.
///
/// **And the tool turns only as the arm does** ("топор ... ведёт себя как
/// сосиска"). Each place had a tilt of the tool in the fist as well, up to
/// nearly a right angle, and the arm -- one straight box from a
/// shoulder off the frame -- turned a third of that to reach the fist: at
/// the end of a straight arm with no wrist drawn the haft bent one way and
/// the other through the blow, a kink travelling along a string of
/// sausages. What turns the tool now is what turns an arm without a wrist:
/// the arm swung about its shoulder to reach the fist, the shoulder itself
/// leaning back into the wind-up and forward into the blow, and the forearm
/// rolling over -- the edge turned onto the wood -- all three carrying the
/// tool as one body with the arm (`OwnBody::build_hands_holding`).
#[derive(Clone, Copy)]
struct Swing {
    wind: Reach,
    hit: Reach,
    through: Reach,
    /// Off what was met, from `hit`: a jolt back, as much as the work says
    /// (`rebound_of`).
    rebound: Reach,
}

/// **The head comes down because the arm does**: at the hit the shoulder is
/// up and the fist down and forward, so the arm -- and the haft with it --
/// points down at what is struck. The shoulder went down with the fist, as
/// a hand pushed forward does: the haft stood as upright at the hit as at
/// rest, and a blow read as the arm sliding the tool across the frame and
/// back ("елозит рукой"), with nothing coming down on anything.
///
/// **A chop, as an axe is swung at a trunk** ("рубка как в The Forest"):
/// back and up over the right shoulder, the forearm rolled out so the head
/// leans back to the right; then down across to the left into the
/// crosshair, fast, the shoulder going into it and the edge rolled onto
/// the wood; a short jump back off it or, into air, on down and across by
/// its own weight.
const CHOP: Swing = Swing {
    wind: Reach { fist: Vec3::new(0.16, 0.40, 0.18), shoulder: Vec3::new(0.04, 0.09, 0.08), roll: -0.35 },
    hit: Reach { fist: Vec3::new(-0.20, -0.12, -0.18), shoulder: Vec3::new(-0.10, 0.20, -0.02), roll: 0.22 },
    through: Reach { fist: Vec3::new(-0.30, -0.25, -0.15), shoulder: Vec3::new(-0.12, 0.24, 0.0), roll: 0.32 },
    rebound: Reach { fist: Vec3::new(0.03, 0.05, 0.04), shoulder: Vec3::new(0.0, 0.02, 0.02), roll: -0.10 },
};
/// **A pick comes down from over the head**, straight, into the face: the
/// shoulder up and back for it and then down into the blow, hardly rolled.
const OVERHEAD: Swing = Swing {
    wind: Reach { fist: Vec3::new(0.03, 0.42, 0.16), shoulder: Vec3::new(0.0, 0.10, 0.08), roll: -0.08 },
    hit: Reach { fist: Vec3::new(-0.08, -0.14, -0.20), shoulder: Vec3::new(-0.04, 0.22, -0.02), roll: 0.05 },
    through: Reach { fist: Vec3::new(-0.08, -0.27, -0.13), shoulder: Vec3::new(-0.04, 0.26, 0.0), roll: 0.05 },
    rebound: Reach { fist: Vec3::new(0.0, 0.06, 0.05), shoulder: Vec3::new(0.0, 0.02, 0.02), roll: 0.0 },
};
/// **A spade is driven in low and forward** and levered, not swung over.
const SCOOP: Swing = Swing {
    wind: Reach { fist: Vec3::new(0.02, 0.10, 0.10), shoulder: Vec3::new(0.0, 0.02, 0.04), roll: -0.10 },
    hit: Reach { fist: Vec3::new(-0.06, -0.18, -0.22), shoulder: Vec3::new(-0.01, -0.04, -0.08), roll: 0.10 },
    through: Reach { fist: Vec3::new(-0.06, -0.24, -0.18), shoulder: Vec3::new(-0.01, -0.05, -0.07), roll: 0.15 },
    rebound: Reach { fist: Vec3::new(0.0, 0.04, 0.03), shoulder: Vec3::ZERO, roll: 0.0 },
};
/// **A knife cuts, it does not chop**: a short cock out to the right with
/// the forearm rolled out, and a quick stroke across to the left with the
/// edge rolled through it -- a hand's breadth, where an axe goes half a
/// block. A sickle and anything else that cuts green stuff the same.
const SLASH: Swing = Swing {
    wind: Reach { fist: Vec3::new(0.12, 0.10, 0.06), shoulder: Vec3::new(0.02, 0.02, 0.03), roll: -0.45 },
    hit: Reach { fist: Vec3::new(-0.16, -0.06, -0.16), shoulder: Vec3::new(-0.02, -0.02, -0.06), roll: 0.35 },
    through: Reach { fist: Vec3::new(-0.24, -0.10, -0.10), shoulder: Vec3::new(-0.03, -0.03, -0.05), roll: 0.50 },
    rebound: Reach { fist: Vec3::new(0.03, 0.02, 0.03), shoulder: Vec3::ZERO, roll: -0.10 },
};
// A hoe catches the soil ahead and draws it back; a spade pushes it away.
const RAKE: Swing = Swing {
    wind: Reach { fist: Vec3::new(0.04, 0.22, -0.05), shoulder: Vec3::new(0.0, 0.06, 0.02), roll: -0.14 },
    hit: Reach { fist: Vec3::new(-0.08, -0.12, -0.24), shoulder: Vec3::new(0.0, 0.07, -0.06), roll: 0.08 },
    through: Reach { fist: Vec3::new(-0.06, -0.14, 0.07), shoulder: Vec3::new(0.0, 0.02, 0.04), roll: 0.15 },
    rebound: Reach::REST,
};
const JAB: Swing = Swing {
    wind: Reach::fist(Vec3::new(0.03, 0.05, 0.14)),
    hit: Reach { fist: Vec3::new(-0.07, 0.06, -0.30), shoulder: Vec3::new(-0.02, 0.0, -0.08), roll: -0.12 },
    through: Reach::fist(Vec3::new(-0.07, 0.05, -0.32)),
    rebound: Reach::fist(Vec3::new(0.0, 0.01, 0.04)),
};
/// **A block is pushed, not swung**, and an empty fist punches, straight
/// in: drawn back to the shoulder and driven along the look. A block tipped
/// forward in the fist as it was struck once, which an arm with no wrist
/// drawn showed as the block sliding round the knuckles.
///
/// **Drawn back to be seen** ("удар -- это замах и удар, а не «елозит рукой
/// у живота»"): the punch was cocked seven hundredths of a block and driven
/// sixteen, all inside the bottom corner of the frame in a tenth of a
/// second -- a hand rubbing at the belly. It is drawn back a quarter of a
/// block towards the shoulder over the wind-up and driven out to the
/// crosshair, the shoulder going in behind it.
const PUSH: Swing = Swing {
    wind: Reach { fist: Vec3::new(0.05, 0.06, 0.20), shoulder: Vec3::new(0.01, 0.02, 0.07), roll: 0.0 },
    hit: Reach { fist: Vec3::new(-0.10, 0.08, -0.22), shoulder: Vec3::new(-0.03, 0.01, -0.07), roll: 0.0 },
    through: Reach { fist: Vec3::new(-0.12, 0.05, -0.26), shoulder: Vec3::new(-0.03, 0.0, -0.08), roll: 0.0 },
    rebound: Reach { fist: Vec3::new(0.0, 0.02, 0.06), shoulder: Vec3::ZERO, roll: 0.0 },
};
const PUNCH: Swing = Swing {
    wind: Reach { fist: Vec3::new(0.08, 0.04, 0.24), shoulder: Vec3::new(0.02, 0.01, 0.08), roll: -0.25 },
    hit: Reach { fist: Vec3::new(-0.14, 0.12, -0.24), shoulder: Vec3::new(-0.04, 0.02, -0.08), roll: 0.15 },
    through: Reach { fist: Vec3::new(-0.17, 0.10, -0.28), shoulder: Vec3::new(-0.04, 0.01, -0.09), roll: 0.15 },
    rebound: Reach { fist: Vec3::new(0.02, 0.02, 0.06), shoulder: Vec3::ZERO, roll: 0.0 },
};
/// **A stone in the fist comes down on what it hits**, as a hammer does:
/// up over the shoulder, and down into the crosshair.
const HAMMER: Swing = Swing {
    wind: Reach { fist: Vec3::new(0.08, 0.34, 0.16), shoulder: Vec3::new(0.02, 0.08, 0.07), roll: -0.20 },
    hit: Reach { fist: Vec3::new(-0.10, -0.06, -0.22), shoulder: Vec3::new(-0.05, 0.16, -0.02), roll: 0.10 },
    through: Reach { fist: Vec3::new(-0.12, -0.16, -0.18), shoulder: Vec3::new(-0.06, 0.20, 0.0), roll: 0.12 },
    rebound: Reach { fist: Vec3::new(0.0, 0.05, 0.04), shoulder: Vec3::new(0.0, 0.02, 0.02), roll: 0.0 },
};
/// **A log or a block of stone is heaved**: lifted high over the head --
/// the whole of the arm, the shoulder with it -- and brought down hard and
/// low. Slow up (`combat::improvised_swing`, a second and a half a heave),
/// and the widest of all.
const HEAVE: Swing = Swing {
    wind: Reach { fist: Vec3::new(0.02, 0.48, 0.20), shoulder: Vec3::new(0.0, 0.14, 0.10), roll: -0.05 },
    hit: Reach { fist: Vec3::new(-0.10, -0.24, -0.24), shoulder: Vec3::new(-0.03, 0.12, -0.04), roll: 0.05 },
    through: Reach { fist: Vec3::new(-0.12, -0.34, -0.18), shoulder: Vec3::new(-0.03, 0.16, -0.02), roll: 0.05 },
    rebound: Reach { fist: Vec3::new(0.0, 0.06, 0.05), shoulder: Vec3::new(0.0, 0.02, 0.02), roll: 0.0 },
};
/// **How much of a chop anything else makes**: a tool that is not an axe
/// at a trunk, and anything else with a haft -- a stick, a club -- at
/// anything, more of it the heavier the head.
const CHOP_OTHER: f32 = 0.6;
const CHOP_LIGHT: (f32, f32) = (0.45, 0.85);
/// Where in the run-up to the head's arrival the wind-up ends: the rest
/// is the blow itself, gathering speed. And how much of the recovery the
/// rebound off wood takes, and the follow-through into air.
///
/// **The wind-up is most of the run-up** -- seven tenths of it, arriving
/// eased so the arm is seen to stop at the top -- and the blow itself the
/// last three tenths, gathering speed: what an eye reads as a blow struck
/// rather than a hand moved. At a half it was the same distance at half the
/// speed both ways, which read as neither.
const WIND_SHARE: f32 = 0.7;
const REBOUND_SHARE: f32 = 0.15;
const THROUGH_SHARE: f32 = 0.3;
/// **A longer thing swings a wider arc**: the blow's places are for this
/// length, in blocks, and scaled by the held thing's length over it --
/// within `REACH_SPAN`.
const REACH_OF: f32 = 0.7;
const REACH_SPAN: (f32, f32) = (0.85, 1.2);
/// **A thrust drives the fist along the look**, the shoulder going in
/// behind it, at full reach; drawn back it comes the other way by the
/// clock's own share (`hand::BodyMotion::thrust`, which is eased already).
const THRUST: Reach = Reach { fist: Vec3::new(-0.05, 0.03, -0.30), shoulder: Vec3::new(-0.02, 0.0, -0.08), roll: 0.0 };
/// **A spear drawn back for a throw**, at a whole hold: the fist back past
/// the eye and up to the height of the cheek, the shoulder gone back behind
/// it -- a javelin carried back along the look over the shoulder, where the
/// eye sees the haft come in from the right edge and run out to the point
/// right of the crosshair. Off-screen, the fist; the haft is what tells it.
///
/// **Out to the right and below the eye**, a hand's breadth further than
/// the cheek: the haft laid along the look from there is half a block from
/// the eye, and comes in from the edge of the frame a spear's width across.
/// Back at the cheek it ran a third of a block from the eye, as wide as a
/// plank across the right of the frame.
const SPEAR_WOUND: Reach = Reach { fist: Vec3::new(0.18, 0.10, 0.62), shoulder: Vec3::new(0.04, 0.04, 0.12), roll: 0.0 };
/// ...brought through past the shoulder going forward, high, at its
/// fastest (`hand::HURL_RELEASE`)...
const SPEAR_LET_GO: Reach = Reach { fist: Vec3::new(-0.04, 0.12, -0.14), shoulder: Vec3::new(-0.02, 0.03, -0.08), roll: 0.0 };
/// ...and on down across in front of the body, empty, before it comes home.
const SPEAR_FOLLOWED: Reach = Reach { fist: Vec3::new(-0.14, -0.14, -0.26), shoulder: Vec3::new(-0.04, -0.03, -0.10), roll: 0.15 };
/// Where in a throw the arm has followed through furthest, a share of it.
const SPEAR_FOLLOWED_AT: f32 = 0.5;

/// **Where a throw has the arm**: drawn back as far as the hold has wound it,
/// or through the whip and the follow-through (`hand::BodyMotion::hurl`) from
/// wherever the hold had it -- quick out of the wind-up and gathering speed to
/// the release (Better Combat's `EASEINQUAD` strike, as a blow's), eased out
/// across the body, eased home.
fn throw_reach(motion: &crate::logic::hand::BodyMotion) -> Reach {
    let wound = SPEAR_WOUND.scaled(motion.wound);
    match motion.hurl {
        None => wound,
        Some(t) => {
            let keys = [
                key(0.0, wound, Ease::Linear),
                key(crate::logic::hand::HURL_RELEASE, SPEAR_LET_GO, Ease::InQuad),
                key(SPEAR_FOLLOWED_AT, SPEAR_FOLLOWED, Ease::OutQuad),
                key(1.0, Reach::REST, Ease::InOutQuad),
            ];
            sample(&keys, t)
        }
    }
}

/// **How level the eye's spear is laid**, 0 carried to 1 along the look: by
/// the thrust as it drives the point out (`SPEAR_DRIVEN`, the figure's own),
/// and by a throw as it is wound back (once thrown, it is not in the hand).
///
/// The eye's spear stayed at its carry through a thrust -- a third of a
/// right angle up off the look, the fist moving under it -- so the point went
/// out over whatever was aimed at, never to it. The figure's has been
/// levelled by the thrust from the start (`held_sprite_transform_on`).
fn spear_level(motion: &crate::logic::hand::BodyMotion) -> f32 {
    // **Levelled by the drive alone; drawn back, it goes with the arm** --
    // which cocks its point three degrees up over the draw, smoothly, and
    // brings it down through the drive. It was levelled by the draw too
    // (`thrust.abs()`), so a spear
    // drawn back a third of the way level had to come back up to its carry
    // where the thrust passes rest -- two frames into the strike -- and go
    // down again: the point flicked five degrees up and down at the start of
    // every thrust (`the_spear_wound_up_frame_by_frame`), the "дёргается" of
    // the wind-up. Rejected, the signed thrust: a spear that rose as it was
    // drawn back would dip its point the wrong way before the blow. Rejected
    // too, a lay of its own off the blow's clock rising through the draw: a
    // field on `BodyMotion` for a third of a tenth of a second of levelling
    // nobody misses -- the draw is a pull back along the carry, and the
    // drive is where the point comes down to what it is aimed at.
    let driven = motion.thrust.clamp(0.0, 1.0);
    driven.max(motion.wound).clamp(0.0, 1.0)
}

/// Whether a thrown spear has left the eye's hand: from the first frame of
/// the throw the flight is the spear (`Arms::thrown`, `hand::HURL_RELEASE`
/// for why not later), and the arm that whips through is empty.
fn spear_let_go(motion: &crate::logic::hand::BodyMotion) -> bool {
    motion.hurl.is_some()
}

/// **A block is set down forward and down**, the shoulder dipping into it,
/// quick out and eased home: where the movement is deepest, a share of the
/// way through, and how deep.
const PLACE: Reach = Reach { fist: Vec3::new(-0.06, -0.08, -0.20), shoulder: Vec3::new(-0.01, -0.03, -0.06), roll: 0.10 };
const PLACE_DEEPEST: f32 = 0.35;
/// **A mouthful is brought to the mouth**: under the middle of the frame and
/// near the eye, bobbing as it is chewed -- turned to the mouth by the arm
/// that brings it, the forearm rolled in so its face is to the eye, not in
/// the fist. Up over the first sixth and down over the last quarter
/// (`player_pose::held_up`'s timing), so the hand arrives with a snap and
/// goes back without one.
const MOUTH: Vec3 = Vec3::new(0.04, -0.17, -0.40);
const MOUTH_ROLL: f32 = 0.30;
const CHEW: f32 = 0.015;
/// **A change of slot lowers the thing out of the frame and raises the new
/// one** (vanilla's `equippedProgress`): where the lowered fist is, from
/// where it is held, and its roll; how long the old thing takes to go down
/// and the new one to come up, seconds. It used to change in the fist
/// between one frame and the next, an axe turning into a loaf in place.
///
/// The shoulder goes down nearly as far as the fist: the arm is lowered
/// whole, as vanilla's is, and only tips a little -- a fist dropped under a
/// shoulder left where it was stood the arm on end and the haft with it.
const EQUIP_DROP: Reach = Reach { fist: Vec3::new(0.04, -0.40, 0.10), shoulder: Vec3::new(0.04, -0.34, 0.10), roll: -0.25 };
const EQUIP_DOWN_SECONDS: f32 = 0.12;
const EQUIP_UP_SECONDS: f32 = 0.24;
/// **How much of the arm's box is the hand**, blocks from its end: the
/// part a haft goes through. The fist (`player.bbmodel`'s `fist right`) is a
/// hand's breadth and a half -- 1.5 sixteenths -- up from the end, so the
/// hand is twice that; past it is the forearm, which nothing held may be
/// in (`seat_out_of_the_arm`). And how far clear of the forearm the
/// thing's deepest corner is kept.
pub(crate) const HAND_LENGTH: f32 = 3.0 / 16.0;
const SEAT_CLEAR: f32 = 0.01;
/// **How deep in the forearm a line has to run before what lies on it is
/// slid the whole way out**, in blocks from the middle of its chord to the
/// nearest face: under this the slide is the share of it the depth is
/// (`seat_out_of_the_arm`). A sixteenth and a half, of the 1.8 from the
/// forearm's middle to its face (`SEAT_CLEAR` included): a haft through the
/// sleeve is slid all the way, and one that only clips its edge is let clip
/// it. Wider is a gentler slide as a haft turns into the sleeve and a deeper
/// clip; at a sixteenth the spear drawn back to be thrown still went a
/// tenth of a block in a frame.
const SEAT_GRAZE: f32 = 1.5 / 16.0;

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
    /// The torso and legs as `OwnBody::build_into` draws them, laid into the
    /// hand's slice as depth alone before the arms
    /// (`renderer::own_trunk_depth_pipeline`).
    pub trunk: (Vec<ActorVertex>, Vec<u32>),
}

impl FirstPersonHands {
    pub fn clear(&mut self) {
        self.trunk.0.clear();
        self.trunk.1.clear();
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
/// **The arms nod forward at each footfall**, radians at a walk, a little
/// behind the dip in the stride (radians of it): vanilla's view bob turns
/// the hand about its side axis by `|cos(f*pi - 0.2)| * 5 deg` as well as
/// moving it, and without the turn a stride is a fist sliding along a
/// curve rather than an arm carried by a body putting its weight down.
const STRIDE_NOD: f32 = 0.035;
const STRIDE_NOD_LAG: f32 = 0.2;
/// **A run carries the arms lower**, tipped down about the eye, the stride
/// half again as big: where the fists go and how far they tip, at a sprint.
const RUN_LOWER: Vec3 = Vec3::new(0.02, -0.06, 0.03);
const RUN_TIP: f32 = 0.10;
const RUN_SWAY: f32 = 1.5;
/// **Off the ground the arms come up a little**, for balance.
const AIR_LIFT: Vec3 = Vec3::new(0.0, 0.035, 0.0);
/// **The arms lag a look swept round** and come back after it: how quickly
/// the arms' own look follows the eye's, a second -- empty-handed and with
/// the heaviest thing there is in the fist (`Sway::heavy`); how much of the
/// gap they trail by; and the most of a gap that counts, in radians.
const LAG_RATE: f32 = 9.0;
const LAG_RATE_HEAVY: f32 = 5.0;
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
    /// **How heavy what the right fist holds is**, 0 for nothing to 1 for
    /// the heaviest swing there is (`heaviness`): the whole arm, tool and
    /// all, follows a turn slower by it (`LAG_RATE_HEAVY`).
    heavy: f32,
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
        self.look = Some(look - gap + gap * ease(LAG_RATE + (LAG_RATE_HEAVY - LAG_RATE) * self.heavy));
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
        // The nod a step behind the dip (`STRIDE_NOD`).
        let nod = (self.phase - STRIDE_NOD_LAG).cos().abs() * STRIDE_NOD * size;
        Mat4::from_rotation_y(gap.x * LAG_SHARE)
            * Mat4::from_rotation_x(-gap.y * LAG_SHARE - RUN_TIP * self.run - nod)
            * Mat4::from_rotation_z(-self.phase.sin() * STRIDE_ROLL * size)
            * Mat4::from_translation(offset)
    }
}

/// **The screen's fist lowered and raised round a change of slot** (see
/// above `EQUIP_DROP`): what it shows while the old thing goes down, and
/// how far up it is, 0 down out of the frame to 1 held.
#[derive(Debug, Clone, Copy, Default)]
struct Equip {
    /// What the fist shows, once the first step has said.
    shown: Option<Option<primitive_shared::types::BlockId>>,
    up: f32,
}

impl Equip {
    /// A frame of it, `held` in the slot: the old thing goes down while it
    /// is not what is held, changes at the bottom, and the new one comes up.
    /// The first thing ever held is simply there.
    fn step(&mut self, dt: f32, held: Option<primitive_shared::types::BlockId>) {
        let Some(shown) = self.shown else {
            *self = Equip { shown: Some(held), up: 1.0 };
            return;
        };
        if shown != held {
            self.up -= dt / EQUIP_DOWN_SECONDS;
            if self.up <= 0.0 {
                *self = Equip { shown: Some(held), up: 0.0 };
            }
        } else {
            self.up = (self.up + dt / EQUIP_UP_SECONDS).min(1.0);
        }
    }

    /// What the screen's fist draws: the old thing until it is down.
    fn shows(&self, held: Option<primitive_shared::types::BlockId>) -> Option<primitive_shared::types::BlockId> {
        self.shown.unwrap_or(held)
    }

    /// Where the lowering has the arm, off where it is held: one curve both
    /// ways, so a slot changed back halfway down turns round where it is.
    fn reach(&self) -> Reach {
        let up = if self.shown.is_some() { self.up } else { 1.0 };
        EQUIP_DROP.scaled(Ease::InOutQuad.of(1.0 - up))
    }
}

/// **What is held has weight** ("вес предмета не чувствуется, инерции
/// нет"), and it is the whole arm's: a heavy thing in the fist makes the arm
/// follow a turn slower (`Sway::heavy`), the arm and the tool together.
///
/// It was a spring of the tool's own about the fist (`HeldWeight`), thrown
/// by the fist's acceleration: the head left behind as the hand set off and
/// carried on as it stopped -- a quarter of a right angle off the arm at a
/// sprint's footfall, a turn's start and stop, and the most of all through a
/// blow, and still swinging after the hand was still. On the end of a
/// straight arm with no wrist drawn that is not a weight but a joint that is
/// not there: "топор ... ведёт себя как сосиска". Three ways were weighed:
///
/// * *The spring, softer*: still a tool moving in a fist that does not move.
/// * *The spring under the whole arm*, about the shoulder: an arm bouncing
///   on its shoulder at every step -- the same sausage one joint up.
/// * **The arm slower round a turn** (chosen): no joint at all; a heavy axe
///   comes round after the look later than a knife does, and the blow's own
///   length is already the head's (`hand::blow_seconds`).
///
/// 0 for the lightest thing there is (`hand::heft` and a haft's length) to 1
/// for the heaviest.
fn heaviness(held: Option<primitive_shared::types::BlockId>, length: f32) -> f32 {
    const LIGHTEST: f32 = 0.1;
    const HEAVIEST: f32 = 1.2;
    let mass = (crate::logic::hand::heft(held) + 0.4 * (length - 0.5)).clamp(LIGHTEST, HEAVIEST);
    (mass - LIGHTEST) / (HEAVIEST - LIGHTEST)
}

/// An angle brought into -pi..pi.
fn wrap(angle: f32) -> f32 {
    (angle + PI).rem_euclid(std::f32::consts::TAU) - PI
}

/// The body's clocks, and the moment they were last stepped to.
#[derive(Debug, Default)]
pub struct OwnBody {
    animator: Animator,
    /// The figure as everybody else is shown it this frame, crouch, lean and
    /// all: what the sun sees (`build_shadow_into`).
    whole: Rig,
    /// ...and as the eye's own figure is drawn in it: the same arms on the
    /// trunk and legs of the moment before the blow (`still_under_the_blow`).
    rig: Rig,
    /// That trunk and those legs, eased frame to frame as `whole` is.
    still: Option<Rig>,
    /// The pose to draw, or nothing: before the server has said who this
    /// player is, and while they lie dead.
    pose: Option<Pose>,
    last_feet: Option<DVec3>,
    /// Where the physics has the feet: the body is stood back from here
    /// (`drawn_feet`).
    feet: DVec3,
    look_yaw: f32,
    pitch: f32,
    /// The frame's height, radians (`Moment::fov_y`).
    fov_y: f32,
    /// Width / height of the viewport. Headless pose callers use 16:9.
    viewport_aspect: Option<f32>,
    /// Local physics owns both the crouch button's accepted state and the
    /// eased camera height. A server snapshot can be several frames behind.
    local_stance: Option<(bool, f32)>,
    body_room: Option<(Vec3, Vec3)>,
    /// The eye looking about on its own (`logic::free_look`), held or still
    /// coming back.
    looking_about: bool,
    /// The one-off count of the player's own line last seen: a new one is
    /// a blow, a mouthful, a block set down, begun on the figure as it is
    /// on everybody else's (`RemotePlayers::apply`).
    gesture: Option<u8>,
    /// What the body's movement does to the screen's arms (`Sway`).
    sway: Sway,
    /// The change of slot under way (`Equip`).
    equip: Equip,
    /// The look down the arms follow, radians under the level, and how fast
    /// it is coming (`HAND_FOLLOW`); nothing until the first step.
    hand_down: Option<(f32, f32)>,
    /// `rig` with the stride taken out of the holding arm
    /// (`steady_carry`): what the eye's figure is drawn in.
    carry: Rig,
    /// `carry` with the arms at rest -- what the figure's own work does to
    /// them left out, as `still_under_the_blow` leaves it out of the trunk:
    /// what the eye's hands go by (`resting_pose`).
    resting_carry: Rig,
    /// The hand's blow under way, as the hand last said it
    /// (`follow_hand`): what the figure under the eye works by.
    blow: Option<crate::logic::hand::Stroke>,
    /// `seen_rig` with the right arm held back from the eye, as far as a
    /// blow needs it to be (`step_hands`, `eye_rig`); nothing until it has
    /// been worked out this frame.
    eye_rig: Option<Rig>,
    /// Where the middle of what the figure's fist holds is, in that fist's
    /// own frame, and of what: measured wherever the thing was last built
    /// for the figure (`figure_shows_it`).
    held_middle: std::cell::Cell<Option<(primitive_shared::types::BlockId, Vec3)>>,
    /// `figure_shows_it`, decided once a step: asked again between the
    /// building of one fist and the other, with the middle just measured,
    /// it changed its answer inside a frame and both drew the thing.
    figure_shows: bool,
    /// For each box of the figure that can be left out -- every part, and
    /// the pack at `PART_COUNT` -- how much longer it is left out, seconds:
    /// found in something solid it is `BURIED_LINGER`, and it counts down
    /// once it is out (`leave_out_the_buried`). Nought is drawn. Never an
    /// arm: the arms are the view model's.
    buried: [f32; BURIABLE],
    /// **Everything drawn, walls or not**, for a measure of what leaving
    /// the buried out changes from one binary (`the_walls_round_the_eye`).
    #[cfg(test)]
    pub(crate) draw_the_buried: bool,
}

/// How many boxes `OwnBody::leave_out_the_buried` decides about: every part
/// of the figure, and the pack after them (`player_model::first_person_boxes`).
const BURIABLE: usize = crate::logic::player_model::PART_COUNT + 1;
// One bit a box in `OwnBody::left_out`.
const _: () = assert!(BURIABLE <= 32);

/// **How long a box of the figure stays left out after it was last in
/// something**, seconds (`OwnBody::leave_out_the_buried`). A stride swings a
/// boot and a hand in and out of a wall a hand's breadth away twice a
/// second, and a box that came and went with it would blink; a quarter of a
/// second covers a stride's swing at a walk, and is short enough that a
/// player stepping off a wall sees the figure back before they think to
/// look for it.
const BURIED_LINGER: f32 = 0.25;

/// The figure's arms, which are never left out: they are drawn with the
/// screen's, over the world (`OwnBody::build_arms_into`).
const ARM_PARTS: [usize; 4] = [crate::logic::player_model::ARM_RIGHT, crate::logic::player_model::FOREARM_RIGHT, crate::logic::player_model::ARM_LEFT, crate::logic::player_model::FOREARM_LEFT];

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

/// **Which blow a thing makes**: the swing, and how much of it -- by what
/// is swung and what it meets (`hand::Stroke::target`).
fn stroke_swing(held: Option<primitive_shared::types::BlockId>, hold: EyeHold, stroke: &crate::logic::hand::Stroke) -> (Swing, f32) {
    use primitive_shared::blocks::Work;
    use primitive_shared::combat::Heft;
    if held.is_some_and(primitive_shared::types::is_hoe) { return (RAKE, 1.0); }
    if held.is_some_and(primitive_shared::types::is_knife) { return (SLASH, 1.0); }
    // **By what the thing is to a blow** (`combat::heft`): a log heaved, a
    // stone brought down, anything soft or nothing at all punched.
    match (hold, primitive_shared::combat::heft(held)) {
        (EyeHold::Block | EyeHold::Palm, Heft::Heavy) => return (HEAVE, 1.0),
        (EyeHold::Block | EyeHold::Palm, Heft::Stone) => return (HAMMER, 1.0),
        (EyeHold::Block, _) => return (PUSH, 1.0),
        (EyeHold::Palm | EyeHold::Empty, _) => return (PUNCH, 1.0),
        (EyeHold::Haft(_) | EyeHold::Spear, _) => {}
    }
    let def = held.map(|block| primitive_shared::blocks::definition(primitive_shared::types::block_kind(block)));
    let tool = def.filter(|def| def.tool.is_some()).map(|def| def.work);
    match (tool, stroke.target) {
        (Some(Work::Wood), _) => (CHOP, 1.0),
        (Some(Work::Stone), _) => (OVERHEAD, 1.0),
        (Some(Work::Ground), _) => (SCOOP, 1.0),
        (Some(Work::Plant | Work::Any), _) => (SLASH, 1.0),
        (_, Some(Work::Wood)) => (CHOP, CHOP_OTHER),
        _ => (CHOP, CHOP_LIGHT.0 + (CHOP_LIGHT.1 - CHOP_LIGHT.0) * stroke.heft),
    }
}

/// **How hard what was met throws the blow back**, a share of the swing's
/// own `rebound`: stone hardest, wood as the swing says, earth and green
/// stuff hardly at all -- the light kick off a hit (Better Combat's
/// `returnTick`) that tells the hand what it struck.
fn rebound_of(target: primitive_shared::blocks::Work) -> f32 {
    use primitive_shared::blocks::Work;
    match target {
        Work::Stone => 1.3,
        Work::Wood => 1.0,
        Work::Ground => 0.5,
        Work::Plant | Work::Any => 0.3,
    }
}

impl Swing {
    /// **The blow as key frames** (`keyframes::sample`), on the stroke's own
    /// clock: up to the wind-up eased out -- the arm arriving at the top and
    /// pausing -- and from there to the head's arrival eased in, gathering
    /// speed all the way to the wood ("замах набирает скорость"; Better
    /// Combat's `EASEINQUAD` strike); then off what it met, a quick jolt
    /// back and home, or into air on through and home.
    fn keys(self, stroke: &crate::logic::hand::Stroke) -> [Key; 5] {
        let impact = stroke.impact.clamp(0.1, 0.9);
        let after = |share: f32| impact + share * (1.0 - impact);
        let last = match stroke.target {
            Some(work) => key(after(REBOUND_SHARE), self.hit.add(self.rebound.scaled(rebound_of(work))), Ease::OutCubic),
            None => key(after(THROUGH_SHARE), self.through, Ease::OutQuad),
        };
        [
            key(0.0, Reach::REST, Ease::Linear),
            key(WIND_SHARE * impact, self.wind, Ease::InOutQuad),
            key(impact, self.hit, Ease::InQuad),
            last,
            key(1.0, Reach::REST, Ease::InOutCubic),
        ]
    }
}

/// **Where a swung blow has the arm**, `stroke` of the way through it,
/// `size` of the swing's own places.
fn stroke_at(swing: Swing, size: f32, stroke: &crate::logic::hand::Stroke) -> Reach {
    if stroke.phase <= 0.0 || stroke.phase >= 1.0 {
        return Reach::REST;
    }
    sample(&swing.keys(stroke), stroke.phase).scaled(size)
}

/// **Where the right arm goes**, by what it holds and what the hand is
/// doing: its way off `rest` -- where the fist is held this frame -- in the
/// view model's space. See above `Swing`. What it holds goes with it, as
/// one body with the arm (`OwnBody::build_hands_holding`).
fn right_hand(hold: EyeHold, motion: &crate::logic::hand::BodyMotion, held: Option<primitive_shared::types::BlockId>, rest: Vec3) -> Reach {
    use primitive_shared::protocol::Action;
    if let Some(t) = motion.cut {
        let low = Reach { fist: Vec3::new(-0.08, -0.08, -0.17), shoulder: Vec3::new(0.0, -0.02, -0.04), roll: -0.22 };
        let draw = low.add(Reach { fist: Vec3::new(-0.12, 0.015, 0.14), shoulder: Vec3::ZERO, roll: 0.34 });
        return sample(&[key(0.0, Reach::REST, Ease::Linear), key(0.18, low, Ease::InOutQuad),
            key(0.41, draw, Ease::OutQuad), key(0.56, low, Ease::InOutQuad), key(0.82, draw, Ease::OutQuad),
            key(1.0, Reach::REST, Ease::InOutQuad)], t);
    }
    if let Some(t) = motion.till.filter(|_| held.is_some_and(primitive_shared::types::is_hoe)) {
        return sample(&[key(0.0, Reach::REST, Ease::Linear), key(0.23, RAKE.wind, Ease::OutQuad),
            key(0.47, RAKE.hit, Ease::InQuad), key(0.76, RAKE.through, Ease::InOutQuad),
            key(1.0, Reach::REST, Ease::InOutQuad)], t);
    }
    if motion.knife_jab && held.is_some_and(primitive_shared::types::is_knife) {
        if let Some(stroke) = &motion.stroke { return stroke_at(JAB, 1.0, stroke); }
    }
    let mut reach = Reach::REST;
    match hold {
        EyeHold::Spear => {
            // The lunge's own clock is eased (`Hand::lunge`): straight keys
            // from drawn back through rest to the full reach.
            let keys = [key(-1.0, THRUST.scaled(-1.0), Ease::Linear), key(0.0, Reach::REST, Ease::Linear), key(1.0, THRUST, Ease::Linear)];
            reach = reach.add(sample(&keys, motion.thrust)).add(throw_reach(motion));
        }
        EyeHold::Haft(length) => {
            if let Some(stroke) = motion.stroke.as_ref() {
                let longer = (length / REACH_OF).clamp(REACH_SPAN.0, REACH_SPAN.1);
                let (swing, size) = stroke_swing(held, hold, stroke);
                reach = reach.add(stroke_at(swing, size * longer, stroke));
            }
        }
        EyeHold::Block | EyeHold::Palm | EyeHold::Empty => {
            if let Some(stroke) = motion.stroke.as_ref() {
                let (swing, size) = stroke_swing(held, hold, stroke);
                reach = reach.add(stroke_at(swing, size, stroke));
            }
        }
    }
    match motion.act {
        Some((Action::Place, t)) => {
            let keys = [key(0.0, Reach::REST, Ease::Linear), key(PLACE_DEEPEST, PLACE, Ease::OutCubic), key(1.0, Reach::REST, Ease::InOutQuad)];
            reach = reach.add(sample(&keys, t));
        }
        Some((action @ (Action::Eat | Action::Drink), t)) => {
            use crate::logic::player_pose::{bite, mouth_raise};
            let drinking = matches!(action, Action::Drink);
            let target = if drinking { Vec3::new(0.075, -0.22, -0.48) } else { MOUTH };
            let mouth = Reach {
                fist: target - rest,
                shoulder: if drinking { Vec3::new(-0.08, -0.16, -0.12) } else { Vec3::ZERO },
                roll: if drinking { 0.12 } else { MOUTH_ROLL },
            };
            reach = reach.add(mouth.scaled(mouth_raise(t)));
            if !drinking {
                reach = reach.add(Reach::fist(Vec3::Y * CHEW * bite(t)));
            }
        }
        _ => {}
    }
    reach
}

/// **Kept out of the forearm**: how far to slide what the fist holds along
/// its own length, `along`, so that no corner of it is inside the box the
/// arm is drawn as, short of the hand at its end (`HAND_LENGTH`) -- given
/// those corners where the fist has them (`points`), and the arm's box
/// (`player_model::eye_arm_box`).
///
/// "Предметы в руках просто болтаются внутри руки": a haft is gripped at
/// the fist, which is on the arm's centre line a hand's breadth short of
/// its end, and the screen's arm comes from behind the eye
/// (`RIGHT_ARM_FROM`) -- so it runs up into the frame along the look, a
/// third of a right angle off the haft standing up out of it. Everything
/// of the haft below the grip ran back down the forearm, a quarter of a
/// block deep: a third of an axe, half of a spear (which then read as a
/// knife), and the butt of every tool in the sleeve. Slid up its own
/// length until its last corner is in the hand, it comes out of the fist
/// and none of it is in the forearm; the slide is the same every frame
/// for one thing in one hold, so it stays as fixed in the fist as the grip
/// was.
///
/// Four ways were weighed:
///
/// * *Out of the box altogether*, the butt on the box's end. Photographed:
///   the haft stood on the end of the arm like a stick balanced on a
///   stump, three tenths of a block up, an axe's head off the top of the
///   frame at rest. A fist holds a haft *through* it.
/// * *A shorter butt* -- the grip moved to the end of every model. It
///   changes the figure's hold, which shares the grip (`HAFT_UP`), and does
///   nothing for a spear, whose length runs along the arm.
/// * *The haft held square to the arm*, as a real fist holds it. With the
///   arm from behind the eye that stands the haft back towards the eye --
///   a tool pointing at the player -- and the hold the owner approved is
///   gone.
/// * **Slid up its own length until it is out of the forearm** (chosen):
///   the same hold, the same line through the fist, the butt in the hand
///   -- where a hand holds an axe it swings.
fn seat_out_of_the_arm(points: impl Iterator<Item = Vec3>, along: Vec3, arm: (Mat4, Vec3, Vec3)) -> f32 {
    let (to_unit, low, high) = arm;
    let along = along.normalize_or_zero();
    let way = to_unit.transform_vector3(along);
    if way.length_squared() < 1e-12 {
        return 0.0;
    }
    // The forearm: the box less the hand at its end (`HAND_LENGTH`), grown
    // by `SEAT_CLEAR` -- in the arm's own units.
    let unit = crate::logic::player_model::SCALE;
    let clear = SEAT_CLEAR / unit;
    let low = Vec3::new(low.x, low.y + HAND_LENGTH / unit, low.z) - Vec3::splat(clear);
    let high = high + Vec3::splat(clear);
    let mut slide = 0.0f32;
    for point in points {
        let p = to_unit.transform_point3(point);
        // Where along `way` this corner is in the box, if ever: the slab
        // test, axis by axis.
        let (mut enter, mut leave) = (f32::MIN, f32::MAX);
        for axis in 0..3 {
            if way[axis].abs() < 1e-9 {
                if p[axis] <= low[axis] || p[axis] >= high[axis] {
                    enter = f32::MAX;
                }
                continue;
            }
            let (a, b) = ((low[axis] - p[axis]) / way[axis], (high[axis] - p[axis]) / way[axis]);
            enter = enter.max(a.min(b));
            leave = leave.min(a.max(b));
        }
        // **As much of the way out as the line is deep in the box**
        // (`SEAT_GRAZE`): the whole of it for a haft running down the
        // forearm, nothing for a line that only grazes an edge.
        //
        // "При замахе копья оно немного дёргается": every corner whose line
        // crossed the box at all used to be slid the whole way out past it.
        // The slide is a slide along the haft, and while the hold stays the
        // hold that is one number every frame; but drawn back to be thrown,
        // the spear turns against the forearm, and the moment the line from
        // its butt began to clip a corner of the sleeve the whole spear went
        // seven tenths of a block along its own length in one frame, eight
        // tenths of a second into the hold, and came back as suddenly a
        // seventh of a second later (`the_spear_wound_up_frame_by_frame`).
        // How deep a line runs in a box grows from nothing as it starts to
        // cross it, and falls to nothing as it leaves by a side, so the
        // slide weighted by it does too. What it costs: a corner may sit in
        // the sleeve's edge, never deeper than `SEAT_GRAZE`.
        // Rejected: **easing the slide over time**, which turns the snap into
        // a lurch a tenth of a second long and still slides a spear a block
        // for a clipped edge; **sliding only corners inside the box**, which
        // still jumps when a corner crosses into it through the face its way
        // out is furthest from; and **the whole way for a corner inside, by
        // depth for one outside** -- tried, and a corner leaving the sleeve
        // by its side took the whole slide with it: 0.23 blocks for a
        // quarter of a degree (`a_spear_turned_against_the_forearm_...`).
        if enter < leave && leave > 0.0 {
            // How deep in the box the line runs, in blocks: from the middle
            // of its chord through it to the nearest face. Nothing where it
            // grazes or leaves by a side, half the forearm's thickness down
            // its middle.
            let middle = p + way * (0.5 * (enter.max(-1e3) + leave.min(1e3)));
            let deep = ((middle - low).min(high - middle).min_element().max(0.0) * unit / SEAT_GRAZE).clamp(0.0, 1.0);
            slide = slide.max(leave * deep * deep * (3.0 - 2.0 * deep));
        }
    }
    // `way` is one block of `along` in the arm's units, so the slide is
    // in blocks already.
    slide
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

/// **`PRIMITIVE_OWN_DIG=1` puts the player's own figure to work**, as if a
/// block were being broken, without a block or a click: the figure under
/// the eye is the one thing a photograph of a dig through the player's own
/// eye has to show, and it digs only while the server echoes a mouse held
/// on a block -- which nobody can hold from the environment. It moves the
/// drawn figure and nothing else. Read once.
fn digging_by_env() -> bool {
    static DIG: OnceLock<bool> = OnceLock::new();
    *DIG.get_or_init(|| std::env::var("PRIMITIVE_OWN_DIG").is_ok_and(|v| v.trim() == "1"))
}

/// **Whether the figure under the eye works this by the server's echo**
/// rather than by the hand's own blow (`OwnBody::follow_hand`): a rod, whose
/// work is drawing it back for a cast (`hand::Rod`), and a weapon, whose
/// blow is a thrust (`Hand::lunge`) -- neither is a `hand::Stroke`, so the
/// hand has no blow to lend the figure. Everything else -- a tool, a block,
/// a stick, a fist -- swings on the hand's clock.
fn works_by_the_echo(held: primitive_shared::types::BlockId) -> bool {
    primitive_shared::types::block_kind(held) == primitive_shared::types::BLOCK_FISHING_ROD || primitive_shared::types::is_weapon(held)
}

/// **How near the eye the figure's own blow may bring what it swings**, in
/// blocks, from the eye to the nearest corner of the thing (or the fist,
/// for an empty hand); and how much of the frame the thing may cover, a
/// share of it (`seen_in_view`). See `OwnBody::eye_rig`.
pub(crate) const BLOW_CLEARS_THE_EYE: f32 = 0.3;
pub(crate) const BLOW_FILLS_AT_MOST: f32 = 0.25;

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

/// **On the feet**, upright or crouched: the two postures whose arms hold
/// things out ahead and are handed to and from the screen's. A crouch is a
/// standing body with its knees bent, and the hands it holds a spear in
/// are the same hands.
fn on_feet(posture: Posture) -> bool {
    matches!(posture, Posture::Standing | Posture::Crouching)
}

/// How high over the feet the game holds the eye in a posture
/// (`Resting::eye`): what the top of the chest is measured under.
fn eye_over_feet(posture: Posture) -> f32 {
    use crate::logic::posture::Resting;
    let resting = match posture {
        Posture::Sitting => Resting::Sitting { facing: None },
        Posture::Mounted => Resting::Astride,
        // A crouch's eye is the physics' (`Player::eye_drop`), all the way
        // down: the figure is the one the eased eye is going to.
        Posture::Crouching => return primitive_shared::geometry::CROUCH_EYE,
        _ => Resting::Standing,
    };
    resting.eye(DVec3::ZERO).y as f32
}

/// **How a thing is seen**, given its corners in the eye's view space (the
/// eye at nought, looking down -z) and a frame `fov_y` high: how near its
/// nearest corner comes, blocks, and how much of the frame it covers, 0..1
/// -- the box round its corners on the screen, cut to a frame `VIEW_ASPECT`
/// wide, over the whole frame. A thing with corners on both sides of the
/// eye's own plane wraps round the eye and covers it all; one wholly behind
/// it covers nothing. Far away and nothing for no corners.
pub(crate) fn seen_in_view(points: &[Vec3], fov_y: f32) -> (f32, f32) {
    if points.is_empty() {
        return (f32::INFINITY, 0.0);
    }
    let nearest = points.iter().map(|p| p.length()).fold(f32::INFINITY, f32::min);
    let ahead = |p: &&Vec3| -p.z > IN_FRONT;
    let in_front = points.iter().filter(ahead).count();
    if in_front == 0 {
        return (nearest, 0.0);
    }
    if in_front < points.len() {
        return (nearest, 1.0);
    }
    let tan = (fov_y * 0.5).tan().max(1e-3);
    let (mut low, mut high) = (Vec2::splat(f32::INFINITY), Vec2::splat(f32::NEG_INFINITY));
    for p in points {
        let on = Vec2::new(p.x, p.y) / (-p.z * tan);
        low = low.min(on);
        high = high.max(on);
    }
    let low = low.max(Vec2::new(-VIEW_ASPECT, -1.0));
    let high = high.min(Vec2::new(VIEW_ASPECT, 1.0));
    let size = (high - low).max(Vec2::ZERO);
    (nearest, size.x * size.y / (4.0 * VIEW_ASPECT))
}

/// The frame's width over its height that `seen_in_view` cuts to: the
/// desktop's, the widest the eye's figure is planned for.
pub(crate) const VIEW_ASPECT: f32 = 16.0 / 9.0;
/// How far in front of the eye's own plane a corner has to be to be
/// projected, blocks: nearer is treated as round the eye.
const IN_FRONT: f32 = 0.02;

/// **The eye's own figure at work: the arms of the blow on the trunk and
/// legs of the moment before it** -- `rig` with everything below the
/// shoulders taken from the same pose with no blow, no work and no crouch.
///
/// "Когда ломаешь, игрок отклоняется назад, будто жопу подставляет." A blow
/// and the digging rhythm lean the trunk a tenth of a radian forward and
/// back on every stroke and turn it a fifth, and a dig at the feet drops the
/// figure into a crouch (`player_pose::swung`, `Drive::crouch`). The figure
/// is stood back by the top of its own chest (`stood_back`), so every one of
/// those moved the whole body under the eye: on each blow the legs and boots
/// slid a tenth of a block back and returned, three times a second, and the
/// crouch took the body a third of a block back and folded it -- looking
/// down a shaft at the block being dug, the belt in the middle of the
/// frame, the thighs running up it and the hips under the eye where the
/// standing figure's legs had been. Measured by
/// `a_blow_moves_the_arms_and_never_the_body_under_the_eye`: at the owner's
/// ninety-five degrees the stand-back went from 0.43 standing to 0.47..0.56
/// through the strokes and to 0.78..0.89 crouched at the feet, and some
/// corner of the trunk moved 0.15 of a block in every blow and 0.52 in a dig
/// at the feet. It never rose higher in the frame -- the stand-back saw to
/// that -- it slid away and back under the eye, and that is what was seen.
///
/// Three ways were weighed:
///
/// * *Stand the figure back by the pose before the blow, and leave the
///   blow's lean on it*: the legs stay put, and the chest leaned forward
///   comes over them into a look straight down -- the slab the stand-back
///   exists to keep out of the frame, rocking on every stroke.
/// * *Leave the lean and the crouch to everybody else and draw no body at
///   all while digging*: the arms holding the pick are the figure's from
///   forty degrees down (`HANDOFF`), and would hang from nothing.
/// * **The trunk and the legs of the moment before the blow, the arms of
///   the blow** (chosen): what `steady_carry` already does to a stride. A
///   person swinging at the ground in front of them does not see their own
///   back move; they see their arms. Everybody else's picture of the same
///   player -- and the shadow (`whole`) -- leans, twists and crouches as
///   before; only the figure the eye looks down at stands as it stood.
///
/// What it costs: from inside, the arms of a blow swing from shoulders
/// that do not lean into it, so the fist at the bottom of a dig at the feet
/// is a little higher than the crouched figure's -- the arms still reach
/// the work they are aimed at (`player_pose::aim`).
///
/// **Nor the air under the feet, nor a landing.** The ground a player digs
/// at their own feet goes down a quarter at a time (`dig::lowered`), and
/// each quarter is a fall: a few frames in the air and a landing that gives
/// at the knees (`Pose::air`, `Pose::land`). Both drop the chest, the figure
/// is stood back by it, and each quarter slid the body 0.12 of a block back
/// under a look down and eased it forward again over a third of a second --
/// in the open as much as at a wall ("иногда при ломании тело будто вперёд
/// отодвигается";
/// `breaking_a_block_in_front_or_underfoot_never_moves_the_body_at_a_wall_or_in_the_open`).
/// Standing it back by the pose without them and drawing them still left
/// the chest dipping 0.08 at every quarter. What it costs: a jump seen from
/// inside does not tuck its legs, and a landing does not give at the knees;
/// everybody else, and the shadow, still see both.
///
/// The still body is eased toward its own target as the animator eases the
/// whole one (`Rig::toward`), from the same start: with no blow, no work,
/// no crouch and the feet on the ground the two targets are one, so a walk,
/// a run and a look down are drawn exactly as they were. Returns the rig to
/// draw, and the eased still one to carry to the next frame.
fn still_under_the_blow(pose: &Pose, whole: &Rig, last_still: Option<Rig>, dt: f32, crouch: Option<f32>) -> (Rig, Rig) {
    let rest = Pose { arm: None, crouch: 0.0, air: 0.0, rise: 0.0, land: 0.0, ..*pose };
    let target = crate::logic::player_pose::rig(&rest);
    let mut still = last_still.map_or(*whole, |last| last.toward(&target, dt));
    if let Some(t) = crouch.filter(|&t| t > 0.0 && t < 1.0 && rest.from.is_none_or(|(from, _)| on_feet(from))) {
        // Do not damp the crouch twice: the camera has already eased it.
        let standing = crate::logic::player_pose::rig(&Pose { posture: Posture::Standing, from: None, ..rest });
        let low = crate::logic::player_pose::rig(&Pose { posture: Posture::Crouching, from: None, ..rest });
        let aligned = standing.lerp(&low, t);
        still.drop = aligned.drop;
        still.lean = aligned.lean;
        still.hip = aligned.hip;
        still.knee = aligned.knee;
    }
    (Rig { shoulder: whole.shoulder, elbow: whole.elbow, wrist: whole.wrist, ..still }, still)
}

/// **Which way the body faces when that is not the look's to say**, as the
/// others are shown it: astride, the horse's way, at once -- a body easing
/// round behind a turning horse is legs through its flanks; in bed, along
/// the bed with the head on the pillow (the snapshot's yaw is the head's
/// way, `RemotePlayer::follow`), however the sleeper looks about; and **at
/// the oars, the bow's way, as this client draws the raft this frame**.
///
/// The rower was faced by the snapshot's yaw, the way a chair's sitter is
/// (`players::snapshot`'s `seat_facing`), and that was wrong twice over. The
/// server sends a player their own line only when it changes by more than
/// `PlayerState::same_figure` lets pass, measured against the tick before
/// -- and a raft rowed round turns a fortieth of a radian a tick, so the
/// line was never sent again and the rower's seat faced, for ever, the way
/// the raft had faced when the oars were taken. And the body on a moving
/// deck counts as walking (the deck carries the feet), so it was turned to
/// that stale yaw briskly on every frame -- undoing, in the same frame, the
/// turn the deck had just given it (`carried`). Rowed right round, the
/// figure sat facing the stern, its back a wall of tunic across the eye
/// ("на плоту игрок не поворачивается вместе с ним";
/// `a_rower_rowed_right_round_and_drifting_turns_with_the_raft_and_looks_round_it_freely`).
/// Even sent every tick, the snapshot's yaw is a round trip behind the
/// raft this client draws a frame ahead of the server, so the seat faces
/// the drawn deck, as the saddle faces the drawn horse.
fn fixed_facing(own: &PlayerState, horse_yaw: Option<f32>, oars_yaw: Option<f32>) -> Option<f32> {
    match own.posture {
        Posture::Mounted => Some(horse_yaw.unwrap_or(own.yaw)),
        Posture::Lying => Some(own.yaw + PI),
        Posture::Sitting => oars_yaw,
        _ => None,
    }
}

impl OwnBody {
    pub fn new() -> Self {
        Self::default()
    }

    /// Set before stepping so the hand-over and the screen grip use the same lens.
    pub(crate) fn set_local_view(&mut self, aspect: f32, crouched: bool, eye_drop: f32) {
        self.viewport_aspect = (aspect.is_finite() && aspect > 0.0).then_some(aspect);
        self.local_stance = Some((crouched, eye_drop));
    }

    fn eye_height(&self, posture: Posture) -> f32 {
        if let Some((_, drop)) = self.local_stance.filter(|_| on_feet(posture)) {
            return primitive_shared::geometry::EYE_HEIGHT - drop;
        }
        eye_over_feet(posture)
    }

    fn half_width(&self, half_height: f32) -> f32 {
        half_height * self.viewport_aspect.unwrap_or(16.0 / 9.0)
    }

    /// One frame of the body's clocks. Stepped whether it is drawn or not,
    /// so switching it on mid-walk shows a walk and not a figure starting
    /// from rest.
    pub fn step(&mut self, dt: f32, moment: &Moment) {
        let dt = dt.max(0.0);
        let Some(own) = moment.own.filter(|own| own.posture != Posture::Fallen) else {
            // Dead or not yet anybody: nothing drawn, and the clocks start
            // over, so the body that gets up is not easing out of it. In
            // bed it is drawn (`lying_place`).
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
        let facing = fixed_facing(own, moment.horse_yaw, moment.oars_yaw);
        let arms = primitive_shared::protocol::Arms::from_wire(own.arms);
        // **With Alt held the figure looks where the body does**
        // (`LookingAbout`): the head that turns is the eye's, and the eye's
        // head is not drawn. So the figure is driven by the body's own look,
        // as if the key had never gone down -- it stands, its arms where they
        // were -- rather than by the eye's with the animator's free look,
        // which past the neck's reach carries the shoulders round with the
        // head ("тело крутится даже когда зажимаю alt").
        let (body_yaw, body_pitch) = moment.free_look.map_or((moment.look_yaw, moment.pitch), |about| (about.yaw, about.pitch));
        // **A sleeper's body does not follow the look up or down**: it lies
        // on its back, and a figure driven by a look sixty degrees down
        // leaned its chest up toward the eye on the pillow until the cut
        // of the neck was a tenth of a block from it (`lying_place`).
        let body_pitch = if own.posture == Posture::Lying { 0.0 } else { body_pitch };
        let look_yaw = match own.posture {
            // A seat faces its own way (`players::snapshot`'s
            // `seat_facing`), and the body sits facing it whatever the eye
            // turns to -- the stern of a raft the bow's (`fixed_facing`).
            Posture::Sitting => facing.unwrap_or(own.yaw),
            // Astride, the look is the look -- the hips are the horse's
            // (`Drive::seat`) and the shoulders turn on them after it, as
            // everybody else is shown them turn.
            Posture::Mounted => body_yaw,
            _ => facing.unwrap_or(body_yaw),
        };
        // ...and the hips put on it at once, astride and at the oars: a
        // rower's hips easing round after the raft were a body turning on
        // the planks under a look that never asked it to.
        let seat = match own.posture {
            Posture::Mounted | Posture::Sitting => facing.map(|yaw| crate::logic::player_pose::Seat { yaw, stride: None }),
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
            working: self.blow.is_some() || (own.gesture.digging && works_by_the_echo(own.outfit.holding)) || digging_by_env(),
            guard: arms.guard,
            shield: arms.shield(),
            draw: arms.draw,
            limp: f32::from(own.limp) / 255.0,
            limp_left: own.limp_left,
            // The one crouch the game has, by the rule another player's is
            // drawn by (`RemotePlayer::follow`): down at work at the feet.
            crouch: (own.gesture.digging || digging_by_env()) && body_pitch < -0.95,
            skin: own.skin,
            free_look: false,
            steer: None,
            seat,
        };
        // A new one-off, from its beginning, as another player's is begun --
        // not the one already standing in the first line seen.
        // ...but not a blow the hand struck itself: that one is already
        // under way, on the hand's clock (`follow_hand`).
        let struck_by_the_hand = match own.gesture.last {
            primitive_shared::protocol::Action::Strike => !works_by_the_echo(own.outfit.holding),
            primitive_shared::protocol::Action::Mow => true,
            _ => false,
        };
        if self.gesture.is_some_and(|count| count != own.gesture.count) && own.gesture.last != primitive_shared::protocol::Action::Nothing && !struck_by_the_hand {
            let held = (own.outfit.holding != primitive_shared::types::BLOCK_AIR).then_some(own.outfit.holding);
            self.animator.begin(own.gesture.last, held);
        }
        self.gesture = Some(own.gesture.count);
        if let Some(blow) = self.blow {
            self.animator.lead_work(blow.phase);
        }
        self.animator.step(dt, &drive);
        // The screen's arms sway with the eye's look: they are the eye's.
        self.sway.step(dt, Vec2::new(moment.look_yaw, moment.pitch), velocity, moment.on_ground);
        self.whole = self.animator.shown(dt);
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
        let crouch = self.local_stance.filter(|_| on_feet(pose.posture)).map(|(_, drop)| {
            use primitive_shared::geometry::{CROUCH_EYE, EYE_HEIGHT};
            (drop / (EYE_HEIGHT - CROUCH_EYE)).clamp(0.0, 1.0)
        });
        let (rig, still) = still_under_the_blow(&pose, &self.whole, self.still, dt, crouch);
        self.rig = rig;
        self.still = Some(still);
        self.pose = Some(pose);
        self.feet = moment.feet;
        self.look_yaw = moment.look_yaw;
        self.pitch = moment.pitch;
        self.hand_down = Some(follow_down(self.hand_down, -moment.pitch, dt));
        self.fov_y = moment.fov_y;
        self.looking_about = moment.free_look.is_some();
        self.carry = self.steady_carry();
        self.eye_rig = None;
        // The arms as the still rig has them -- eased toward the pose with
        // no work in it, from where the whole one started -- carried the
        // same way.
        self.resting_carry = match (self.resting_pose(), self.still) {
            (Some(resting), Some(still)) => self.carry_of(&resting, Rig { shoulder: still.shoulder, elbow: still.elbow, wrist: still.wrist, ..self.rig }),
            _ => self.carry,
        };
        self.figure_shows = self.figure_shows_it();
    }

    /// **Where the figure is drawn from**: the physics' feet, stood back
    /// along the way the body faces until the top of its chest is on the
    /// bottom edge of a look straight down (`SHOULDERS_INSIDE_THE_FRAME`).
    /// Never by the look -- a person looking at their feet does not step
    /// back from them.
    ///
    /// **...and never moved for what is behind it**: a wall the figure would
    /// stand in leaves the boxes in it out (`leave_out_the_buried`), and
    /// moves none of it: the player is kept off the wall instead
    /// (`OwnBody::heels`).
    ///
    /// **In bed, toward the pillow and down** until the eye is over its
    /// chest (`lying_place`).
    fn drawn_feet(&self) -> Option<DVec3> {
        let pose = self.pose.as_ref()?;
        if pose.posture == Posture::Lying {
            return Some(self.feet + lying_place(pose, &self.rig, self.fov_y).as_dvec3());
        }
        let facing = Vec3::new(pose.yaw.cos(), 0.0, pose.yaw.sin());
        let back = self.stood_back(pose, &self.rig);
        Some(self.feet - facing.as_dvec3() * f64::from(back))
    }

    /// **The figure behind the eye, for the collider** (`physics::Player::
    /// heels`): the way the drawn figure faces and whether it is crouched,
    /// on its feet only -- or nothing, before there is a figure, in bed, on a
    /// seat, astride and down on the ground, where it is not stood back
    /// behind the eye on its feet.
    ///
    /// **The figure's way, not the look's.** The body lags a look turned on
    /// the spot by up to fifty degrees before its feet follow
    /// (`player_pose::TURN_FROM`), and with Alt held it faces the keys and
    /// not the look at all (`LookingAbout`) -- and it is the figure's heels
    /// that are in a wall or out of it. Rejected: the look's yaw, which the
    /// collider has already and the server is sent -- a head turned forty
    /// degrees along a wall swung the heels into it and stepped the player
    /// off a wall no part of the drawn figure was touching. The server needs
    /// neither: it never sweeps a player against blocks
    /// (`primitive_shared::heels`).
    pub fn heels(&self) -> Option<primitive_shared::heels::Heels> {
        let pose = self.pose.as_ref()?;
        let crouched = match pose.posture {
            Posture::Standing => false,
            Posture::Crouching => true,
            _ => return None,
        };
        Some(primitive_shared::heels::Heels { yaw: pose.yaw, crouched })
    }

    /// The corners of the torso as `build_into` draws it, in world blocks --
    /// whether or not it is left out.
    #[cfg(test)]
    pub(crate) fn drawn_torso(&self) -> Option<[Vec3; 8]> {
        let (pose, feet) = (self.pose.as_ref()?, self.drawn_feet()?);
        Some(crate::logic::player_model::torso_corners(pose, &self.seen_rig(), feet.as_vec3()))
    }

    /// **Leaves out what of the torso and the legs is in something solid**,
    /// once a frame after `step`: `solid` is asked of every box the figure
    /// can be drawn with but the arms (`player_model::first_person_boxes`),
    /// as it is drawn this frame and from the feet it was stepped with,
    /// whether it is in anything but the ground under the feet
    /// (`physics::box_in_solid`). What is in is not drawn, and stays undrawn
    /// for `BURIED_LINGER` after it is out.
    ///
    /// **The figure is never moved for a wall, and nothing is moved off
    /// one.** It stands where it stands in a field, the top of its chest
    /// just under a look straight down (`SHOULDERS_INSIDE_THE_FRAME`),
    /// whatever is round it -- so what the eye sees of its body at a wall is
    /// what it sees in the open, and walking up to a wall, backing into one
    /// or striking at one moves nothing under the eye. **The hands are
    /// Minecraft's**: the screen's arms, the figure's arms and whatever
    /// either holds are drawn after the world in the hand's own slice of
    /// the depth range (`build_hands_into`, `build_arms_into`,
    /// `build_held_into`, `renderer::HAND_DEPTH_SLICE`), at every look, so
    /// a hand or a tool three tenths of a block from a wall is drawn whole
    /// over it and never needs drawing back. What is left to the world is
    /// the torso and the legs, and the collider keeps those out of every
    /// wall but the one behind: the figure stood back behind the eye has its
    /// back, its pack and its heels in a wall at its back, and in a shaft a
    /// block across. There the eye looks at the wall's face, which covers
    /// them; only a look down past the wall's foot sees where one comes out
    /// of the stone, and that box is left out.
    ///
    /// "Почему камера отходит от тела рядом со стеной? Почему нельзя сделать
    /// как в Майнкрафте?" Weighed, in the order they were tried:
    ///
    /// * *Bring the figure forward until none of it is in the wall*
    ///   (`stand_clear`): it stood under the eye, its shoulders half of a
    ///   look straight down at seventy degrees (51% of the frame against 18%
    ///   in a field), and every blow pulled it forward ("иногда при ломании
    ///   тело будто вперёд отодвигается").
    /// * *Leave out every box in something, arms and boots with the rest*:
    ///   a stride at a wall took a forearm, a boot and the pack away and
    ///   gave them back, and the thing in the figure's fist went to the
    ///   screen's ("части тела просто пропадают").
    /// * *Step the figure out of the wall*, forward, aside or back, the pack
    ///   pressed flat and the knees bent against it: the body slid out from
    ///   under the eye as the wall came, which reads as the camera leaving
    ///   the body -- the owner's words above.
    /// * *Draw the screen's arms in to the chest and down out of the frame
    ///   at a wall*, a rifle kept off a wall: a pose for every wall, eased
    ///   in and out, and a hand that is not where it was a moment ago.
    ///   Minecraft's answer is the one already half here: draw the hand over
    ///   the wall.
    /// * *Lower the figure, shrink it, push the camera off the wall, cut the
    ///   figure at the wall's face in the shader*: a body smaller or lower
    ///   at a wall than in a field, an eye that lurches as the player backs
    ///   up, or a texture of the cells round the eye and a test on every
    ///   fragment for a cut the depth test already makes.
    /// * **The figure where it stands, the hands over the world, and the
    ///   buried torso and legs left out by the box** (chosen). Measured
    ///   with `the_walls_round_the_eye` (`WALLS_RARE=1`): the back to a
    ///   wall, in a corner and in a shaft, the look all the way round and
    ///   from level to straight down, at seventy and ninety-five.
    ///   Of 2736 looks, 1976 have a box of the trunk in the stone and 728
    ///   see a pixel of difference for leaving it out -- every one of them
    ///   at least fifty-five degrees down at ninety-five and sixty-five at
    ///   seventy, none at a look ahead or a look forty-five down; the most
    ///   is 7% of the frame, looking straight down in the shaft. Drawn
    ///   instead and left to the depth test, the same looks see the chest
    ///   and the legs cut off at the wall's face, the inside of the stone
    ///   round them -- a body in a wall; left out, they see the arms over
    ///   the floor and no chest, which is what Minecraft shows at every
    ///   look.
    ///
    /// **...and then left out of the world's draw only**: "а возле стены
    /// части тела исчезают" was that last look -- arms and no body. What
    /// this finds is drawn over the world with the arms instead
    /// (`build_buried_into`), whole, where it stands in a field.
    ///
    /// Not astride: the rider's legs are round the horse, and the horse is
    /// a body of its own. Nor in bed: what of a sleeper is under the
    /// mattress's top is meant to be under it (`lying_place`), and drawn
    /// over the world it would be drawn through the bed.
    pub fn leave_out_the_buried(&mut self, dt: f32, solid: impl Fn(&[Vec3; 8]) -> bool) {
        let dt = dt.max(0.0);
        let found = match (self.pose.as_ref(), self.drawn_feet()) {
            (Some(pose), Some(feet)) if !matches!(pose.posture, Posture::Mounted | Posture::Lying) => {
                let mut found = [false; BURIABLE];
                let from = (feet - self.feet).as_vec3();
                for (part, corners) in crate::logic::player_model::first_person_boxes(pose, &self.seen_rig(), from) {
                    if part < BURIABLE && !ARM_PARTS.contains(&part) && !found[part] && solid(&corners) {
                        found[part] = true;
                    }
                }
                found
            }
            _ => [false; BURIABLE],
        };
        for (left, found) in self.buried.iter_mut().zip(found) {
            *left = if found { BURIED_LINGER } else { (*left - dt).max(0.0) };
        }
    }

    /// Which boxes `build_into` leaves out, as bits by part
    /// (`leave_out_the_buried`).
    #[cfg(test)]
    pub(crate) fn left_out_for_test(&self) -> u32 {
        self.left_out()
    }

    /// Which boxes `build_into` leaves out, as bits by part
    /// (`leave_out_the_buried`).
    fn left_out(&self) -> u32 {
        #[cfg(test)]
        if self.draw_the_buried {
            return 0;
        }
        self.buried.iter().enumerate().filter(|(_, &left)| left > 0.0).fold(0, |bits, (part, _)| bits | 1 << part)
    }

    /// How far `drawn_feet` stands a figure posed `pose` in `rig` back.
    fn stood_back(&self, pose: &Pose, rig: &Rig) -> f32 {
        let facing = Vec3::new(pose.yaw.cos(), 0.0, pose.yaw.sin());
        match pose.posture {
            Posture::Standing | Posture::Crouching | Posture::Sitting | Posture::Mounted => {
                let neck = crate::logic::player_model::neck_front(pose, rig, Vec3::ZERO);
                let under = (self.eye_height(pose.posture) - neck.y).max(0.0);
                neck.dot(facing) + under * (self.fov_y.max(NARROWEST_FIELD) * 0.5 - SHOULDERS_INSIDE_THE_FRAME).tan()
            }
            _ => PRONE_BACK,
        }
    }

    /// **`rig` as the eye's own figure is drawn in it, carrying what it
    /// holds** (`CARRY_FORWARD_MOST`): the stride taken out of the holding
    /// arm, and that arm brought forward until the fist is as near as it
    /// comes to where it is standing still, from the eye. Nothing held, or
    /// off the feet, is `rig` as it is.
    fn steady_carry(&self) -> Rig {
        match self.pose.as_ref() {
            Some(pose) => self.carry_of(pose, self.rig),
            None => self.rig,
        }
    }

    /// `steady_carry` for the figure posed `pose` in the rig `base`: what
    /// the figure at rest is carried in too (`resting_carry`).
    fn carry_of(&self, pose: &Pose, base: Rig) -> Rig {
        use crate::logic::player_model::{fist_of, Figure};
        use crate::logic::player_pose::Side;
        let held = pose.outfit.holding;
        if held == primitive_shared::types::BLOCK_AIR || !on_feet(pose.posture) {
            return base;
        }
        // A bow is carried in the hand that will hold it out.
        let side = if primitive_shared::arms::is_bow(held) { Side::Left } else { Side::Right };
        let i = side.index();
        let still_pose = Pose { speed: 0.0, shuffle: 0.0, ..*pose };
        let (moving, still) = (crate::logic::player_pose::rig(pose), crate::logic::player_pose::rig(&still_pose));
        let mut carry = base;
        for axis in 0..3 {
            carry.shoulder[i][axis] -= moving.shoulder[i][axis] - still.shoulder[i][axis];
        }
        carry.elbow[i] -= moving.elbow[i] - still.elbow[i];
        carry.wrist[i] -= moving.wrist[i] - still.wrist[i];
        // Where the fist is from the eye, the figure in `rig` stood back as
        // `back` says.
        let facing = Vec3::new(pose.yaw.cos(), 0.0, pose.yaw.sin());
        let fist = |pose: &Pose, rig: &Rig, back: &Rig| {
            let feet = -facing * self.stood_back(pose, back);
            fist_of(&Figure::new(pose, rig, feet), side) - Vec3::Y * self.eye_height(pose.posture)
        };
        let wanted = fist(&still_pose, &still, &still);
        // ...the hand cocked back by as much, and by the run's lean, so what
        // it holds is laid as it is standing still: an arm brought forward
        // with the wrist left alone tipped the haft back at the eye.
        let lean = carry.lean - still.lean;
        let forward = |by: f32| {
            let mut rig = carry;
            rig.shoulder[i][0] += by;
            rig.wrist[i] -= by + lean;
            rig
        };
        // The fist goes round the shoulder on a circle, so the swing that
        // brings it nearest where it is standing still is one minimum, found
        // by golden sections. Matching only how far under the level it was
        // seen slid it along the line of sight instead, and where a walk's
        // lowest footfall put that line out of the circle's reach the arm
        // went to the end of its swing for three frames in thirty.
        let off = |by: f32| fist(pose, &forward(by), &base).distance(wanted);
        let (mut low, mut high) = (0.0f32, CARRY_FORWARD_MOST);
        let golden = 0.5 * (5f32.sqrt() - 1.0);
        for _ in 0..18 {
            let (a, b) = (high - golden * (high - low), low + golden * (high - low));
            if off(a) < off(b) {
                high = b;
            } else {
                low = a;
            }
        }
        // ...and less of it as the look comes down past sixty to straight
        // down, which sees the hip where it is: brought forward there, the
        // shoulder's top came round into the bottom of the frame, a quarter
        // of its height at a sprint (`looking_down_the_shoulders_are_under_
        // the_frame_and_no_box_fills_it`).
        let t = ((self.hand_down().to_degrees() - CARRY_FORWARD_TO.0) / (CARRY_FORWARD_TO.1 - CARRY_FORWARD_TO.0)).clamp(0.0, 1.0);
        let mut carried = forward(0.5 * (low + high) * (1.0 - t * t * (3.0 - 2.0 * t)));
        // ...and looking at the feet, a haft laid forward and down out of
        // the fist, away from the eye (`FEET_HOLD`). Not a bow, which the
        // left carries let down at the side and draws by its own rule.
        let s = ((self.hand_down().to_degrees() - FEET_HOLD.0) / (FEET_HOLD.1 - FEET_HOLD.0)).clamp(0.0, 1.0);
        let s = s * s * (3.0 - 2.0 * s);
        // A torch keeps its flame up and a rod its line hanging from the tip.
        let haft = crate::logic::player_model::Grip::of(held, true) == crate::logic::player_model::Grip::Haft && !primitive_shared::types::is_torch(held);
        if s > 0.0 && side == Side::Right && haft {
            carried.wrist[i] += (FEET_HAFT - crate::logic::player_pose::haft_angle(&carried)) * s;
        }
        carried
    }

    /// **Whether the eye's own arms are on the screen this frame**
    /// (`build_hands_into`): on the feet until the look is `HANDOFF` down,
    /// carried to the figure's fist on the way (`handed_over`); on a seat
    /// or in the saddle at every look; and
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
                // ...by the look the arms follow, and by the look itself:
                // the figure's fist is under the frame below `HANDOFF`, and
                // a look flicked back up past it while the arms were still
                // coming after it left the thing there for a few frames
                // with nothing in the frame. The screen's fist takes it back
                // at once, carried where the arms are and kept in the frame
                // (`FLOOR`).
                //
                // ...and until the figure's fist shows what it holds
                // (`figure_shows_it`): a block or a mouthful is in the fist,
                // and at seventy degrees of field the fist at the hip is
                // under the frame to 47 degrees down.
                //
                // **Not for a wall.** The figure's arms were given back to
                // the screen while they were in something, and the thing in
                // the fist travelled up the frame and back as a stride swung
                // a hand into a wall behind; the figure's arms are drawn over
                // the world now (`build_arms_into`), so a wall is nothing to
                // them, as it is nothing to the screen's.
                Posture::Standing | Posture::Crouching => {
                    self.hand_down() < HANDOFF.1 || -self.pitch < HANDOFF.1 || !self.figure_shows
                }
                Posture::Sitting | Posture::Mounted => true,
                _ => false,
            }
    }

    /// **The fist holding the thing on the eye's figure, as a frame**: the
    /// right, or the left for a bow (`player_pose::upper_body`).
    fn holding_fist(figure: &crate::logic::player_model::Figure, held: primitive_shared::types::BlockId) -> Mat4 {
        use crate::logic::player_model as model;
        use crate::logic::player_pose::Side;
        let (side, fore) = if primitive_shared::arms::is_bow(held) { (Side::Left, model::FOREARM_LEFT) } else { (Side::Right, model::FOREARM_RIGHT) };
        Mat4::from_rotation_translation(figure.orientation(fore), model::fist_of(figure, side))
    }

    /// Notes where `middle` -- the middle of what the figure's fist holds,
    /// as the figure `figure` is drawn -- is in that fist. Only the figure's
    /// own: the screen's thing carried there is the figure's only as far as
    /// the hand-over's two anchors agree, and for a bow they do not -- a
    /// middle taken from it said the figure showed the bow, the figure's
    /// said it did not, and the two fists took it in turn every frame.
    fn note_held_middle(&self, figure: &crate::logic::player_model::Figure, middle: Option<Vec3>) {
        let (Some(pose), Some(middle)) = (self.pose.as_ref(), middle) else {
            return;
        };
        let held = pose.outfit.holding;
        self.held_middle.set(Some((held, Self::holding_fist(figure, held).inverse().transform_point3(middle))));
    }

    /// **Whether what the figure's fist holds is in the frame where the
    /// screen's would be let go of it**: its middle (`held_middle`) no lower
    /// than `FLOOR`, through the
    /// look as it is. The screen's fist keeps the thing until it is, so the
    /// figure takes it where it is seen.
    ///
    /// Once the figure has it, it keeps it to `FLOOR_SLACK` under that: a
    /// sprint's bob about the floor swapped the screen's arm and the
    /// figure's on alternate footfalls -- the thing in one place, the arm
    /// holding it a different shape each time.
    fn figure_shows_it(&self) -> bool {
        // **Further down the frame, not less far**: `floor` is a share of the
        // way from the middle to the bottom edge, so the slack is added. It
        // was taken off -- the figure's own bar a little *higher* than the
        // one it had just passed -- and from sixty degrees down to sixty-three
        // a pebble went to the figure's fist on one frame, failed the figure's
        // bar on the next and went back to the screen's, and passed the
        // plain bar again on the one after: two arms of two shapes in turn,
        // thirty times a second, and at a debug build's frame rate a shake
        // ("при взгляде вниз рука трясётся и мерцает";
        // `a_slow_look_down_hands_the_arms_over_once_and_moves_what_is_held_one_way`).
        let floor = FLOOR + if self.figure_shows { FLOOR_SLACK } else { 0.0 };
        let Some(pose) = self.pose.as_ref() else {
            return true;
        };
        let held = pose.outfit.holding;
        if held == primitive_shared::types::BLOCK_AIR {
            return true;
        }
        // **Asked of the figure at rest, facing the look** -- its own work
        // left out (`resting_pose`) and its body come round to where the
        // eye looks -- so that the answer is the look's and nothing else's.
        // Asked of the figure as it was drawn, the answer was its blow's
        // and its turn's: at forty-five and sixty degrees down the figure's
        // own dig took the axe under the floor and back, and the body coming
        // round a moment after a turn of the look (`Animator`) swung its
        // fist into the frame and out -- the axe changed fists twice a blow
        // and twice a turn, and the left arm, the figure's, blinked out with
        // every change ("левая рука исчезает при повороте камеры").
        let pose = Pose { arm: None, yaw: self.look_yaw, head_yaw: 0.0, ..*pose };
        let facing = Vec3::new(pose.yaw.cos(), 0.0, pose.yaw.sin());
        let feet = self.feet - facing.as_dvec3() * f64::from(self.stood_back(&pose, &self.rig));
        let figure = crate::logic::player_model::Figure::new(&pose, &self.swung_back(self.resting_carry), (feet - self.feet).as_vec3());
        // Not yet built for this thing, it is the figure's: the next frame
        // has measured it.
        let Some((_, local)) = self.held_middle.get().filter(|&(of, _)| of == held) else {
            return true;
        };
        let middle = Self::holding_fist(&figure, held).transform_point3(local) - Vec3::Y * self.eye_height(pose.posture);
        let look = Vec3::new(self.look_yaw.cos() * self.pitch.cos(), self.pitch.sin(), self.look_yaw.sin() * self.pitch.cos());
        let seen = Mat4::look_to_rh(Vec3::ZERO, look, Vec3::Y).transform_point3(middle);
        let half_height = -seen.z * (self.fov_y * 0.5).tan();
        -seen.z >= FLOOR_NEAREST
            && seen.y.abs() <= floor * half_height
            && seen.x.abs() <= floor * self.half_width(half_height)
    }

    /// **The look down the arms go by**, radians under the level: the
    /// mouse's, followed on a spring (`HAND_FOLLOW`).
    fn hand_down(&self) -> f32 {
        self.hand_down.map_or(-self.pitch, |(down, _)| down)
    }

    /// **How far the screen's arm has been carried to the figure's fist**,
    /// 0..1 (`HANDOFF`): on the feet only, eased, and not with Alt held.
    fn handed_over(&self) -> f32 {
        if self.looking_about || self.pose.as_ref().is_none_or(|pose| !on_feet(pose.posture)) {
            return 0.0;
        }
        let (from, to) = HANDOFF;
        let t = ((self.hand_down() - from) / (to - from)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    }


    /// **Whether the figure's own arms are drawn**: whenever the screen's
    /// are not -- one pair of arms at every look. They took over at thirty
    /// degrees while the screen's were still sinking to thirty-five: two
    /// right arms for five degrees.
    pub fn figure_arms(&self) -> bool {
        !self.screen_hands()
    }

    /// **Whether the figure's left arm is drawn beside the screen's right**:
    /// on the feet, past the hand-over, where the screen's fist keeps what
    /// it holds only because the figure's would hold it under the frame
    /// (`figure_shows_it`) -- a mouthful, a sheaf of fibre, a pebble at the
    /// hip. The screen's right arm is then carried all the way to the
    /// figure's right fist (`handed_over`), and the figure's left is where
    /// it would be with nothing held: one pair of arms still, one of each.
    ///
    /// "Левая рука пропадает при переключении предметов под каким-то
    /// углом": the hand-back took the whole pair off the figure, and the
    /// screen draws a right arm only. Fifty degrees down at a field of
    /// ninety-five, with the look turned a little left of the body -- which
    /// it is whenever the head has turned less than the body follows
    /// (`player_pose::TURN_FROM`) -- the figure's left shoulder and sleeve are
    /// a third of the bottom of the frame, and a change of slot from an
    /// empty hand to fibre or bread took them away and left them away for
    /// as long as it was held (`the_left_arm_through_every_change_of_slot`).
    /// Weighed:
    ///
    /// * *The figure keeps both arms and the thing goes under the frame*:
    ///   what `FLOOR` was written against -- a thing held where it cannot
    ///   be seen.
    /// * *A left arm of the screen's own*: a second view-model arm hung in
    ///   the frame where the figure's left shoulder is not, and two shapes
    ///   of left arm in turn as the look crosses the hand-over.
    /// * **The figure's own left arm** (chosen): the one that was there a
    ///   frame before the change, in the same place.
    ///
    /// Not with a bow in either fist (the bow is the left's, and the
    /// screen's left holds it), a shield up (the view model draws it), Alt
    /// held (the figure has both already).
    fn left_beside_the_screen(&self) -> bool {
        let Some(pose) = self.pose.as_ref() else {
            return false;
        };
        let bow = |held: Option<primitive_shared::types::BlockId>| held.is_some_and(primitive_shared::arms::is_bow);
        self.screen_hands()
            && on_feet(pose.posture)
            && !self.looking_about
            && self.hand_down() >= HANDOFF.1
            && -self.pitch >= HANDOFF.1
            && pose.shield.is_none()
            && !bow(Some(pose.outfit.holding))
            && !bow(self.equip.shows(None))
    }

    /// **Which of the figure's arms `build_arms_into` draws**: both with its
    /// own pair (`figure_arms`), the left alone beside the screen's right
    /// (`left_beside_the_screen`) -- as the parts it leaves out, over what
    /// of the trunk is in a wall (`left_out`) -- or none.
    fn figure_arms_drawn(&self) -> (bool, u32) {
        use crate::logic::player_model as model;
        if self.figure_arms() {
            (true, self.left_out())
        } else if self.left_beside_the_screen() {
            (true, self.left_out() | 1 << model::ARM_RIGHT | 1 << model::FOREARM_RIGHT)
        } else {
            (false, self.left_out())
        }
    }

    /// **The rig the figure the eye sees is drawn in**: everybody else's,
    /// with its arms swung back by `FIGURE_ARMS_BACK` at a level look and
    /// coming forward to where everybody else sees them by forty degrees
    /// down, as the mod swings them -- in from behind, under the frame, as
    /// they take over from the screen's, rather than appearing hung in the
    /// middle of the look.
    fn seen_rig(&self) -> Rig {
        self.swung_back(self.carry)
    }

    /// A rig the eye's figure is carried in, its arms swung back for the
    /// look as `seen_rig` swings them.
    fn swung_back(&self, carry: Rig) -> Rig {
        // Not a sleeper's: their arms lie at their sides whatever the look,
        // and swung "back" on the back they would go down through the bed
        // and up past the eye as the look went level.
        if self.pose.as_ref().is_some_and(|pose| pose.posture == Posture::Lying) {
            return carry;
        }
        let down = self.hand_down().to_degrees();
        let back = (2.0 - down / FIGURE_ARMS_BACK_DEGREES).clamp(0.0, FIGURE_ARMS_BACK);
        let mut rig = carry;
        for shoulder in &mut rig.shoulder {
            shoulder[0] -= back;
        }
        rig
    }

    /// Whether the figure's own fist has something to draw this frame. The
    /// frame used to rebuild the world's carried things on every frame for
    /// it; what the fist holds is built with the arms now, every frame
    /// (`build_held_into`), and only the tests ask.
    #[cfg(test)]
    pub fn figure_holds(&self) -> bool {
        self.figure_arms() && self.pose.as_ref().is_some_and(|pose| pose.outfit.holding != primitive_shared::types::BLOCK_AIR || pose.shield.is_some())
    }

    /// The deck under the feet turned by `turn` this frame and carried them
    /// by `by`: the body turns with it (`player_pose::Animator::carried_round`),
    /// and **the deck's travel is not the body's stride**.
    ///
    /// The stride is read off how far the feet went since the last frame
    /// (`step`), and a deck under way took them as far as the raft went: a
    /// passenger standing still on a raft at an oar's pace was a body
    /// walking -- legs striding on the planks, and the body turned briskly
    /// to wherever the eye looked, as a walker's is, so a look over the
    /// shoulder swung the whole figure round with it. Taken off where the
    /// feet were, the raft's travel is the raft's and a body standing on it
    /// stands.
    pub fn carried(&mut self, turn: f32, by: DVec3) {
        self.animator.carried_round(turn);
        if by.is_finite() {
            self.last_feet = self.last_feet.map(|feet| feet + by);
        }
    }

    /// The frame falls back to the standalone hand until a pose is available.
    pub(crate) fn pose(&self) -> Option<&Pose> {
        self.pose.as_ref()
    }

    /// **The body less its arms, as `build_into` draws it**: the chest, the
    /// hips and the legs with what is worn on them, measured from `origin`
    /// -- the boxes no blow is meant to bring into the frame. Triangles, as
    /// corners and indices.
    #[cfg(test)]
    pub fn trunk(&self, origin: Vec3) -> (Vec<Vec3>, Vec<u32>) {
        let (Some(pose), Some(feet)) = (self.pose.as_ref(), self.drawn_feet()) else {
            return (Vec::new(), Vec::new());
        };
        let (mut vertices, mut indices) = (Vec::new(), Vec::new());
        crate::logic::player_model::append_first_person(pose, &self.seen_rig(), (feet - origin.as_dvec3()).as_vec3(), false, self.left_out(), &mut vertices, &mut indices);
        (vertices.iter().map(|v| Vec3::from(v.position)).collect(), indices)
    }

    /// **Every box `build_into` draws this frame, by part**, measured from
    /// `origin`: the figure less its head, less what is in a wall, and less
    /// the arms the screen's stand for (`figure_arms_drawn`) -- what a sweep
    /// asks whether an arm is in the frame of.
    #[cfg(test)]
    pub(crate) fn drawn_boxes(&self, origin: Vec3) -> Vec<(usize, [Vec3; 8])> {
        use crate::logic::player_model as model;
        let (Some(pose), Some(feet)) = (self.pose.as_ref(), self.drawn_feet()) else {
            return Vec::new();
        };
        let (arms, left_out) = self.figure_arms_drawn();
        let arm_parts = [model::ARM_RIGHT, model::FOREARM_RIGHT, model::ARM_LEFT, model::FOREARM_LEFT];
        model::first_person_boxes(pose, &self.drawn_rig(), (feet - origin.as_dvec3()).as_vec3())
            .into_iter()
            .filter(|(part, _)| left_out & (1 << part) == 0 && (arms || !arm_parts.contains(part)))
            .collect()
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
        let (side, forward) = (pose.phase * std::f32::consts::TAU).sin_cos();
        let settle = Vec3::new(0.018 * side, -0.014 * (2.0 * forward * forward - 1.0), 0.0);
        (settle - PUMP_FIST * forward) * size
    }

    /// **Where the right fist is held this frame** before anything is done
    /// with it: let down or up at work (`HELD_DOWN`, `HELD_AT`), swung by a
    /// run.
    fn right_rest(&self, ready: f32) -> Vec3 {
        HELD_DOWN.lerp(HELD_AT, ready) + self.pump(ready)
    }

    /// Both renderers must switch at the bottom of the same equip animation.
    pub(crate) fn visual_slot(&self, selected: Option<primitive_shared::types::BlockId>) -> Option<primitive_shared::types::BlockId> {
        self.equip.shows(selected)
    }

    /// The local inventory is ahead of the server's figure. Step Equip once,
    /// before building either pose, without modifying the network snapshot.
    pub(crate) fn step_local(
        &mut self,
        dt: f32,
        moment: &Moment,
        selected: Option<primitive_shared::types::BlockId>,
        models: Option<&crate::engine::texture::TextureManager>,
    ) {
        self.equip.step(dt.max(0.0), selected);
        let shown = self.visual_slot(selected);
        let own = moment.own.copied().map(|mut own| {
            own.outfit.holding = shown.unwrap_or(primitive_shared::types::BLOCK_AIR);
            if let Some((crouched, _)) = self.local_stance.filter(|_| on_feet(own.posture)) {
                own.posture = if crouched { Posture::Crouching } else { Posture::Standing };
            }
            own
        });
        self.step(dt, &Moment { own: own.as_ref(), ..*moment });
        if self.pose.is_some() {
            self.update_hand_rig(dt, shown, eye_hold(shown, models), models);
        }
    }

    /// **The weight of what the right fist holds**, a frame of it: how
    /// slowly the arm comes round after a turn (`Sway::heavy`), eased so a
    /// change of slot does not jerk the arm. Called once a frame after the
    /// hand's clocks (`Hand::update`) and before the arms are built.
    pub fn step_hands(&mut self, dt: f32, held: Option<primitive_shared::types::BlockId>, models: Option<&crate::engine::texture::TextureManager>) {
        self.step_hands_holding(dt, held, eye_hold(held, models), models);
    }

    /// `step_hands`, the way the fist holds `held` decided.
    fn step_hands_holding(
        &mut self,
        dt: f32,
        held: Option<primitive_shared::types::BlockId>,
        hold: EyeHold,
        models: Option<&crate::engine::texture::TextureManager>,
    ) {
        self.equip.step(dt.max(0.0), held);
        let shown = self.visual_slot(held);
        let hold = if shown == held { hold } else { eye_hold(shown, models) };
        self.update_hand_rig(dt, shown, hold, models);
    }

    fn update_hand_rig(
        &mut self,
        dt: f32,
        held: Option<primitive_shared::types::BlockId>,
        hold: EyeHold,
        models: Option<&crate::engine::texture::TextureManager>,
    ) {
        let length = match hold {
            EyeHold::Haft(length) => length,
            EyeHold::Spear => 1.0,
            _ => 0.0,
        };
        let bow = held.is_some_and(primitive_shared::arms::is_bow);
        let heavy = if bow || length <= 0.0 { 0.0 } else { heaviness(held, length) };
        self.sway.heavy += (heavy - self.sway.heavy) * (1.0 - (-dt.max(0.0) * STRIDE_EASE).exp());
        self.eye_rig = Some(self.eye_rig(models));
    }

    /// **The hand's blow, for the figure under the eye to work by**, once a
    /// frame (`Hand::body_motion`'s `stroke`): its next `step` swings the
    /// figure's arm through the same blow at the same moment
    /// (`Animator::lead_work`), instead of through the blow the server's
    /// echo of the dig starts a round trip later on a clock of its own.
    ///
    /// "Топор при взмахе иногда резко отбрасывает влево": the figure under
    /// the eye chopped by `Gesture::digging`, every `hand::dig_seconds` from
    /// whenever the echo arrived -- a second and a fifth a blow for an axe
    /// at the turf, against the hand's half second fitted to the bite. Where
    /// it holds what is held, a look past forty degrees down, that was the
    /// blow the eye saw: out of step with the knock and the block giving,
    /// and on no two blows alike. Everybody else still sees the echo; only
    /// this figure is the hand's.
    pub fn follow_hand(&mut self, blow: Option<crate::logic::hand::Stroke>) {
        self.blow = blow;
    }

    /// **The rig the figure under the eye is drawn in**: `seen_rig`, with the
    /// right arm held back from the eye as far as `eye_rig` worked out this
    /// frame.
    fn drawn_rig(&self) -> Rig {
        self.eye_rig.unwrap_or_else(|| self.seen_rig())
    }

    /// **`seen_rig`, the arms of a blow held back until what they swing
    /// clears the eye**: no corner of the thing in the right fist nearer the
    /// eye than `BLOW_CLEARS_THE_EYE`, and the thing spanning no more of the
    /// view than `BLOW_FILLS_AT_MOST` -- found by easing the arms from the
    /// blow towards the figure at rest (`resting_carry`) until it does.
    ///
    /// The figure's blow is everybody else's (`player_pose::chop`): from
    /// outside a haft goes up over the shoulder and down. Under the eye that
    /// shoulder is the eye's, and the head of the axe came up through the
    /// camera at the top of every wind-up, a third of the screen of grey
    /// blade sweeping past the eye at forty-five and fifty degrees down. Here
    /// alone the blow is cut short at the top; the shadow (`whole`) and
    /// everybody watching keep it whole. Rejected: *a lower wind-up for the
    /// figure everywhere* -- the swing a watcher reads a chop by would be
    /// gone for a fault only the striker's own eye has; and *the far plane
    /// of the hand's depth slice moved in* -- the blade would be cut in two
    /// by the near plane rather than kept out of the eye.
    fn eye_rig(&self, models: Option<&crate::engine::texture::TextureManager>) -> Rig {
        use crate::logic::player_model::{held_points_on, Figure};
        use crate::logic::player_pose::Arm;
        let worked = self.seen_rig();
        let (Some(pose), Some(feet)) = (self.pose.as_ref(), self.drawn_feet()) else {
            return worked;
        };
        if !matches!(pose.arm, Some(Arm::Chop { .. } | Arm::Swing(_) | Arm::Mow(_) | Arm::Thrust(_))) {
            return worked;
        }
        let at = (feet - self.feet).as_vec3();
        let eye = Vec3::Y * self.eye_height(pose.posture);
        let look = Vec3::new(self.look_yaw.cos() * self.pitch.cos(), self.pitch.sin(), self.look_yaw.sin() * self.pitch.cos());
        let view = Mat4::look_to_rh(eye, look, Vec3::Y);
        // A constrained swing probes up to fourteen poses. Reuse one
        // camera-space buffer across the whole search, skipping the world copy.
        let mut points = Vec::new();
        let mut seen = |rig: &Rig| {
            points.clear();
            held_points_on(pose, &Figure::new(pose, rig, at), models, |p| points.push(view.transform_point3(p)));
            seen_in_view(&points, self.fov_y)
        };
        // **Never nearer, nor bigger, than at rest** where the rest itself is
        // nearer than the bar: looking straight down the haft held at the hip
        // stands up towards the eye, and the hold the owner approved is not
        // what this is for.
        let rest = self.swung_back(self.resting_carry);
        let (near_at_rest, cover_at_rest) = seen(&rest);
        let (nearest_let, cover_let) = (BLOW_CLEARS_THE_EYE.min(near_at_rest) - 1e-3, BLOW_FILLS_AT_MOST.max(cover_at_rest) + 1e-3);
        let mut clears = |rig: &Rig| {
            let (nearest, cover) = seen(rig);
            nearest >= nearest_let && cover <= cover_let
        };
        if clears(&worked) {
            return worked;
        }
        let between = |s: f32| {
            let mut rig = worked;
            for side in 0..2 {
                for axis in 0..3 {
                    rig.shoulder[side][axis] = rest.shoulder[side][axis] + (worked.shoulder[side][axis] - rest.shoulder[side][axis]) * s;
                }
                rig.elbow[side] = rest.elbow[side] + (worked.elbow[side] - rest.elbow[side]) * s;
                rig.wrist[side] = rest.wrist[side] + (worked.wrist[side] - rest.wrist[side]) * s;
            }
            rig
        };
        // The most of the blow that clears, by halving: nought is the
        // figure at rest, which is where the hand-over leaves the thing.
        let (mut low, mut high) = (0.0f32, 1.0f32);
        for _ in 0..12 {
            let mid = 0.5 * (low + high);
            if clears(&between(mid)) {
                low = mid;
            } else {
                high = mid;
            }
        }
        between(low)
    }

    /// The body, appended to the actor mesh, measured from `origin` and lit
    /// where it stands -- `build_actor_mesh_into`'s terms for everybody else:
    /// the figure less its head, less its arms (`build_arms_into`) and less
    /// what of it is in a wall (`leave_out_the_buried`). The torso and the
    /// legs: what the world's depth decides about.
    ///
    /// **In bed, the arms too** (`lying_place`): a sleeper's arms lie at
    /// their sides, their backs under the mattress's top with the chest's,
    /// and drawn over the world as the arms are on the feet they would be
    /// drawn whole through it.
    pub fn build_into(&self, origin: Vec3, light: &LightMap, vertices: &mut Vec<ActorVertex>, indices: &mut Vec<u32>) {
        let (Some(pose), Some(feet)) = (self.pose.as_ref(), self.drawn_feet()) else {
            return;
        };
        let first = vertices.len();
        let arms = pose.posture == Posture::Lying;
        crate::logic::player_model::append_first_person(pose, &self.drawn_rig(), (feet - origin.as_dvec3()).as_vec3(), arms, self.left_out(), vertices, indices);
        self.light_the_figure(light, &mut vertices[first..]);
    }

    /// **The figure's own arms, as many as are drawn** (`figure_arms_drawn`:
    /// both past the hand-over, the left alone beside the screen's right),
    /// posed and placed as `build_into` places the rest of it, lit as it is
    /// -- into the screen's arms' mesh (`FirstPersonHands::arms`), which the
    /// frame draws after the world in the hand's slice of the depth range
    /// (`renderer::HAND_DEPTH_SLICE`). **Whatever is in the hands is the
    /// view model's, at every look**, so the figure's fist at the hip with
    /// the back to a wall, or reaching past a wall beside it at a look down,
    /// is drawn over the wall as the screen's is, never cut by it -- and the
    /// hand-over from the screen's arms to the figure's changes which arm is
    /// drawn, never which pass. Weighed:
    ///
    /// * *The figure's arms in the world, left out where they are in a
    ///   wall and the thing handed back to the screen's fist*: what this
    ///   replaced -- an arm that went and a thing that travelled up the
    ///   frame and back as a stride swung a hand at a wall behind.
    /// * *The whole figure over the world*: the legs and the chest would be
    ///   drawn through the floor of a pit and through a block at the shins.
    /// * **The arms and what they hold over the world, the trunk in it**
    ///   (chosen). It was written here that an arm drawn over the chest
    ///   where the chest is in front of it costs nothing, because from an
    ///   eye above the shoulders the chest never is. It is: the tunic stands
    ///   proud of the arms' inner faces, nearer the eye, and a look straight
    ///   down saw both arms laid over a chest a third narrower than it is --
    ///   "руки выпирают или тело вжато". So the trunk's depth, and none of
    ///   its colour, is laid into the hand's slice before the arms
    ///   (`renderer::own_trunk_depth_pipeline`), and an arm is behind the
    ///   chest there as it is in the world.
    pub fn build_arms_into(&self, origin: Vec3, light: &LightMap, vertices: &mut Vec<ActorVertex>, indices: &mut Vec<u32>) {
        let (Some(pose), Some(feet)) = (self.pose.as_ref(), self.drawn_feet()) else {
            return;
        };
        let (arms, left_out) = self.figure_arms_drawn();
        // A sleeper's are the world's, with the chest (`build_into`).
        if !arms || pose.posture == Posture::Lying {
            return;
        }
        // Everything but the arms left out, and of the arms what
        // `figure_arms_drawn` leaves out.
        let arm_bits = ARM_PARTS.iter().fold(0u32, |bits, &part| bits | 1 << part);
        let first = vertices.len();
        crate::logic::player_model::append_first_person(pose, &self.drawn_rig(), (feet - origin.as_dvec3()).as_vec3(), true, !arm_bits | (left_out & arm_bits), vertices, indices);
        self.light_the_figure(light, &mut vertices[first..]);
    }

    pub(crate) fn body_on_foot(&self) -> bool {
        self.pose.as_ref().is_some_and(|pose| on_feet(pose.posture))
    }

    pub(crate) fn fit_to_walls(&mut self, chunks: &crate::logic::chunk_manager::ChunkManager, floor: f64) {
        self.body_room = self.pose.as_ref().filter(|pose| on_feet(pose.posture)).and_then(|pose| {
            crate::logic::physics::body_room(chunks, self.feet, floor, self.eye_height(pose.posture))
        });
    }

    // Fit the complete mesh about the eye axis. A single transform keeps
    // knees, clothes and the pack joined; clamping vertices flattens faces.
    fn fit_trunk(&self, origin: Vec3, vertices: &mut [ActorVertex]) {
        let Some((low, high)) = self.body_room else { return };
        let centre = (self.feet - origin.as_dvec3()).as_vec3();
        let (mut min, mut max) = (Vec3::ZERO, Vec3::ZERO);
        for vertex in vertices.iter() {
            let p = Vec3::from(vertex.position) - centre;
            min = min.min(p);
            max = max.max(p);
        }
        let mut scale = Vec3::ONE;
        for axis in [0, 2] {
            if min[axis] < low[axis] {
                scale[axis] = low[axis] / min[axis];
            }
            if max[axis] > high[axis] {
                scale[axis] = scale[axis].min(high[axis] / max[axis]);
            }
        }
        if scale != Vec3::ONE {
            for vertex in vertices {
                vertex.position = (centre + (Vec3::from(vertex.position) - centre) * scale).to_array();
            }
        }
    }

    /// Keep the walking body in a single depth range. Switching individual
    /// limbs between passes at a voxel boundary makes them appear to jump.
    pub(crate) fn build_view_body_into(
        &self, origin: Vec3, light: &LightMap, world: &mut Vec<ActorVertex>, indices: &mut Vec<u32>, hands: &mut FirstPersonHands,
    ) {
        if self.body_on_foot() {
            let (Some(pose), Some(feet)) = (self.pose.as_ref(), self.drawn_feet()) else { return };
            // Draw colour only at world depth. A turn at a corner can put
            // the pack behind either wall; neither should show it through stone.
            // Keep a depth-only copy for occlusion of the screen arms.
            let (vertices, local_indices) = &mut hands.trunk;
            let (first, start) = (vertices.len(), local_indices.len());
            crate::logic::player_model::append_first_person(pose, &self.drawn_rig(), (feet - origin.as_dvec3()).as_vec3(), false, 0, vertices, local_indices);
            self.fit_trunk(origin, &mut vertices[first..]);
            self.light_the_figure(light, &mut vertices[first..]);
            let base = world.len() as u32;
            world.extend_from_slice(&vertices[first..]);
            indices.extend(local_indices[start..].iter().map(|&i| base + (i - first as u32)));
        } else {
            // Beds and saddles must still be able to obscure the body.
            self.build_into(origin, light, world, indices);
            self.build_into(origin, light, &mut hands.trunk.0, &mut hands.trunk.1);
            self.build_buried_into(origin, light, &mut hands.arms.0, &mut hands.arms.1);
        }
    }

    /// **What of the torso, the legs and the pack is in a wall, drawn over
    /// the world rather than nowhere** (`leave_out_the_buried`): into the
    /// arms' mesh, after the world, in the hand's slice of the depth range.
    ///
    /// "А возле стены части тела исчезают." They were left out altogether,
    /// and with the back to a wall a look down saw two arms and no body under
    /// them: the boots, the legs and the chest went because their heels and
    /// backs were in the stone. Drawn in the world they are cut off at the
    /// wall's face, a body sunk in the wall; drawn here they are whole and
    /// stand where they stand in a field, laid over the wall's foot at the
    /// bottom of the frame -- the arms' answer, "как в Майнкрафте", given to
    /// the rest of the figure only where the wall would take it.
    pub fn build_buried_into(&self, origin: Vec3, light: &LightMap, vertices: &mut Vec<ActorVertex>, indices: &mut Vec<u32>) {
        let (Some(pose), Some(feet)) = (self.pose.as_ref(), self.drawn_feet()) else {
            return;
        };
        let buried = self.left_out();
        if buried == 0 {
            return;
        }
        let first = vertices.len();
        crate::logic::player_model::append_first_person(pose, &self.drawn_rig(), (feet - origin.as_dvec3()).as_vec3(), false, !buried, vertices, indices);
        self.light_the_figure(light, &mut vertices[first..]);
    }

    /// The figure's light, where its chest is, into `vertices`.
    fn light_the_figure(&self, light: &LightMap, vertices: &mut [ActorVertex]) {
        let (sky, block) = crate::logic::entities::sampled_light(self.feet + DVec3::Y * CHEST, light);
        let word = crate::engine::mesh::pack_light(sky, block, 3, 0);
        for vertex in vertices {
            vertex.light = word | (vertex.light & crate::net::remote_players::SKIN_BITS);
        }
    }

    /// **What the figure's own fists hold**, while its arms are the ones
    /// drawn (`screen_hands`): the tool, the block, the drawn bow and the
    /// raised shield, built exactly as another player's are
    /// (`remote_players::build_held_items_into`) -- into the meshes the
    /// screen's fist's thing goes in (`FirstPersonHands::held`, `items`),
    /// drawn over the world with the arms holding it (`build_arms_into`).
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
        let (Some(pose), Some(feet)) = (self.pose.as_ref(), self.drawn_feet()) else {
            return;
        };
        use crate::logic::player_model as model;
        // In bed the fist is at the side, half under the mattress's top
        // (`lying_place`), and what is drawn here is drawn over the world:
        // a tool through the bed. A sleeper holds nothing the eye sees.
        if pose.posture == Posture::Lying {
            return;
        }
        let drawn = self.figure_arms();
        // **Measured while it is being carried there, and not drawn**: the
        // figure takes the thing only where it will be seen
        // (`figure_shows`), which is a question about the figure's thing
        // before the figure has ever drawn it -- answered blind, the first
        // hand-over of every thing gave it to a figure holding it under the
        // frame for a frame.
        if !drawn && self.handed_over() <= 0.0 {
            return;
        }
        let rig = self.drawn_rig();
        // During hand-over only the centre is needed. Use the caller's
        // reusable buffers and roll back just this append after measuring it.
        let (first_index, first_item_index) = (indices.len(), item_indices.len());
        let (first, first_item) = (vertices.len(), item_vertices.len());
        let figure = model::Figure::new(pose, &rig, (feet - origin.as_dvec3()).as_vec3());
        model::append_held_on(pose, &figure, model::HeldFor::OTHERS, origin, layers, light, models, vertices, indices, item_vertices, item_indices);
        let corners = vertices[first..].iter().map(|v| Vec3::from(v.position)).chain(item_vertices[first_item..].iter().map(|v| Vec3::from(v.position)));
        let (sum, count) = corners.fold((Vec3::ZERO, 0usize), |(sum, count), p| (sum + p, count + 1));
        self.note_held_middle(&figure, (count > 0).then(|| sum / count as f32));
        if !drawn {
            vertices.truncate(first);
            indices.truncate(first_index);
            item_vertices.truncate(first_item);
            item_indices.truncate(first_item_index);
        } else {
            model::append_shield(pose, &rig, feet, origin, layers, light, models, item_vertices, item_indices);
            // Looking down hands the item back to the rigged figure. Its
            // visual fist can be inside stone even with the player in air.
            let (sky, lamp) = crate::logic::entities::sampled_light(self.feet + DVec3::Y * CHEST, light);
            let illumination = u32::from(sky.min(15)) | (u32::from(lamp.min(15)) << 4);
            for v in &mut vertices[first..] {
                v.packed = (v.packed & !0xff) | illumination;
            }
            for v in &mut item_vertices[first_item..] {
                v.packed = (v.packed & !0xff) | illumination;
            }
        }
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
        // The old thing while it is lowered out of the frame (`Equip`).
        let held = self.visual_slot(held);
        self.build_hands_holding(origin, light, to_world, fov_y, motion, held, eye_hold(held, models), layers, models, out);
    }

    /// `build_hands_into`, the way the fist holds `held` decided: what a
    /// test without the atlas's models puts in the fist to stand for one.
    #[allow(clippy::too_many_arguments)]
    fn build_hands_holding(
        &self,
        origin: Vec3,
        light: &LightMap,
        to_world: Mat4,
        fov_y: f32,
        motion: crate::logic::hand::BodyMotion,
        held: Option<primitive_shared::types::BlockId>,
        hold: EyeHold,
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
        if !matches!(pose.posture, Posture::Standing | Posture::Crouching | Posture::Sitting | Posture::Mounted) {
            return;
        }
        let eye = to_world.transform_point3(Vec3::ZERO);
        let hand_light = crate::logic::entities::sampled_light(self.feet + DVec3::Y * CHEST, light);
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
        // rest turns the arm after it from the shoulder; the shoulder
        // carried and the arm rolled (`keyframes::Reach`) turn it too.
        let feet = eye - Vec3::Y * primitive_shared::geometry::EYE_HEIGHT;
        let shoulders = model::first_person_shoulders(&pose, &rig, feet);
        let sides = [Side::Right, Side::Left];
        // Lowered and raised round a change of slot (`Equip`), the whole
        // arm with what it holds.
        let equip = self.equip.reach();
        let arm = |side: usize, rest: Vec3, from: Vec3, reach: Reach| {
            let shift = at(view_shoulder(sides[side], rest, from) + reach.shoulder) - shoulders[side];
            let mut fists = [None, None];
            fists[side] = Some(at(rest + reach.fist));
            let mut rolls = [0.0; 2];
            rolls[side] = reach.roll;
            Some(model::first_person_arm_figure_rolled(&pose, &rig, feet + shift, fists, rolls))
        };
        let (first_arm, first_held, first_item) = (out.arms.0.len(), out.held.0.len(), out.items.0.len());
        let mut arms: [Option<model::Figure>; 2] = [None, None];
        // What the hand-over carries to the figure's fist (`handed_over`):
        // the thing in the screen's right fist, in the view model's space.
        let mut carried: Option<Mat4> = None;
        // ...and how far the arm holding it is turned off its rest by what
        // it is doing (a blow, a mouthful): what the hand-over leaves alone
        // (`carried_over`).
        let mut working = glam::Quat::IDENTITY;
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
            let grip_at = BOW_CARRIED.lerp(BOW_GRIP, raised) + bow.shiver + Vec3::new(0.0, -0.3, -1.0) * (BOW_JUMP * bow.kick) + equip.fist;
            let left = if motion.shield { None } else { arm(1, grip_at, BOW_CARRIED_FROM.lerp(BOW_ARM_FROM, raised), Reach::REST) };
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
                    layers,
                    hand_light,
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
                    let wanted = (self.right_rest(motion.ready) + equip.fist).lerp(string, on_string);
                    let from = RIGHT_ARM_FROM.lerp(DRAWING_ARM_NOCKING.lerp(DRAWING_ARM_FROM, bow.draw), on_string);
                    arms[0] = arm(0, wanted, from, Reach::REST);
                }
                arms[1] = Some(left);
            }
        } else {
            // The rod is the view model's: its line hangs from that tip.
            if held.is_none_or(crate::logic::hand::body_can_hold) {
                let mut rest = self.right_rest(motion.ready);
                if held.is_some_and(model::compact_material) {
                    // A small lump should show above the knuckles, even
                    // at a narrow FOV. Bring the entire arm with it.
                    rest += Vec3::new(-0.065, 0.15, -0.08);
                }
                let reach = right_hand(hold, &motion, held, rest).add(equip);
                arms[0] = arm(0, rest, RIGHT_ARM_FROM, reach);
                let held = held.filter(|_| !(hold == EyeHold::Spear && spear_let_go(&motion)));
                if let (Some(block), Some(right)) = (held, arms[0].as_ref()) {
                    let fist = model::fist_of(right, sides[0]);
                    let spear_lay = if hold == EyeHold::Spear { spear_level(&motion) } else { 0.0 };
                    let (along, across) = match hold {
                        EyeHold::Spear => {
                            let laid = if motion.thrust != 0.0 { SPEAR_DRIVEN } else { SPEAR_AIMED };
                            (SPEAR_CARRIED.normalize().lerp(laid.normalize(), spear_lay), Vec3::Y)
                        }
                        EyeHold::Palm => (EYE_PALM_UP, EYE_PALM_ACROSS),
                        EyeHold::Block | EyeHold::Empty => (EYE_BLOCK_UP, EYE_BLOCK_ACROSS),
                        EyeHold::Haft(_) if motion.knife_jab && primitive_shared::types::is_knife(block) => {
                            let level = motion.stroke.map_or(0.0, |s| {
                                (s.phase / s.impact.max(0.01)).min((1.0 - s.phase) / (1.0 - s.impact).max(0.01)).clamp(0.0, 1.0)
                            });
                            (HAFT_UP.normalize().lerp(Vec3::NEG_Z, level), HEAD_WAY)
                        }
                        EyeHold::Haft(_) => (HAFT_UP, HEAD_WAY),
                    };
                    // **Turned only as the arm is** ("ведёт себя как
                    // сосиска"): the way the arm has turned off its rest to
                    // reach the fist -- a blow, a push, a mouthful -- and
                    // nothing else. Held where the arm rests, the thing is
                    // laid as `along` and `across` say; anywhere else it is
                    // that, turned with the arm, so the fist and what is in
                    // it are one body. See above `Keys` for what it was.
                    let turned = arm(0, rest, RIGHT_ARM_FROM, Reach::REST)
                        .map_or(glam::Quat::IDENTITY, |resting| right.orientation(model::ARM_RIGHT) * resting.orientation(model::ARM_RIGHT).inverse());
                    // **A spear levelled is laid by the look, not by the
                    // arm**: an arm drawn back past the eye turns a third of a
                    // right angle, and a spear turned with it pointed off to
                    // the right of whatever it was to be thrown at.
                    let turned = turned.slerp(glam::Quat::IDENTITY, spear_lay);
                    working = turned;
                    let (along, across) = (turned * (level * along), turned * (level * across));
                    carried = model::eye_held_anchor(block, fist, along, across, models);
                    let (held_from, item_from) = (out.held.0.len(), out.items.0.len());
                    model::append_held_at_the_eye(
                        block,
                        fist,
                        along,
                        across,
                        layers,
                        hand_light,
                        models,
                        &mut out.held.0,
                        &mut out.held.1,
                        &mut out.items.0,
                        &mut out.items.1,
                    );
                    // ...and slid up its own length out of the arm
                    // (`seat_out_of_the_arm`), the anchor the hand-over
                    // carries with it.
                    let corners = out.held.0[held_from..].iter().map(|v| Vec3::from(v.position)).chain(out.items.0[item_from..].iter().map(|v| Vec3::from(v.position)));
                    let slide = along.normalize_or_zero() * seat_out_of_the_arm(corners, along, model::eye_arm_box(right, Side::Right));
                    for vertex in &mut out.held.0[held_from..] {
                        vertex.position = (Vec3::from(vertex.position) + slide).to_array();
                    }
                    for vertex in &mut out.items.0[item_from..] {
                        vertex.position = (Vec3::from(vertex.position) + slide).to_array();
                    }
                    carried = carried.map(|anchor| Mat4::from_translation(slide) * anchor);
                }
            }
        }
        // **Each arm one straight box**, shoulder to fist, in the figure's
        // own section and skin -- it runs in from off the frame's edge and
        // nothing of it ends in the frame.
        let mut arm_ranges = [0..0, 0..0];
        for (side, arm) in arms.iter().enumerate() {
            let Some(arm) = arm else { continue };
            let shown = if side == 0 { [true, false] } else { [false, true] };
            let start = out.arms.0.len();
            model::append_straight_arms(arm, &pose, shown, &mut out.arms.0, &mut out.arms.1);
            arm_ranges[side] = start..out.arms.0.len();
        }
        let (sky, block) = hand_light;
        let word = crate::engine::mesh::pack_light(sky, block, 3, 0);
        for vertex in &mut out.arms.0[first_arm..] {
            vertex.light = word | (vertex.light & crate::net::remote_players::SKIN_BITS);
        }
        // Into the eye's frame (`view_model_to_world`), carried on the way
        // to the figure's fist as far as the look has come down
        // (`handed_over`).
        let handed = self.handed_over();
        // The middle of what the right fist holds -- the bow in the left --
        // where the view model holds it.
        let corners = out.held.0[first_held..].iter().map(|v| Vec3::from(v.position)).chain(out.items.0[first_item..].iter().map(|v| Vec3::from(v.position)));
        let (sum, count) = corners.fold((Vec3::ZERO, 0usize), |(sum, count), p| (sum + p, count + 1));
        let held_middle = (count > 0).then(|| sum / count as f32);
        // The arms lag a look at the feet turned about their fist
        // (`VIEW_MODEL_LOOK`); what the fist holds does not.
        let grip_side = if bow.is_some() || arms[0].is_none() { 1 } else { 0 };
        let pivot = arms[grip_side].as_ref().map(|arm| model::fist_of(arm, sides[grip_side]));
        let mut into_eye = self.view_model_to_world(to_world, fov_y, level, eye, handed, pivot);
        let mut into_held = self.view_model_to_world(to_world, fov_y, level, eye, handed, None);
        if handed > 0.0 {
            // The fist that holds the thing: the bow's is the left, which
            // the figure carries it in too (`player_pose::upper_body`). The
            // drawing hand's carried the bow to the figure's right fist and
            // let it jump to the left at the hand-over.
            let side = grip_side;
            if let (Some(screen_arm), Some(figure), Some(still)) = (arms[side].as_ref(), self.figure_seen(origin), self.unswung(origin)) {
                let unwidened = self.view_model_to_world(to_world, fov_y, level, eye, 1.0, None);
                let fist = model::fist_of(screen_arm, sides[side]);
                // **Where the figure holds it, turned as it is held with the
                // arms not swung back** (`seen_rig`, `unswung`): the arms
                // come forward from behind over the same degrees of look the
                // hand-over takes, and a thing turned to the swung fist turned
                // three and a half degrees for every degree of the look -- a
                // pebble going round in the screen's fist on its way down.
                // From forty degrees, where the hand-over ends, the two are
                // one figure.
                // The thing itself where both fists hold one; otherwise the
                // fist, turned as the figure's forearm is.
                let held_by_figure = self.resting_pose().and_then(|pose| {
                    let at = model::held_anchor_on(&pose, &figure, models)?;
                    let (size, turn, _) = model::held_anchor_on(&pose, &still, models)?.to_scale_rotation_translation();
                    Some(Mat4::from_scale_rotation_translation(size, turn, at.transform_point3(Vec3::ZERO)))
                });
                let mut working_seen = glam::Quat::IDENTITY;
                let (screen, held_by_figure) = match (carried.filter(|_| side == 0), held_by_figure) {
                    (Some(screen), Some(held_by_figure)) => {
                        let (_, look, _) = unwidened.to_scale_rotation_translation();
                        working_seen = look * working * look.inverse();
                        (unwidened * screen, held_by_figure)
                    }
                    // ...or, where they do not -- a bow, carried in a fist
                    // of the screen's own making -- the middle of the thing
                    // in each, as the figure's was last measured
                    // (`held_middle`): the fists alone left the bow a seventh
                    // of a block from the figure's when the figure took it.
                    _ => {
                        let fore = if side == 0 { model::FOREARM_RIGHT } else { model::FOREARM_LEFT };
                        let measured = self.pose.as_ref().zip(held_middle).and_then(|(pose, middle)| {
                            let (of, local) = self.held_middle.get()?;
                            (of == pose.outfit.holding).then(|| (middle, Self::holding_fist(&figure, of).transform_point3(local)))
                        });
                        let (on_screen, on_figure) = measured.unwrap_or((fist, model::fist_of(&figure, sides[side])));
                        (
                            unwidened * Mat4::from_rotation_translation(screen_arm.orientation(fore), on_screen),
                            Mat4::from_rotation_translation(still.orientation(fore), on_figure),
                        )
                    }
                };
                let to_figure = held_by_figure * screen.inverse();
                let pivot = unwidened.transform_point3(fist);
                let at = pivot.lerp(to_figure.transform_point3(pivot), handed);
                into_held = carried_over(to_figure, pivot, at, handed, true, working_seen) * into_held;
                // **...and the arm turned about the fist it carries towards
                // the line of the figure's own arm**, by the same share: from
                // the fist up to the figure's shoulder. Carried alone, the
                // arm kept the line the view model gave it -- along the look,
                // from behind the eye -- and a look at the feet saw it carried
                // down to the figure's fist at the hip end on: a box of skin
                // from the bottom edge to the middle of the frame with the
                // sleeve at its foot, for the fifth of a second the arms took
                // to come back from a wall ("предметы и анимации не
                // адаптированы к взгляду на свои ноги";
                // `looking_at_one_s_own_feet`, `aside`).
                let (to_unit, low, high) = model::eye_arm_box(screen_arm, sides[side]);
                let middle = (low + high) * 0.5;
                let from_unit = to_unit.inverse();
                let (top, end) = (from_unit.transform_point3(Vec3::new(middle.x, high.y, middle.z)), from_unit.transform_point3(Vec3::new(middle.x, low.y, middle.z)));
                let along_screen = (into_eye.transform_point3(end) - into_eye.transform_point3(top)).normalize_or_zero();
                let figure_shoulder = self.resting_pose().zip(self.drawn_feet()).map(|(resting, feet)| model::first_person_shoulders(&resting, &self.swung_back(self.resting_carry), (feet - origin.as_dvec3()).as_vec3())[side]);
                let along_figure = figure_shoulder.map_or(Vec3::ZERO, |shoulder| (model::fist_of(&figure, sides[side]) - shoulder).normalize_or_zero());
                // Only where the arm has stopped following the look
                // (`VIEW_MODEL_LOOK`): above it the look's own hand-over
                // carries the arm down the frame along the look, as the
                // owner approved, and a blow there turns the arm and what it
                // holds as one body.
                let (from, to) = (VIEW_MODEL_LOOK.0.to_radians(), VIEW_MODEL_LOOK.1.to_radians());
                let steep = ((-self.pitch - from) / (to - from)).clamp(0.0, 1.0);
                let share = handed * steep * steep * (3.0 - 2.0 * steep);
                let turn = if along_screen == Vec3::ZERO || along_figure == Vec3::ZERO { glam::Quat::IDENTITY } else { glam::Quat::IDENTITY.slerp(glam::Quat::from_rotation_arc(along_screen, along_figure), share) };
                let carried_arm = carried_over(to_figure, pivot, at, handed, false, working_seen) * into_eye;
                let arm_fist = carried_arm.transform_point3(fist);
                into_eye = Mat4::from_translation(arm_fist) * Mat4::from_quat(turn) * Mat4::from_translation(-arm_fist) * carried_arm;
            }
        }
        // **Never under `FLOOR`**: the arm and what it holds lifted, as one,
        // until the middle of the thing is that far up the frame. A sprint
        // lowers the arm and tips it (`RUN_LOWER`, `RUN_TIP`), and a mouthful
        // in the palm at rest is near the frame's bottom edge: at a sprint a
        // loaf was under it at every look from level to fifteen degrees
        // down. And the hand-over carries the fist to the figure's at the
        // hip, under the frame until the look is nearly down to it: a block
        // was gone from 26 degrees to 38 at a field of seventy, a torch 29 to
        // 35, a mouthful 23 to 47, a carried bow 24 to 40
        // (`where_the_held_thing_goes`). Held up instead, it comes down the
        // frame only as the figure's fist comes up into it -- and the figure
        // takes it only once it needs no lift (`figure_shows`), so it is
        // exactly the figure's then.
        //
        // ...as it would be held: a thing lowered for a change of slot
        // (`Equip`) is meant to go out of the frame, and lifted back to the
        // floor it was a thing stuck at the bottom edge for the change.
        if let Some(middle) = held_middle.map(|middle| middle - level * equip.fist) {
            let view = to_world.inverse();
            let seen = view.transform_point3(into_held.transform_point3(middle));
            // Where it is let be: inside the edges of the frame,
            // and no nearer the eye than `FLOOR_NEAREST` -- at a field of a
            // hundred and twenty the figure stands far enough back that its
            // fist at the hip is behind the eye's own plane at forty degrees
            // down, and nothing lifted there comes into the frame.
            let ahead = (-seen.z).max(FLOOR_NEAREST);
            let floor = -FLOOR * (fov_y * 0.5).tan() * ahead;
            // Move the grip and the item together. A narrow lens or a tall
            // viewport can put the entire item past either side of the frame.
            let edge = self.half_width(-floor);
            if seen.y.abs() > -floor || -seen.z < FLOOR_NEAREST || seen.x.abs() > edge {
                let to = Vec3::new(seen.x.clamp(-edge, edge), seen.y.clamp(floor, -floor), -ahead);
                let lift = Mat4::from_translation(to_world.transform_vector3(to - seen));
                into_eye = lift * into_eye;
                into_held = lift * into_held;
            }
        }
        if bow.is_some() {
            // Keep the shoulder rotations but pin each fist to its own
            // contact point during the hand-over and the drawing animation.
            for (side, range) in arm_ranges.into_iter().enumerate() {
                let Some(arm) = &arms[side] else { continue };
                let fist = model::fist_of(arm, sides[side]);
                let pinned = pin_fist(into_eye, into_held, fist);
                into_view_model(pinned, &mut out.arms.0[range], &mut [], &mut []);
            }
        } else {
            into_view_model(into_eye, &mut out.arms.0[first_arm..], &mut [], &mut []);
        }
        into_view_model(into_held, &mut [], &mut out.held.0[first_held..], &mut out.items.0[first_item..]);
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
    /// and nothing of them is stretched across the frame. Taken back out by
    /// `handed`, the share of the way to the figure's fist (`handed_over`):
    /// the figure is drawn through the slider's field, and a thing widened
    /// on one frame and not the next jumps.
    fn view_model_to_world(&self, to_world: Mat4, fov_y: f32, level: Mat3, eye: Vec3, handed: f32, fist: Option<Vec3>) -> Mat4 {
        let widen = widen(fov_y) + (1.0 - widen(fov_y)) * handed;
        // An arm turned back up about its `fist` by as much of the look as it
        // does not follow (`VIEW_MODEL_LOOK`), inside the widening, so the
        // picture is still the one a seventy-degree lens takes of it.
        let behind = match fist {
            Some(fist) => {
                let at = level.transpose() * (fist - eye);
                Mat4::from_translation(at) * Mat4::from_rotation_x(view_model_lag(-self.pitch)) * Mat4::from_translation(-at)
            }
            None => Mat4::IDENTITY,
        };
        to_world * Mat4::from_scale(Vec3::new(widen, widen, 1.0)) * self.sway.carried() * behind * Mat4::from_mat3(level.transpose()) * Mat4::from_translation(-eye)
    }

    /// **The figure's pose with its right arm at rest**: the dig, the blow
    /// and the mouthful the snapshot set it doing (`Pose::arm`) left out.
    ///
    /// **What the eye's hands go by, never the figure's own work.** The
    /// figure under the eye works by the server's echo of the dig
    /// (`Drive::working`) on the animator's clock, a blow of its own length
    /// begun a round trip after the hand's; the eye's blow is the hand's
    /// (`Hand::body_motion`), drawn by the screen's arm. The hand-over carried
    /// the screen's axe towards the figure's fist as the figure's blow had it
    /// that frame, and asked whether the figure's fist showed the axe where
    /// its blow had it: so at the turf at the feet, thirty to sixty degrees
    /// down, every blow was the eye's plus most of the figure's out of step
    /// -- the axe struck the turf and was flung up to the left past the eye
    /// and back, on one blow and not the next -- and the axe changed fists
    /// in the middle of a blow, the left arm blinking with it ("топор при
    /// взмахе иногда резко отбрасывает влево", at grass and into air; a
    /// trunk at eye level hands nothing over, and never did it). Weighed:
    ///
    /// * *The figure's blow put on the hand's clock*: one blow, but the
    ///   figure's is a third-person chop at the hip and the screen's a
    ///   first-person one in front of the eye -- two shapes still mixed by
    ///   the hand-over's share, the axe drawn in between them.
    /// * *The screen's arm kept for any look while working*: no mixing, but
    ///   the figure that held the axe gives it up at the first blow -- the
    ///   left arm gone exactly when the owner said it goes.
    /// * **The figure's fist at rest as the place the hand-over goes, and as
    ///   the place asked whether it shows** (chosen): the eye's blow is the
    ///   only blow the screen draws, and which fists hold the thing is a
    ///   question about the look alone. Past the hand-over, where the figure
    ///   holds, it still works as everybody else sees it work.
    fn resting_pose(&self) -> Option<Pose> {
        self.pose.as_ref().map(|pose| Pose { arm: None, ..*pose })
    }

    /// **The figure the eye sees, as it is drawn, its right arm at rest**
    /// (`resting_pose`), in the world less `origin`: where its arms take the
    /// screen's over (`handed_over`).
    fn figure_seen(&self, origin: Vec3) -> Option<crate::logic::player_model::Figure> {
        let (pose, feet) = (self.resting_pose()?, self.drawn_feet()?);
        Some(crate::logic::player_model::Figure::new(&pose, &self.swung_back(self.resting_carry), (feet - origin.as_dvec3()).as_vec3()))
    }

    /// `figure_seen` with its arms where the body has them, not swung back
    /// for the look (`seen_rig`): what the hand-over turns the thing to.
    fn unswung(&self, origin: Vec3) -> Option<crate::logic::player_model::Figure> {
        let (pose, feet) = (self.resting_pose()?, self.drawn_feet()?);
        Some(crate::logic::player_model::Figure::new(&pose, &self.resting_carry, (feet - origin.as_dvec3()).as_vec3()))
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
        crate::logic::player_model::append_rigged(pose, &self.whole, (feet - origin.as_dvec3()).as_vec3(), [1.0; 3], vertices, indices);
    }
}

/// **How much of a look `down` radians under the level the screen's arms do
/// not follow**, radians (`VIEW_MODEL_LOOK`): nothing to its first look, then
/// a curve whose slope rises from nought to one by its second -- no corner in
/// how the arm moves on the screen -- and the whole of the look past it.
pub(crate) fn view_model_lag(down: f32) -> f32 {
    let (from, to) = (VIEW_MODEL_LOOK.0.to_radians(), VIEW_MODEL_LOOK.1.to_radians());
    if down <= from {
        0.0
    } else if down <= to {
        (down - from).powi(2) / (2.0 * (to - from))
    } else {
        down - 0.5 * (from + to)
    }
}

/// **`last` (the look down the arms follow and its rate) a step `dt`
/// toward `down`**, critically damped at `HAND_FOLLOW`: the closed form of
/// the spring rather than a step of it, so a long frame settles instead of
/// overshooting. Nothing yet is the look itself, at rest.
fn follow_down(last: Option<(f32, f32)>, down: f32, dt: f32) -> (f32, f32) {
    let Some((at, rate)) = last else {
        return (down, 0.0);
    };
    let (w, off) = (HAND_FOLLOW, at - down);
    let carry = rate + w * off;
    let fade = (-w * dt).exp();
    (down + (off + carry * dt) * fade, (rate - w * carry * dt) * fade)
}

/// **`handed` of the way along the move `to_figure`** (`handed_over`): the
/// fist -- `pivot` -- moved to `at`, that share of the way straight; and
/// what it holds (`held`) turned about it by that share of the move's turn
/// and grown by that share of its size -- a block is a tenth bigger in the
/// figure's fist than in the eye's, a mouthful differs more -- so it is
/// the figure's thing in the figure's fist when the figure's arms take
/// over.
///
/// **The arm is carried, not turned with what it holds.** Turned with what
/// it holds, the arm -- which comes from behind the eye (`RIGHT_ARM_FROM`)
/// -- swung its shoulder end round in front of the eye and into the bottom
/// of the frame on the way down, a cut box end; carried with the fist it
/// keeps its way into the frame, and the fist, going down to the figure's
/// at the hip, is under the frame's edge for most of the way. What it is
/// turned by instead is its own line onto the figure's arm's, about the
/// fist (`build_hands_holding`): carried alone it reached the figure's fist
/// end on, a pillar under a look at the feet. What it holds turns against
/// it only as the look comes down, slowly, there, never with a step or a
/// blow (`what_the_eye_s_fist_holds_moves_with_the_arm_as_one_body`).
///
/// **The turn is the resting arm's, carried by the arm** (`working`, how far
/// a blow or a mouthful has turned the arm off its rest, in the eye's
/// frame). The share of the turn to the figure's hold used to be taken
/// from the arm *as it was this frame*: mid-blow that turn was a different
/// one, so at a look twenty or thirty degrees down -- where blows at the
/// feet are struck -- the tool swam round in the fist through every blow,
/// a share of the blow's own turn added and taken away again ("болтаются
/// внутри руки"). Taken from the arm at rest and turned with the arm, it is
/// the same turn in the fist's own frame whatever the arm does, and only
/// the look changes it.
fn carried_over(to_figure: Mat4, pivot: Vec3, at: Vec3, handed: f32, held: bool, working: glam::Quat) -> Mat4 {
    let (size, turn, _) = to_figure.to_scale_rotation_translation();
    if !held {
        return Mat4::from_translation(at - pivot);
    }
    let size = 1.0 + (size.x.cbrt() * size.y.cbrt() * size.z.cbrt() - 1.0) * handed;
    let at_rest = turn * working;
    Mat4::from_translation(at)
        * Mat4::from_quat(working * glam::Quat::IDENTITY.slerp(at_rest, handed) * working.inverse())
        * Mat4::from_scale(Vec3::splat(size))
        * Mat4::from_translation(-pivot)
}

fn pin_fist(arm: Mat4, item: Mat4, fist: Vec3) -> Mat4 {
    Mat4::from_translation(item.transform_point3(fist) - arm.transform_point3(fist)) * arm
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

/// **What one frame of the eye shows of the thing in hand**: which fists
/// hold it -- the screen's (`true`) or the figure's -- and where the middle
/// of it is on the screen, in half-heights of the frame (x right, y up),
/// if any of it is drawn. See `OwnBody::what_the_eye_sees_held`.
#[cfg(test)]
#[derive(Debug, Clone, Copy)]
pub(crate) struct HeldSeen {
    pub screen: bool,
    pub middle: Option<Vec2>,
    /// How near the eye the nearest corner of the thing comes, blocks, and
    /// how much of the frame it covers (`seen_in_view`); an empty hand's
    /// fist is measured as the thing when the figure's arms are drawn.
    pub nearest: f32,
    pub cover: f32,
}

impl OwnBody {
    /// **What the eye sees of the thing in hand this frame, built the way
    /// the frame builds it** (`frame::scene`): stepped as `step_hands` steps
    /// it, the figure's fist filled by `build_held_into` and -- while the
    /// screen's arms are the ones drawn (`screen_hands`) -- the screen's by
    /// `build_hands_into`; and the middle of whichever is drawn, seen from
    /// `to_world` (the camera's view to the world less `origin`) through a
    /// field `fov_y` high, with how near it comes and how much it covers.
    ///
    /// A haft `haft` blocks long in the screen's fist, the way the atlas's
    /// model of a tool would have it held (`eye_hold`): a test has no atlas,
    /// and without one a tool is held as a block and swung as a push.
    /// `None` holds it as `eye_hold` does without an atlas: a block, or an
    /// empty fist.
    #[cfg(test)]
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn what_the_eye_sees_held(
        &mut self,
        dt: f32,
        origin: Vec3,
        to_world: Mat4,
        fov_y: f32,
        motion: crate::logic::hand::BodyMotion,
        held: primitive_shared::types::BlockId,
        haft: Option<f32>,
    ) -> HeldSeen {
        let hold = haft.map_or_else(|| eye_hold(Some(held), None), EyeHold::Haft);
        self.step_hands_holding(dt, Some(held), hold, None);
        let layers = crate::engine::texture::FaceLayers::empty_for_test();
        let light = LightMap::new();
        let mut figure = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        self.build_held_into(origin, &layers, &light, None, &mut figure.0, &mut figure.1, &mut figure.2, &mut figure.3);
        let screen = self.screen_hands();
        let points: Vec<Vec3> = if screen {
            let mut hands = FirstPersonHands::default();
            let shown = self.equip.shows(Some(held));
            self.build_hands_holding(origin, &light, to_world, fov_y, motion, shown, hold, &layers, None, &mut hands);
            hands.held.0.iter().map(|v| Vec3::from(v.position)).chain(hands.items.0.iter().map(|v| Vec3::from(v.position))).collect()
        } else if held == primitive_shared::types::BLOCK_AIR {
            match (self.pose.as_ref(), self.drawn_feet()) {
                (Some(pose), Some(feet)) => {
                    let figure = crate::logic::player_model::Figure::new(pose, &self.drawn_rig(), (feet - origin.as_dvec3()).as_vec3());
                    vec![crate::logic::player_model::fist_of(&figure, crate::logic::player_pose::Side::Right)]
                }
                _ => Vec::new(),
            }
        } else {
            figure.0.iter().map(|v| Vec3::from(v.position)).chain(figure.2.iter().map(|v| Vec3::from(v.position))).collect()
        };
        let view = to_world.inverse();
        let middle = (!points.is_empty()).then(|| {
            let m = points.iter().fold(Vec3::ZERO, |sum, p| sum + view.transform_point3(*p)) / points.len() as f32;
            Vec2::new(m.x, m.y) / (-m.z * (fov_y * 0.5).tan())
        });
        let seen: Vec<Vec3> = points.iter().map(|p| view.transform_point3(*p)).collect();
        let (nearest, cover) = seen_in_view(&seen, fov_y);
        HeldSeen { screen, middle, nearest, cover }
    }
}

#[cfg(test)]
#[path = "own_body_tests.rs"]
mod tests;
