//! The player's own arm, and whatever is in it.
//!
//! ## Why the game needs one at all
//!
//! Everything the player does happens at the crosshair, and until now
//! nothing on screen said *who* was doing it. Blocks crumbled, items
//! appeared in the bar, and the hands that did the work were not there.
//! The view model is how a first-person game answers "what am I holding"
//! without the player having to look down at the hotbar and read it: the
//! pick is in the frame, so the pick is the answer.
//!
//! It is also the only place a swing can be *seen*. The mining bar and
//! the cracks say a block is being broken; neither says anything about
//! effort or rhythm, and the difference between a game where digging is
//! a progress bar and one where it is work is almost entirely this
//! animation.
//!
//! ## Where it lives, and why it is not in `engine`
//!
//! This module reads an inventory slot, a mining state and a texture
//! pack, and writes vertices. That is the same shape as
//! [`crate::logic::entities`] -- game state in, geometry out -- so it
//! sits beside it. The vertex format it fills used to travel with it;
//! since Bad Engine step 8b-2a it is the engine's (`HandVertex`, below),
//! because the pipeline that reads it is the renderer's and the renderer
//! is leaving the game.
//!
//! ## The space it is built in
//!
//! Not the world. A hand welded to the camera and expressed in world
//! coordinates has to be rebuilt from the camera basis every time the
//! player so much as turns their head, and every rounding error in that
//! basis lands as a jitter a foot from the eye where it is most visible.
//!
//! So the geometry is authored directly in *view* space -- x right, y
//! up, -z forward, the eye at the origin -- and the renderer gives it a
//! projection of its own. The hand is then literally standing still: the
//! only things that move it are the swing and the stride, which is
//! exactly the set of things that should.
//!
//! What that costs is that this geometry cannot be drawn by any of the
//! existing pipelines, all of which multiply by `view_proj`. It gets one
//! of its own, four dozen quads wide. See `vs_held` in `engine/shader.wgsl` and
//! `GraphicsState::hand_pipeline`, which also owns the answer to the
//! other half of the problem -- how a hand held ten centimetres from the
//! eye avoids being sliced in half by the wall the player is standing
//! against.
//!
//! ## What is in the hand
//!
//! Whatever the selected slot holds, drawn the way the world draws it:
//! a tool is a sprite given a thickness by
//! [`crate::engine::item_model`], a block is a block. That mechanism
//! already exists for dropped items and is reused whole rather than
//! reimplemented -- one model per texture, built once at load, and a
//! transform per frame. A new tool is still a new PNG and nothing else.

use glam::{Mat4, Vec3};

use primitive_shared::types::BlockId;
use std::time::{Duration, Instant};

use crate::engine::item_model::{nearest_face, ItemVertex};
use crate::engine::mesh::{face_uv, faces, pack_light};
use crate::engine::texture::{FaceLayers, TextureManager};

// **The view model's vertex is Bad Engine's** (`bad_engine_render::vertex`,
// plan step 8b-2a, coupling i): the renderer's hand pipeline reads it, and
// the arm, the tool and the sentinel that says "no picture" (`HELD_UNTEXTURED`
// in shader.wgsl) are one contract with that pipeline. What goes into it --
// where the parts sit, how they swing -- is all still here.
pub use bad_engine_render::vertex::{HandVertex, HELD_UNTEXTURED as UNTEXTURED};

// --- where the parts sit, at rest, in view space ---
//
// All of these were chosen against a 16:9 frame with the hand
// projection's 70-degree vertical field (see `HAND_FOV_Y` in the
// renderer). The forearm enters from off the bottom-right corner and
// runs away from the eye and inwards; the item sits at the far end of
// it, near enough to the crosshair to be read at a glance and far
// enough from it not to cover what is being aimed at.


/// Middle of whatever is being held.
///
/// **On the end of the forearm**, which is the thing the earlier
/// numbers got wrong: the arm and the item were positioned separately,
/// so moving one moved it away from the other and the tool came out
/// hanging in mid-air beside a stump of wrist. This is derived from the
/// arm's far end rather than chosen next to it.
const ITEM_CENTRE: Vec3 = Vec3::new(0.46, -0.38, -0.78);
/// How big a held tool is.
///
/// Sized against the frame rather than against anything in the world:
/// a view model is judged entirely by how much of the view it takes up.
/// With no arm behind it the tool is the whole of the model, so it can
/// afford to be the size a carried tool actually looks -- head up near
/// the middle of the frame's height, haft running off the bottom edge.
/// Small enough to read as an icon in the corner was the earlier
/// mistake, and it made the thing look like a sticker rather than
/// something being carried.
const ITEM_SCALE: f32 = 0.78;

/// ...and how big a torch is, which is a third again. See `held_scale`
/// for why an upright picture needs more scale to be the same length.
/// A third again was tried first and is a torch that fills the frame.
const TORCH_SCALE: f32 = ITEM_SCALE * 1.15;
/// How the tool is turned in the hand.
///
/// **Both were solved by looking at the actual textures**, which is the
/// only way they could have been: the sprite is a picture of a tool
/// already lying at some angle of its own, so the rotation that puts it
/// in a working grip depends on how the artist drew it. All three flint
/// tools are drawn head-above-haft but at different leans -- the pick
/// at about seventy degrees, the axe upright, the knife at fifty -- so
/// one shared pair of angles cannot give all three the same pose, only
/// the same *kind* of pose: head up and forward, haft running off the
/// bottom-right corner.
///
/// **The yaw turns the head away from the player**, and that is what it
/// is for. The tool is held to the right of the eye with its head up and
/// to the *left* of its own middle, so a negative yaw -- the sprite
/// turning about the vertical -- carries the head and the edge forward,
/// towards whatever the crosshair is on. At -0.35 that was barely a
/// turn: the axe was held flat to the camera like a card being shown to
/// the player, blade square across the screen, and it read as a picture
/// of an axe rather than as an axe about to hit something. At -0.80 the
/// head leads, the haft falls back to the near hand, and the tool is
/// aimed where it is swung.
///
/// It does not go further than that, and the reason is the sprite: a
/// plate one texel thick seen at a steep angle is a plate seen edge-on,
/// and past about sixty degrees the foreshortening eats the head --
/// which is the half of the picture that says which tool this is. Half a
/// turn is the trade between "aimed" and "still recognisable".
const ITEM_YAW: f32 = -0.80;
const ITEM_ROLL: f32 = 0.55;

/// Where a spear is held: the two ends of its shaft, in view space.
///
/// **A spear is posed by its ends and not by three angles, and that is
/// the whole fix.** Everything above was tuned on the flint tools --
/// pictures of a head over a haft, held *across* the frame -- and the
/// spear went through the same grip because the code's only question
/// was "does this picture have a model?". A two-metre shaft drawn
/// broadside is a plank lying over the bottom-right of the screen, and
/// that is exactly what the player reported: "выглядит как палка".
///
/// What a spear is held like is the one thing the tool grip cannot say:
/// **down the line of sight**, butt at the near hand, point out towards
/// whatever the crosshair is on. That is a statement about two places
/// in the frame, so it is written as two places in the frame, and every
/// angle and scale below is derived from them by
/// [`spear_transform`]. Nothing here has to be kept in step with
/// anything else: move an end and the pose follows.
///
/// The numbers, measured through the hand's own projection
/// (`HAND_FOV_Y`, 70 degrees, at 16:9), which is what
/// `a_spear_is_held_down_the_line_of_sight` checks:
///
/// * the point lands at about x=0.28, y=0.09 in clip space -- right of
///   the crosshair and a little above it: in view, aimed, and *not*
///   over the thing being aimed at, which is the constraint that keeps
///   the head out of the middle;
/// * the butt is off the bottom-right corner entirely, at about
///   x=1.64, y=-2.23 -- a haft leaving the screen past the near hand,
///   the same place the tool grip puts a haft;
/// * and the two are more than a metre of depth apart, which is what
///   makes the thing read as pointing away rather than as lying across
///   the screen. Perspective does the rest: the near end is drawn twice
///   the size of the far one, so a shaft of even thickness comes out a
///   taper, and a taper is a spear.
///
/// **How far off the corner the butt is, is set by the thrust and not
/// by taste.** It was half of this, so that the butt sat exactly *on*
/// the corner at rest -- and the first photograph of a blow showed why
/// that is wrong: a thrust of a quarter of a unit moves a near end
/// through a third of its own depth, and the whole of that is screen
/// travel towards the shaft's vanishing point. The cut end of the haft
/// came up into the middle of the right-hand side of the frame, hanging
/// over a river with nothing holding it -- a spear flying away from the
/// player rather than a spear being driven forward. Started far enough
/// out, it is still below the bottom edge at full extension, which is
/// what `the_cut_end_of_the_haft_never_comes_into_the_frame` measures
/// at every phase of the blow.
///
/// **And the two ends are a whole spear apart** (`throwing::SPEAR_LENGTH`):
/// the butt is where it was, 1.5 behind the point, carried on back along the
/// same line to two -- further off the corner and still in front of the eye
/// (a tenth of a block), so the point, the line and everything on screen are
/// where they were, and the spear is as long here as in every other hand.
const SPEAR_BUTT: Vec3 = Vec3::new(1.173, -1.077, -0.123);
const SPEAR_POINT: Vec3 = Vec3::new(0.565, 0.102, -1.62);

/// **Where a held rod's butt and tip are**, in view space, the spear's way
/// (`laid_along`): stated as the two ends because what is wrong with a rod
/// is where its ends are.
///
/// "удочка повёрнута не так как надо": the rod was held as a tool is, by
/// `item_transform`'s yaw and roll -- which suit a thing a hand chops with
/// and seen broadside -- so the rod stood up the right edge of the frame
/// like a pole and its painted line ran from the tip *up* out of the top of
/// the frame. A rod is held with its butt in the hand low at the right and
/// its length going up and away over the water, the tip in view above and
/// right of the crosshair where the line leaves it. **Forty-five degrees
/// across the screen**, the angle the rod is drawn at in its picture: the
/// line is painted straight down from the tip, so at that angle it hangs
/// straight down on screen too, beside the crosshair and not across it --
/// steeper and it swung in over the middle of the frame. `a_held_rod_points_forward_and_up_with_its_line_hanging_from_the_tip`
/// holds it there. The wind-up and the throw turn the whole grip about the
/// shoulder on top of this (`Rod`), as they did.
///
/// **The tip out over the right, not over the crosshair**: "удочка в руке
/// повёрнута слишком влево". At (0.6, 0.67) the tip came to a fifth of the
/// way right of the middle of the frame and the rod lay across the right
/// half of the screen, leaning in over whatever the player was looking at,
/// its line and float swung out to the left of the tip with it. Half a unit
/// further right stands it nearer upright in the right-hand side of the
/// frame -- and the forty-five degrees above no longer holds the line
/// straight down, so it is not what holds it now: the plate is rolled
/// about the rod until the picture's own down hangs down (`laid_along`'s
/// `hang_down`), which costs a third of the plate's width as the eye sees
/// it and leaves the line hanging from the tip beside the crosshair.
const ROD_GRIP: Vec3 = Vec3::new(0.95, -0.62, -0.6);
const ROD_TIP: Vec3 = Vec3::new(1.1, 0.7, -2.4);

/// How wide, across the frame, a carried *material* is drawn: a lump of
/// native copper, a flint nodule, a handful of fibre, a twig.
///
/// **A material is not a tool, and holding it like one is what this
/// number is for.** Everything above was tuned against the three flint
/// tools, whose pictures are a head and a haft drawn corner to corner
/// and whose whole pose depends on the haft leaving the frame. The pose
/// was then handed to *everything that is not a cube*, because that is
/// the question the code asked -- "does this picture have a model?" --
/// and a lump of ore answers yes. Held that way, native copper's
/// ten-by-seven blob covered nearly twelve percent of the whole frame
/// -- an opaque plate of ore lying across the bottom-right corner at
/// fifty-six screen pixels a texel, which is what it was reported as:
/// "a big tilted plane in a green-brown-grey check, right up against
/// the camera".
///
/// Measured across the *silhouette* rather than the sprite -- see
/// `ItemModel::silhouette` -- so a lump, a nodule and a twig are the
/// same size in the hand whatever margins their pictures were drawn
/// with. In view units at `ITEM_CENTRE`'s depth, a quarter is a thing
/// held up in the fingers: read at a glance, and the corner of the
/// screen still shows the world.
const MATERIAL_WIDTH: f32 = 0.26;

/// A held *block* is a cube, and a cube of the same measurement as a
/// sprite reads much larger -- a plate has no bulk. Same trade the
/// dropped-item code makes, in the other direction.
const BLOCK_SCALE: f32 = 0.30;
const BLOCK_YAW: f32 = -0.60;
const BLOCK_PITCH: f32 = 0.20;
/// How long the longest side of a held *model* is -- a barrel, a jug, a bed
/// (see `mesh::carried_model`) -- in the units `BLOCK_SCALE` gives a cube's.
///
/// **Under a held cube's side, not over it**, and the photograph decided
/// that. The first number was 0.36 -- "a model holds less of the frame than a
/// cube of its longest side" -- and through `what_models_look_like_in_the_light`
/// a barrel held at it filled a quarter of the frame's width and ran off its
/// bottom edge, and the jug's handle did the same: the model is held at the
/// middle of the grip, so what grows is the part below it. At this a barrel
/// sits whole in the corner, about the size the cube of planks was.
const MODEL_SPAN: f32 = 0.28;


/// Where the arm is turned about when it swings: down and behind, about
/// where a shoulder would be if the model had one.
///
/// Not the middle of the arm. A hand that rotates about its own centre
/// wobbles like a compass needle; one that rotates about a joint below
/// the frame swings, and the difference is the entire animation.
///
/// How far below matters more than it looks. The item is held about two
/// thirds of a unit from this point, so every radian of swing moves it
/// two thirds of a unit -- put the joint much further away and a
/// perfectly reasonable-sounding angle throws the whole hand off the
/// bottom of the screen.
const SHOULDER: Vec3 = Vec3::new(0.50, -0.62, -0.30);

/// How long the old corner view model's blow took, from rest back to rest:
/// what a frozen photograph of a blow with no blow under way is a phase of
/// (`Hand::freeze`), and what the corner hand's own arc is timed against.
pub(crate) const SWING_SECONDS: f32 = 0.28;
/// Where in a blow the head lands: the end of the wind-up, the server's own
/// share (`combat::WINDUP_SHARE`). Everything before it is the arm drawn
/// back and brought down; everything after, the recovery.
pub(crate) const IMPACT: f32 = primitive_shared::combat::WINDUP_SHARE;

/// How much longer a blow at a block takes with the heaviest head in the
/// game than the tool's own swing (`dig_seconds`): a third again, so an iron
/// pick works at 0.78 s a blow where a fist works at 0.6.
///
/// **Why the blow's length carries the weight and not its amplitude
/// alone.** A tool that swung at exactly the speed of a fist and merely
/// travelled further did not read as heavy -- it read as a bigger fist.
/// What an arm actually does with a mass on the end of a haft is take
/// longer to get it up there and longer to stop it, and *time* is the
/// only channel the eye reads mass through.
///
/// **A third and not double.** This is the rhythm of work: a player at a
/// rock face hears and sees a blow three or four times a second, and
/// halving that turns mining from a rhythm into a wait. The difference
/// has to be felt between two tools held one after the other, not
/// suffered for the length of a shift.
const HEFT_SLOWS: f32 = 0.30;
/// ...and how much further the arm travels at full heft: a sixth again.
///
/// Small on purpose. The item is held two thirds of a unit from the
/// shoulder, so every extra radian is two thirds of a unit of screen
/// travel; the arc is the seasoning on the timing, not the dish.
const HEFT_ARC: f32 = 0.16;
/// How far the arm drops at the moment of impact, in radians (about 31
/// degrees). See [`SHOULDER`] for why this is not the 50-odd degrees a
/// swing sounds like it should be.
const SWING_PITCH: f32 = 0.30;
/// ...and how far it rolls, and how far it is thrown forward, which are
/// the two things that keep the blow from looking like a hinge.
const SWING_ROLL: f32 = 0.14;
const SWING_REACH: f32 = 0.07;

/// How far a spear is driven forward along its own shaft, in view-space
/// units, at the furthest point of a thrust.
///
/// **A thrust, not a swing.** A pick is swung: the arm turns about a
/// joint and the head comes down in an arc, which is what
/// [`SWING_PITCH`] and [`SWING_ROLL`] describe. Nobody chops with a
/// spear -- the blow is the point going *out* along the shaft and
/// coming back -- and running the arc on a shaft pointed down the line
/// of sight is a spear waving at the sky.
///
/// A fifth of a unit against a butt held half a unit from the eye: the
/// near end goes a third further away and shrinks by a quarter, which
/// in perspective is the whole of the effect -- the shaft foreshortens
/// and the point slides up towards the crosshair.
///
/// **It is bounded, and not by taste.** A thrust moves the near end
/// through a fraction of its own depth, and all of that is screen
/// travel towards the shaft's vanishing point -- so past a certain
/// reach the cut end of the haft climbs into the frame, and a stump of
/// wood hanging over the landscape reads as the spear being thrown
/// away rather than driven forward. That was photographed at a quarter
/// of a unit. This is what the pose above leaves room for; see
/// `the_cut_end_of_the_haft_never_comes_into_the_frame`, which is the
/// test that fails when either number is opened up.
const LUNGE_REACH: f32 = 0.20;
/// How far the point is pulled *back* first, as a share of the reach.
///
/// The load. A thrust with no draw behind it starts at full speed from
/// nowhere and reads as the spear teleporting forward; a short pull
/// back is what says the blow was intended. Kept small because the butt
/// is already near the eye and drawing it much further is a shaft
/// through the player's own face.
const LUNGE_DRAW: f32 = 0.30;
/// Where in the blow the draw is finished, and where the point is
/// furthest out.
///
/// The strike is the stretch between them, and it is the shortest of
/// the three: a fifth of the blow to load, a quarter to drive, and more
/// than half to come back. That ordering is the difference between a
/// jab and a stir, and it is the same shape [`swing_curve`] uses for
/// the same reason -- what an eye reads as force is the *recovery*
/// being slower than the strike.
///
/// `pub(crate)` because another player's thrust is drawn to the same timing
/// (`player_model::thrust_angle`): the point is out at the same fraction of
/// the second on the screen of the player holding the spear and on the screen
/// of the one it is pointed at.
pub(crate) const LUNGE_COCK: f32 = 0.18;
pub(crate) const LUNGE_HIT: f32 = 0.42;

/// Sway and rise of the walking bob, in view-space units.
const BOB_SWAY: f32 = 0.022;
const BOB_RISE: f32 = 0.016;
/// Radians of stride phase per block travelled -- the same figure the
/// camera's own bob uses, so the hand and the head are in step. See
/// `shake::RUN_PHASE_PER_BLOCK`; duplicated rather than shared because
/// the two effects are free to diverge and a shared constant would
/// quietly forbid it.
const BOB_PHASE_PER_BLOCK: f32 = 0.90;
/// How fast the bob winds up when the player starts moving and down
/// when they stop. Instant would snap the arm.
const BOB_BLEND_PER_SEC: f32 = 6.0;

/// How long a blow struck with this in hand lasts on screen, in seconds.
///
/// **A spear's thrust is the spear's cooldown, to the frame**, and that is
/// the whole of the player's request that a thrust take a second: the
/// point is drawn, driven and brought home in exactly the time the server
/// will not take another (`combat::swing_seconds`), so the spear coming to
/// rest *is* the spear being ready. At the shared [`SWING_SECONDS`] it was
/// a third of a second of movement and then a still spear the button did
/// nothing with.
///
/// **And now everything else is its rate too.** It kept a quick blow of
/// its own, 0.28 s whatever was held, on the argument that a second-long
/// flick reads as underwater -- and a flick is what the owner sent back: "удар
/// -- это замах и удар, а не «елозит рукой у живота»". A blow is drawn back
/// for as long as the thing weighs (`combat::windup_seconds`, the server's
/// own number, so the head comes down when the server takes the blow),
/// brought down fast, and let come home: a stick in seven tenths of a
/// second, a log in a second and a half. The blows of digging are the same
/// blow (`dig_seconds`), timed to the work (`Hand::set_dig_pace`).
pub fn blow_seconds(held: Option<BlockId>) -> f32 {
    primitive_shared::combat::swing_seconds(held)
}

/// How heavy what is in the hand feels, 0 for a fist and 1 for the
/// heaviest head in the game.
///
/// **Not a mass in kilograms, and deliberately not one.** Nothing in
/// this game weighs anything -- a stack of forty logs is carried up a
/// mountain -- and inventing a mass table to drive an animation would be
/// a second set of numbers about every block, arguable in every row, for
/// a thing the player can only ever feel as *more* or *less*. What
/// actually decides how a tool swings is the head: what it is made of,
/// and how big a head that work needs. Both of those are already in
/// `blocks::definition`, and reading them is what keeps this honest --
/// a new tool gets a weight from its tier and its work without anybody
/// adding a row.
///
/// **The tiers are not in density order, and that is the point.** A
/// ground stone axe head is a fist-sized lump of rock at 2.6 g/cm³; a
/// copper one is a casting a smith paid for in ore and made no bigger
/// than it had to be, at 8.9. The two come out close, with stone a
/// little ahead -- which is exactly the thing a player notices when they
/// finally hang up the stone axe. Flint is the lightest because a flint
/// tool is a knapped flake lashed to a haft and most of what is in the
/// hand is the haft. Bronze and iron are the heavy end: a smith who can
/// cast bronze can afford a head that does the work in one blow.
///
/// A held *block* is not a tool and is not swung, but it is not nothing
/// either: it is carried, and setting it down has a weight to it.
pub fn heft(held: Option<BlockId>) -> f32 {
    use primitive_shared::blocks::{Tier, Work};
    let Some(id) = held else { return 0.0 };
    let def = primitive_shared::blocks::definition(primitive_shared::types::block_kind(id));
    let Some(tier) = def.tool else {
        // Anything else in the hand: a block, an ingot, a handful of
        // berries. A sixth, which is under the lightest tool there is.
        return 0.15;
    };
    let head: f32 = match tier {
        // A tool that brings no tier with it is a fist with a handle,
        // and weighs what a fist does. Named rather than swept into a
        // catch-all, so a rung added to the ladder fails to compile here
        // instead of silently arriving with somebody else's weight.
        Tier::Hand => 0.0,
        Tier::Flint => 0.34,
        Tier::Stone => 0.52,
        Tier::Copper => 0.60,
        Tier::Bronze => 0.74,
        Tier::Iron => 0.85,
    };
    // ...and how much head the work needs. A pick and a hammer are all
    // head; an axe nearly so; a spade moves earth and is mostly a blade
    // of nothing; a knife is an edge and a grip, and a rod is a stick.
    let shape = match def.work {
        Work::Stone => 1.15,
        Work::Wood => 1.0,
        Work::Ground => 0.7,
        Work::Plant | Work::Any => 0.55,
    };
    (head * shape).clamp(0.0, 1.0)
}

/// How long one blow at a *block* would take with this in hand, in
/// seconds: the blow struck at a creature (`blow_seconds`), the same
/// movement, and a heavier head a little slower at it.
///
/// The rhythm the arm works at, and the one a watcher's figure is shown
/// working at (`player_pose::Animator`). The arm's own blows at a block are
/// fitted to the block (`Hand::set_dig_pace`): as many of about this length
/// as land the last one when the block gives.
pub fn dig_seconds(held: Option<BlockId>) -> f32 {
    blow_seconds(held) * (1.0 + HEFT_SLOWS * heft(held))
}

/// How far through its own blow the head lands, 0..1: at the end of the
/// wind-up (`IMPACT`), whatever is held -- the weight is in the blow's
/// length, so a heavy head comes down later in seconds.
pub(crate) fn impact_at(_held: Option<BlockId>) -> f32 {
    IMPACT
}

/// How long after the click a blow with this in hand *lands*, in seconds:
/// for a spear the moment its point is furthest out, [`LUNGE_HIT`] of the
/// thrust, and for everything else the click itself.
///
/// **Held back on the client, because that is where a hit is decided to
/// have happened.** The client says "I struck that" and the server judges
/// reach and rate against its own positions on arrival (see the server's
/// `attack_animal`). So the only way a thrust can land at its peak is for
/// the message to leave at its peak -- and holding it back costs the rate
/// rule nothing, because it measures the gap between messages and every
/// thrust is held back by the same amount. The target is looked for again
/// when the point is out, so a deer that stepped off the line while the
/// spear was drawn is a miss, which is what a thrust is.
///
/// Rejected: the server holding the blow. A timer per player on the
/// authority, landing a hit judged against positions the attacker never
/// saw, and the client would still have to animate the wait. Rejected
/// too: every blow landing at its peak. A pick's impact is 84 ms into its
/// swing, inside a frame of network jitter, and a delay nobody can see is
/// a queue somebody has to maintain.
pub fn impact_seconds(held: Option<BlockId>) -> f32 {
    // The server's own number (`combat::windup_seconds`), which for a spear
    // is this hand's thrust to its peak and for a club the top of the swing
    // coming down: the landing is when the server judges an interruption
    // from, and the two have to be the same moment.
    primitive_shared::combat::windup_seconds(held)
}

/// When the player may strike, and when a strike already started lands.
///
/// **The frame loop's cooldown, moved here and given a second clock.** It
/// was one `last_swing` instant, checked and reset at the moment a blow
/// was sent -- which was also the moment it landed, so one clock was
/// enough. A thrust starts when it is clicked and lands when the point is
/// out ([`impact_seconds`]), and the two have to be kept apart: the rate
/// counts from the start, so a click during a thrust starts nothing and
/// has no queue to wait in, and the message leaves at the landing.
///
/// Measured against `combat::swing_seconds` exactly, as the old check
/// was. The server allows `COOLDOWN_SLACK_SECS` under that for jitter; the
/// client asks for none of it, so an honest player is never the one
/// leaning on the slack.
#[derive(Default)]
pub struct Strikes {
    /// When the last blow was started.
    started: Option<Instant>,
    /// A thrust on its way out: when it lands, and what was in the hand.
    landing: Option<(Instant, Option<BlockId>)>,
    /// How hurt the worse arm is, 0..1, as the server last said: what slows
    /// the rate (`combat::swing_seconds_hurt`). Set by the frame, not
    /// passed to `frame`, so every caller of that keeps its shape.
    arm: f32,
    /// What was in the hand for the blow under way, for `swinging`.
    swung_with: Option<BlockId>,
}

/// What one frame of [`Strikes`] decided.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Beat {
    /// A blow begins: the arm starts moving.
    pub starts: bool,
    /// A blow lands: it is sent at whoever is under the crosshair.
    pub lands: bool,
}

impl Strikes {
    /// Whether a thrust is due to land by `now`, so the caller looks
    /// under the crosshair even with the button let go.
    pub fn due(&self, now: Instant) -> bool {
        self.landing.is_some_and(|(at, _)| now >= at)
    }

    /// How hurt the worse arm is (`injury::Injuries::arm_hurt`).
    pub fn set_arm(&mut self, arm_hurt: f32) {
        self.arm = if arm_hurt.is_finite() { arm_hurt.clamp(0.0, 1.0) } else { 0.0 };
    }

    /// Whether a blow started less than its own length ago: the arm is
    /// still going, and the shield waits for it (`fight::Fighter::raise`).
    pub fn swinging(&self, now: Instant) -> bool {
        self.started.is_some_and(|at| {
            now.saturating_duration_since(at).as_secs_f32()
                < primitive_shared::combat::swing_seconds_hurt(self.swung_with, self.arm)
        })
    }

    /// **A blow on this body loses the wind-up under way.** The thrust that
    /// was on its way out lands nothing and sends nothing: the server would
    /// refuse it (`fight::Fighter::lands`), and the arm is seen to falter
    /// rather than to finish a blow that was not struck. The rate still
    /// counts from when it began -- a lost blow is a blow's worth of time.
    pub fn interrupt(&mut self) {
        self.landing = None;
    }

    /// Whether a blow with a wind-up began this frame and the server is to
    /// be told (`ClientMessage::WindUp`).
    pub fn winding(&self, beat: Beat, held: Option<BlockId>) -> bool {
        beat.starts && !beat.lands && impact_seconds(held) > 0.0
    }

    /// One frame. `wanted` is whether the button is held with somebody
    /// to hit under the crosshair, and `held` is what is in the hand.
    pub fn frame(&mut self, now: Instant, wanted: bool, held: Option<BlockId>) -> Beat {
        let mut beat = Beat::default();
        if let Some((at, with)) = self.landing {
            if with != held {
                // Put away mid-thrust. What is in the hand now was not
                // being driven at anybody, and landing the spear's blow
                // with a handful of berries would be a hit nobody made.
                self.landing = None;
            } else if now >= at {
                self.landing = None;
                beat.lands = true;
            }
        }
        let ready = self.started.is_none_or(|last| {
            now.saturating_duration_since(last).as_secs_f32()
                >= primitive_shared::combat::swing_seconds_hurt(held, self.arm)
        });
        if wanted && ready && self.landing.is_none() && !beat.lands {
            self.started = Some(now);
            self.swung_with = held;
            beat.starts = true;
            let delay = impact_seconds(held);
            if delay > 0.0 {
                self.landing = Some((now + Duration::from_secs_f32(delay), held));
            } else {
                beat.lands = true;
            }
        }
        beat
    }
}

/// **How long each blow at a block is, for a bite of it that takes `bite`
/// seconds**: as many blows of about the arm's own rhythm (`dig_seconds`)
/// as fit the bite, so that the head comes down on the bite's last moment,
/// and no quicker than `DIG_BLOW_LEAST`.
///
/// **The block gives when a blow lands** (`mining::Mining::update`, which
/// holds a finished bite until the head comes down). With blows of their own
/// length the last one of a bite fell anywhere in the arm's swing, and the
/// bite was held back for up to a whole blow -- a dig a third slower. Fitted,
/// the first bite of a hold is held for its first wind-up, which is what
/// "удар срабатывает в конце замаха" asks, and every one after lands on a
/// blow exactly. Weighed:
///
/// * *The bite sent when its time is up, the arm left to its own rhythm*:
///   what it was -- the block went between blows, in the middle of a
///   wind-up.
/// * *Every blow its natural length, the bite held for the next one*: the
///   same block in more time, for every tool.
/// * **The blows stretched or squeezed to the bite** (chosen): a clod of
///   earth by hand is three blows in its second and a half, a turf's
///   quarter-second mow one quick one.
pub fn dig_blow_seconds(held: Option<BlockId>, bite: Option<f32>) -> f32 {
    let natural = dig_seconds(held);
    match bite.filter(|bite| bite.is_finite() && *bite > 0.0) {
        Some(bite) => (bite / (bite / natural).round().max(1.0)).max(DIG_BLOW_LEAST),
        None => natural,
    }
}

/// The least of the arm's travel a quick blow makes: a quarter-second mow
/// is a flick of the wrist, not a whole blow played four times as fast.
///
/// **A short blow is a short movement.** «Если так стоять и кликать по траве,
/// то копьё или другой инструмент дрожит»: a click at the turf is a mow, a
/// bite of a quarter of a second, and the blow fitted to it
/// (`dig_blow_seconds`) played the arm's *whole* travel in that time -- a
/// spear drawn back a third of its reach and driven out to full length in
/// four frames, and back. Clicked again and again it was a tremble. Measured
/// by playing the click (`grass_tests`): the point went from -0.30 to +0.23
/// of the reach between two frames. Scaled by how much shorter than its own
/// rhythm the blow is, the same mow is a small poke. Rejected: **a longer
/// least blow** -- every mow held back for the head, a meadow cut slower for
/// the sake of a picture.
const QUICK_BLOW_REACH: f32 = 0.3;
/// The quickest a blow at a block is let be, in seconds: a quarter of one,
/// still a blow drawn back and brought down and not a twitch.
const DIG_BLOW_LEAST: f32 = 0.25;

/// One blow under way: how far into it the arm is, and how long it lasts.
///
/// **The length travels with the blow**, because blows are not all one
/// length any more (see [`blow_seconds`]). Read off what is in the hand
/// each frame instead, a player who spun the wheel mid-thrust would see
/// the arm jump to whatever fraction of a pick's blow the spear's elapsed
/// time happened to be.
#[derive(Clone, Copy, Debug)]
struct Blow {
    elapsed: f32,
    length: f32,
    /// Where in this blow the head lands, and how heavy that head is --
    /// taken from what was in the hand when the blow started, for the
    /// same reason `length` is. See [`impact_at`] and [`heft`].
    impact: f32,
    heft: f32,
    /// How much of the arm's whole travel this blow makes, 0..1: all of it
    /// for a blow of its own length, less for one squeezed short to a quick
    /// bite (`Blow::digging`). See [`Hand::swing`].
    reach: f32,
    /// What the blow is going to meet, as far as the crosshair said up to
    /// the head's arrival: what was under it then, by the work it takes
    /// (`Hand::aim`), or nothing for a blow into the air. Past the
    /// arrival it is what the blow met, and decides whether it rebounds or
    /// carries through (`own_body`).
    target: Option<primitive_shared::blocks::Work>,
}

impl Blow {
    /// The blow that what is in the hand makes, from rest.
    fn of(held: Option<BlockId>) -> Blow {
        Blow {
            elapsed: 0.0,
            length: blow_seconds(held),
            impact: impact_at(held),
            heft: heft(held),
            reach: 1.0,
            target: None,
        }
    }

    /// The same, at the *digging* rhythm, fitted to a bite of the block
    /// that takes `bite` seconds (`dig_blow_seconds`): a spear held against
    /// a rock face chops at a pick's pace rather than jabbing once a second.
    /// See `Hand::update`.
    fn digging(held: Option<BlockId>, bite: Option<f32>) -> Blow {
        let length = dig_blow_seconds(held, bite);
        Blow { length, reach: (length / dig_seconds(held)).clamp(QUICK_BLOW_REACH, 1.0), ..Blow::of(held) }
    }

    /// 0 at the start of the blow and 1 at its end.
    fn phase(self) -> f32 {
        self.elapsed / self.length
    }
}

/// The animation state of the view model. Geometry is built from it and
/// nothing else.
#[derive(Default)]
pub struct Hand {
    knife_jab_next: bool,
    knife_jab: bool,
    till_elapsed: Option<f32>,
    pub(crate) cut_phase: Option<f32>,
    /// The current blow, or `None` at rest.
    swing: Option<Blow>,
    /// Advances with distance travelled, so the bob keeps step with the
    /// stride rather than with the frame rate.
    bob_phase: f32,
    /// 0..1, how much of the bob is currently applied.
    bob_blend: f32,
    /// A block set down, a mouthful or a drink under way, and how many
    /// seconds into it. See [`Hand::gesture`].
    act: Option<(Action, f32)>,
    /// The rod: how far it is drawn back, and the throw under way. See
    /// [`Hand::wind_rod`].
    rod: Rod,
    /// What the line is telling the hand: the float's phase and the fish on
    /// it, and the strike under way. See [`Hand::feel_line`].
    line: Line,
    /// A spear drawn back for a throw (eased 0..1), and the throw under way:
    /// seconds into it. See [`Hand::wind_throw`].
    spear_wound: f32,
    hurl: Option<(f32, f32)>,
    /// The heft of a blow whose head arrived this frame, waiting to be
    /// taken -- see [`Hand::take_landed`].
    landed: Option<f32>,
    /// Whether a blow's head arrived in the last `update`: when a bite of a
    /// block gives and the knock is heard (`Hand::struck_now`).
    struck_now: bool,
    /// How long a bite of the block being dug takes, seconds, if one is:
    /// what the blows at it are fitted to (`Hand::set_dig_pace`).
    dig_pace: Option<f32>,
    /// The pestle worked at a mortar: the bowl's cell and the seconds since
    /// the last stroke went to the server. See [`Hand::pound`].
    pounding: Option<((i32, i32, i32), f32)>,
    /// The bow: how far the string is drawn (eased), and the snap of a shot
    /// under way. See [`Hand::set_arms`].
    draw: f32,
    loose_for: Option<f32>,
    /// How long the string has been held at a full draw, seconds: what the
    /// bow arm's tremble grows with. See [`Hand::bow_shiver`].
    full_for: f32,
    /// How far the bow is up at the eye, 0..1, eased: up while the string
    /// is drawn, however little. See [`Hand::bow_up`].
    raised: f32,
    /// The shield in the other hand, raised: which one, and how far up
    /// (eased), and a blow on it under way.
    shield: Option<BlockId>,
    guard: f32,
    shield_hit: Option<f32>,
    /// The arrow that goes on the string when the bow is drawn: the one
    /// the server will loose (`arms::arrow_to_loose`). See [`Hand::nock`].
    nocked: Option<BlockId>,
    /// The body's own fist holds what is held, and this draws only what it
    /// does not. See [`Hand::set_body_holds`].
    /// A cell, because it is the frame's to say and the frame holds the
    /// hand by reference while it builds.
    body_holds: std::cell::Cell<bool>,
    /// What the crosshair is on, for a blow (`Hand::aim`).
    aim: Option<primitive_shared::blocks::Work>,
    /// A chop into wood that landed this frame, waiting to be taken
    /// (`Hand::take_chop`).
    chopped: Option<f32>,
    /// **How far up the arms are held**, 0 let down at the sides to 1 up at
    /// work, eased; and how long the hands have had nothing to do
    /// (`Hand::update`).
    ready: f32,
    idle_for: Option<f32>,
}

/// **How long the arms stay up after the work stops**, in seconds, and how
/// fast they come up and go down, a share of the way a second: up in a
/// tenth of a second, down over most of one. "Руки в покое должны быть
/// опущены" -- they were held up at the height of work whatever the player
/// did; a pause between two blows at a trunk is not a rest, half a second
/// of nothing is.
const READY_LINGER: f32 = 0.6;
const READY_RISE: f32 = 14.0;
const READY_FALL: f32 = 3.5;

/// How long a shot's snap forward lasts, in seconds.
const LOOSE_SECONDS: f32 = 0.25;
/// How long a blow on the shield shakes it, in seconds.
const SHIELD_HIT_SECONDS: f32 = 0.3;
/// How fast the bow comes up to the eye and the shield up in front, a
/// second: a raise takes about a fifth of a second.
const ARMS_FOLLOW_PER_SEC: f32 = 12.0;

/// Where a raised shield is held, in view space: in front and to the left,
/// low enough to see over, big enough to be the thing between the eye and
/// the boar. The shield is the item's own picture given thickness
/// (`item_model`), turned square to the eye.
const SHIELD_RAISED: Vec3 = Vec3::new(-0.36, -0.26, -0.74);
/// ...and where it starts from, below the frame.
const SHIELD_LOWERED: Vec3 = Vec3::new(-0.42, -0.95, -0.55);
const SHIELD_SCALE: f32 = 0.46;

/// **A drawn bow, held the way an archer sees their own**: upright at
/// arm's length right of the crosshair, its belly away from the eye and its
/// string towards it, the arrow on the string running from under the eye
/// out past the grip, and the string drawn back towards the eye as far as
/// the draw has gone.
///
/// It was the picture stood upright square to the eye -- a bow seen from
/// the side, as somebody beside the archer sees it -- with the whole of it
/// slid towards the eye as the draw grew. The string was the straight line
/// painted in the picture whatever the draw, no arrow was on it, and the
/// player's report was that the bow had no draw at all. The string is
/// drawn now as its own two lengths from the nocks to the fingers
/// (`item_model::BowParts`), and the arrow that will be loosed is on it.
///
/// `BOW_GRIP` is where the grip is, in view space; the bow is turned about
/// it. **The arrow lies along the line of sight**, parallel to it, so in
/// the picture it runs from the fingers straight at the crosshair -- the
/// way Vintage Story and Minecraft frame a drawn bow. Its plane holds that
/// line, a quarter of a block left of the eye, so the eye sees it at a
/// slant and not square: the stave is a bow seen from behind its string,
/// and the string comes back towards the eye in a V that perspective opens
/// wide, the nearer the wider.
///
/// It was turned a third of a right angle round to face the eye
/// (`BOW_TURN`, 0.6), on the reasoning that a bow in the plane of the shot
/// is a stick. Turned, its plane faced the eye: the string came back
/// sideways across the picture to the right instead of towards the eye,
/// the arrow on it lay across the stave pointing a third of a right angle
/// off the aim, and the owner's word was that the bow was in the wrong
/// place and its string and arrow broken. `BOW_CANT` leans the top out to
/// the right, as a bow is held; `BOW_SCALE` and the grip's depth keep the
/// fingers on the screen at a full draw (they come to a third of a block
/// from the eye) and the whole of it right of the crosshair.
///
/// **Right of the crosshair, in the right hand** ("лук со стрелой должны
/// быть справа"). It stood a quarter of a block left, where a right-handed
/// archer's bow hand is -- and where nothing else the player holds ever is:
/// every tool, the rod, the spear and the torch are on the right, so the
/// bow alone jumped across the screen when it came up, and the arm that now
/// holds what is held (`player_model::append_first_person_arms`) would have
/// had to cross the chest to reach it. The arrow lies on the face of the
/// stave towards the eye, which on this side is the picture's front.
const BOW_GRIP: Vec3 = Vec3::new(0.24, -0.07, -0.85);
const BOW_CANT: f32 = 0.25;
const BOW_SCALE: f32 = 0.6;
/// What the hand is doing, for the body's arms: see [`Hand::body_motion`].
///
/// **The clocks, not a pose.** This used to hand over how far the old view
/// model's item had moved -- its blow, its bob and its gestures as an offset
/// in a space of its own -- and the body's fist was carried by that. It was
/// the corner view model's motion worn by an arm it was never made for: the
/// same nudge for a knife and a pick, a mouthful that slid the fist sideways
/// and never reached the mouth, a bob ten times smaller than the arm. The
/// body's arms take the clocks and decide the movement by what is in the
/// fist (`own_body::OwnBody::build_hands_into`).
#[derive(Debug, Clone, Copy, Default)]
pub struct BodyMotion {
    pub knife_jab: bool,
    pub till: Option<f32>,
    pub cut: Option<f32>,
    /// How far a thrust has driven the point: negative while it is drawn
    /// back, 1 at full reach, nought at rest and for anything swung.
    pub thrust: f32,
    /// A block set down, a mouthful, a drink: which, and how far through it,
    /// 0..1.
    pub act: Option<(Action, f32)>,
    pub bow: Option<BodyBow>,
    /// A shield up: the left arm is the view model's, behind it.
    pub shield: bool,
    /// How far up the arms are held, 0 let down to 1 at work, eased
    /// (`Hand::update`).
    pub ready: f32,
    /// The blow under way, its own clock, for a haft swung by the arm
    /// (`own_body`).
    pub stroke: Option<Stroke>,
    /// A spear drawn back for a throw, 0..1, eased (`Hand::wind_throw`);
    /// through a throw, how far back it was let go from.
    pub wound: f32,
    /// A throw under way, 0..1 through it (`Hand::hurl`): the spear has left
    /// the hand, and the arm whips through after it ([`HURL_RELEASE`]).
    pub hurl: Option<f32>,
}

/// **How long a throw's whip and follow-through are**, in seconds: the arm
/// from behind the shoulder to out in front and back to rest. A third of a
/// second -- the rod's whip (`ROD_WHIP_SECONDS`) is a wrist and this is the
/// whole arm -- and a little over half of `throwing::THROW_SECONDS`, so the
/// arm is home before the next throw may start.
pub const HURL_SECONDS: f32 = 0.4;

const TILL_SECONDS: f32 = 0.64;

/// **Where in the throw the fist passes the shoulder**, going forward at its
/// fastest, a share of [`HURL_SECONDS`]: the whip is eased into it and the
/// follow-through out of it.
///
/// The spear itself is gone from the hand from the first frame of the throw,
/// not from here: its flight starts on the frame the key is let go
/// (`Arms::thrown`, the server's moment too), drawn from where the held
/// spear's point was (`spear_let_go_from`). Held until the fist passed the
/// shoulder, there were two spears on the screen for five frames -- the one
/// in the hand and the one already in the air in front of it.
pub const HURL_RELEASE: f32 = 0.22;

/// How quickly the arm follows the hold of a throw back, a second: slower
/// than the rod's wrist (`ROD_FOLLOW_PER_SEC`, fourteen), because it is the
/// whole arm going back, and quick enough that a whole hold (a second,
/// `throwing::FULL_CHARGE_SECONDS`) is a whole wind-up.
const THROW_FOLLOW_PER_SEC: f32 = 8.0;

/// **A blow, as its own clock**: how far through it, 0..1; where in it the
/// head arrives; how heavy the head is, 0..1; and what it is meeting, or
/// met (`Hand::aim`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stroke {
    pub phase: f32,
    pub impact: f32,
    pub heft: f32,
    pub target: Option<primitive_shared::blocks::Work>,
}

/// A bow at the eye, for the body's arms.
#[derive(Debug, Clone, Copy, Default)]
pub struct BodyBow {
    /// How far up it has come, 0..1, eased.
    pub raised: f32,
    /// How far the string is drawn, 0..1.
    pub draw: f32,
    /// The arrow on the string, if one is.
    pub arrow: Option<BlockId>,
    /// The bow fist's tremble at a long full draw, in view space
    /// ([`Hand::bow_shiver`]).
    pub shiver: Vec3,
    /// The stave's jump out of a shot, 1 at the loose to 0 ([`Hand::bow_kick`]).
    pub kick: f32,
}

/// What the body's own fist holds rather than the view model. Not the
/// fishing rod: its line and float hang from the view model's tip
/// (`Hand::line_pitch`), and a rod in the body's fist would fish from
/// somewhere else.
pub fn body_can_hold(block: BlockId) -> bool {
    primitive_shared::types::block_kind(block) != primitive_shared::types::BLOCK_FISHING_ROD
}
/// How far a full draw takes the string back from rest, in the picture's
/// own units: about half its length, an archer's draw on a bow of this size.
pub(crate) const BOW_PULL: f32 = 0.5;
/// How far a shot kicks the bow forward, in view units.
const BOW_KICK: f32 = 0.06;
/// How far the bow fist shakes at the longest hold, in view units (blocks):
/// about a degree of the frame at the distance the bow is held. See
/// [`Hand::bow_shiver`].
pub(crate) const BOW_SHIVER: f32 = 0.007;

/// **A rod drawn back while the cast is wound up, and whipped forward when
/// it is let go.** The throw used to be a bar under the crosshair and nothing
/// else: the float appeared on the water and the rod in the hand never moved,
/// so a twelve-block cast and a two-block one looked the same from behind the
/// eyes.
///
/// **Driven by the wind-up itself** (`fishing::Hold::charge`), so how far
/// back the rod is *is* how far the float will go -- the gauge and the arm
/// are one number, and a player can learn the throw off either.
///
/// **A turn of the whole grip about the shoulder, not a bend in the rod.**
/// The rod is a picture given thickness (`item_model`); curving it would be a
/// second model of it that the carried, dropped and held copies would all
/// have to agree with. A rod tipped back over the shoulder and snapped
/// forward past level reads as a cast at the size it is drawn; the rest is
/// the float landing where the arm pointed.
#[derive(Clone, Copy, Debug, Default)]
struct Rod {
    /// How far back it is, 0 at rest and 1 at a full wind-up. Eased toward
    /// the wind-up rather than set to it, so letting go of a screen that
    /// cancelled the throw does not snap the rod home.
    wound: f32,
    /// A throw under way: how far back it started from, and how many
    /// seconds into it.
    whip: Option<(f32, f32)>,
}

/// **What the line does to the rod in the hand, once it is in the water.**
///
/// The throw was the only thing the rod ever did: from the moment the float
/// landed the rod sat in the corner of the screen like a stick in a stand,
/// through the bite, the strike and the fight -- all of which were drawn on
/// the float a dozen blocks away and on a gauge under the crosshair. A rod
/// is what a fisher *feels* a bite through, and the hand is the one place on
/// the screen a player's eye always passes. So:
///
/// * **a tremble** of the tip while the float is nosed -- small and quick,
///   so it reads as "something" and not as "now";
/// * **the tip nodding down** on the dip, and further on the take, towards
///   the water;
/// * **a jerk up** when the player strikes, whatever the server says -- the
///   hand struck, and the arm moving is the hand's own news;
/// * **the rod raised and bowed** while a fish is on: held up to play it,
///   the tip hauled down by the strain, shaking with it, and pulled aside
///   when the fish runs -- which is the run made visible a moment before the
///   gauge climbs (`ServerMessage::Line::run`).
///
/// **Still a turn of the whole grip, never a bend** -- the argument on
/// [`Rod`] holds: a curved rod would be a second model of it. Bowed is the
/// tip pitched down against a raised grip, which at the size a rod is drawn
/// reads as the rod taking the weight.
#[derive(Clone, Copy, Debug, Default)]
struct Line {
    phase: Option<crate::logic::fishing::Phase>,
    /// Seconds in the float's phase, and in the whole cast.
    since: f32,
    age: f32,
    strain: f32,
    run: f32,
    /// A strike under way: seconds into it.
    jerk: Option<f32>,
}

/// How long the strike's jerk is, up and back, in seconds.
pub const ROD_STRIKE_SECONDS: f32 = 0.4;
/// How far the strike lifts the rod, in radians.
const ROD_STRIKE_PITCH: f32 = 0.5;
/// How high a rod is held while a fish is played, before the strain bows
/// it back down, in radians.
const ROD_PLAYING_PITCH: f32 = 0.35;
/// How far a line at the edge of parting hauls the tip down, in radians.
const ROD_BOW_PITCH: f32 = 0.3;

/// How far a full wind-up takes the rod back over the shoulder, in radians.
/// Enough to put the tip out of the top of the frame -- a rod drawn back is a
/// rod you mostly cannot see -- and not so far the grip leaves the corner.
const ROD_WIND_PITCH: f32 = 0.85;
/// How far past rest the throw carries the rod forward, in radians: the tip
/// pointing down the line at the water for a moment.
const ROD_WHIP_PITCH: f32 = 0.45;
/// How long a throw is, in seconds, and which share of it is the snap
/// forward: a third of it out, the rest easing back to rest.
pub const ROD_WHIP_SECONDS: f32 = 0.55;
pub(crate) const ROD_WHIP_OUT: f32 = 0.3;
/// How fast the rod follows the wind-up, a share of the way a second: quick,
/// so it is where the gauge says, and not a snap.
const ROD_FOLLOW_PER_SEC: f32 = 14.0;

/// The rod's turn about the shoulder at `t` of a throw (0..1) that started
/// `from` of a full wind-up back: from there to past level, fast, and then
/// home. Positive is back over the shoulder.
pub(crate) fn rod_whip_angle(from: f32, t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    let back = ROD_WIND_PITCH * from.clamp(0.0, 1.0);
    if t < ROD_WHIP_OUT {
        // Squared: the snap accelerates into its end, the way a blow does.
        let k = t / ROD_WHIP_OUT;
        back + (-ROD_WHIP_PITCH - back) * k * k
    } else {
        let k = (t - ROD_WHIP_OUT) / (1.0 - ROD_WHIP_OUT);
        -ROD_WHIP_PITCH * (1.0 - k * k * (3.0 - 2.0 * k))
    }
}

use primitive_shared::protocol::Action;

/// How far the hand goes for each one-off, in view units: forward and down
/// to set a block, in towards the middle and up to the mouth for food, and
/// a little higher for a drink.
const PLACE_REACH: Vec3 = Vec3::new(-0.04, -0.10, -0.12);
const EAT_TO_MOUTH: Vec3 = Vec3::new(-0.34, 0.20, 0.22);
const DRINK_TO_MOUTH: Vec3 = Vec3::new(-0.34, 0.27, 0.20);
/// How far the hand bobs while chewing, in view units.
const CHEW_BOB: f32 = 0.018;

impl Hand {
    pub fn new() -> Self {
        Self::default()
    }

    /// Starts a blow with `held` in the hand, if one is not already under
    /// way.
    ///
    /// Deliberately *not* a restart. Clicking twice inside a third of a
    /// second is one flurry, and resnapping the arm back to rest in the
    /// middle of it looks like a dropped frame rather than like haste.
    /// Whether a blow is struck at all is [`Strikes`]'s question, and the
    /// frame loop calls this only when it says one starts -- so a click in
    /// the middle of a thrust has nowhere to go and queues nothing.
    /// **The arm on a pestle**, one frame of it: the use button held at the
    /// bowl at `at` (`None` when it is not, or the hand is not empty).
    /// Answers whether a stroke is due now -- the first at once, then one
    /// every `mortar::STROKE_SECONDS` for as long as the button stays down
    /// at the same bowl.
    ///
    /// The rhythm is the arm's and not the server's, and the server counts a
    /// stroke only if it came no sooner than its floor
    /// (`mortar::STROKE_FLOOR_SECONDS`); this keeps to the slower rhythm, so
    /// every stroke it sends is one the server counts.
    pub fn pound(&mut self, at: Option<(i32, i32, i32)>, dt: f32) -> bool {
        let Some(at) = at else {
            self.pounding = None;
            return false;
        };
        match &mut self.pounding {
            Some((cell, since)) if *cell == at => {
                *since += dt;
                if *since >= primitive_shared::mortar::STROKE_SECONDS {
                    *since = 0.0;
                    true
                } else {
                    false
                }
            }
            _ => {
                self.pounding = Some((at, 0.0));
                true
            }
        }
    }

    pub fn strike(&mut self, held: Option<BlockId>) {
        if self.swing.is_none() {
            self.knife_jab = held.is_some_and(primitive_shared::types::is_knife) && self.knife_jab_next;
            if held.is_some_and(primitive_shared::types::is_knife) {
                self.knife_jab_next = !self.knife_jab_next;
            }
            self.swing = Some(Blow::of(held));
        }
    }

    pub(crate) fn till(&mut self) {
        self.till_elapsed = Some(0.0);
    }

    /// The bow and the shield, once a frame: how far the string is drawn
    /// (`None` at rest) and which shield is held up, if one is. Eased here,
    /// so the arms come up rather than appear.
    pub fn set_arms(&mut self, draw: Option<f32>, shield: Option<BlockId>, dt: f32) {
        // A new draw takes ownership immediately. The previous release
        // otherwise suppresses the string and arrow for up to LOOSE_SECONDS.
        if draw.is_some() {
            self.loose_for = None;
        }
        let k = 1.0 - (-ARMS_FOLLOW_PER_SEC * dt.clamp(0.0, 0.1)).exp();
        let wanted_draw = draw.unwrap_or(0.0).clamp(0.0, 1.0);
        // The string back with the draw itself, and the stave up to the eye
        // on its own ease: the stave coming up is the ease, the pull is the
        // number.
        self.draw += (wanted_draw - self.draw) * if draw.is_some() { 1.0 } else { k };
        self.full_for = if draw.is_some_and(|d| d >= 0.999) { self.full_for + dt } else { 0.0 };
        let wanted_up = if draw.is_some() { 1.0 } else { 0.0 };
        self.raised += (wanted_up - self.raised) * k;
        // An ease never quite arrives: a bow let down is carried again, not
        // held a thousandth of the way up for the rest of the session.
        if draw.is_none() && self.raised < 1e-3 {
            self.raised = 0.0;
        }
        if shield.is_some() {
            self.shield = shield;
        }
        let wanted_guard = if shield.is_some() { 1.0 } else { 0.0 };
        self.guard += (wanted_guard - self.guard) * k;
        // The same left hand must be available on the first frame of a draw.
        // A fading guard used to hide the bow until the easing finished.
        if shield.is_none() && draw.is_some() {
            self.guard = 0.0;
        }
        if self.guard < 0.01 && shield.is_none() {
            self.shield = None;
        }
        if let Some(t) = self.loose_for.as_mut() {
            *t += dt;
        }
        self.loose_for = self.loose_for.filter(|t| *t < LOOSE_SECONDS);
        if let Some(t) = self.shield_hit.as_mut() {
            *t += dt;
        }
        self.shield_hit = self.shield_hit.filter(|t| *t < SHIELD_HIT_SECONDS);
    }

    /// The arrow on the string while the bow is drawn, once a frame:
    /// whichever arrow the next shot would take, `None` with none in the
    /// pack.
    pub fn nock(&mut self, arrow: Option<BlockId>) {
        self.nocked = arrow;
    }

    /// The string let go: the bow snaps forward in the hand.
    pub fn loose(&mut self) {
        self.loose_for = Some(0.0);
        self.draw = 0.0;
        self.full_for = 0.0;
    }

    /// **How hard the bow is jumping forward out of a shot**, 1 the moment
    /// the string goes to 0 a quarter of a second later, falling off
    /// quickly: the stave springs forward in the fist and comes back.
    ///
    /// The bow did not move when it was loosed: the string snapped straight
    /// and the arrow left, and the stave stood where it stood as if the
    /// string had been pulled on a picture of a bow. A bow is a spring, and
    /// what a hand feels when it lets go is the spring arriving -- "лук
    /// ощущается как пластик" was, in part, a spring that never arrived.
    pub fn bow_kick(&self) -> f32 {
        self.loose_for.map_or(0.0, |t| (1.0 - t / LOOSE_SECONDS).clamp(0.0, 1.0).powi(2))
    }

    /// **The bow arm trembling under a full draw held too long**, as an
    /// offset of the fist in view space (blocks): nothing for the first
    /// second at full draw, then a fine shake that grows to `BOW_SHIVER` at
    /// `arms::LONGEST_HOLD`.
    ///
    /// Not the aim's sway (`logic::arms::Arms::sway`), which turns the view
    /// slowly and only from `arms::STEADY_FOR`: that is where the arrow
    /// goes, and it is a decision to wait for it to come round. This is the
    /// muscle -- quick, small, and starting a second *before* the aim
    /// wanders, so a player feels the arm tiring and can choose to let go
    /// while the point is still still. A draw that held as steady at six
    /// seconds as at one was a bow with no weight in it.
    ///
    /// Two rates near the eight to twelve a second a tired arm shakes at,
    /// that do not line up, so it is a tremble and not a buzz; driven by
    /// the time held, so a picture of it is the same picture every run.
    pub fn bow_shiver(&self) -> Vec3 {
        let from = primitive_shared::arms::STEADY_FOR * 0.5;
        let k = ((self.full_for - from) / (primitive_shared::arms::LONGEST_HOLD - from)).clamp(0.0, 1.0);
        if k <= 0.0 {
            return Vec3::ZERO;
        }
        let t = self.full_for * std::f32::consts::TAU;
        let a = BOW_SHIVER * k.sqrt();
        Vec3::new(a * (t * 9.1).sin(), a * 0.8 * (t * 11.7).sin(), 0.0)
    }

    /// A blow taken on the shield: it shakes.
    pub fn shield_struck(&mut self) {
        self.shield_hit = Some(0.0);
    }

    /// How far the bow is up at the eye, 0..1: drawn, or still coming down
    /// from a shot.
    ///
    /// **Its own ease, not the draw.** It was the draw: a bow a quarter
    /// drawn was a sixth of the way up from the hip, and the string came
    /// back while the stave was still on its way to the eye -- the two moves
    /// an archer makes one after the other, made as one. Raised in a fifth
    /// of a second now, and the draw is the string's alone.
    fn bow_up(&self) -> f32 {
        let after = self.loose_for.map_or(0.0, |t| 1.0 - t / LOOSE_SECONDS);
        self.raised.max(after).clamp(0.0, 1.0)
    }

    /// Acts out a one-off the server has confirmed: a block set down, a
    /// mouthful, a drink. A blow is not one of them -- that is `strike`,
    /// started on the click because it has to land where the crosshair is.
    ///
    /// **The hand did nothing at all for these.** A player ate, and the
    /// only sign was the bar filling; everybody *watching* them saw the
    /// food go to the mouth (`player_model::Arm::Eat`), and the player did
    /// not. Timed by the same seconds the watchers' figure is
    /// (`player_model::EAT_SECONDS` and the rest), so the two screens agree
    /// about how long a mouthful takes. A new one restarts the gesture: the
    /// second mouthful of a hurried meal is a second lift, not nothing.
    pub fn gesture(&mut self, action: Action) {
        if matches!(action, Action::Place | Action::Eat | Action::Drink) {
            self.act = Some((action, 0.0));
        }
    }

    /// Where the wind-up of a cast has got to, once a frame: `Some` with the
    /// charge (0..1) while the button is held with a rod in hand, `None` at
    /// any other time.
    pub fn wind_rod(&mut self, charge: Option<f32>, dt: f32) {
        let wanted = charge.unwrap_or(0.0).clamp(0.0, 1.0);
        let k = 1.0 - (-ROD_FOLLOW_PER_SEC * dt.clamp(0.0, 0.1)).exp();
        self.rod.wound += (wanted - self.rod.wound) * k;
    }

    /// **A spear drawn back while the throw is held** (`Arms::throw_charge`),
    /// eased as the rod's wind-up is: the arm goes back and up and the spear
    /// comes level along the look, point forward, over the hold of a whole
    /// throw. `None` lets it come home.
    ///
    /// It used to be nothing: the drop key held for a second with a spear in
    /// the hand left the spear carried as it was, and the release drew the
    /// melee thrust -- a spear driven out a step, and another flying thirty
    /// blocks away from the same hand.
    pub fn wind_throw(&mut self, charge: Option<f32>, dt: f32) {
        let wanted = charge.unwrap_or(0.0).clamp(0.0, 1.0);
        let k = 1.0 - (-THROW_FOLLOW_PER_SEC * dt.clamp(0.0, 0.1)).exp();
        self.spear_wound += (wanted - self.spear_wound) * k;
    }

    /// **The spear let go**: out of the hand at once, and the arm whips
    /// forward from wherever it was drawn back to and follows through
    /// (`BodyMotion::hurl`, `HURL_RELEASE`).
    pub fn hurl(&mut self) {
        self.hurl = Some((smooth(self.spear_wound), 0.0));
        self.spear_wound = 0.0;
    }

    /// The line has been let go: the rod whips forward from wherever it was
    /// drawn back to.
    pub fn cast_rod(&mut self) {
        self.rod.whip = Some((self.rod.wound, 0.0));
        self.rod.wound = 0.0;
    }

    /// **What the line is doing, once a frame**: the float as the server
    /// last described it, or `None` with no line in the water. See [`Line`].
    pub fn feel_line(&mut self, float: Option<&crate::logic::fishing::Float>) {
        match float {
            Some(float) => {
                self.line.phase = Some(float.phase);
                self.line.since = float.since;
                self.line.age = float.age;
                self.line.strain = float.strain;
                self.line.run = float.run;
            }
            None => self.line.phase = None,
        }
    }

    /// The hand struck: the rod jerks up. See [`Line`].
    pub fn strike_rod(&mut self) {
        self.line.jerk = Some(0.0);
    }

    /// How far the line turns the rod this frame, in radians about the
    /// shoulder -- up positive -- on top of [`Hand::rod_pitch`]. See [`Line`].
    pub fn line_pitch(&self) -> f32 {
        use crate::logic::fishing::Phase;
        let line = &self.line;
        let held = match line.phase {
            // Two waves that do not divide, as the float's own tremble:
            // a shiver, not a beat.
            Some(Phase::Nibbling) => {
                0.012 * ((line.since * 29.0).sin() * 0.6 + (line.since * 43.0 + 0.7).sin() * 0.4)
            }
            Some(Phase::Dipping) => -0.06 * (line.since * 6.0).min(1.0),
            Some(Phase::Taking) => -0.06 - 0.08 * (line.since * 3.0).min(1.0) + 0.01 * (line.since * 21.0).sin(),
            Some(Phase::Fighting) => {
                ROD_PLAYING_PITCH - ROD_BOW_PITCH * line.strain
                    + 0.035 * line.strain * (line.age * 17.0).sin()
                    + 0.03 * line.run * (line.age * 7.0).sin()
            }
            _ => 0.0,
        };
        let jerk = line.jerk.map_or(0.0, |t| {
            let k = (t / ROD_STRIKE_SECONDS).clamp(0.0, 1.0);
            // Snapped up in the first fifth, eased home over the rest.
            if k < 0.2 {
                ROD_STRIKE_PITCH * (k / 0.2)
            } else {
                let back = (k - 0.2) / 0.8;
                ROD_STRIKE_PITCH * (1.0 - back * back * (3.0 - 2.0 * back))
            }
        });
        held + jerk
    }

    /// How far a running fish pulls the rod aside, in radians about the
    /// line of sight. Nought with no fish on.
    pub fn line_sway(&self) -> f32 {
        match self.line.phase {
            Some(crate::logic::fishing::Phase::Fighting) => {
                0.12 * self.line.run * (self.line.age * 0.9).sin().signum()
            }
            _ => 0.0,
        }
    }

    /// How far the rod is turned back over the shoulder this frame, in
    /// radians; negative while a throw carries it past level.
    pub fn rod_pitch(&self) -> f32 {
        match self.rod.whip {
            Some((from, elapsed)) => rod_whip_angle(from, elapsed / ROD_WHIP_SECONDS),
            None => ROD_WIND_PITCH * self.rod.wound,
        }
    }

    /// Holds the blow at one phase of itself, for a photograph.
    ///
    /// **A blow is a third of a second long and starts when the player
    /// clicks**, so a screenshot taken at a chosen second can only ever
    /// catch a hand at rest -- and every pose *inside* a blow, which is
    /// where an animation is right or wrong, was reachable only with a
    /// finger on a mouse button. The animation is a pure function of
    /// elapsed time, so setting the time is the whole of what a tool
    /// needs. See `PRIMITIVE_SWING` in `lib.rs`.
    ///
    /// `phase` is 0 at rest and 1 at the end of the blow. It changes
    /// the arm and nothing else: no block comes apart, nothing is sent
    /// to the server.
    pub fn freeze(&mut self, phase: f32) {
        // At the length of the blow under way, if there is one, so a
        // photograph of a thrust is a phase of the spear's second; at
        // rest, the quick blow's. The pose reads only the fraction, so
        // either is the same picture.
        let held = self.swing.unwrap_or(Blow { elapsed: 0.0, length: SWING_SECONDS, impact: IMPACT, heft: 0.0, reach: 1.0, target: self.aim });
        self.swing = Some(Blow { elapsed: phase.clamp(0.0, 1.0) * held.length, ..held });
        // A photograph of a blow is of an arm already up for it.
        self.ready = 1.0;
    }

    /// **What is under the crosshair for a blow**, once a frame, by the
    /// work it takes -- `Work::Wood` for a trunk, `Work::Stone` for a rock
    /// face, `Work::Any` for a creature or anything soft -- or nothing:
    /// the blow under way meets it if it is still there when the head
    /// arrives (`Blow::target`), and the body's arm swings it accordingly.
    pub fn aim(&mut self, target: Option<primitive_shared::blocks::Work>) {
        self.aim = target;
    }

    /// **How long a bite of the block under the crosshair takes**, seconds,
    /// or nothing when no block is being dug: the blows at it are fitted to
    /// it (`dig_blow_seconds`). Once a frame, before `update`.
    pub fn set_dig_pace(&mut self, bite: Option<f32>) {
        self.dig_pace = bite;
    }

    /// **Whether a blow's head came down in the last `update`**: when a
    /// bite of the block gives (`mining::Mining::update`) and when the knock
    /// is heard (`audio::soundscape`). Read, not taken: both ask it.
    pub fn struck_now(&self) -> bool {
        self.struck_now
    }

    /// **A chop that bit into wood**, taken once a blow: how hard, by the
    /// heft of the head -- the one blow the view is moved by
    /// (`Shake::on_chop`), for the reason given there.
    pub fn take_chop(&mut self) -> Option<f32> {
        self.chopped.take()
    }

    /// Advances the animation by one frame.
    ///
    /// `digging` is whether the player is currently making progress on a
    /// block: while they are, the arm swings again the moment it comes
    /// back to rest, which is what turns a click into a rhythm. `speed`
    /// is horizontal speed in blocks per second and `grounded` whether
    /// the player is actually on the floor -- the bob is a footfall, and
    /// there are none in mid-air. `held` is what is in the hand *now*,
    /// which is what the next blow of a rhythm weighs -- swapping a fist
    /// for an iron pick mid-dig slows the arm from the next blow on
    /// rather than from the next click.
    pub fn update(&mut self, dt: f32, digging: bool, speed: f32, grounded: bool, held: Option<BlockId>) {
        // A stall must not throw the arm through a whole blow in one
        // step; the same clamp physics and the camera shake use.
        let dt = dt.clamp(0.0, 0.1);
        self.struck_now = false;
        self.till_elapsed = self.till_elapsed.map(|t| t + dt)
            .filter(|&t| t < TILL_SECONDS && held.is_some_and(primitive_shared::types::is_hoe));
        if digging { self.knife_jab = false; }

        match self.swing {
            Some(blow) => {
                let elapsed = blow.elapsed + dt;
                // **The head arrives once per blow, and this is where
                // that is noticed.** Nothing else in the client knows
                // when a swing is *down* -- the click is up to a third
                // of a second earlier, and for a heavy tool further
                // still. See [`Hand::take_landed`] for who asks.
                if blow.elapsed < blow.impact * blow.length
                    && elapsed >= blow.impact * blow.length
                {
                    self.landed = Some(blow.heft);
                    self.struck_now = true;
                    let axe = held.is_some_and(|block| {
                        primitive_shared::blocks::definition(primitive_shared::types::block_kind(block)).work
                            == primitive_shared::blocks::Work::Wood
                    });
                    if axe && self.aim == Some(primitive_shared::blocks::Work::Wood) {
                        self.chopped = Some(0.5 + 0.5 * blow.heft);
                    }
                }
                // Until the head arrives, the blow is aimed at whatever the
                // crosshair is on; after, it met what it met.
                let target = if elapsed < blow.impact * blow.length { self.aim } else { blow.target };
                self.swing = if elapsed < blow.length {
                    Some(Blow { elapsed, target, ..blow })
                } else if digging {
                    // Carry the overshoot into the next blow rather than
                    // starting it from zero, or the rhythm slows to
                    // whatever the frame rate happens to be.
                    //
                    // **At the digging rhythm, whatever the last blow
                    // was.** The next one is a swing at a block, and a
                    // block comes apart at the pace its cracks spread and
                    // the soundscape knocks: a spear held while digging
                    // jabs at a pick's rate, rather than once a second
                    // while the cracks run four times as fast. That pace
                    // is `dig_seconds` and not a constant, because what
                    // is in the hand has a weight -- see [`HEFT_SLOWS`].
                    Some(Blow { elapsed: elapsed - blow.length, ..Blow::digging(held, self.dig_pace) })
                } else {
                    None
                };
            }
            None if digging => self.swing = Some(Blow::digging(held, self.dig_pace)),
            None => {}
        }
        // **The arms come up for work and go down after it** (`ready`):
        // up quickly at a blow, a mouthful, a bow or a shield, and let down
        // slowly once the hands have had nothing to do for a moment.
        let busy = self.swing.is_some() || self.till_elapsed.is_some() || self.cut_phase.is_some() || self.act.is_some() || self.bow_up() > 0.0 || self.guard > 0.01;
        // Never having worked is a long rest, not a moment ago.
        self.idle_for = if busy { Some(0.0) } else { self.idle_for.map(|idle| idle + dt) };
        let up = busy || self.idle_for.is_some_and(|idle| idle < READY_LINGER);
        let rate = if up { READY_RISE } else { READY_FALL };
        self.ready += (f32::from(u8::from(up)) - self.ready) * (1.0 - (-rate * dt).exp());

        self.act = self.act.and_then(|(action, elapsed)| {
            let elapsed = elapsed + dt;
            (elapsed < act_seconds(action)).then_some((action, elapsed))
        });
        self.rod.whip = self.rod.whip.and_then(|(from, elapsed)| {
            let elapsed = elapsed + dt;
            (elapsed < ROD_WHIP_SECONDS).then_some((from, elapsed))
        });
        self.hurl = self.hurl.and_then(|(from, elapsed)| {
            let elapsed = elapsed + dt;
            (elapsed < HURL_SECONDS).then_some((from, elapsed))
        });
        self.line.jerk = self.line.jerk.and_then(|elapsed| {
            let elapsed = elapsed + dt;
            (elapsed < ROD_STRIKE_SECONDS).then_some(elapsed)
        });

        let target = if grounded && speed > 0.1 { 1.0 } else { 0.0 };
        let step = BOB_BLEND_PER_SEC * dt;
        self.bob_blend += (target - self.bob_blend).clamp(-step, step);
        self.bob_blend = self.bob_blend.clamp(0.0, 1.0);
        self.bob_phase =
            (self.bob_phase + speed * dt * BOB_PHASE_PER_BLOCK).rem_euclid(std::f32::consts::TAU);
    }

    /// How far through a blow the arm is, 0 at rest and 1 at the moment
    /// of impact.
    pub fn swing(&self) -> f32 {
        match self.swing {
            Some(blow) => swing_curve(blow.phase(), blow.impact) * blow.reach,
            None => 0.0,
        }
    }

    /// The heft of a blow whose head arrived since this was last asked,
    /// or `None`.
    ///
    /// **Taken rather than read**, so one blow is reported once
    /// however many times a frame loop asks. A blow that landed during
    /// a stall is still reported: the frame was long and the arm went
    /// through the impact inside it.
    ///
    /// **Nothing in the frame reads this at the moment.** It fed the
    /// camera's recoil until the owner asked for that to go (see
    /// `logic::shake`), and it is kept because it is the only answer in
    /// the client to "when is the head actually down" -- which is what
    /// a blow's sound, a spark or a dent would each need. The tests
    /// below are what keep it honest in the meantime.
    #[allow(dead_code)]
    pub fn take_landed(&mut self) -> Option<f32> {
        self.landed.take()
    }

    /// How far the arm travels this frame as a share of a fist's, which
    /// is 1: a heavier head is swung further. See [`HEFT_ARC`].
    fn arc(&self) -> f32 {
        1.0 + HEFT_ARC * self.swing.map_or(0.0, |blow| blow.heft)
    }

    /// The same blow read as a *thrust*: 0 at rest, 1 at full
    /// extension, and briefly negative while the point is drawn back.
    ///
    /// **One clock, two shapes.** The blow is timed in one place --
    /// `update` counts seconds against the blow's own length and nothing
    /// else -- and what differs between a pick and a spear is how that
    /// fraction is turned into a pose.
    ///
    /// **And one duration per weapon, which this comment used to argue
    /// against.** The fear was a second number drifting from the repeat
    /// rate, and it was the wrong fear: the thrust was a third of a second
    /// against a spear the server would not take again for 0.9, so the
    /// spear jabbed and then stood still, which is the drift. The length
    /// is now *read from* the repeat rate (`blow_seconds`), so the two
    /// cannot come apart.
    pub fn lunge(&self) -> f32 {
        match self.swing {
            Some(blow) => lunge_curve(blow.phase()) * blow.reach,
            None => 0.0,
        }
    }

    /// Builds this frame's view model.
    ///
    /// `shown` is the caller's decision and not this module's: the hand
    /// is hidden behind the inventory, a chest, the pause menu and the
    /// death screen, and every one of those is a fact about the
    /// interface rather than about the arm. It is a parameter rather
    /// than a `return` at the call site so that "nothing is built while
    /// a screen is up" is a property this module can be *tested* for.
    ///
    /// `light` is the sky/block light at the player's own head. A hand
    /// lit as though it were always outdoors stays bright in a cave,
    /// which is exactly where the player is looking hardest at their
    /// torch.
    #[allow(clippy::too_many_arguments)]
    pub fn build_into(
        &self,
        shown: bool,
        held: Option<BlockId>,
        layers: &FaceLayers,
        models: Option<&TextureManager>,
        light: (u8, u8),
        // Which picture of fire to draw over the head of a lit torch,
        // or `None` for everything that is not one.
        //
        // Handed in already chosen rather than worked out here, because
        // choosing it needs a clock and this function has none -- and
        // the clock it would need is the one the campfire is already
        // animated by, so the flame in the hand and the flame in the
        // ring are the same flame at the same moment. See the caller.
        flame: Option<u32>,
        vertices: &mut Vec<HandVertex>,
        indices: &mut Vec<u32>,
    ) {
        self.build_into_as(shown, held, layers, models, light, flame, true, vertices, indices);
    }

    /// `build_into`, told whether a block with a model of its own is held as
    /// that model.
    ///
    /// **`false` is how such a block was held before it was**, kept reachable
    /// so one binary can photograph both (`model_light_repro`): what it falls
    /// through to is the sprite and the cube every other held thing still
    /// gets, so it draws the old picture rather than a copy of it.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn build_into_as(
        &self,
        shown: bool,
        held: Option<BlockId>,
        layers: &FaceLayers,
        models: Option<&TextureManager>,
        light: (u8, u8),
        flame: Option<u32>,
        carried_models: bool,
        vertices: &mut Vec<HandVertex>,
        indices: &mut Vec<u32>,
    ) {
        if !shown {
            return;
        }
        // **The shield in the other hand, raised**, before what is in this
        // one -- and whatever this one holds, an empty hand included: a
        // shield held up in front of a fist is still a shield held up.
        self.build_shield(layers, models, light, vertices, indices);
        // **What the body holds is not drawn here as well**: it is in the
        // fist of the body's own right arm (`player_model::append_held_on`).
        if self.body_holds.get() && held.is_some_and(body_can_hold) {
            return;
        }
        // **An empty hand is not drawn at all.**
        //
        // A bare forearm has nothing on it: no texture, no silhouette
        // worth the name, nothing for the eye to read except a wedge of
        // flat colour across the corner of the screen. Held *something*
        // it is a hand holding a thing, and reads as one instantly --
        // the tool does the work and the arm is what the tool is
        // attached to. On its own it is a slab of skin-coloured card,
        // and it was on screen for every minute the player spent not
        // carrying anything, which is most of the early game.
        //
        // So the arm is drawn as part of holding, rather than the thing
        // being drawn as part of the arm.
        let Some(block) = held else {
            return;
        };

        let group = self.pose(block);

        // --- no arm ---
        //
        // **There is no forearm, and that is the fix rather than a
        // shortcut.** Every version of one was a flat-shaded box a foot
        // from the eye, and a box is what it looked like: first a plank
        // of skin colour across a sixth of the frame, then a stump in
        // the corner, then a fist that read as a brown pebble glued to
        // the haft. The arm had nothing to be made of except a solid
        // colour -- and a solid-colour cuboid does not become an arm at
        // any size.
        //
        // **Half of that is no longer true**, and the next person to
        // want an arm here should know it: there is a character model
        // now, and a skin drawn for it, with a sleeve and a hand already
        // on the sheet (`logic::player_model`, `assets/textures/players`
        // -- the same picture other players wear). What is still true is
        // the argument below, which was never about the missing texture.
        //
        // What the view model is for is answering "what am I holding",
        // and the tool answers it by itself. Held low and to the right,
        // swinging on a blow, it reads as being carried whether or not
        // there is a hand drawn round it -- which is how most
        // first-person games with no character art do it.
        //
        // If an arm comes back it should come back as *art*: a sprite of
        // a hand, drawn by the same hand that drew the tools, given
        // thickness by `item_model` like everything else. That is a PNG
        // and a transform, not a bigger box.
        //
        // **It came back as the body's own arm**, with the first-person
        // body on: the figure's sleeves and skin from its shoulders, and the
        // tool in its fist (`own_body::OwnBody::build_hands_into`), moved by
        // this hand's clocks (`Hand::body_motion`). Not a box in this mesh
        // -- this mesh has no skin to wear -- and then this mesh draws only
        // the shield and the rod (`Hand::set_body_holds`).

        // --- what is in it ---
        //
        // **What the block says about its own colour**, which for
        // everything but a garment is nothing. Twelve pieces of armour
        // share four greyscale pictures and are told apart by a tint
        // alone (see `types::garment_tint`), and the hand was passing
        // white: a bronze cuirass was drawn in the pack in bronze and
        // held in the hand in the raw grey of the leather one. Three
        // materials, one picture, and the only thing that distinguished
        // them switched off in the one place the player is looking.
        //
        // Through `hotbar::icon_tint` rather than a second reading of
        // `garment_tint`, so the hand and the pack cannot come to
        // different answers about the same shirt.
        let tint = crate::ui::hotbar::icon_tint(block, [1.0; 4]);
        // **A block with a model of its own is held as that model** -- a
        // barrel as staves round water, a jug with its handle standing off
        // the belly -- and not as the sprite cut from its icon. See
        // `mesh::carried_model` for the report and the choice. Held the way
        // a cube is, turned to show a top and two sides, and sized by its
        // longest side so that a bed and a jug are both things in a hand.
        if carried_models && crate::engine::mesh::has_carried_model(block) {
            let mut model = (Vec::new(), Vec::new());
            crate::engine::mesh::carried_model(block, layers, &mut model.0, &mut model.1);
            let (low, high) = crate::engine::mesh::extent(&model.0);
            // **A torch is held in the icon's grip, at a size of its own**
            // (`torch_model_transform`).
            let transform = match primitive_shared::types::is_torch(block) {
                true => torch_model_transform(group),
                false => {
                    group
                        * Mat4::from_translation(ITEM_CENTRE)
                        * Mat4::from_rotation_y(BLOCK_YAW)
                        * Mat4::from_rotation_x(BLOCK_PITCH)
                        * Mat4::from_scale(Vec3::splat(MODEL_SPAN / (high - low).max_element().max(1.0 / 16.0)))
                        * Mat4::from_translation(-(low + high) * 0.5)
                }
            };
            let mut placed = Vec::with_capacity(model.0.len());
            let mut placed_indices = Vec::with_capacity(model.1.len());
            crate::engine::mesh::place_carried(&model.0, &model.1, transform, light, &mut placed, &mut placed_indices);
            // **The wilt yellows the leaves, not the earth** (`garden::
            // life_left`): `icon_tint` says it for the whole picture, which
            // in the pack is the plant's alone. Here the plant is two planes
            // in a clod of boxes, and only the planes -- the plant's own
            // picture -- take it.
            let leaves = primitive_shared::garden::is_rooted(block).then(|| {
                let kind = primitive_shared::types::block_kind(block);
                layers.layer_for_face(kind, crate::engine::mesh::cross_face(kind))
            });
            // Every model emitter writes quads -- four corners, then their two
            // triangles -- so the quads are the vertices four at a time.
            for quad in placed.chunks_exact(4) {
                let corners = std::array::from_fn(|k| Vec3::from_array(quad[k].position));
                let uv = std::array::from_fn(|k| quad[k].uv());
                // The fire the model carries is already kept in this word.
                let word = quad[0].light();
                let lit = ((word & 15) as u8, ((word >> 4) & 15) as u8);
                let tint = match leaves {
                    Some(leaves) if quad[0].tex_layer() != leaves => [1.0; 4],
                    _ => tint,
                };
                push_quad(vertices, indices, corners, uv, quad[0].tex_layer(), tint, lit);
            }
            return;
        }
        match models.and_then(|models| models.item_model(block)) {
            // A tool: the sprite with a thickness that the dropped-item
            // code already knows how to build. Same model, same texture,
            // a different transform -- which is the whole reason
            // `append_transformed` exists.
            Some(model) => {
                // **A bow at the eye is a bow held upright and drawn**: the
                // stave, the string back to the fingers and the arrow on
                // it. See `BOW_GRIP`.
                if primitive_shared::arms::is_bow(block) && self.bow_up() > 0.0 {
                    if let Some(parts) = models.and_then(|m| m.bow_parts(block)) {
                        self.build_drawn_bow(group, block, model, parts, layers, models, light, tint, vertices, indices);
                        return;
                    }
                }
                let transform = if primitive_shared::arms::is_bow(block) && self.bow_up() > 0.0 {
                    self.bow_transform(group, block, model, None)
                } else {
                    held_transform(group, block, model)
                };
                let layer = layers
                    .layer_for_item(block)
                    .unwrap_or_else(|| layers.layer_for_face(block, 0));
                // Built through the item vertex and then converted,
                // rather than by a second copy of the same loop. The
                // scratch is a few dozen vertices on a mesh that is
                // rebuilt at most 120 times a second; the alternative is
                // two implementations of the winding, which is what the
                // face-normal bug in `item_model` came out of.
                let mut scratch: Vec<ItemVertex> = Vec::with_capacity(model.quads.len() * 4);
                let mut scratch_indices: Vec<u32> = Vec::new();
                model.append_transformed(
                    &mut scratch,
                    &mut scratch_indices,
                    transform,
                    layer,
                    light.0,
                    light.1,
                );
                for quad in scratch.chunks_exact(4) {
                    let corners = [
                        Vec3::from_array(quad[0].position),
                        Vec3::from_array(quad[1].position),
                        Vec3::from_array(quad[2].position),
                        Vec3::from_array(quad[3].position),
                    ];
                    let uv = [quad[0].uv, quad[1].uv, quad[2].uv, quad[3].uv];
                    // The layer each quad was built with, not the item's: a
                    // model of parts wears the post on its haft and the
                    // metal on its head (`item_parts`).
                    push_quad(vertices, indices, corners, uv, quad[0].packed >> 16, tint, light);
                }
                // **The flame, and it is the campfire's own.** A torch
                // burning in the hand is the one thing in this game a
                // player looks at for minutes at a time, and a still
                // picture of fire is the one thing fire never is.
                //
                // A quad rather than six more pictures of the torch:
                // the fire is already drawn, already animated, and
                // already in the atlas, so this costs no layer at all
                // and cannot come to disagree with the fire in the ring
                // of stones. It is flat and faces the eye, which is what
                // every flame in every game of this kind is -- there is
                // nothing to be gained by giving a flame a back.
                if let Some(flame) = flame {
                    // **Laid on the torch, in the torch's own space.**
                    // Every corner of this quad comes out of two
                    // measurements of two pictures -- where the fire is
                    // drawn inside its tile, and where the wad is drawn
                    // inside the torch's -- and goes through the same
                    // matrix as the sprite. So the fire is in the
                    // plate's own plane, at the plate's own scale and
                    // angle, covering exactly the texels it is meant to
                    // cover. There is nothing here to tune and nothing
                    // to drift: redraw either picture and the
                    // measurements above are what changes.
                    //
                    // Two earlier versions were billboards -- one
                    // upright in the eye's space, one rolled along the
                    // stick -- and both were a fire sized and placed by
                    // hand against a sprite whose size and place come
                    // from a matrix. Every setting that covered the
                    // wad's tip hung the fire's base out past the
                    // stick, and every setting that did not left the
                    // wad's shoulders showing. That is what guessing
                    // looks like when the two are in different spaces.
                    let tile = flame_tile_on_sprite();
                    // Texels to the sprite's own -0.5..0.5, the same
                    // conversion `item_model` builds its quads with.
                    //
                    // **z is nought: the middle of the plate, not the
                    // front of it.** It was `+FLAME_NEAR`, a plate's
                    // thickness proud of the face, and the player's
                    // report was that the fire is not on the torch --
                    // which is exactly what that is, and it is worse
                    // than it sounds. The torch is *held turned*: the
                    // plate's normal is about forty-six degrees off the
                    // line of sight (`ITEM_YAW`), so an offset along it
                    // is mostly an offset **across the screen**.
                    // Photographed through the real pipeline at 960 by
                    // 540 (`the_hand_through_the_real_pipeline`), the
                    // fire's centre sat nine pixels to the left of the
                    // head it is drawn to cover, and 437 pixels of bare
                    // torch showed beside it above the binding. Moving
                    // it to the middle takes that to 150 -- what is
                    // left is the plate's own one-texel rim, which is a
                    // hair of fibre at the edge of a flame and not a
                    // slice of stick beside one.
                    //
                    // The middle of the plate is the one depth at which
                    // that shift is zero, whatever the torch is turned
                    // to, because it is the depth the wad itself is at.
                    let at = |x: f32, y: f32| {
                        Vec3::new(x / RESOLUTION - 0.5, 0.5 - y / RESOLUTION, 0.0)
                    };
                    let corners = drawn_in_front_of_the_plate(
                        [
                            transform.transform_point3(at(tile[0], tile[3])),
                            transform.transform_point3(at(tile[2], tile[3])),
                            transform.transform_point3(at(tile[2], tile[1])),
                            transform.transform_point3(at(tile[0], tile[1])),
                        ],
                        transform,
                    );
                    let uv = [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]];
                    // Full light: a flame is not lit by the room, it is
                    // what is lighting the room. Handing it the cell's
                    // own light would put the fire out in the dark,
                    // which is the one place it has to be brightest.
                    push_quad(vertices, indices, corners, uv, flame, [1.0; 4], (15, 15));
                }
            }
            // A block is a block. Nothing here knows which blocks are
            // which: a block with no model of its own is a cube, exactly
            // the rule `entities` uses for the dropped version.
            None => {
                let transform = group
                    * Mat4::from_translation(ITEM_CENTRE)
                    * Mat4::from_rotation_y(BLOCK_YAW)
                    * Mat4::from_rotation_x(BLOCK_PITCH)
                    * Mat4::from_scale(Vec3::splat(BLOCK_SCALE));
                append_box(vertices, indices, transform, Some((block, layers)), tint, light);
            }
        }
    }

    /// A bow at the eye, sprite space to view space: from the carried pose
    /// by how far it is up to the drawn one (`BOW_GRIP`), kicked forward by
    /// a shot. `parts` says where its grip is; without them (a picture with
    /// no string on its diagonal) the grip is taken to be where the shipped
    /// bows have it.
    fn bow_transform(
        &self,
        group: Mat4,
        block: BlockId,
        model: &crate::engine::item_model::ItemModel,
        parts: Option<&crate::engine::item_model::BowParts>,
    ) -> Mat4 {
        let up = self.bow_up();
        let carried = held_transform(group, block, model);
        let grip = parts.map_or(Vec3::new(-0.22, 0.22, 0.0), bow_grip);
        let kick = self.loose_for.map_or(0.0, |t| (1.0 - t / LOOSE_SECONDS) * BOW_KICK);
        let drawn = Mat4::from_translation(BOW_GRIP + Vec3::new(0.0, -0.3 * kick, -kick) + self.bow_shiver())
            * Mat4::from_rotation_z(-BOW_CANT)
            * Mat4::from_mat3(bow_upright())
            * Mat4::from_scale(Vec3::splat(BOW_SCALE))
            * Mat4::from_translation(-grip);
        lerp_mat(carried, drawn, smooth(up))
    }

    /// The drawn bow in its parts: the stave, the string back as far as
    /// the draw, and the nocked arrow while the string is drawn -- not
    /// while it is coming down from a shot, which has just let it go.
    #[allow(clippy::too_many_arguments)]
    fn build_drawn_bow(
        &self,
        group: Mat4,
        block: BlockId,
        model: &crate::engine::item_model::ItemModel,
        parts: &crate::engine::item_model::BowParts,
        layers: &FaceLayers,
        models: Option<&TextureManager>,
        light: (u8, u8),
        tint: [f32; 4],
        vertices: &mut Vec<HandVertex>,
        indices: &mut Vec<u32>,
    ) {
        let frame = self.bow_transform(group, block, model, Some(parts));
        let layer = layers.layer_for_item(block).unwrap_or_else(|| layers.layer_for_face(block, 0));
        let pull = if self.loose_for.is_some() { 0.0 } else { self.draw * BOW_PULL };
        let arrow = self.nocked.filter(|_| self.draw > 0.0 && self.loose_for.is_none()).and_then(|arrow| {
            let model = models?.item_model(arrow)?;
            let layer = layers.layer_for_item(arrow).unwrap_or_else(|| layers.layer_for_face(arrow, 0));
            // On the face of the stave towards the eye: right of the eye,
            // the picture's front (`bow_upright` turns its back to +x). On
            // the other it is behind the stave, and so is the arrow leaving
            // it -- "стрела рисуется вне лука".
            Some((model, layer, arrow_on_string(parts), 1.0))
        });
        let mut scratch: Vec<ItemVertex> = Vec::new();
        let mut scratch_indices: Vec<u32> = Vec::new();
        parts.append_drawn(frame, pull, layer, arrow, light.0, light.1, &mut scratch, &mut scratch_indices);
        for quad in scratch.chunks_exact(4) {
            let corners = std::array::from_fn(|k| Vec3::from_array(quad[k].position));
            let uv = [quad[0].uv, quad[1].uv, quad[2].uv, quad[3].uv];
            push_quad(vertices, indices, corners, uv, quad[0].packed >> 16, tint, light);
        }
    }

    /// The raised shield, if one is up or coming down.
    fn build_shield(
        &self,
        layers: &FaceLayers,
        models: Option<&TextureManager>,
        light: (u8, u8),
        vertices: &mut Vec<HandVertex>,
        indices: &mut Vec<u32>,
    ) {
        let (Some(block), Some(models)) = (self.shield, models) else { return };
        if self.guard <= 0.01 {
            return;
        }
        let Some(model) = models.item_model(block) else { return };
        let shake = self.shield_hit.map_or(Vec3::ZERO, |t| {
            let left = 1.0 - t / SHIELD_HIT_SECONDS;
            Vec3::new((t * 70.0).sin() * 0.02 * left, 0.03 * left, 0.05 * left)
        });
        let at = SHIELD_LOWERED.lerp(SHIELD_RAISED, smooth(self.guard)) + shake + self.bob_offset();
        let transform = Mat4::from_translation(at)
            * Mat4::from_rotation_y(0.25)
            * Mat4::from_scale(Vec3::splat(SHIELD_SCALE));
        let layer = layers.layer_for_item(block).unwrap_or_else(|| layers.layer_for_face(block, 0));
        let tint = crate::ui::hotbar::icon_tint(block, [1.0; 4]);
        let mut scratch: Vec<ItemVertex> = Vec::with_capacity(model.quads.len() * 4);
        let mut scratch_indices: Vec<u32> = Vec::new();
        model.append_transformed(&mut scratch, &mut scratch_indices, transform, layer, light.0, light.1);
        for quad in scratch.chunks_exact(4) {
            let corners = std::array::from_fn(|k| Vec3::from_array(quad[k].position));
            let uv = [quad[0].uv, quad[1].uv, quad[2].uv, quad[3].uv];
            push_quad(vertices, indices, corners, uv, quad[0].packed >> 16, tint, light);
        }
    }

    /// **What the hand is doing, for the arms of the body to do it**
    /// (`own_body::OwnBody::build_hands_into`): how far through a blow or a
    /// thrust, which one-off and how far into it, a bow raised and how far
    /// it is drawn, a shield up. The clocks the view model ran by are still
    /// the clocks; the body decides the movement by what its fist holds, and
    /// the stride, the run and the jump by its own clocks (`own_body::Sway`).
    pub fn body_motion(&self, held: Option<BlockId>) -> BodyMotion {
        let weapon = held.is_some_and(primitive_shared::types::is_weapon);
        let bow = held
            .filter(|&block| primitive_shared::arms::is_bow(block) && self.bow_up() > 0.0)
            .map(|_| BodyBow {
                raised: smooth(self.bow_up()),
                draw: if self.loose_for.is_some() { 0.0 } else { self.draw },
                arrow: self.nocked.filter(|_| self.draw > 0.0 && self.loose_for.is_none()),
                shiver: self.bow_shiver(),
                kick: self.bow_kick(),
            });
        BodyMotion {
            knife_jab: self.knife_jab && held.is_some_and(primitive_shared::types::is_knife) && self.swing.is_some(),
            till: self.till_elapsed.map(|t| t / TILL_SECONDS),
            cut: self.cut_phase,
            thrust: if weapon && self.hurl.is_none() { self.lunge() } else { 0.0 },
            // Through a throw, how far back it started from.
            wound: match self.hurl {
                Some((from, _)) => from,
                None if weapon => smooth(self.spear_wound),
                None => 0.0,
            },
            hurl: self.hurl.map(|(_, elapsed)| (elapsed / HURL_SECONDS).clamp(0.0, 1.0)),
            act: self.act.map(|(action, elapsed)| (action, (elapsed / act_seconds(action).max(1e-3)).clamp(0.0, 1.0))),
            bow,
            shield: self.shield.is_some() && self.guard > 0.01,
            ready: self.ready,
            stroke: self.swing.filter(|_| !weapon).map(|blow| Stroke { phase: blow.phase().clamp(0.0, 1.0), impact: blow.impact, heft: blow.heft, target: blow.target }),
        }
    }

    /// Whether the body holds what is held (`build_hands_into`): the view
    /// model then draws only what the body does not -- the raised shield and
    /// the fishing rod, whose line and float hang from the view model's tip.
    pub fn set_body_holds(&self, holds: bool) {
        self.body_holds.set(holds);
    }

    /// Whether the body held what is held last frame: which bow a loosed
    /// arrow is seen to leave (`frame::arms`).
    pub fn body_holds(&self) -> bool {
        self.body_holds.get()
    }

    /// This frame's pose of the arm for *what is in it*.
    ///
    /// Two poses and not one, because a blow is not one movement. See
    /// [`Self::thrust`]: a spear is driven along its own shaft and
    /// everything else is swung about a shoulder, and the arc run on a
    /// shaft that points down the line of sight is a spear waving at
    /// the sky rather than stabbing.
    ///
    /// Public because the pose tool draws it -- see
    /// `ui::snapshot::hand_pose`, which photographs the blow at
    /// several phases and would otherwise be photographing a pose the
    /// game does not use.
    pub fn pose(&self, held: BlockId) -> Mat4 {
        if primitive_shared::types::is_weapon(held) {
            self.thrust()
        } else if primitive_shared::types::block_kind(held) == primitive_shared::types::BLOCK_FISHING_ROD {
            // The rod turns about the same shoulder a blow does, on top of
            // everything else the arm is doing. See `Rod`.
            Mat4::from_translation(SHOULDER)
                * Mat4::from_rotation_x(self.rod_pitch() + self.line_pitch())
                * Mat4::from_rotation_z(self.line_sway())
                * Mat4::from_translation(-SHOULDER)
                * self.group()
        } else {
            self.group()
        }
    }

    /// The pose of a hand that is *stabbing*: the whole grip slid along
    /// the shaft and back, and nothing turned at all.
    ///
    /// **No rotation, deliberately.** The shoulder arc that makes a
    /// pick land is a rotation about a joint below the frame, and a
    /// spear held down the line of sight has its length along the axis
    /// that arc sweeps -- so a quarter of the pick's pitch throws the
    /// point clean off the top of the screen while moving it barely a
    /// hand's breadth forward. A thrust is a translation, and the
    /// perspective divide turns it into the whole of the animation: the
    /// near end shrinks as it goes, which is what a thing moving away
    /// from an eye does.
    fn thrust(&self) -> Mat4 {
        Mat4::from_translation(self.carried_offset() + spear_shaft() * (LUNGE_REACH * self.lunge()))
    }

    /// This frame's pose of the whole arm, before anything is placed in
    /// it.
    ///
    /// Everything the hand does happens about the shoulder, so the
    /// swing is built once and both parts ride it. Read right to left:
    /// the parts are placed, thrown forward, rotated about the joint,
    /// and finally nudged by the stride.
    ///
    /// Its own function so that a test can build the same pose the
    /// frame does and compare a quad against it. A test that rebuilt
    /// these six matrices from the constants would be a second copy of
    /// the pose, and a second copy is a thing that agrees with the
    /// first until somebody changes one of them.
    pub fn group(&self) -> Mat4 {
        // The weight of what is held reaches the pose here and nowhere
        // else, so the arm, the tool and the forearm cannot disagree
        // about how far the blow went.
        let swing = self.swing() * self.arc();
        Mat4::from_translation(self.carried_offset())
            * Mat4::from_translation(SHOULDER)
            * Mat4::from_rotation_x(-SWING_PITCH * swing)
            * Mat4::from_rotation_z(SWING_ROLL * swing)
            * Mat4::from_translation(-SHOULDER)
            * Mat4::from_translation(Vec3::new(0.0, 0.0, -SWING_REACH * swing))
    }

    /// Where the stride has carried the hand this frame.
    ///
    /// Vertical at twice the rate of horizontal, so the hand traces a
    /// flattened figure of eight -- one dip per footfall, one sway per
    /// pair of them. The same shape the camera bob traces, and for the
    /// same reason: a hand that swayed without dipping would look like
    /// it was being waved.
    /// Where the stride and the one-off under way have carried the hand.
    fn carried_offset(&self) -> Vec3 {
        self.bob_offset() + self.act_offset()
    }

    /// Where a block set down, a mouthful or a drink has taken the hand.
    fn act_offset(&self) -> Vec3 {
        use crate::logic::player_pose::{bite, mouth_raise};
        let Some((action, elapsed)) = self.act else {
            return Vec3::ZERO;
        };
        let t = (elapsed / act_seconds(action)).clamp(0.0, 1.0);
        match action {
            Action::Place => PLACE_REACH * (std::f32::consts::PI * t).sin(),
            Action::Eat => EAT_TO_MOUTH * mouth_raise(t) + Vec3::Y * CHEW_BOB * bite(t),
            Action::Drink => DRINK_TO_MOUTH * mouth_raise(t),
            _ => Vec3::ZERO,
        }
    }

    fn bob_offset(&self) -> Vec3 {
        if self.bob_blend <= 0.0 {
            return Vec3::ZERO;
        }
        Vec3::new(
            self.bob_phase.sin() * BOB_SWAY,
            (self.bob_phase * 2.0).cos() * BOB_RISE,
            0.0,
        ) * self.bob_blend
    }
}

/// How long a one-off lasts in the player's own hand: exactly as long as it
/// does on everybody else's screen.
fn act_seconds(action: Action) -> f32 {
    use crate::logic::player_model::{DRINK_SECONDS, EAT_SECONDS, PLACE_SECONDS};
    match action {
        Action::Place => PLACE_SECONDS,
        Action::Eat => EAT_SECONDS,
        Action::Drink => DRINK_SECONDS,
        _ => 0.0,
    }
}

/// Where the wad sits on a torch, in the item model's own space.
///
/// One side of the sprite grid the torch and its fire are drawn on.
///
/// The pictures are square and this is their edge in texels, which is
/// what every measurement below is written in. `item_model` maps the
/// same grid to -0.5..0.5.
pub(crate) const RESOLUTION: f32 = 16.0;

/// Where the fire is actually drawn inside its own tile: left, top,
/// right, bottom, in texels, over all six frames.
///
/// **Measured, not assumed.** The tile is sixteen wide and the drawing
/// uses seven of them, and the difference is the whole reason the first
/// attempts at this could not be made to work by choosing numbers: a
/// quad sized to the tile is not a fire sized to anything. See
/// `generate_torch_flame`, which draws it.
const FLAME_ART: [f32; 4] = [4.0, 2.0, 11.0, 16.0];

/// ...and where the wad is drawn on the torch, in the same texels.
///
/// Four across and seven deep, ending at the binding. From
/// `generate_torch`; move the head in that drawing and this moves with
/// it, and the fire follows without anything else being touched.
const WAD_FACE: [f32; 4] = [6.0, 2.0, 10.0, 9.0];

/// How far the flame reaches past the wad, in texels of the same grid:
/// over the top, out to either side, and down past the binding.
///
/// **These are the smallest values that cover the head on every frame,
/// and that was computed rather than chosen.** The fire is six pictures
/// of different heights and widths; laying the tallest of them over the
/// wad says nothing about the shortest, and the shortest is the one
/// that used to leave the wad's shoulders showing past the flame --
/// which is what "the edge of the torch is still visible" meant. Every
/// drawn texel of the head is checked against every drawn texel of
/// every frame by
/// `every_frame_of_the_fire_covers_the_whole_head_of_the_torch`. Three
/// Three quarters of a texel aside leaves two texels of the wad bare on
/// the worst frame; a whole one leaves none.
/// **`FLAME_BELOW` is one texel, and it was three for a while.**
/// Sunk into the stick the fire comes *out of* the torch rather than
/// sitting on it, which reads better -- and it costs width, because the
/// deeper the base goes the higher up its own tapering tongue the wad
/// sits and the wider the tongue has to be drawn for its narrow part to
/// still cover the head. Three texels down took a flame seven texels
/// across; one texel takes six. The fire belongs at the end of the
/// torch and the stick belongs in sight, so one texel is what it is:
/// just enough that the drawing's foot laps over the binding.
///
/// **The side is what binds, and the height comes free.** The scale is
/// one number for both axes, and the fire is drawn twice as tall as it
/// is wide, so whatever width the head needs already buys more height
/// than the head has. `FLAME_ABOVE` is therefore not what settles the
/// covering any more -- it only says how far the tongue stands proud of
/// the fibre, which is a matter of what a burning wad looks like.
///
/// They are margins on `WAD_FACE` rather than absolute positions, so a
/// redrawn head moves the fire with it -- and the head *was* redrawn
/// for this: rounding the wad's two square shoulders was worth a texel
/// of margin in every direction, which is a quarter off the width of
/// the flame the player sees. See `generate_torch`.
const FLAME_ABOVE: f32 = 1.0;
const FLAME_SIDE: f32 = 1.0;
const FLAME_BELOW: f32 = 1.0;

/// Where the fire's whole tile lands on the torch's sprite, in that
/// sprite's texels: left, top, right, bottom.
///
/// Its own function because two things need the same answer and must
/// not drift: the quad `build_into` lays on the torch's face, and the
/// test that checks the fire actually covers the fibre. It is all
/// arithmetic on the two measurements above and has no state, which is
/// what makes that test worth anything.
pub(crate) fn flame_tile_on_sprite() -> [f32; 4] {
    // The rectangle the *drawn* fire has to fill.
    let want = [
        WAD_FACE[0] - FLAME_SIDE,
        WAD_FACE[1] - FLAME_ABOVE,
        WAD_FACE[2] + FLAME_SIDE,
        WAD_FACE[3] + FLAME_BELOW,
    ];
    // **One scale for both axes**, and that is not tidiness. Fitting
    // the drawing to the rectangle axis by axis stretches it, and a
    // stretched flame is the fault it looks like: the tongue is drawn
    // seven texels across and fourteen deep, the rectangle wanted eight
    // by ten and a half, and the fire came out squashed into an orange
    // slab lying along the stick. Whichever axis needs the most is what
    // both get, so the fire keeps the shape it was drawn in and the
    // other axis simply reaches further than it had to.
    let scale = ((want[2] - want[0]) / (FLAME_ART[2] - FLAME_ART[0]))
        .max((want[3] - want[1]) / (FLAME_ART[3] - FLAME_ART[1]));
    // Centred across the wad, and standing on the bottom of the
    // rectangle: those are the two edges that have to be right. The
    // fire's own base is the tile's bottom row, so aligning the bottom
    // is what puts the flame on the fibre rather than beside it.
    let middle = (WAD_FACE[0] + WAD_FACE[2]) / 2.0;
    let art_middle = (FLAME_ART[0] + FLAME_ART[2]) / 2.0;
    let x0 = middle - art_middle * scale;
    let y1 = want[3] + (RESOLUTION - FLAME_ART[3]) * scale;
    [x0, y1 - RESOLUTION * scale, x0 + RESOLUTION * scale, y1]
}

/// Moves a quad toward the eye until it clears the plate it lies in,
/// **without moving it a pixel on screen**.
///
/// ## The problem this solves
///
/// The fire belongs at the plate's own mid-depth -- that is where the
/// wad it is a picture of actually is, and it is the only depth at
/// which the fire lands on the head from every angle the swing turns
/// the torch to. But the pipeline it goes through writes depth and
/// tests it with `Less` (see `hand_pipeline`) and the sprite is a
/// *cutout*: at the mid-plane the plate's own front face is half a
/// thickness nearer the eye and opaque over exactly the texels the fire
/// is drawn to cover, so the fire would be hidden behind the very thing
/// it is meant to be burning on.
///
/// ## Why toward the eye and not along the plate's normal
///
/// The plate's normal is not the line of sight -- the torch is held
/// turned by `ITEM_YAW`, some forty-six degrees -- so a step along it
/// moves the quad sideways on screen as well as nearer. That is the
/// whole of the fault this replaces: `FLAME_NEAR`, which is what used
/// to be here, bought its depth clearance with a visible sideways
/// shift, and the fire came out beside the torch rather than on it.
///
/// The hand is built in view space with **the eye at the origin** (see
/// `vs_held` in shader.wgsl), so scaling the quad about the origin slides every
/// corner along its own ray from the eye. A perspective projection
/// cannot see that: the screen position of every corner is unchanged to
/// the last bit, the quad stays planar and keeps its winding, and all
/// that changes is the depth. It is the one direction that is free.
///
/// ## How far
///
/// `CLEARANCE` plate thicknesses, taken from the transform rather than
/// written down, so a change of scale cannot leave a fixed number
/// behind. Two is not tuning: the quad is longer than it is far from
/// the eye is deep, so its far corner is pulled proportionally less
/// than its near one, and the plate is seen at an angle so the
/// half-thickness it has to clear costs more than half a thickness
/// along the ray. Both are measured at thirteen points of a blow by
/// `the_fire_is_drawn_where_the_middle_of_the_torch_is`.
fn drawn_in_front_of_the_plate(corners: [Vec3; 4], transform: Mat4) -> [Vec3; 4] {
    let middle = (corners[0] + corners[1] + corners[2] + corners[3]) / 4.0;
    let distance = middle.length();
    // A quad at the eye has no ray to slide along. It cannot happen --
    // the hand is held most of a metre out -- and dividing by it would
    // be a NaN in a vertex buffer, which draws nothing anywhere.
    if distance < 1e-4 {
        return corners;
    }
    let thickness = transform
        .transform_vector3(Vec3::Z * crate::engine::item_model::THICKNESS)
        .length();
    // One factor for all four corners, so the quad stays a plane: four
    // corners each moved the same *distance* toward the eye is a
    // bilinear patch with a crease down the middle of it.
    let scale = (1.0 - CLEARANCE * thickness / distance).max(0.0);
    corners.map(|corner| corner * scale)
}

/// How many plate thicknesses the fire is slid toward the eye. See
/// `drawn_in_front_of_the_plate`.
const CLEARANCE: f32 = 2.0;

/// Where a held *tool* sits, under the swing group.
///
/// Its own function because two things need it and they must not drift
/// apart: the model built for the screen, and the pose tool that draws
/// the same transform into a picture -- see `ui::snapshot::hand_pose`.
/// A grip is four angles that only mean anything together, and the only
/// honest way to tune one is to look at it.
pub fn held_transform(group: Mat4, block: BlockId, model: &crate::engine::item_model::ItemModel) -> Mat4 {
    // A spear is not held the way a tool is held, and it is the only
    // thing here that is posed by where its *ends* go rather than by
    // angles. See `spear_transform`.
    if primitive_shared::types::is_weapon(block) {
        return spear_transform(group, model);
    }
    if primitive_shared::types::block_kind(block) == primitive_shared::types::BLOCK_FISHING_ROD {
        return laid_along(group, model, ROD_GRIP, ROD_TIP, true);
    }
    item_transform(group, held_scale(block, model))
        * Mat4::from_translation(Vec3::Y * held_lift(block))
}

/// Which way a spear points, in view space, and how long it is.
///
/// Its own function because three things need the same answer and must
/// not drift: the grip, the direction a thrust travels in, and the test
/// that says the two are the same line. A thrust along anything but the
/// shaft is a spear sliding sideways through the air.
fn spear_shaft() -> Vec3 {
    (SPEAR_POINT - SPEAR_BUTT).normalize()
}

/// A spear laid along [`SPEAR_BUTT`]..[`SPEAR_POINT`].
///
/// ## Why this one is built from a segment and not from Euler angles
///
/// Every other grip in this file is a yaw and a roll chosen by looking
/// at a picture, and that works because those pictures are held
/// broadside: what the angles decide is a lean, and a lean is easy to
/// judge and easy to nudge. A spear is held pointing *away*, and there
/// the same three numbers decide something else entirely -- where the
/// point lands on screen -- through a perspective divide. Nudging a yaw
/// to move a point that is a metre and a half down the view axis is
/// aiming by arithmetic nobody can do in their head, and the two
/// earlier attempts at exactly that are what "выглядит как палка" was
/// a report of.
///
/// So the pose is stated as the two things that can actually be judged
/// -- where the butt is and where the point is -- and everything else
/// is derived:
///
/// * **the scale** is the segment's length over the drawing's own
///   length, so a spear is exactly as long as it was asked to be
///   whatever margins the sprite was drawn with (`ItemModel::drawn_box`
///   -- the same measurement `held_scale` uses for a lump of ore);
/// * **the direction** is the segment;
/// * **the roll about the shaft is not chosen at all.** A sprite is a
///   plate one texel thick, so a roll that turns its face away from the
///   eye is a spear that disappears -- and once the shaft points down
///   the line of sight there is exactly one roll that shows the most of
///   it: the one whose plate normal is the part of "towards the eye"
///   that is perpendicular to the shaft. That is what is computed here,
///   and `the_flat_of_the_spear_is_turned_as_far_towards_the_eye_as_the_shaft_allows`
///   checks against thirty-two other rolls that none of them shows
///   more.
fn spear_transform(group: Mat4, model: &crate::engine::item_model::ItemModel) -> Mat4 {
    laid_along(group, model, SPEAR_BUTT, SPEAR_POINT, false)
}

/// A drawing laid corner to corner along `butt`..`point` in view space, its
/// flat turned as far towards the eye as the shaft allows -- the spear's
/// grip, and the rod's (see [`spear_transform`] for every step of it).
///
/// `hang_down`: roll the plate about the shaft so that straight down in the
/// picture is as near straight down in view as the shaft allows, instead
/// of turning its flat to the eye. A rod's line is painted straight down
/// from its tip, below and right of the diagonal. It used to be the flat to
/// the eye, turned over if the lower right came out on top -- which left the
/// line hanging at whatever angle the rod made with the screen, and a rod
/// stood more upright swung its line out to the left (`ROD_TIP`).
fn laid_along(
    group: Mat4,
    model: &crate::engine::item_model::ItemModel,
    butt: Vec3,
    point: Vec3,
    hang_down: bool,
) -> Mat4 {
    let (low, high) = model.drawn_box();
    // The drawing's own long axis: the diagonal of what is actually
    // drawn, which for the spear is butt in one corner and point in the
    // other -- see `a_spear_is_drawn_corner_to_corner_with_its_head_at_the_top`,
    // which is what says this picture may be read this way at all.
    let drawn = Vec3::new(high[0] - low[0], high[1] - low[1], 0.0);
    // A picture with nothing in it cannot be laid along anything. The
    // texture loader throws those away before they get here; the floor
    // is one texel, so this divides by a sixteenth at worst instead of
    // by zero.
    let drawn_length = drawn.length().max(1.0 / RESOLUTION);
    let drawn_axis = drawn / drawn_length;
    // The other axis of the picture's own plane, right-handed with the
    // sprite's +Z: turning the drawing must not mirror it, or every
    // face of the plate ends up wound inside out and the pipeline culls
    // the side facing the player.
    let drawn_across = Vec3::new(-drawn_axis.y, drawn_axis.x, 0.0);
    let drawn_middle = Vec3::new((low[0] + high[0]) / 2.0, (low[1] + high[1]) / 2.0, 0.0);

    let shaft = point - butt;
    let along = shaft.normalize();
    let middle = (butt + point) * 0.5;
    // The plate's normal: "towards the eye" with the part along the
    // shaft taken out of it.
    //
    // **Towards the eye, not down +z.** The eye is the origin of this
    // space, so the way back to it from the middle of the spear is
    // `-middle` -- and the spear is held a good half-unit off to the
    // right, so that is twenty-seven degrees away from the view axis.
    // Rolling to face +z instead showed 0.399 of the plate where the
    // best roll shows 0.461: a sixth of the width of the thing thrown
    // away by using the axis the camera looks down in place of the
    // direction the spear is actually seen from. The test caught it.
    let towards_eye = -middle.normalize();
    let normal = towards_eye - along * along.dot(towards_eye);
    // Only if the shaft points exactly at the eye, which no setting of
    // the two ends above can produce -- but a NaN basis is a hand that
    // draws nothing at all, and that is worth two lines.
    let normal = if normal.length_squared() > 1e-6 {
        normal.normalize()
    } else {
        Vec3::X
    };
    // `drawn_across` is up and left of the diagonal in the picture, so the
    // lower right lies along `-across` once laid: that has to point down.
    // The picture's down is half back along the shaft and half against
    // `drawn_across`; with `across` the part of up square to the shaft, the
    // rest of it is as near down as a line square to a rising shaft gets.
    let (normal, across) = match (Vec3::Y - along * along.y).try_normalize() {
        Some(up) if hang_down => (along.cross(up), up),
        _ => (normal, normal.cross(along)),
    };

    // The rotation that carries the picture's own basis onto that one.
    // Both are right-handed and orthonormal, so this is a rotation and
    // not a reflection -- see `drawn_across`.
    let rotation = glam::Mat3::from_cols(along, across, normal)
        * glam::Mat3::from_cols(drawn_axis, drawn_across, Vec3::Z).transpose();
    group
        * Mat4::from_translation(middle)
        * Mat4::from_mat3(rotation)
        * Mat4::from_scale(Vec3::splat(shaft.length() / drawn_length))
        // The *drawing* is centred on the segment, not the picture: a
        // margin at one corner would otherwise slide the whole spear
        // down its own axis, which is the same fault `held_scale` fixed
        // for a lump of ore.
        * Mat4::from_translation(-drawn_middle)
}

/// How far up its own length a held thing is slid before it is drawn.
///
/// **Nought for everything but a torch**, and for a torch it is what
/// makes the stick visible. `ITEM_CENTRE` puts the *middle* of a
/// picture at the hand, which is right for a tool -- an axe is held
/// about its middle -- and wrong for a stick a third longer than that,
/// held by its end: lengthening the torch pushed its butt off the
/// bottom corner of the frame, so the player got a flame and no torch
/// under it. Sliding it up its own axis brings the end back into view
/// without moving the fire off the corner or touching the grip angles.
///
/// In the sprite's own units, where the whole picture is one.
fn held_lift(block: BlockId) -> f32 {
    if primitive_shared::types::is_torch(block) {
        TORCH_LIFT
    } else {
        0.0
    }
}

const TORCH_LIFT: f32 = 0.22;

/// **A torch held as its model**: the icon's grip -- the same yaw, roll and
/// swing every tool is held with (`item_transform`) -- at a scale and a
/// slide of its own. The model is laid out on the icon's sixteen texels
/// (`mesh::HAND_TORCH_FOOT`), so the cell's 0..1 is the sprite's -0.5..0.5.
///
/// **Not `TORCH_SCALE` and `TORCH_LIFT`**, which size the icon. Through them
/// the model covered half the frame (`what_torches_look_like`, `hand_*`):
/// they were tuned to make a one-texel plate standing upright read as long
/// as a diagonal axe, and the model is not a plate -- its head is four texels
/// deep and its fire stands above the icon's top, nearer the eye than the
/// plate ever was. So it is sized against the axe it sits beside in the hotbar:
/// `a_torch_in_the_hand_takes_no_more_of_the_frame_than_an_axe` holds the
/// torch's height on screen to the axe's and keeps its fire up and to the
/// right, clear of the crosshair. Other players hold it through their own
/// grip (`player_model::append_held_torch`), which this does not touch.
pub fn torch_model_transform(group: Mat4) -> Mat4 {
    item_transform(group * Mat4::from_translation(TORCH_MODEL_NUDGE), TORCH_MODEL_SCALE)
        * Mat4::from_translation(TORCH_MODEL_SLIDE)
        * Mat4::from_translation(Vec3::splat(-0.5))
}

/// The torch model's scale in the hand: three quarters of a tool's
/// (`ITEM_SCALE`), which on screen is two thirds of the axe's height --
/// the upright stick and its fire against the axe's corner-to-corner
/// diagonal. Read off `where_a_held_torch_lands_at_each_size`.
const TORCH_MODEL_SCALE: f32 = 0.6;
/// ...how far it is slid up its own length (a whole picture is one), so the
/// fire stands above the middle of the frame's height and the stick comes
/// into the corner from below...
const TORCH_MODEL_SLIDE: Vec3 = Vec3::new(0.0, 0.3, 0.0);
/// ...and how far the grip is moved right, in view space, to stand the fire
/// up and to the right of the crosshair and keep the torch from reaching
/// further in than the axe: upright, the same grip leans the stick's top in
/// toward the middle of the frame.
const TORCH_MODEL_NUDGE: Vec3 = Vec3::new(0.14, 0.0, 0.0);

/// The grip alone, without the slide `held_lift` adds.
///
/// Still its own function because two things need the same angles and
/// must not drift apart, and `held_transform` is built on it.
pub fn item_transform(group: Mat4, scale: f32) -> Mat4 {
    group
        * Mat4::from_translation(ITEM_CENTRE)
        * Mat4::from_rotation_y(ITEM_YAW)
        * Mat4::from_rotation_z(ITEM_ROLL)
        * Mat4::from_scale(Vec3::splat(scale))
}

/// How big the thing in the hand is drawn.
///
/// **The table decides, not the picture.** `build_into` picks the pose
/// by asking whether a block has a cut-out model, which is a question
/// about the *shape of the PNG* -- every item, every cross-shaped plant
/// and every flat-lying stone answers yes, and so all of them were held
/// in the grip and at the scale of a flint axe. `durability` is the
/// field that already says "this is a thing you swing": it is `Some`
/// for exactly the tools and `None` for everything else, so it is what
/// gets asked here instead.
///
/// **A torch is drawn longer than a tool**, and it is the one thing
/// here that is sized by what it is rather than by what it measures.
/// `ITEM_SCALE` was tuned on the flint axe, whose picture runs corner to
/// corner of its tile; a torch stands upright, so the same scale draws
/// a shorter object out of the same square -- a diagonal fits half as
/// much again into a sixteen-texel box as a vertical does. This gives
/// back what the upright pose costs, and a torch then reads as the
/// arm's-length stick it is instead of a stub.
///
/// A tool keeps the frame-sized scale it was tuned at. Anything else is
/// sized by its silhouette to `MATERIAL_WIDTH`, which is what stops the
/// next lump of ore from being a wall.
pub fn held_scale(block: BlockId, model: &crate::engine::item_model::ItemModel) -> f32 {
    // **A torch is asked about first, because `durability` no longer
    // answers only one question.** The field means "swings left" for
    // every row in the block table but one: a lit torch spends it as
    // seconds of fibre. So a torch that was alight came out at the tool
    // scale and the same torch unlit came out at the material scale --
    // three times smaller -- and the size of the thing in the player's
    // hand changed at the moment they lit it, which reads as the game
    // swapping one object for another.
    //
    // It takes the tool scale, both ways round: it is a full-length
    // stick held by the end, exactly like an axe haft, and the only
    // thing that must never differ between the three states is this.
    if primitive_shared::types::is_torch(block) {
        return TORCH_SCALE;
    }
    if primitive_shared::blocks::definition(block).durability.is_some() {
        return ITEM_SCALE;
    }
    let [width, height] = model.silhouette();
    // A one-texel sliver would divide by a sixteenth and come out
    // sixteen times life size; the floor is one texel of a 16x16
    // sprite, which is the smallest silhouette that can exist.
    MATERIAL_WIDTH / width.max(height).max(1.0 / 16.0)
}

/// The shape of one blow, over 0..1 of its duration.
///
/// **Not a sine.** A sine is symmetric, and a symmetric swing reads as a
/// pendulum: the arm takes as long to come back as it took to go, and
/// nothing about it says that anything was *hit*. What a blow looks like
/// is almost all of the travel spent in the first third -- a hard,
/// decelerating strike -- and a slow, eased recovery afterwards.
///
/// The strike is a fractional power, so it leaves rest fast and arrives
/// slowing; the recovery is a square, so it leaves the impact slowly and
/// settles rather than stopping.
/// `impact` is where in the blow the head lands -- [`IMPACT`] for an
/// empty hand, later for a heavy one ([`impact_at`]). Passed in rather
/// than read off the constant, because a blow is authored by what was in
/// the hand when it started and the hand can change mid-swing.
fn swing_curve(t: f32, impact: f32) -> f32 {
    if t <= 0.0 || t >= 1.0 {
        return 0.0;
    }
    // A fraction of a blow, never its ends: a zero would divide by
    // nothing on the strike and a one on the recovery.
    let impact = impact.clamp(0.05, 0.95);
    if t < impact {
        (t / impact).powf(0.55)
    } else {
        let back = (1.0 - t) / (1.0 - impact);
        back * back
    }
}

/// The shape of one *thrust*, over 0..1 of the same duration.
///
/// **Three stretches and not two**, which is the difference between a
/// thrust and the swing above:
///
/// 1. the draw, `0..LUNGE_COCK`: the point comes *back*, to
///    -[`LUNGE_DRAW`] of the reach, easing to a stop -- the load;
/// 2. the strike, to [`LUNGE_HIT`]: out to full extension on a
///    fractional power, so it leaves the loaded position fast and
///    arrives slowing, the way something that has hit an animal does;
/// 3. the recovery, the rest of the blow: squared, so it comes off the
///    hit slowly and settles rather than snapping back.
///
/// The negative first stretch is the whole reason this cannot be
/// [`swing_curve`] with a different constant in front of it: a swing
/// leaves rest in the direction it is going and a thrust does not.
fn lunge_curve(t: f32) -> f32 {
    if t <= 0.0 || t >= 1.0 {
        return 0.0;
    }
    if t < LUNGE_COCK {
        let u = t / LUNGE_COCK;
        // Eased out -- u(2-u) -- so the arm arrives at the loaded
        // position and *waits* there for an instant. Linear, it turns
        // the corner into the strike with no pause at all, and the
        // whole blow reads as one wobble.
        -LUNGE_DRAW * u * (2.0 - u)
    } else if t < LUNGE_HIT {
        let u = (t - LUNGE_COCK) / (LUNGE_HIT - LUNGE_COCK);
        -LUNGE_DRAW + (1.0 + LUNGE_DRAW) * u.powf(0.6)
    } else {
        let back = (1.0 - t) / (1.0 - LUNGE_HIT);
        back * back
    }
}

/// A unit cube, transformed.
///
/// `textured` is the block whose faces should be drawn on it, or `None`
/// for a solid colour -- the forearm being the only caller that wants
/// the second.
fn append_box(
    vertices: &mut Vec<HandVertex>,
    indices: &mut Vec<u32>,
    transform: Mat4,
    textured: Option<(BlockId, &FaceLayers)>,
    tint: [f32; 4],
    light: (u8, u8),
) {
    for (index, face) in faces().iter().enumerate() {
        let layer = match textured {
            Some((block, layers)) => layers.layer_for_face(block, index),
            None => UNTEXTURED,
        };
        // `faces()` gives corners of the unit cube in 0..1; the box is
        // centred on the origin so that the transform's rotation turns
        // it about its middle rather than about a corner.
        let corners = std::array::from_fn(|i| {
            let c = face.corners[i];
            transform.transform_point3(Vec3::new(c[0] - 0.5, c[1] - 0.5, c[2] - 0.5))
        });
        let uv = std::array::from_fn(|i| face_uv(index, face.corners[i]));
        push_quad(vertices, indices, corners, uv, layer, tint, light);
    }
}

/// One quad, with its normal taken from how it is wound.
///
/// **Not from a stored face index, and that is the point.** The terrain
/// and the dropped items can name a face because their geometry is axis
/// aligned; the hand's is not -- it is pitched, rolled and swung -- and
/// a quad that still called itself "+Y" after being turned forty degrees
/// would be lit as though it had not been. The winding is the one
/// description of a quad's facing that survives an arbitrary transform,
/// so it is what gets asked.
fn push_quad(
    vertices: &mut Vec<HandVertex>,
    indices: &mut Vec<u32>,
    corners: [Vec3; 4],
    uv: [[f32; 2]; 4],
    layer: u32,
    tint: [f32; 4],
    light: (u8, u8),
) {
    let normal = (corners[1] - corners[0]).cross(corners[2] - corners[1]);
    // Ambient occlusion 3 -- unoccluded. Nothing is standing between the
    // player and their own hand.
    let packed = (layer << 16) | pack_light(light.0, light.1, 3, nearest_face(normal));
    let base = vertices.len() as u32;
    for (corner, uv) in corners.iter().zip(uv.iter()) {
        vertices.push(HandVertex {
            position: corner.to_array(),
            uv: *uv,
            packed,
            tint,
        });
    }
    indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
}

/// Smoothstep of 0..1, for an ease that starts and ends at rest.
fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Two poses blended, column by column: close enough to a proper blend of
/// rotations for the quarter turn a bow comes up through, and the shear it
/// leaves in the middle of the move lasts a tenth of a second.
fn lerp_mat(a: Mat4, b: Mat4, t: f32) -> Mat4 {
    Mat4::from_cols(
        a.x_axis.lerp(b.x_axis, t),
        a.y_axis.lerp(b.y_axis, t),
        a.z_axis.lerp(b.z_axis, t),
        a.w_axis.lerp(b.w_axis, t),
    )
}

/// The turn that stands a bow's picture up in view space: its string (the
/// picture's diagonal, bottom left to top right) upright, its belly (the
/// upper left) pointing away down the line of sight, and so its face to the
/// left -- the eye, to the right of the bow, sees the back of the plate,
/// which is the same picture.
fn bow_upright() -> glam::Mat3 {
    let h = std::f32::consts::FRAC_1_SQRT_2;
    // The picture's x is half string and half the way back from the belly;
    // its y half string and half belly.
    glam::Mat3::from_cols(Vec3::new(0.0, h, h), Vec3::new(0.0, h, -h), Vec3::new(-1.0, 0.0, 0.0))
}

/// Where a bow is held, in its picture: on the line of the arrow, at the
/// back of the stave.
fn bow_grip(parts: &crate::engine::item_model::BowParts) -> Vec3 {
    let [x, y] = crate::engine::item_model::BOW_BELLY_AXIS;
    parts.string_middle() + Vec3::new(x, y, 0.0) * parts.belly
}

/// How long the arrow on a bow's string is, in the bow's picture: from
/// the string at a full draw to a texel past the back of the stave, so a
/// full draw brings the point to the grip, as it does on a real bow.
pub(crate) fn arrow_on_string(parts: &crate::engine::item_model::BowParts) -> f32 {
    BOW_PULL + parts.belly + parts.texel
}

/// Where a loosed arrow is first drawn, in view space, less where its
/// flight starts (`archery::NOCK_AHEAD` down the line of sight): what it is
/// drawn moved by as it leaves the string, fading as it flies
/// (`arms::Predicted`), so it is seen to leave the bow and not to appear on
/// the crosshair.
///
/// **Its tail where the nock was, its point straight ahead of that** -- a
/// whole arrow's length out along the line of sight from the fingers at a
/// full draw. Started where the drawn arrow's point was, at the grip, it
/// was behind the stave: the bow is drawn over the world, and the arrow
/// left it unseen. The nock is on the eye's side of the stave and below
/// the crosshair, so from there the arrow is seen going away into the aim.
/// `SHIPPED_BELLY` is the shipped bows' stave depth (`BowParts::belly`),
/// which a constant cannot ask a picture for; a few hundredths either way
/// is a few pixels at the start of a flight a tenth of a second long.
/// **Where a thrown spear is drawn from, as it leaves the eye's hand**, less
/// where its flight starts (`Arms::thrown`'s `from_hand`), in view space:
/// where the point of the spear in the eye's fist is at a whole wind-up
/// (`own_body::SPEAR_WOUND`, measured through the view model: right of the
/// crosshair and a little under it, two blocks out), so the spear in the air
/// starts where the one in the hand was and the haft never comes back
/// through the eye.
///
/// A flight starts at the eye (`archery::NOCK_AHEAD`) and a spear's point is
/// where the flight is, so drawn there the haft ran back two blocks through
/// the thrower's own head: for the first frames after a throw the screen was
/// a brown slab of the haft seen from inside. Drawn from here it closes onto
/// its flight as an arrow does onto its own (`Predicted::drawn_at`).
pub fn spear_let_go_from() -> Vec3 {
    Vec3::new(0.70, -0.13, -(2.10 - primitive_shared::archery::NOCK_AHEAD))
}

pub fn loosed_from() -> Vec3 {
    let nock = BOW_GRIP + Vec3::Z * (BOW_PULL + crate::logic::player_model::SHIPPED_BELLY) * BOW_SCALE;
    nock - Vec3::new(0.0, 0.0, crate::logic::entities::ARROW_LENGTH - primitive_shared::archery::NOCK_AHEAD)
}

#[cfg(test)]
#[path = "hand_tests.rs"]
mod tests;
