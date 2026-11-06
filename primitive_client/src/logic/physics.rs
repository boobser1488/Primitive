//! Этап 4: "Простая физика: гравитация, прыжок, столкновение с блоками."
//! Plan's suggested starting point: "проверяйте, не находится ли новая
//! позиция игрока внутри блока. Если находится -- откатывайте движение."
//! This does exactly that, one axis at a time (so sliding along a wall
//! still lets the other axis keep moving, instead of a single combined
//! check freezing all motion the instant any axis touches a block).
//!
//! Changes this pass:
//! - `move_speed` comes from settings instead of being a hard-coded
//!   constant the settings file only *pretended* to control;
//! - `teleport()` exists so the server's anti-cheat can rubber-band the
//!   player back without the client fighting it;
//! - `grounded` is reported to the server, which cross-checks it against
//!   the real world.

use glam::{DVec3, Vec3};

use crate::logic::chunk_manager::ChunkManager;
use primitive_shared::collider::{self, BodyBoxes, CellColumn, Cells, Contact};

// Re-exported from the shared crate so the client and the server can't
// drift apart on what counts as "inside a player".
pub use primitive_shared::geometry::{
    EYE_HEIGHT, PLAYER_HALF_WIDTH, PLAYER_HEIGHT, PLAYER_STEP_HEIGHT,
};

/// How much clearance a resolved collision leaves: the engine's sweep's own
/// (`bad_engine_voxel::collide`, whose note says why a tenth of a
/// millimetre), named here because the step, the settle and the escape add
/// it to their own arithmetic and must add the same number the sweep does.
use primitive_shared::collider::CONTACT_SKIN;

/// How long the view takes to catch up with a step.
///
/// The collider is lifted onto a layer in one frame -- it has to be, or
/// it would be inside the layer for a frame and the world would have to
/// decide what that means. The *camera* rising a fifth of a metre in one
/// frame is a jolt, so it keeps the old height and closes the gap over
/// this long. Long enough to read as walking up onto something, short
/// enough that the view is never meaningfully behind where the player
/// is.
///
/// **Eased, not slid.** The gap used to close at a constant speed over
/// 0.12 s: the view stood still, then rose at four blocks a second from
/// the first frame, then stopped dead on the tread -- a change of speed of
/// 0.069 blocks a frame at each end, which a player walking over a run of
/// slabs read as being put on each one ("переходит сразу -- слишком
/// резко"). It is now a critically damped spring ([`StepEase`]) that is
/// within a twentieth of the step by this long: it starts gently, arrives
/// gently (0.05 a frame at the sharpest, measured by
/// `the_view_eases_up_and_down_a_flight_of_steps_while_the_feet_take_each_at_once`),
/// and never overshoots, because a view that bobbed past the tread and
/// back would be a second jolt in the other direction. A little longer
/// than the slide was, because a spring spends its last part arriving.
const STEP_SMOOTHING_SECONDS: f32 = 0.15;

/// The spring's rate, from [`STEP_SMOOTHING_SECONDS`]: a critically
/// damped spring let go from rest is within 5% of home after 4.74 of its
/// time constants.
const STEP_EASE_RATE: f32 = 4.74 / STEP_SMOOTHING_SECONDS;

/// How far the camera may trail the collider after steps: two of them.
///
/// **A step's tread is half a cell and the player is 0.6 wide**, so a body
/// walking onto a stair or a roof step meets the riser behind the tread
/// before its middle is over the tread at all: the second lift comes a
/// tenth of a second after the first. With the trail capped at one step,
/// the first lift glided and the second was thrown into the view whole --
/// "it puts me straight onto the second step". Two steps' trail lets a
/// flight be walked as the smooth climb it is; the collider is where it
/// always was.
const STEP_LAG_MAX: f32 = 2.0 * PLAYER_STEP_HEIGHT;

/// How far the view trails the feet's height, and how fast the trail is
/// closing: the eye's own easing over steps, for the player here and for
/// the figures of others (`remote_players`).
///
/// **Only the view.** The collider, the reach, the aim and everything
/// the server is told are where the feet are; this is subtracted from
/// what is *drawn* -- the camera, the first-person body, another
/// player's figure -- and from nothing else. So the anticheat sees the
/// same steps it always saw.
///
/// Positive is the view below the feet (a step up it has not caught up
/// with), negative above them (a step down).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct StepEase {
    lag: f32,
    rate: f32,
}

impl StepEase {
    /// How far below where it belongs the view is drawn, in blocks.
    pub fn lag(&self) -> f32 {
        self.lag
    }

    /// The feet moved `rise` up (down, if negative) and the view did not.
    /// The trail's own motion is kept: a second step taken while the
    /// first is still closing adds to the gap and does not restart it.
    pub fn feet_moved(&mut self, rise: f32) {
        self.lag = (self.lag + rise).clamp(-STEP_LAG_MAX, STEP_LAG_MAX);
    }

    /// Closes the trail over `dt`, exactly: the closed form of the
    /// critically damped spring rather than a step of it, because a
    /// frame of a twentieth of a second is past where an Euler step of
    /// this stiffness stays stable, and a view that rang after a hitch
    /// would be worse than the snap this replaced.
    pub fn settle(&mut self, dt: f32) {
        let w = STEP_EASE_RATE;
        let decay = (-w * dt).exp();
        let carried = self.rate + w * self.lag;
        self.lag = (self.lag + carried * dt) * decay;
        self.rate = (self.rate - w * carried * dt) * decay;
        if self.lag.abs() < 1e-4 && self.rate.abs() < 1e-3 {
            *self = StepEase::default();
        }
    }
}

/// The furthest a player is moved to get them out of a block they are
/// already inside.
///
/// A whole block and a bit: enough to step out of anything a single
/// block can bury you in, short enough that it can never read as a
/// teleport. Anything deeper than this is a hole somebody dug around
/// you, and being left in it is the honest answer -- see
/// `escape_solids`.
const MAX_ESCAPE: f32 = 1.2;

pub const GRAVITY: f32 = -22.0;
pub const JUMP_VELOCITY: f32 = 8.0;
const TERMINAL_VELOCITY: f32 = -50.0;

// --- water ---
//
// The old model was "weak gravity, a lot of drag, and a sink speed you
// could not escape without holding jump". Three things were wrong with
// it:
//
// * **You could never rest.** Doing nothing sank you until you drowned,
//   so staying alive in a lake meant holding jump for as long as you
//   were in it. Water was a thing to get out of, not to be in.
// * **There was no inertia.** Horizontal velocity was *assigned* from
//   the input, so a swimmer reached full speed and stopped dead inside
//   one frame -- in water, of all places, and exactly the thing ground
//   movement was rewritten to stop doing.
// * **A puddle was a lake.** Any water touching any part of the
//   collider put the player in swimming mode, so an eighth-deep film
//   left behind by a receding puddle turned walking into treading
//   water: a third of your speed, no friction, and the jump key
//   swimming you upward out of it. That was invisible while every cell
//   of water was full. It is not now.
//
// What replaces all three is one measurement -- how far up the player
// the water comes -- and buoyancy, which is a force rather than a mode.

/// **A loaded swimmer goes down, and an empty one floats.** The other
/// half of `load::buoyancy` -- the server halves the breath and this is
/// what puts the head under it. Both halves are the same shared number
/// so the picture and the drowning agree.
#[cfg(test)]
mod load_tests {
    use super::*;

    /// Where a swimmer ends up after ten seconds of doing nothing, in
    /// the ten-deep lake the other water tests use.
    fn resting_depth(buoyancy: f32) -> f32 {
        let chunks = super::tests::lake_world();
        let mut player = Player::new((Vec3::new(0.5, 18.0, 0.5)).as_dvec3(), 5.5);
        player.buoyancy = buoyancy;
        for _ in 0..200 {
            player.update(&chunks, &[], Vec3::ZERO, Vec3::X, false, false, false, 0.05);
        }
        player.position.y as f32
    }

    #[test]
    fn an_empty_pack_floats_and_a_stone_one_goes_to_the_bottom() {
        let floating = resting_depth(1.0);
        let sinking = resting_depth(0.0);
        assert!(
            sinking < floating - 2.0,
            "a swimmer with no buoyancy rested at {sinking:.1} and one with all of it at \
             {floating:.1}"
        );
        // ...and a part load rides *lower* rather than either bobbing
        // like an empty pack or going to the bottom like a full one:
        // the ramp is a ramp while the body can still float at all.
        let laden = resting_depth(0.8);
        assert!(laden < floating - 0.05, "a part load floated as high as nothing");
        assert!(laden > sinking + 1.0, "a part load sank like a full one");
    }

    #[test]
    fn a_swimmer_who_opens_their_pack_stops_sinking_and_still_does_not_rise() {
        // **"Если игрок задыхается, то рюкзак нельзя нормально достать."**
        // The one way out of being too heavy to swim was to open the pack
        // and drop something, and opening the pack took the keys away --
        // so the seconds spent choosing were seconds spent sinking faster
        // into the thing being escaped. See `Player::treading`.
        let chunks = super::tests::lake_world();
        let sink_while = |treading: bool| {
            let mut player = Player::new((Vec3::new(0.5, 18.0, 0.5)).as_dvec3(), 5.5);
            player.buoyancy = 0.0;
            // Two seconds of going down, which is where a player notices
            // they are in trouble and reaches for the pack.
            for _ in 0..40 {
                player.update(&chunks, &[], Vec3::ZERO, Vec3::X, false, false, false, 0.05);
            }
            let reached_for_it = player.position.y;
            // ...and three seconds of rummaging.
            player.treading = treading;
            for _ in 0..60 {
                player.update(&chunks, &[], Vec3::ZERO, Vec3::X, false, false, false, 0.05);
            }
            (reached_for_it, player.position.y)
        };
        let (was, sank) = sink_while(false);
        let (also_was, held) = sink_while(true);
        assert!((was - also_was).abs() < 1e-4, "the two runs did not start together");
        assert!(was - sank > 1.0, "a full load did not sink at all, so this proves nothing");
        assert!(
            was - held < 0.35,
            "three seconds in the pack cost {} blocks of depth, against {} without treading",
            was - held,
            was - sank
        );
        // **And it is a hold, not a lift.** A player who could rise by
        // opening their pack would have a free way out of the decision that
        // sinking under a load exists to pose.
        assert!(held <= was + 1e-3, "opening the pack carried a loaded swimmer upward to {held} from {was}");
    }
}

/// How deep the water has to be before walking becomes swimming.
///
/// Waist deep. Below it the feet are still on the floor and the player
/// is *wading*: ordinary walking, slowed by what they are pushing
/// through. Above it there is more water than legs, and nothing to push
/// against.
const SWIM_DEPTH: f32 = PLAYER_HEIGHT * 0.5;

/// **A single cell of water has to stay a ford, and the margin is two
/// centimetres.**
///
/// A player standing on the floor of a cell of water is
/// `1.0 - fluid::SURFACE_DROP` = 0.88 deep in it -- whatever the flow
/// simulation thinks that cell holds, because every cell of water is
/// drawn and collided at one height on purpose (see
/// `fluid::surface_height`). `SWIM_DEPTH` is 0.90. Six hundredths of a
/// block is the whole of what keeps a brook from being something you
/// have to swim across.
///
/// Nothing else says so, and the three constants that decide it live in
/// three files. Raise `SURFACE_DROP` to 0.10, shorten `PLAYER_HEIGHT`,
/// or take this fraction below a half, and every ford in the world
/// quietly becomes a lake: the player stops being grounded in
/// ankle-deep water, the jump key turns into a stroke, and crossing a
/// stream carries them off their feet. Nobody would connect that to the
/// constant they touched, so it is caught here -- at compile time,
/// where it cannot be filtered out of a test run.
const _: () = assert!(
    1.0 - primitive_shared::fluid::SURFACE_DROP < SWIM_DEPTH,
    "a single cell of water is now deeper than SWIM_DEPTH: every ford has become a lake",
);

/// **A swimmer lies along the water, and so does the collider.** The
/// figure has been drawn face down at the water line for a long while
/// (`player_pose`, `Posture::Swimming`), and the body that hit things was
/// still a man standing in the lake: legs a block and a half deep that
/// caught on every shelf under the surface, so a swimmer stopped short of
/// a shore with open water in front of the face, and a gap a block high
/// under a raft or into a flooded cave was a wall. "Во время плавания
/// менять коллизию игрока, чтобы он принимал горизонтальное положение".
///
/// **The top of the body, not a body moved.** The collider keeps its crown
/// where it was and gives up everything under the chest: `SWIM_BODY` deep,
/// round the eye and the back the figure draws at the surface. The feet
/// stay where buoyancy, the drowning check, the anti-cheat and everybody
/// else's picture of this player already read them -- a point under the
/// swimmer that may be inside the bed of a shallow, which is where a
/// swimmer's legs trailing behind them would be if they had any length.
/// The other way, moving the feet up to the belly on the frame a body
/// lies down, was weighed and is worse: the feet would jump a block and
/// more each way (the anti-cheat bills a jump that size as speed), and
/// every server reading of `feet + EYE_HEIGHT` -- breath, the sky, a hit
/// -- would have to learn the posture to stay true.
///
/// `UPRIGHT` and `LYING` are the collider's span over the feet; see
/// [`Player::lying_along`] for when a body lies down and gets up, and
/// [`Player::crouched`] for `CROUCHED`.
const SWIM_BODY: f32 = 0.6;
const LYING_ALONG: f32 = PLAYER_HEIGHT - SWIM_BODY;

/// **Where the collider starts and ends over the feet**: its floor and its
/// crown.
///
/// **A span and not a floor alone.** It was one number -- how far over the
/// feet the box began -- because the only other body there was was the
/// swimmer's, whose crown stays where it was and whose legs are given up
/// (`SWIM_BODY`). A crouch is the other way round: the feet stay on the
/// ground and the crown comes down (`geometry::CROUCH_HEIGHT`). A second
/// flag beside the floor was weighed and refused: every sweep, push-out and
/// stand-up check would have had to be handed both and to combine them the
/// same way, and the one that forgot would be a crouched body that cannot
/// go under the gap it fits.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Span {
    low: f32,
    high: f32,
}
const UPRIGHT: Span = Span { low: 0.0, high: PLAYER_HEIGHT };
const LYING: Span = Span { low: LYING_ALONG, high: PLAYER_HEIGHT };
const CROUCHED: Span = Span { low: 0.0, high: primitive_shared::geometry::CROUCH_HEIGHT };

/// How long the eye takes to go down into a crouch or up out of one, as the
/// time constant of an exponential ease, in seconds.
///
/// **Eased and not snapped**: the body's box changes in one step -- it has
/// to, or a crouch under a lintel would be half a frame inside it -- but an
/// eye that dropped a third of a block in one frame reads as the floor
/// giving way. A tenth of a second is a knee bending.
const CROUCH_EASE_SECONDS: f32 = 0.1;

/// How steeply down a stroke has to be aimed, as the sine of its angle
/// under the level, for the swimmer to be diving rather than swimming at
/// what is in front of them: about nine degrees. A look held level, or a
/// little under it as a player's is at rest, still climbs a bank
/// (`move_axis`); one turned down at the water is going under.
const DIVING_SLOPE: f32 = 0.15;

/// How slowly you wade when the water is as deep as it can be and still
/// be walked through.
const WADE_SPEED: f32 = 0.45;

/// How much of a jump's take-off the water takes from a body standing in it
/// waist deep. See [`Player::wade_jump`] for why a tenth.
const WATER_JUMP_LOSS: f32 = 0.1;

/// How much of the player ends up under the surface once they have
/// settled with nothing pressed.
///
/// The eyes are at 1.62 and the crown at 1.8, so this floats a player
/// with their head clear of the water by a hand's breadth. It has to
/// clear `EYE_HEIGHT` by more than the surface moves about, or a
/// floating player's view dips under and the fog flickers on and off.
const FLOAT_SUBMERSION: f32 = 1.5;

/// How hard a fully submerged player is pushed upward, net of gravity.
///
/// About a metre a second once drag has settled it: enough that falling
/// in and doing nothing brings you back to air, never so much that the
/// water reads as a lift.
const RISE_ACCEL: f32 = 4.0;

/// Buoyancy per unit of submerged fraction, and the gravity it works
/// against.
///
/// Derived from the two numbers above rather than tuned beside them.
/// Tuned beside them they drift apart, and the pair has to cancel at
/// `FLOAT_SUBMERSION` *exactly*: a few percent out and a floating
/// player creeps up out of the water or sinks under it, slowly enough
/// that it looks like a bug in something else entirely.
const BUOYANCY: f32 = RISE_ACCEL * PLAYER_HEIGHT / (PLAYER_HEIGHT - FLOAT_SUBMERSION);

/// How long a body takes to kick most of a sink out of itself once the
/// client has taken its keys away. See [`Player::treading`].
///
/// A third of a second: fast enough that opening a pack a metre down does
/// not cost another metre, slow enough that it reads as a body arresting
/// itself rather than as the game freezing one axis. Instant would be the
/// second of those, and would also mean a dive interrupted by the
/// inventory key stops dead in open water, which no body does.
const TREAD_SECONDS: f32 = 0.35;
// The downward half of the pair used to be its own constant,
// `WATER_GRAVITY = -BUOYANCY * FLOAT_SUBMERSION / PLAYER_HEIGHT`. It is
// gone because the resting depth is no longer fixed: a load moves it
// (see the buoyancy term in `update`), so the pair cancels at a depth
// that is worked out per tick rather than baked into a second constant
// that could only ever describe the empty-handed case.

/// How fast a fully submerged body rises once it has stopped
/// accelerating, in blocks per second.
///
/// A metre and a bit. The figure the comment on [`RISE_ACCEL`] has
/// always claimed -- and it is *enforced* now rather than hoped for,
/// because the drag coefficient below is derived from it.
const RISE_SPEED: f32 = 1.25;

/// Water's resistance, as **v-squared per block**.
///
/// **The single change that made water stop feeling like a menu.** It
/// used to be `velocity *= 0.02^dt` -- ninety-eight per cent of your
/// speed gone every second, in proportion to the speed you had. Two
/// things follow from that and both of them are wrong:
///
/// * **Drag proportional to velocity has no scale.** Moving slowly is
///   resisted exactly as hard, in proportion, as moving fast, so water
///   never feels *thick* -- it feels like a low ceiling on speed.
///   Real fluid drag at any speed a body swims at goes as the square,
///   which is why a slow stroke is nearly free and a fast one is not.
/// * **At ninety-eight per cent a second you stop dead.** Let go and
///   you are motionless in a fifth of a second. Nothing with mass does
///   that in water; the glide is most of what swimming *is*.
///
/// The vertical figure is not chosen, it is derived: it is the drag
/// that makes a submerged body settle at [`RISE_SPEED`] against
/// [`RISE_ACCEL`]. Sideways is far lighter, because a body pushed
/// along its own length is a great deal more slippery than one pushed
/// broadside -- and because that is where the glide lives.
/// ...and the **linear** half of the same law, which dominates when
/// barely moving.
///
/// Real drag is the sum of two terms, and leaving either one out breaks
/// something specific. Without the linear term a body in water never
/// actually stops -- a v-squared law decays as `1/t`, so a floating
/// player bobs on the buoyancy spring for ever with nothing to damp it,
/// which is precisely what the settling test caught the moment the
/// quadratic law went in on its own.
///
/// The vertical figure is the one that matters: buoyancy is a spring
/// (see [`BUOYANCY`]) and this is its damper. At two it puts the
/// damping ratio near a third, so a body dropped in settles in about
/// three seconds instead of nodding indefinitely.
const WATER_LINEAR_VERTICAL: f32 = 2.0;
const WATER_LINEAR_SIDEWAYS: f32 = 1.0;

/// The quadratic half. Derived so that the two together settle a
/// submerged body at [`RISE_SPEED`] against [`RISE_ACCEL`], which is
/// what makes that constant a statement rather than a wish.
const WATER_DRAG_VERTICAL: f32 =
    (RISE_ACCEL - WATER_LINEAR_VERTICAL * RISE_SPEED) / (RISE_SPEED * RISE_SPEED);
const WATER_DRAG_SIDEWAYS: f32 = 0.35;

/// How hard a swimmer pulls, per unit of the speed they are pulling
/// toward. A fifth of a second to full speed, against the ground's
/// twelfth: the difference between pushing off something and pulling
/// against nothing.
///
/// **Up from three, and diving is why.** A stroke has to beat buoyancy
/// *and* drag to go downward, and with a real drag law those two
/// together come to about twelve blocks a second squared -- so at three
/// a diver settled at eight tenths of a block a second and the bottom
/// of a lake stopped being somewhere you could get to. This is what a
/// swimmer can actually pull; the top speed is still
/// [`WATER_MOVE_FACTOR`]'s to set, because `swim` caps at it.
const SWIM_ACCEL: f32 = 5.0;

/// Top swimming speed, as a fraction of walking speed.
///
/// **Down from 0.55, and the drag is why.** At 0.55 this was a target
/// the old drag never let anybody reach -- water took ninety-eight per
/// cent of your speed every second, so the number in the constant and
/// the speed on the screen were different things. With a drag that
/// leaves room to move, the target became the answer, and swimming came
/// out *faster than wading*: a body with its feet on the bottom
/// overtaken by one with nothing to push against.
///
/// Two fifths is about what a fast swimmer does against a runner, and
/// it restores the order the three regimes have to be in -- path,
/// ford, lake.
const WATER_MOVE_FACTOR: f32 = 0.38;

/// Upward acceleration from holding jump under water, and the speed it
/// tops out at.
///
/// Acceleration rather than an assignment: setting the velocity made
/// the stroke a step change, so tapping jump under water jerked. The
/// cap is what stops it from becoming a launch.
const SWIM_STROKE_ACCEL: f32 = 12.0;
const SWIM_UP_SPEED: f32 = 3.0;

// **Water has no speed limit of its own any more, and that is the
// point.** There used to be one at three blocks a second, and it was
// doing two jobs: stopping a long fall carrying somebody through the
// bed of a shallow lake, and -- in practice -- being the only reason
// water slowed anybody down at all.
//
// Quadratic drag does the first properly. Speed decays as `e^(-k x)`,
// so how deep you go is set by how fast you arrived, which is what
// entering water is; a clamp made a step off a kerb and a fifty-block
// fall reach the same depth. And air already bounds the worst case at
// `TERMINAL_VELOCITY`, which the collider has always survived, so there
// is nothing left for a second clamp to guard against.

/// How fast a swimmer pressed against something rises along it.
///
/// **This is how you get out of a lake.** A swimmer is never grounded,
/// so the step-up that walks a player over a kerb never fires for them:
/// the bank of a river is a wall to somebody in it, and the only way
/// out was to hold jump until you cleared the top and then swim
/// forward, which nobody discovers by accident. Swimming into something
/// now climbs it -- and cannot become a way to climb *anything*,
/// because it stops the moment the player is no longer swimming, which
/// is to say at the surface.
const LEDGE_CLIMB_SPEED: f32 = 3.0;

/// **How fast a body is stepped out of its heels' way**, blocks a
/// second (`Player::out_of_the_heels_way`): under half a walk, so a turn with
/// the back to a wall is a shuffle off it rather than a shove -- the quarter
/// of a block a figure on its feet needs takes an eighth of a second, the
/// half a crouch needs a quarter, and meanwhile what of the figure is still
/// in the wall is drawn over it as it was before there were heels
/// (`OwnBody::leave_out_the_buried`). Not chosen by eye against a faster
/// and a slower one: it is the pace the scenarios hold the step to
/// (`scenario::heels_tests`). Inside every budget the anti-cheat keeps: a
/// crouch's three blocks a second (`anticheat::FASTEST_CROUCH`) and backing
/// off's 5.2 (`anticheat::BACKING_SPEED`), which a step out at a slant to the
/// facing is billed to.
const HEELS_STEP_SPEED: f32 = 2.0;
/// How fast a player walks, in blocks a second.
///
/// **Five and a half was a run, and the whole game was played at it.**
/// A block is a metre here, so 5.5 m/s is a fast jog and the sprint on
/// top of it was 8.8 -- which is roughly the world record for the
/// hundred metres, held indefinitely, while carrying eighty kilograms
/// of rock. The consequence was not that anybody complained about the
/// number; it was that distance stopped meaning anything. A hill you
/// can be on top of in nine seconds is not a hill you decide to climb,
/// and a world crossed at a sprint is a world with no middle distance
/// in it -- which is where every mechanic in this game lives: the walk
/// to the ore, the walk back to the tannery, the choice to camp rather
/// than push on.
///
/// **4.3 is the number, and it is chosen rather than halved.** It is
/// still faster than a person really walks, because a game where the
/// meadow takes as long to cross as a real meadow is a game nobody
/// plays; it is slow enough that the ground has size again. Below about
/// four the controls start to read as sticky rather than heavy, which
/// is the failure at the other end and the reason this is not 3.
///
/// Everything downstream of it is a ratio and needed no change: the
/// anti-cheat ceiling (9 b/s) keeps its headroom, load slows you by a
/// fraction of this, and the animals are compared against it through
/// `animals::NOMINAL_SPRINT_SPEED` -- which is derived from this and
/// the sprint multiplier and has to be updated with them.
#[allow(dead_code)] // fallback used by tests and by callers without a settings file
pub const DEFAULT_MOVE_SPEED: f32 = 4.3;

/// How much faster sprinting is than walking.
///
/// Half again, so a sprint is 6.45 blocks a second -- a hard run rather
/// than the flat-out 8.8 it used to be. The gap matters more than
/// either number: sprinting has to be visibly worth the food it burns
/// (see `body::SPRINT_THIRST_PER_SECOND`) and must not be the speed a
/// player simply travels at, which is what a 1.6 multiplier on a fast
/// walk had made it.
///
/// Bounded by the server: the anti-cheat allows 9 blocks per second
/// horizontally, which leaves plenty of headroom for the lag spikes the
/// limit exists to tolerate. Raising this without raising
/// `max_horizontal_speed` would get sprinting players rubber-banded.
pub const SPRINT_MULTIPLIER: f32 = 1.5;

/// How far off straight ahead a sprint may still go, as the cosine of the
/// angle between the way the keys walk and the way the body faces: sixty
/// degrees either side.
///
/// **A run is forwards.** The sprint key used to multiply whatever the keys
/// asked for, so a player backing away from a boar did it at a full run --
/// faster than the boar, eyes on it the whole way, which made "run or fight"
/// a choice with no cost on the running side. Backwards and straight to the
/// side are a walk now, whatever is held; forward and the diagonals ahead
/// (forty-five degrees, well inside the sixty) still run, because a runner
/// leans into a bend without turning round to take it.
///
/// Rejected: **a multiplier that fades with the angle** (a full sprint
/// ahead, half of one at the side). It is smoother and it is a number the
/// player cannot read: a sidestep at five and a third blocks a second is
/// neither the walk nor the run, and the boar's 6.1 is measured against
/// the run. A gate is a rule a player learns in one try.
///
/// **The server holds it too** (`anticheat::BACKING_SPEED`): a move more
/// than this far off the facing is billed against a walk and a fifth, as a
/// budget a second and a half deep -- a mouse flick or a jump turned round
/// in the air carries a run backwards for a moment, and a per-sample angle
/// test would correct exactly those honest players. It was left out at
/// first for that reason; the owner asked for it, and the budget is the
/// form of it that does not rubber-band anybody.
pub const SPRINT_ARC_COS: f32 = 0.5;

/// Whether a wish to move along `wish` may be a sprint, with `ahead` the way
/// the body faces -- both read flat. Nothing asked is no sprint.
pub fn sprints_toward(wish: Vec3, ahead: Vec3) -> bool {
    let wish = Vec3::new(wish.x, 0.0, wish.z);
    let ahead = Vec3::new(ahead.x, 0.0, ahead.z).normalize_or_zero();
    let length = wish.length();
    length > 1e-4 && wish.dot(ahead) / length > SPRINT_ARC_COS
}

// --- ground movement ---
//
// Velocity used to be assigned straight from the input direction, which
// meant the player reached full speed and stopped dead within one frame,
// and -- the part that mattered -- could do that in mid-air. Steering
// with no ground under you was as effective as steering on it, so a jump
// was a free change of direction and a free change of speed.
//
// The model here is the standard one: friction bleeds speed off, and an
// acceleration step tops it back up toward what the player asked for,
// but only up to a cap on how fast they may go *in that direction*.
// Everything interesting falls out of choosing different caps for ground
// and air.

/// How hard the player accelerates on the ground, per unit of desired
/// speed.
///
/// **Eleven rather than fourteen, and it is the other half of making
/// the walk feel like a walk.** Fourteen brought a standing player to
/// full speed inside a tenth of a second, which is not walking, it is
/// a switch; the body reads as weightless whatever its top speed is.
/// At eleven it takes about a fifth of a second -- still immediate to
/// the hand, and long enough that starting to move is a thing that
/// happens rather than a state change. Much below this and the controls
/// go soft, which is the failure this number is bounded by at the
/// bottom.
///
/// **It must stay above `GROUND_FRICTION`, and that is not a matter of
/// taste.** Friction and acceleration are integrated one step at a
/// time; while acceleration wins, the player reaches the speed cap and
/// is *clamped* there, which is the same number at every frame rate.
/// Drop it below friction and there is no clamp any more -- the two
/// balance somewhere short of the cap, and where they balance depends
/// on the size of the step. The first attempt at this change set 11
/// against a friction of 12 and the two frame-rate independence tests
/// went red immediately: a running jump carried 4.49 blocks at 144 Hz
/// against 4.73 at 60. So both numbers came down together.
const GROUND_ACCEL: f32 = 11.0;
/// Speed bled off per second while standing on something.
///
/// Lowered with `GROUND_ACCEL` and for two reasons: the ordering above
/// has to hold, and a heavier walk that stopped dead would be a body
/// with mass in one direction only.
const GROUND_FRICTION: f32 = 9.0;
/// Acceleration available in mid-air.
const AIR_ACCEL: f32 = 8.0;
/// The cap that stops mid-air acceleration.
///
/// This is a limit on the component of velocity *along the direction the
/// player is asking for*, not on total speed. Jump while sprinting and
/// your forward speed is already far past it, so pressing forward adds
/// nothing: momentum is preserved and cannot be added to. Press sideways
/// and you can still nudge the arc, because sideways speed starts near
/// zero. That is the difference between steering and accelerating.
const AIR_CONTROL_SPEED: f32 = 1.6;

/// How long a flying player takes to reach the speed they asked for, or
/// to come back to rest, as a time constant in seconds.
///
/// **Flight steers toward a velocity rather than being pushed and
/// dragged**, which is a real difference and not a shortcut. Walking is
/// a body: an acceleration fights a friction, and where the two balance
/// *is* the top speed -- which is why `move_speed` and `GROUND_FRICTION`
/// have to be chosen together. Flight has no ground to push off and
/// nothing to rub against, so the same construction gives an
/// equilibrium that has nothing to do with the number anybody typed. It
/// was tried, and `/fly 12` flew at eight.
///
/// So the target velocity is the answer and this is only how quickly it
/// is approached. Eighty milliseconds reaches nineteen twentieths of it
/// in a quarter of a second, in both directions: immediate to a player,
/// and not so immediate that a stop is a wall.
const FLY_RESPONSE_SECONDS: f32 = 0.08;

/// Vertical speed while flying, as a fraction of the horizontal one.
///
/// Below one, because a player looking straight down and holding
/// descend should not outrun their own render distance.
const FLY_CLIMB_FACTOR: f32 = 0.8;

/// What the client flies at until a server says otherwise.
///
/// Only ever used if a `Flight` message arrives with a speed that makes
/// no sense; the granting side always names one. See
/// `protocol::ServerMessage::Flight`.
pub const DEFAULT_FLY_SPEED: f32 = 12.0;

/// What the collider asks of the world: a column of cells, or one cell
/// (the engine's [`Cells`], which the sweep walks), and the two things only
/// this game's player asks besides.
///
/// A trait rather than the chunk store itself so that the same sweep can be
/// run against the store as it is (the tests, which stand near zero) and
/// against the store seen from beside the player ([`Local`]), which is what
/// `update` does.
pub trait Solids: Cells {
    /// A raft, as this view of the world measures it.
    fn deck(&self, deck: &primitive_shared::raft::Body) -> primitive_shared::raft::Body {
        *deck
    }
    /// How far this view's cells are moved off the world's, (x, z): what a
    /// cell is added to name the world cell a shape is hashed from.
    fn frame(&self) -> (i32, i32) {
        (0, 0)
    }
    /// The water a holder at this cell holds beside its block, in eighths
    /// (`primitive_shared::held`): nought where the view knows of none.
    fn held(&self, _x: i32, _y: i32, _z: i32) -> u8 {
        0
    }
    /// **The cell as a body in it meets it** (`held::as_water`): `block`, or
    /// the water it holds standing in for it. What the client's swimming,
    /// wading and view under water read -- the same answer the server's
    /// breath and anticheat read through `World::wet_block`, or a swimmer
    /// in a flooded campfire's ring is corrected for floating in the air.
    /// The layer is asked only of a holder.
    #[inline]
    fn as_water(&self, x: i32, y: i32, z: i32, block: primitive_shared::types::BlockId) -> primitive_shared::types::BlockId {
        if primitive_shared::held::holds(block) {
            primitive_shared::held::as_water(block, self.held(x, y, z))
        } else {
            block
        }
    }
}

impl Cells for ChunkManager {
    type Column<'a> = crate::logic::chunk_manager::Column<'a>;
    #[inline]
    fn column(&self, bx: i32, bz: i32) -> Option<crate::logic::chunk_manager::Column<'_>> {
        ChunkManager::column(self, bx, bz)
    }
    #[inline]
    fn block_at(&self, x: i32, y: i32, z: i32) -> Option<primitive_shared::types::BlockId> {
        ChunkManager::block_at(self, x, y, z)
    }
}

impl Solids for ChunkManager {
    fn held(&self, x: i32, y: i32, z: i32) -> u8 {
        self.held_water(x, y, z)
    }
}

impl CellColumn for crate::logic::chunk_manager::Column<'_> {
    #[inline]
    fn block(&self, y: i32) -> primitive_shared::types::BlockId {
        crate::logic::chunk_manager::Column::block(self, y)
    }
}

/// The chunk store seen from the corner of the block the player is in.
///
/// ## The failure
///
/// "на больших координатах начинаются проблемы с движением". The feet were
/// an `f32` in world space, and an `f32` a million blocks out has neighbours
/// 0.0625 apart; at two million, 0.125; at ten million, a whole block. Every
/// frame adds a velocity times a sixtieth of a second to that, and the sum
/// rounds to the grid: a sneak of 0.065 a frame at two million blocks is
/// either nothing or 0.125, so the player stood still or ran at twice the
/// pace. The collider was worse. `CONTACT_SKIN` is a ten-thousandth of a
/// block, a player is 0.3 either side of their middle, and a wall's face is
/// a whole number -- none of which the numbers could say out there, so a
/// wall was met a sixteenth early or late and `escape_solids` flung the
/// player out of walls they had only rounded into.
///
/// ## What is done instead
///
/// The position is kept in `f64` ([`Player::position`]), and a move is
/// worked out in a frame whose corner is the whole block under the feet:
/// the feet become a number between nought and one, the cells are asked for
/// by their offset from the corner, and a block's box -- which depends on
/// the block and never on where it is (`geometry::block_box` only adds the
/// cell) -- comes back as small numbers too. Height is left as it is: it
/// never leaves a few hundred.
///
/// Weighed:
///
/// * *Every position in physics an `f64`.* The collider, the sweep, the
///   step and the escape would each be rewritten in a second float type,
///   and the boxes `geometry` hands over are `f32` already -- in world
///   space, which is exactly where they cannot be precise.
/// * *A frame per session, moved when the player strays far.* Every piece
///   of client state measured in it would have to move with it, and a
///   piece that was forgotten would be a teleport.
/// * **A frame per move (chosen).** Nothing outside `update` ever sees it,
///   so nothing outside can be left in the wrong one.
pub struct Local<'a> {
    chunks: &'a ChunkManager,
    x: i32,
    z: i32,
}

impl<'a> Local<'a> {
    /// The frame whose corner is the block `feet` stands in.
    pub fn around(chunks: &'a ChunkManager, feet: DVec3) -> Self {
        Self { chunks, x: feet.x.floor() as i32, z: feet.z.floor() as i32 }
    }

    /// A world position, measured from the corner.
    #[inline]
    pub fn local(&self, world: DVec3) -> Vec3 {
        Vec3::new((world.x - f64::from(self.x)) as f32, world.y as f32, (world.z - f64::from(self.z)) as f32)
    }

    /// A position measured from the corner, back in the world.
    #[inline]
    pub fn world(&self, local: Vec3) -> DVec3 {
        DVec3::new(f64::from(self.x) + f64::from(local.x), f64::from(local.y), f64::from(self.z) + f64::from(local.z))
    }

}

impl Cells for Local<'_> {
    type Column<'a> = crate::logic::chunk_manager::Column<'a> where Self: 'a;
    #[inline]
    fn column(&self, bx: i32, bz: i32) -> Option<crate::logic::chunk_manager::Column<'_>> {
        self.chunks.column(bx + self.x, bz + self.z)
    }
    #[inline]
    fn block_at(&self, x: i32, y: i32, z: i32) -> Option<primitive_shared::types::BlockId> {
        self.chunks.block_at(x + self.x, y, z + self.z)
    }
}

impl Solids for Local<'_> {
    /// A raft, moved into the frame.
    fn deck(&self, deck: &primitive_shared::raft::Body) -> primitive_shared::raft::Body {
        primitive_shared::raft::Body {
            x: deck.x - f64::from(self.x),
            z: deck.z - f64::from(self.z),
            ..*deck
        }
    }
    fn frame(&self) -> (i32, i32) {
        (self.x, self.z)
    }
    fn held(&self, x: i32, y: i32, z: i32) -> u8 {
        self.chunks.held_water(x + self.x, y, z + self.z)
    }
}

pub struct Player {
    /// Feet position (bottom-centre of the collider), world space.
    ///
    /// **`f64`, and nothing that moves the player is done in it.** A body
    /// a million blocks out is a number whose `f32` neighbours are six
    /// centimetres apart, so a position kept in `f32` walks on a grid:
    /// see [`Local`] for what that did and where the arithmetic happens
    /// instead.
    pub position: DVec3,
    /// The feet measured from the corner of the frame `update` is working
    /// in. Only meaningful inside `update`; see [`Local`].
    at: Vec3,
    /// Other players' feet in that frame, kept to be refilled rather than
    /// allocated every frame.
    others: Vec<Vec3>,
    pub velocity: Vec3,
    pub grounded: bool,
    pub move_speed: f32,
    /// How far up the player the water comes, in blocks, capped at their
    /// own height.
    ///
    /// **The one measurement everything about water is derived from.**
    /// It used to be three independent samples answering three
    /// yes-or-nos, which is the same thing only while every cell of
    /// water is full to the brim: a cell can hold an eighth now, so
    /// "there is water at my feet" and "I am in water" stopped being
    /// the same statement. A depth answers both, and buoyancy needs it
    /// anyway.
    pub submersion: f32,
    /// Any part of the collider is in water. Wading counts.
    pub in_water: bool,
    /// There is more water than legs: no walking, only swimming.
    pub swimming: bool,
    /// The body lies along the water, and only its top half-metre collides
    /// (`LYING_ALONG`).
    ///
    /// **Lying down is asked of the bed under the swimmer, not of the
    /// feet**: once a body lies along the water its feet are a point that
    /// may be inside a shallow's sand, and asked of them the water is as
    /// deep as the swimmer is tall to the last stroke onto the beach. So a
    /// body lies down where the water is over a wader's waist *from the
    /// bottom* and gets up where it is not -- the shallows of a shore, a
    /// ford -- and only where there is room over the bed to stand: in a
    /// flooded tunnel a block high it swims on.
    pub lying_along: bool,
    /// **The crouch key is down** (toggled: see `frame::body`), as whoever
    /// drives this body says. What the body *is* is [`Player::crouched`]:
    /// asked for, a body crouches at once; let go, it stands only where
    /// there is room to.
    pub crouch_wanted: bool,
    /// **Crouched**: the collider [`CROUCHED`] high, the pace a third of a
    /// walk (`geometry::CROUCH_SPEED_SHARE`) and no sprint.
    ///
    /// **Never in water past the waist, never flying**: a swimmer lies along
    /// the water instead (`lying_along`), and a crouch there would be a body
    /// folded under the surface for no reason a player could see. **Stays
    /// down under a low roof** even with the key let go -- standing up into
    /// a slab is a head inside it -- and comes up the frame there is room.
    pub crouched: bool,
    /// How far down into the crouch the eye has gone, 0 standing to 1
    /// crouched, eased (`CROUCH_EASE_SECONDS`). See [`Player::eye_drop`].
    crouch_ease: f32,
    /// What the server was last told of [`Player::crouched`]
    /// (`take_crouch_change`).
    crouch_told: bool,
    /// This frame's stroke is aimed down into the water (`DIVING_SLOPE`):
    /// a diver going down a wall, who is not climbing it. See
    /// `move_axis`'s ledge climb.
    diving: bool,
    /// The head is under water (drives the underwater fog).
    pub submerged: bool,
    /// Multiplier on walking and sprinting speed, from carried weight.
    ///
    /// Applied here rather than by scaling `move_speed` directly,
    /// because `move_speed` is the player's *setting* and overwriting it
    /// with a derived value means the setting is gone the moment
    /// anything recomputes it.
    pub speed_scale: f32,
    /// Snowshoes on the feet: a drift is walked over rather than waded
    /// (`types::surface_drag_shod`). Set beside `speed_scale`, from the same
    /// equipment, by whoever drives this body.
    pub snowshoes: bool,
    /// How much of the water's lift the player still gets, 1 (bobs) to
    /// 0 (goes straight down).
    ///
    /// **The same number the server drowns them by**: it comes from
    /// `load::buoyancy` off the same carried weight `speed_scale` comes
    /// from, and it is set beside it (`lib.rs`). A client that floated
    /// while the server thought the player was on the bottom would be a
    /// player drowning at the surface.
    pub buoyancy: f32,
    /// Whether the last `update` actually pushed off the ground.
    ///
    /// Not the same question as "was the jump key down", which is what
    /// the caller already knows: a jump is refused in mid-air, and
    /// swimming up is not a jump at all. Stamina is billed for the ones
    /// that happened, for the same reason the sprint is -- being charged
    /// for a jump that physics refused is the kind of thing a player
    /// notices and cannot explain.
    pub jumped: bool,
    /// How far the view is still behind the feet after a step up or
    /// down. See `STEP_SMOOTHING_SECONDS` and [`StepEase`].
    step_lag: StepEase,
    /// The feet walked off an edge without jumping and have not landed
    /// yet: their drop is eased into the view. See the end of `step`.
    stepping_off: bool,

    /// Gravity does not apply, and the player moves where they point.
    ///
    /// **Granted by the server and never by the client.** The client
    /// does not decide this and cannot: it is set by
    /// `protocol::ServerMessage::Flight` and by nothing else, and the
    /// anti-cheat on the other end is what makes that statement mean
    /// something. See that message for why a mode that changes the
    /// client's own physics is not a hole in an authoritative model.
    pub flying: bool,

    /// How fast, in blocks per second, when flying. Server-supplied.
    pub fly_speed: f32,

    /// What the player is asking flight to do vertically this frame:
    /// `1.0` up, `-1.0` down, `0.0` hold. Ignored unless `flying`.
    ///
    /// A field set before `update` rather than an eighth argument to it,
    /// for the same reason `speed_scale` above is one: it means nothing
    /// in the fifty-odd calls that are not flying, and an argument that
    /// is `false` at every call site but one is noise at all of them.
    pub climb: f32,

    /// The rafts near enough to stand on, as they are this frame.
    ///
    /// **A floor that is not in the chunks.** A raft's deck moves and turns,
    /// so it cannot be cells, and the sweep that walks the player through
    /// cells cannot see it (see `raft` for why a raft is a body). What it
    /// gets instead is a floor test after the vertical move: feet over a deck
    /// and at or a little under its top are put on it (`stand_on_decks`).
    /// Set before `update`, like `climb`, and for the same reason: it means
    /// nothing in the calls that are not near water.
    pub decks: Vec<primitive_shared::raft::Body>,

    /// Whether the *client* has taken the movement keys away this frame --
    /// a screen is open, the game is paused -- rather than the player
    /// having let go of them.
    ///
    /// ## The trap this closes
    ///
    /// A player reported that with the breath meter running they could not
    /// get at their pack. They could open it; what they could not do was
    /// survive doing so. A loaded swimmer sinks (`load::buoyancy`, and the
    /// spring in `update`), and the only way to stop being a loaded swimmer
    /// is to open the pack and drop something -- which zeroes the wish
    /// direction and releases every key (`InputState::release_all`), so the
    /// seconds spent deciding what to throw away are seconds spent sinking
    /// faster into the thing being escaped. **The trouble was never that a
    /// loaded player sinks. It is that the one way out was itself the
    /// fastest way down.**
    ///
    /// So a body whose keys have been taken treads water: it holds the depth
    /// it is at instead of settling to the depth its load asks for. A person
    /// rummaging in a bag in deep water is not holding still, and this is
    /// what "not holding still" is worth.
    ///
    /// **It is a hold, not a lift**, and that is the whole of why the
    /// mechanic survives. Nobody rises by opening their pack, nobody travels
    /// with it open, and the breath meter runs the entire time. What it buys
    /// is that the decision costs what it takes to make, and not more.
    ///
    /// Rejected: leaving the keys live under an open screen, so a swimmer
    /// could keep stroking while sorting. It puts every key back in two
    /// places at once -- W is a stroke and the letter W in the search field
    /// beside the recipe list -- for a fix that is about one axis.
    /// Rejected too: a quick drop with no screen. That exists already
    /// (`Action::Drop`), and it throws away whatever is in hand rather than
    /// whatever is heaviest, which is the choice the player opened the pack
    /// to make.
    pub treading: bool,

    /// **The figure behind the eye**, as the eye's own body is drawn this
    /// frame (`OwnBody::heels`): which way it faces and whether it is
    /// crouched, or nothing where no figure stands behind the eye -- the
    /// body not drawn, in bed, astride, downed, seated. Set before `update`,
    /// like `climb`.
    ///
    /// **Part of the player** (`primitive_shared::heels`): a move backward
    /// stops where the figure's heels and back meet a wall
    /// (`Heels::travel`), and a turn that puts them in one steps the body
    /// out of it (`out_of_the_heels_way`). Not swimming, lying along
    /// the water or flying, whatever is set: the figure is not stood back
    /// behind the eye there (`own_body::PRONE_BACK`), or not on its feet.
    pub heels: Option<primitive_shared::heels::Heels>,

    /// Which way the water the player is in is running, in blocks a second
    /// as (x, z): a river's current (`WorldGen::river_current`), asked of
    /// the generator by the frame before `update`, like `decks`. Nothing
    /// outside a river.
    ///
    /// **A swimmer is carried; a wader is not.** The stroke and the water's
    /// drag are both measured against the moving water rather than against
    /// the ground -- the argument `raft::step` makes for a hull -- so a body
    /// nobody is swimming ends up going where the river goes, and a swimmer's
    /// own speed is added to it: across a lazy reach they drift a few metres
    /// downstream and land on the far bank, and against a rapid faster than
    /// they swim they go backwards however hard they try. Feet on the bottom
    /// are not swimming (`swimming`), so a ford is exactly the place a river
    /// can be walked across whatever it is doing, and that is the decision a
    /// river puts to a player: where to cross, not whether.
    ///
    /// Rejected: a push added to the velocity every frame, the way a wind
    /// would be. Against drag that is quadratic in the speed through the
    /// water it has no fixed point at the river's speed -- a drifting body
    /// ran at a fraction of the current and a swimmer with the current at
    /// more than both together, depending on the frame rate.
    pub current: (f32, f32),

    /// **A python's coils round this body** (`ServerMessage::Held`): where it
    /// is held and how far from there it may go. `update` keeps the body
    /// inside them, and a body pressing out against them is straining
    /// (`take_struggle`), which is what the server is told.
    ///
    /// **Kept here, not by the server putting the body back.** It used to be
    /// the server alone: the client walked on as though nothing held it, got
    /// a block out, and was moved back -- four or five `PositionCorrection`s
    /// a second for as long as the hold lasted, each a snap of most of a
    /// block, and the friend watching saw the same jerking. The server still
    /// puts back a body that is well past the hold, for a client that does
    /// not keep to it.
    ///
    /// Rejected: the walk refused outright while held, the body frozen. The
    /// coils give a little and the body twists in them; a player who can
    /// move a step and is stopped there feels held, and one whose keys do
    /// nothing at all thinks the game has hung.
    pub coils: Option<Coils>,
    /// **The Rust mods' chain over [`Player::update`]**
    /// (`rustmod::player_step`), or `None` -- which is every player whose
    /// client runs no mod that wraps the step, and which costs the step one
    /// test of a pointer. On the body rather than in a static because a
    /// process holds more than one client (two players in a scenario), and
    /// one of them turning gravity down must not turn it down for the
    /// other.
    pub chain: Option<std::sync::Arc<crate::rustmod::player_step::Hook>>,
}

/// A python's hold on the player, as the server last said it: see
/// [`Player::coils`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Coils {
    /// Where the body is held, feet.
    pub at: DVec3,
    /// How far from `at` it may go, across the ground, in blocks.
    pub reach: f32,
    /// How much of the way out the player is, 0..1: the server's count of
    /// the blows on the python and the pulls against it.
    pub freed: f32,
    /// Seconds of pressing out against the rim not yet told to the server.
    pub pulled_for: f32,
}

/// How long a press against the coils is before it is told
/// (`ClientMessage::Struggle`), in seconds: half the server's
/// `snakes::STRUGGLE_EVERY`, so that a message which arrives a tick early
/// for the server's count is followed by one that does not, and a player who
/// pulls without stopping is counted at the full rate.
pub const STRUGGLE_TOLD_EVERY: f32 = 0.125;

/// How near the rim of the coils a body has to be, as a fraction of their
/// reach, for a push out of them to be a pull against them.
const COILS_RIM: f32 = 0.95;

impl Player {
    pub fn new(spawn: DVec3, move_speed: f32) -> Self {
        Self {
            position: spawn,
            at: Vec3::ZERO,
            others: Vec::new(),
            velocity: Vec3::ZERO,
            grounded: false,
            move_speed: move_speed.clamp(0.5, 20.0),
            submersion: 0.0,
            in_water: false,
            swimming: false,
            lying_along: false,
            crouch_wanted: false,
            crouched: false,
            crouch_ease: 0.0,
            crouch_told: false,
            diving: false,
            submerged: false,
            speed_scale: 1.0,
            snowshoes: false,
            buoyancy: 1.0,
            jumped: false,
            step_lag: StepEase::default(),
            stepping_off: false,
            flying: false,
            fly_speed: DEFAULT_FLY_SPEED,
            climb: 0.0,
            decks: Vec::new(),
            treading: false,
            heels: None,
            current: (0.0, 0.0),
            coils: None,
            chain: None,
        }
    }

    /// **Inside the coils** (`coils`), after the body has moved: put back
    /// onto their rim if it went past it, its speed out of them taken away,
    /// and the time spent pressing out against them counted.
    ///
    /// Across the ground only. A python does not hold a body up off the
    /// ground or down in the water, and the server measures its hold across
    /// the ground too.
    fn keep_to_the_coils(&mut self, wish_dir: Vec3, dt: f32) {
        let Some(coils) = self.coils.as_mut() else {
            return;
        };
        let reach = f64::from(coils.reach.max(0.05));
        let out = DVec3::new(self.position.x - coils.at.x, 0.0, self.position.z - coils.at.z);
        let far = out.length();
        if far > reach {
            let back = out * (reach / far);
            self.position.x = coils.at.x + back.x;
            self.position.z = coils.at.z + back.z;
            let outward = (back / reach).as_vec3();
            let along = self.velocity.dot(outward);
            if along > 0.0 {
                self.velocity -= outward * along;
            }
        }
        let outward = if far > 1e-6 { (out / far).as_vec3() } else { Vec3::ZERO };
        let pressing = far >= reach * f64::from(COILS_RIM) && wish_dir.dot(outward) > 0.3;
        if pressing {
            coils.pulled_for += dt;
        }
    }

    /// Whether a pull against the coils is due to be told to the server
    /// (`ClientMessage::Struggle`): once a `STRUGGLE_TOLD_EVERY` of pressing
    /// out against them. Asked by the frame after the body has moved.
    pub fn take_struggle(&mut self) -> bool {
        match self.coils.as_mut() {
            Some(coils) if coils.pulled_for >= STRUGGLE_TOLD_EVERY => {
                coils.pulled_for = 0.0;
                true
            }
            _ => false,
        }
    }

    pub fn eye_position(&self) -> DVec3 {
        self.position + DVec3::new(0.0, f64::from(EYE_HEIGHT - self.eye_drop()), 0.0)
    }

    /// **The crouch key, pressed or not, and whether a crouch may be had at
    /// all** -- on foot, standing, alive and up.
    ///
    /// **A toggle, on a desk as on glass.** A hold was the other way, and
    /// it is what a sprint is: but a sprint lasts a run, and a stalk lasts
    /// minutes of a deer lifting and lowering its head, with W under one
    /// finger and the mouse under the other hand -- C held through all of
    /// it is a hand that cannot reach anything else. A phone has no held
    /// key to give it either (`settings::Emits::Crouch`). The latch the
    /// glass refuses for SHIFT (a modifier outliving the finger is found
    /// out three actions later) does not bite here, because a crouch says
    /// so the frame it starts: the view drops a third of a block and the
    /// pace falls to a third.
    ///
    /// **Let go of by anything that takes the feet**: a saddle, a seat, a
    /// bed, the ground (`may`). A rider who got down to find themselves
    /// crouched from before they mounted would not know why.
    pub fn crouch_key(&mut self, pressed: bool, may: bool) {
        if !may {
            self.crouch_wanted = false;
        } else if pressed {
            self.crouch_wanted = !self.crouch_wanted;
        }
    }

    /// **The crouch to tell the server about**, once a change: `Some(true)`
    /// the step the body went down, `Some(false)` the step it stood -- which
    /// under a slab may be long after the key was let go. What is told is
    /// the body, not the key: the server draws the posture and bills the
    /// pace (`ClientMessage::Crouch`), and both are the body's.
    pub fn take_crouch_change(&mut self) -> Option<bool> {
        (self.crouched != self.crouch_told).then(|| {
            self.crouch_told = self.crouched;
            self.crouched
        })
    }

    /// **How far under the standing eye a crouch has taken it**, eased:
    /// nothing standing, `EYE_HEIGHT - CROUCH_EYE` crouched, and between the
    /// two for the tenth of a second the knees take. Part of `eye_position`,
    /// not only of the view, because the aim goes down with the head: a
    /// crouched player looking under a ledge is looking from under it.
    pub fn eye_drop(&self) -> f32 {
        (EYE_HEIGHT - primitive_shared::geometry::CROUCH_EYE) * self.crouch_ease
    }

    /// How far *below* the eye the view should be drawn while a step
    /// catches up. Zero except in the tenth of a second after one.
    ///
    /// Deliberately not folded into `eye_position`: that is where the
    /// player is, and it is what the interaction ray is cast from and
    /// what reach is measured against. Only the view lags -- an aim that
    /// lagged with it would put the crosshair somewhere the player is
    /// not looking, and the server, which knows nothing of any of this,
    /// would disagree about what was clicked.
    pub fn view_step_lag(&self) -> f32 {
        self.step_lag.lag()
    }

    /// Server-authoritative reposition (anti-cheat correction, or a future
    /// spawn/respawn). Velocity is cleared so the player doesn't
    /// immediately continue the move that got them corrected.
    /// Turns flight on or off. See the [`flying`](Self::flying) field.
    ///
    /// Leaving it drops the player: velocity is kept, so switching off
    /// mid-air is a fall from wherever you were rather than a
    /// teleport to the ground. That is the honest behaviour and it is
    /// also the one that cannot be used to cross a gap for free.
    pub fn set_flying(&mut self, flying: bool, speed: f32) {
        self.flying = flying;
        if speed.is_finite() && speed > 0.0 {
            self.fly_speed = speed.clamp(1.0, 80.0);
        }
        if !flying {
            self.climb = 0.0;
        }
    }

    /// `refresh_fluid_state` from outside `update`, for the tests that ask
    /// about water without walking into it.
    #[cfg(test)]
    fn refresh_fluid_state_here(&mut self, chunks: &ChunkManager) {
        let frame = Local::around(chunks, self.position);
        self.at = frame.local(self.position);
        self.refresh_fluid_state(&frame);
    }

    pub fn teleport(&mut self, position: DVec3) {
        self.position = position;
        self.velocity = Vec3::ZERO;
    }

    /// Horizontal speed this frame, in blocks per second.
    ///
    /// Read by the camera bob, which has to know how fast the player is
    /// actually moving rather than how fast they asked to move -- a
    /// player running into a wall should not bob.
    pub fn horizontal_speed(&self) -> f32 {
        Vec3::new(self.velocity.x, 0.0, self.velocity.z).length()
    }

    /// `wish_dir` is a normalized (or zero) horizontal move direction in
    /// world space, already combining WASD with camera yaw. `look` is
    /// where the camera is pointing, which matters only in water -- see
    /// `stroke_direction`. `other_players` are other players' current
    /// feet positions -- their hitboxes are solid obstacles too, same as
    /// blocks.
    ///
    /// Jump takes two flags because water and land want different ones:
    /// on land a jump fires on the press edge (holding the key must not
    /// auto-hop), in water holding it swims upward continuously.
    ///
    /// **Everything below is worked out beside the player, not at the
    /// planet's origin.** See [`Local`] for the failure this prevents: the
    /// world position is `f64`, and the move is measured in a frame whose
    /// corner is the whole block the feet are in, so every number the
    /// collider compares is under a few blocks whatever the coordinates.
    #[allow(clippy::too_many_arguments)]
    pub fn update(
        &mut self,
        chunks: &ChunkManager,
        other_players: &[DVec3],
        wish_dir: Vec3,
        look: Vec3,
        jump_pressed: bool,
        jump_held: bool,
        sprinting: bool,
        dt: f32,
    ) {
        match self.chain.clone() {
            None => self.update_native(chunks, other_players, wish_dir, look, jump_pressed, jump_held, sprinting, dt),
            Some(chain) => chain.call(
                Player::update_native,
                self,
                chunks,
                other_players,
                wish_dir,
                look,
                jump_pressed,
                jump_held,
                sprinting,
                dt,
            ),
        }
    }

    /// The game's own step, which [`Player::update`] is when no mod wraps
    /// it, and which the mods' chain ends in when one does.
    #[allow(clippy::too_many_arguments)]
    pub fn update_native(
        &mut self,
        chunks: &ChunkManager,
        other_players: &[DVec3],
        wish_dir: Vec3,
        look: Vec3,
        jump_pressed: bool,
        jump_held: bool,
        sprinting: bool,
        dt: f32,
    ) {
        let frame = Local::around(chunks, self.position);
        self.at = frame.local(self.position);
        let mut others = std::mem::take(&mut self.others);
        others.clear();
        others.extend(other_players.iter().map(|&other| frame.local(other)));
        self.step(&frame, &others, wish_dir, look, jump_pressed, jump_held, sprinting, dt);
        self.others = others;
        self.position = frame.world(self.at);
        self.keep_to_the_coils(wish_dir, dt);
    }

    #[allow(clippy::too_many_arguments)]
    fn step(
        &mut self,
        chunks: &impl Solids,
        other_players: &[Vec3],
        wish_dir: Vec3,
        look: Vec3,
        jump_pressed: bool,
        jump_held: bool,
        sprinting: bool,
        dt: f32,
    ) {
        self.jumped = false;
        self.diving = false;
        self.refresh_fluid_state(chunks);
        self.lie_or_stand(chunks, other_players);
        self.crouch_or_rise(chunks, other_players, dt);

        // Sprinting is a land move. Swimming has its own top speed and
        // its own drag, and letting the multiplier through would make
        // swimming faster than running -- but *wading* is running, in
        // water up to your knees, and refusing to sprint through a
        // puddle was one of the things that made shallow water feel
        // like a trap.
        //
        // What is underfoot slows you down: snow is the one surface
        // you go *through* rather than over, and the deeper it is the
        // more of a stride it takes. Sampled once per frame, from the
        // cell the feet are in and the one below them -- a player
        // standing in a drift is in its cell, and one standing on a
        // full block of it is in the air above it. Water shallow enough
        // to walk through is the same idea and is folded in the same
        // way.
        let underfoot = self.surface_drag(chunks) * self.wade_drag() * self.stake_drag(chunks);
        // **Down to nothing**, where the floor was a twentieth: a load past
        // what a body can carry (`load::speed_scale`) and a staggering one
        // out of breath both stand the player still, and a floor was a
        // quarter of a tonne walked home at a crawl. A NaN is no scale.
        let scale = if self.speed_scale.is_nan() { 1.0 } else { self.speed_scale.clamp(0.0, 1.0) };
        let base = self.move_speed * scale * underfoot;
        let speed = if self.crouched {
            // **A third of a walk, and no sprint under it**: a crouch is a
            // stalk, and a stalk that could run would be a sprint nobody
            // hears. See `geometry::CROUCH_SPEED_SHARE` for why a third.
            base * primitive_shared::geometry::CROUCH_SPEED_SHARE
        } else if sprinting && !self.swimming {
            base * SPRINT_MULTIPLIER
        } else {
            base
        };

        // How much of this step's *constant* vertical acceleration --
        // gravity, and only gravity -- has already been added to
        // `velocity.y`. Read back below to integrate the fall exactly
        // instead of to first order; see the note over `delta`.
        //
        // Measured rather than assumed to be `GRAVITY * dt`, because
        // terminal velocity can cut it short and then half of a
        // deceleration that never happened would be handed to the
        // position.
        let mut gravity_gained = 0.0f32;

        if self.flying {
            // **Flight is the first case and it wins outright**, water
            // included. A flying player in a lake is a flying player;
            // handing them buoyancy as well would mean the two systems
            // fighting over the same axis, and the one that lost would
            // do so intermittently.
            //
            // Collisions are *not* skipped. Flying through walls is a
            // separate power -- it needs the chunk streamer to keep up
            // with somebody inside solid rock, which it does not -- and
            // conflating the two would mean a mod that wanted to lift
            // somebody over a river also let them into the middle of a
            // mountain.
            //
            // Weight still tells: a player carrying half their own
            // body in rock flies slower, for the same reason they walk
            // slower. It is the one thing about a body that survives
            // into this mode, and leaving it out would make flight the
            // way to move a mountain.
            let speed = self.fly_speed * self.speed_scale.clamp(0.05, 1.0);
            let target = wish_dir * speed
                + Vec3::Y * self.climb.clamp(-1.0, 1.0) * speed * FLY_CLIMB_FACTOR;
            // Exponential, so the approach is framerate-independent:
            // the same quarter of a second at thirty frames and at six
            // hundred.
            let blend = 1.0 - (-dt / FLY_RESPONSE_SECONDS).exp();
            self.velocity += (target - self.velocity) * blend;
        } else if self.swimming {
            // **Entry is not a special case any more.** It used to be
            // one multiply on the frame the water was first touched --
            // `velocity.y *= 0.25` -- which is a number, not a splash:
            // the same instant stop whether you stepped off a kerb or
            // fell fifty blocks. Quadratic drag makes the depth you
            // reach a function of the speed you arrived at, which is
            // what entering water is, and it needed no code at all.
            //
            // **Buoyancy, not weak gravity.** A body less submerged
            // than it wants to be sinks and a body more submerged than
            // it wants to be rises, so a swimmer who presses nothing
            // ends up at the surface with their head out and stays
            // there. That is the whole difference between water you can
            // be in and water you have to get out of.
            // **Feet on the bottom push off it.** A body too loaded to float
            // stands on the bed of a lake, and there the jump key was only
            // the stroke -- three blocks a second against its own weight,
            // which is a slow wade upward, not a jump. The push is a jump
            // damped by the water round it (`wade_jump`), and the drag below
            // takes the rest: well under a land jump, and a jump.
            if self.grounded && jump_pressed {
                self.velocity.y = self.velocity.y.max(JUMP_VELOCITY * self.wade_jump());
                self.jumped = true;
            }
            let float = self.submersion / PLAYER_HEIGHT;
            // **What is carried decides how deep the player rides.**
            //
            // The lift is a spring toward a *depth*, and the load moves
            // the depth rather than weakening the spring. Weakening it
            // was the first shape and it was wrong in a way worth
            // recording: the resting point is where lift and gravity
            // cancel, and scaling only the lift moves that point past
            // full submersion at the first hint of weight -- so a
            // quarter of a load and a full one both went straight to
            // the bottom, and the ramp `load::buoyancy` describes did
            // not exist in the water.
            //
            // Moving the target instead gives the whole ramp: empty,
            // the player rides with their head out (`FLOAT_SUBMERSION`);
            // loaded, they ride lower; and past about two thirds of the
            // way down the target is deeper than the player is tall,
            // which is a body that cannot float at any depth and sinks.
            // See `load::buoyancy` for where the number comes from, and
            // `load_tests` for the three cases.
            let wanted = FLOAT_SUBMERSION
                + (1.0 - self.buoyancy.clamp(0.0, 1.0)) * (PLAYER_HEIGHT + 0.6 - FLOAT_SUBMERSION);
            if self.treading {
                // ...unless the client has taken the keys away, in which
                // case the body holds the depth it is at instead of settling
                // to the one its load asks for: treading water. See
                // `treading` for the trap this closes and for why it is a
                // hold and not a lift.
                //
                // The vertical is kicked out rather than left to the water's
                // own drag below, which is quadratic and therefore does
                // almost nothing to a slow sink -- a swimmer who opened
                // their pack while already going down would have gone on
                // going down for the whole time it was open, which is the
                // fault this is here to fix.
                self.velocity.y *= (-dt / TREAD_SECONDS).exp();
            } else {
                self.velocity.y += BUOYANCY * (float - wanted / PLAYER_HEIGHT) * dt;
            }

            // In the water's own frame from here to the drag: a river's
            // current is ground that slides. See `current`.
            //
            // **Plus whatever the flow simulation is moving where the body
            // is** (`fluid::running`), which the generator's river knows
            // nothing about: swimming in a pond somebody has cut into, you
            // are drawn toward the cut, and a lip with the pond pouring
            // over it takes you with it if you let it. Read here from the
            // chunks rather than handed in like `current`, because it is
            // the cell the body is in and the collider already has them;
            // it is nothing at all in water at rest, which is every sea.
            let running = self.running_water(chunks);
            let flow = Vec3::new(
                if self.current.0.is_finite() { self.current.0 } else { 0.0 } + running.0,
                0.0,
                if self.current.1.is_finite() { self.current.1 } else { 0.0 } + running.1,
            );
            self.velocity -= flow;

            // The stroke, which is where the player is looking rather
            // than merely where they are facing -- the only way down
            // there is.
            let stroke = stroke_direction(wish_dir, look);
            self.diving = stroke.y < -DIVING_SLOPE;
            self.swim(stroke, speed * WATER_MOVE_FACTOR, dt);

            // ...and the water pushes back, as the square of how fast
            // it is being pushed through. This is what sets every top
            // speed down here: the stroke pulls, the drag holds, and
            // letting go *coasts* rather than stopping dead.
            self.apply_water_drag(dt);
            self.velocity += flow;
        } else if self.grounded {
            // Friction first, then acceleration: releasing the keys has
            // to actually slow you down, and holding them has to win
            // against the friction that is trying to.
            //
            // **Both scaled by what is underfoot.** Grip is not a top
            // speed -- that is what `drag` above is -- it is how quickly
            // speed can be changed at all, so taking it away leaves a
            // player's top speed alone and stretches everything either
            // side of it: slow to get going, slow to stop, and a corner
            // you have to steer through rather than turn on the spot.
            // See `types::surface_grip`.
            let grip = self.surface_grip(chunks);
            self.apply_friction(GROUND_FRICTION * grip, dt);
            self.accelerate(wish_dir, speed, GROUND_ACCEL * grip, dt);

            if jump_pressed {
                self.velocity.y = JUMP_VELOCITY * self.wade_jump();
                self.jumped = true;
            }
            let before = self.velocity.y;
            self.velocity.y = (before + GRAVITY * dt).max(TERMINAL_VELOCITY);
            gravity_gained = self.velocity.y - before;
        } else {
            // Airborne. No friction -- there is nothing to rub against
            // -- and acceleration capped so hard that it can redirect a
            // jump but never speed one up. See `AIR_CONTROL_SPEED`.
            self.accelerate(wish_dir, AIR_CONTROL_SPEED, AIR_ACCEL, dt);
            let before = self.velocity.y;
            self.velocity.y = (before + GRAVITY * dt).max(TERMINAL_VELOCITY);
            gravity_gained = self.velocity.y - before;
        }

        // --- the jump key in water ---
        //
        // **Outside the swimming branch, and that is the whole of the
        // fix.** The stroke used to live inside it, so it stopped the
        // instant `swimming` did -- which is to say the instant the
        // water was no longer waist deep. That is exactly the moment a
        // player still needs it: they are half out of a lake, there is
        // nothing under their feet to jump off, and the one key that was
        // lifting them stops working. Measured against a bank: ten
        // seconds of holding jump and swimming into it left the player
        // at y=19.22 with the water at 19.88 and the shelf at 21 --
        // bobbing at the waterline for as long as anybody cared to
        // watch. "В воде невозможно прыгать" is what that feels like.
        //
        // Gated on `afloat` rather than on `swimming` for that reason,
        // and bounded by the same thing it always was: `submersion`
        // reaches zero at the surface, so the stroke ends there. It
        // cannot become a way to climb air.
        //
        // Both flags, because the two exist to tell an auto-hop from a
        // hold and there is no auto-hop to prevent down here -- a press
        // is a frame in which the key is down, and a tap has to do
        // something.
        //
        // After the branch above rather than inside it, which puts it
        // after `apply_water_drag`: the drag used to eat a third of
        // every stroke before it was ever applied, so `SWIM_UP_SPEED`
        // was a cap nobody reached and holding jump rose at 2.76 rather
        // than at the three the constant promises.
        //
        // **A stroke adds to a rise and never takes from one.** It was an
        // assignment capped at `SWIM_UP_SPEED`, so the frame after a jump from
        // the bottom of a ford -- off the ground, in the water, key still
        // down -- cut eight blocks a second to three: a hop of a fifth of a
        // block, and no way out of a ford onto the bank beside it. "В воде
        // прыгать нельзя нормально" was that clamp.
        if self.afloat(self.grounded) && (jump_held || jump_pressed) {
            if self.velocity.y < SWIM_UP_SPEED {
                self.velocity.y = (self.velocity.y + SWIM_STROKE_ACCEL * dt).min(SWIM_UP_SPEED);
            }
            if !self.swimming {
                self.clamber(chunks, other_players, wish_dir);
            }
        }

        // Before anything moves: if the player is *already* inside
        // something, get them out. See `escape_solids`.
        //
        // It can overrule the vertical velocity outright -- standing a
        // buried player on the roof of whatever buried them stops the
        // fall that put them there. When it does, the velocity below is
        // no longer the one gravity produced this step, and handing back
        // half of a fall that is no longer happening would leave the
        // move upward by a few millimetres: a player standing still
        // inside something would creep up out of it.
        let after_gravity = self.velocity.y;
        self.escape_solids(chunks, other_players);
        if self.velocity.y != after_gravity {
            gravity_gained = 0.0;
        }

        let mut delta = self.velocity * dt;
        // **A jump has to be the same jump on every machine, and it was
        // not.** Gravity is applied above and the position was then
        // advanced by the velocity that came *out* of it, which is a
        // whole step of falling charged to a body that only fell for
        // part of it -- so every step lost `gravity_gained * dt / 2` of
        // height. Over a jump that came to a measured apex of 1.32
        // blocks at thirty frames a second, 1.39 at sixty and 1.45 on a
        // machine fast enough not to need `PHYSICS_STEP` at all, with
        // the airtime and therefore the length of a running jump
        // stretching to match. The key does the same thing; the game
        // did not.
        //
        // Half of the step's own acceleration handed back is the
        // average of the velocity either side of it, which is exact for
        // a constant acceleration rather than merely better -- the
        // sampled positions now lie *on* the parabola, so the only
        // remaining spread is where a sample happens to fall relative
        // to the true apex, which is under a centimetre.
        //
        // Only gravity: `gravity_gained` is zero while flying and in
        // water, where the vertical acceleration is not constant (see
        // `BUOYANCY`) and this correction would be a guess rather than
        // an identity. A jump is *not* included either -- an impulse is
        // a change of velocity, not an acceleration acting across the
        // step, and averaging it would give away half the jump.
        delta.y -= gravity_gained * dt * 0.5;
        // Read before it is cleared: whether a step up is allowed
        // depends on having been on the ground when the move started,
        // and the horizontal axes are resolved before the vertical one
        // has decided anything about this frame.
        let was_grounded = self.grounded;
        self.grounded = false;
        let feet_before = self.at.y;

        // Resolve one axis at a time so hitting a wall doesn't also kill
        // vertical/other-horizontal motion in the same step -- the heels
        // asked first on a step back against the look (`Heels::travel`).
        let backing = primitive_shared::heels::backing([look.x, look.z], [delta.x, delta.z]);
        self.move_axis(chunks, other_players, delta.x, X, backing, was_grounded);
        self.move_axis(chunks, other_players, delta.z, Z, backing, was_grounded);
        self.move_axis(chunks, other_players, delta.y, Y, backing, was_grounded);
        self.stand_on_decks(chunks, dt);

        // Landing on something while flying is contact, not ground: the
        // player has not stopped flying, and calling it ground would
        // give them footsteps and a jump they cannot use.
        if self.flying {
            self.grounded = false;
        }

        // Anything shallow enough to stand on that the player is
        // nonetheless inside -- a layer laid under their own feet is the
        // whole of this case -- lifts them rather than trapping them.
        self.settle_onto_step(chunks, other_players, !was_grounded);

        // ...and the heels out of what a turn put them in: see
        // `out_of_the_heels_way`.
        self.out_of_the_heels_way(chunks, other_players, wish_dir, dt);

        // A frame that moved the player no distance downward -- standing
        // still in water, or coming to rest exactly on a surface --
        // never asks the sweep about the floor, so ground contact is
        // confirmed here instead. Only while not rising: a player one
        // frame into a jump is still a hair off the ground, and calling
        // that grounded would hand them a second jump.
        if !self.grounded && !self.flying && self.velocity.y <= 0.0 {
            let probe = self.at - Vec3::new(0.0, 4.0 * CONTACT_SKIN, 0.0);
            self.grounded = aabb_intersects_solid(chunks, probe, self.span());
        }

        // **A step down is eased like a step up.** Walking off a slab is
        // a drop under gravity that ends against the tread below in one
        // frame, and the view stopping dead with the feet was the other
        // half of "too sharp". From the moment the feet walk off an edge
        // -- no jump, no water, no flight -- until they land, the drop
        // goes into the trail, so the view follows them down a spring's
        // length behind and settles onto the tread.
        //
        // **Not let go when the drop turns into a fall.** It was, at two
        // steps, and the spring then closed the trail on top of the fall:
        // walking down a flight that drops faster than its treads, the
        // view went down 0.195 a frame while the feet went 0.150 -- the
        // view outrunning the body it hangs from. Held instead: a spring
        // tracking a fall never moves faster than the fall, and the trail
        // is capped at two steps (`STEP_LAG_MAX`), so off a cliff the view
        // is at most that far behind and lands a tenth of a second late.
        let fell = feet_before - self.at.y;
        if fell > 0.0 && was_grounded && !self.flying && !self.in_water && self.velocity.y <= 0.0 {
            self.stepping_off = true;
        }
        if fell > 0.0 && self.stepping_off {
            self.step_lag.feet_moved(-fell);
        }
        if self.grounded || self.flying || self.in_water || self.velocity.y > 0.0 {
            self.stepping_off = false;
        }
        self.step_lag.settle(dt);

        // Recompute after moving so the caller (fog, HUD) sees this
        // frame's state, not last frame's.
        self.refresh_fluid_state(chunks);
    }

    /// Puts feet that are over a raft's deck, and at or a little under its
    /// top, onto it. See `decks`.
    ///
    /// **A little under, not only exactly at**, and the depth is a decision.
    /// Exactly at would be a deck that can only be landed on from above:
    /// a swimmer beside a raft has their feet a body's length under its top
    /// and no ledge to climb, and would bob against its side for ever -- the
    /// bank the swimmer's ledge climb was written for, without the ledge.
    ///
    /// **Two reaches.** Feet within `STEP_ONTO` are put on the deck whatever
    /// the body is doing -- a step, as onto a block. A swimmer who is
    /// swimming *up* is lifted from as deep as a floating body's feet ride
    /// (`CLIMB_ABOARD`). The one reach of 0.9 this began with was measured
    /// short: a swimmer holding jump beside a deck rides with their feet 0.84
    /// under the water and so 1.14 under the planks, and never arrived
    /// (`a_swimmer_who_swims_up_beside_a_deck_climbs_onto_it`). The deep
    /// reach is for a stroke and not for a float, so somebody treading water
    /// beside a raft, or under it, is left where they are rather than pulled
    /// up through the logs.
    ///
    /// No sides and no underside: a raft is a floor. Walking into its edge
    /// from the water is not stopped, and standing up under it is not either
    /// -- a raft that could trap a swimmer beneath it is a raft that drowns
    /// people for being near it.
    ///
    /// **Stepped onto or climbed onto, never lifted onto.** Feet within a
    /// step's height (`PLAYER_STEP_HEIGHT`) are put on the planks at once and
    /// the view is left a step behind to catch up, exactly as a step onto a
    /// block is (`try_step`). Anything deeper -- a swimmer's stroke, a wader's
    /// jump from the shallows -- is a climb: the body is sent up at
    /// `LEDGE_CLIMB_SPEED`, the pace a bank is climbed at, through planks that
    /// have no underside, and is put on the top only once the top is less than
    /// this frame's rise away. Both used to be put on the top in the frame the
    /// feet came in reach, which moved the view 1.44 blocks in one frame for a
    /// swimmer, 1.18 for a wader and 0.19 for a walker off a bank -- what a
    /// player reported as the raft teleporting them onto it
    /// (`a_swimmer_climbing_onto_a_deck_arrives_where_the_last_stroke_left_them`
    /// and its two neighbours in `riding`).
    fn stand_on_decks(&mut self, frame: &impl Solids, dt: f32) {
        /// How far under a deck's top a pair of feet is reached for at all.
        const STEP_ONTO: f32 = 0.9;
        /// How far under it a swimmer swimming up is reached for: the depth
        /// a floating body's feet ride at, the deck's height over the water,
        /// and a hand besides.
        const CLIMB_ABOARD: f32 = FLOAT_SUBMERSION + primitive_shared::raft::FREEBOARD + 0.3;
        /// How fast a swimmer has to be rising to count as climbing: a
        /// stroke, and not the bob of a body settling at its float.
        const CLIMBING_SPEED: f32 = 0.5;
        if self.flying {
            return;
        }
        let rising = self.velocity.y > CLIMBING_SPEED;
        let reach = if self.in_water && rising { CLIMB_ABOARD } else { STEP_ONTO };
        for deck in &self.decks {
            let deck = frame.deck(deck);
            let local = deck.local_of(self.at.as_dvec3().to_array());
            if !primitive_shared::raft::Body::over_deck(local, primitive_shared::raft::DECK_SLACK) {
                continue;
            }
            let under = -local[1];
            if !(0.0..=reach).contains(&under) {
                continue;
            }
            let still_climbing = rising && under > self.velocity.y * dt;
            if under <= PLAYER_STEP_HEIGHT && !still_climbing {
                self.at.y = deck.deck_top();
                // Arrived: a climber is not still rising once they are on top,
                // or the last of the climb would hop them off the planks.
                self.velocity.y = 0.0;
                self.grounded = true;
                self.step_lag.feet_moved(under);
            } else {
                self.velocity.y = self.velocity.y.max(LEDGE_CLIMB_SPEED);
            }
            return;
        }
    }

    /// How much the surface underfoot slows walking, 0..1.
    ///
    /// The cell the feet are in first: a player wading through a drift
    /// is *inside* it, and that is the case that matters. Falling back
    /// to the cell below covers standing on top of a full block of the
    /// How much sharpened stakes hold a body back: all the way to
    /// `spikes::THROUGH_STAKES` while any of it is among the points.
    ///
    /// **A bundle of points is pushed through, not walked through.** The
    /// stakes were a cross the body passed at full stride and a cut on the
    /// way ("сделай движение в шипах медленным"): a wade, then, like snow
    /// and water are, so a ring of stakes costs time as well as blood and a
    /// charge through one is a charge that stops. The server reads the
    /// speed it measures, and a slower body is never one it doubts.
    fn stake_drag(&self, chunks: &impl Solids) -> f32 {
        // **`self.at`, not `self.position`**: `chunks` here is the move's own
        // frame (`Local`), which answers in blocks from the corner the feet
        // are in. The world position read through it looked a whole world
        // position further on -- at x 200 it asked about x 400 -- so stakes
        // slowed nobody anywhere but within a block of the origin, where
        // every unit test stood. The scenario runner found it by walking
        // through a real stand of them (`scenario::tests`).
        let p = self.at.as_dvec3();
        let half = f64::from(primitive_shared::geometry::PLAYER_HALF_WIDTH);
        let among = primitive_shared::spikes::touches(
            [p.x - half, p.y, p.z - half],
            [p.x + half, p.y + f64::from(primitive_shared::geometry::PLAYER_HEIGHT), p.z + half],
            |x, y, z| chunks.block_at(x, y, z).unwrap_or(primitive_shared::types::BLOCK_AIR),
        );
        if among {
            primitive_shared::spikes::THROUGH_STAKES
        } else {
            1.0
        }
    }

    /// stuff.
    fn surface_drag(&self, chunks: &impl Solids) -> f32 {
        let feet = self.at;
        let (x, z) = (feet.x.floor() as i32, feet.z.floor() as i32);
        let Some(column) = chunks.column(x, z) else {
            return 1.0;
        };
        let y = feet.y.floor() as i32;
        let inside = primitive_shared::types::surface_drag_shod(column.block(y), self.snowshoes);
        if inside < 1.0 {
            return inside;
        }
        // A hair below the feet, so standing exactly on top of a block
        // reads as standing on it rather than as standing in the air
        // over it.
        primitive_shared::types::surface_drag_shod(column.block((feet.y - 0.05).floor() as i32), self.snowshoes)
    }

    /// How well the surface underfoot holds a foot, 0..1.
    ///
    /// The cell *below* the feet rather than the one they are in, which
    /// is the opposite of `surface_drag` and right for the opposite
    /// reason: drag is what you are wading through and grip is what you
    /// are standing on. A player standing on ice with their ankles in a
    /// film of water is standing on ice.
    ///
    /// Falls back to the cell the feet are in, so that a player inside
    /// something -- the case a drift of snow makes ordinary -- is
    /// gripping that rather than whatever is buried under it.
    fn surface_grip(&self, chunks: &impl Solids) -> f32 {
        let feet = self.at;
        let Some(column) = chunks.column(feet.x.floor() as i32, feet.z.floor() as i32) else {
            return 1.0;
        };
        // A hair below the feet, so standing exactly on top of a block
        // reads as standing on it rather than as standing in the air
        // above it -- the same offset `surface_drag` uses, and for the
        // same reason.
        let below = primitive_shared::types::surface_grip(column.block((feet.y - 0.05).floor() as i32));
        if below < 1.0 {
            return below;
        }
        primitive_shared::types::surface_grip(column.block(feet.y.floor() as i32))
    }

    /// Is what the player stands on part of a tree -- a bough, a twig, a
    /// crown of leaves, or a trunk lying or standing?
    ///
    /// Asked by the frame loop before a jump, which it bills as a climb when
    /// this says so (`Stamina::climb_cost`). Read a hair below the feet, the
    /// offset `surface_grip` uses, so standing on top of a bough is standing
    /// on it. The ground under a tree is not the tree: a player at the foot
    /// of one jumps like anybody else, and pays the climb from the first
    /// bough up.
    pub fn footing_is_a_tree(&self, chunks: &ChunkManager) -> bool {
        use primitive_shared::types as t;
        if !self.grounded {
            return false;
        }
        let feet = self.position;
        let Some(column) = chunks.column(feet.x.floor() as i32, feet.z.floor() as i32) else {
            return false;
        };
        let under = column.block((feet.y - 0.05).floor() as i32);
        // A trunk is whatever lies as deadfall when it is felled
        // (`BlockDef::felled`): every log of every kind, and a kind added
        // later without a line here.
        t::is_branch(under) || t::is_leafy(under) || primitive_shared::blocks::definition(under).felled.is_some()
    }

    /// Is the player held up by water rather than by the ground?
    ///
    /// **The question everything that gets you *out* of a lake has to
    /// ask, and `swimming` is not it.** Swimming is a movement style,
    /// and it is deliberately false in water shallower than
    /// `SWIM_DEPTH` -- otherwise an ankle-deep puddle would be
    /// something to swim in, which is the fault
    /// `a_shallow_puddle_is_walked_through_rather_than_swum_in` pins
    /// down. But the way *up* -- the jump stroke and the ledge climb --
    /// was gated on that same flag, so both switched off at waist depth:
    /// half out of the water, nothing under the feet, and the key that
    /// had been lifting you doing nothing at all.
    ///
    /// So: any water at all, and no ground. Bounded by the water itself
    /// -- `in_water` is `submersion > 0`, which ends at the surface --
    /// so nothing here can lift anybody through air.
    ///
    /// The caller supplies whether the player is on the ground because
    /// the two callers mean different instants by it: `update` asks
    /// before the flag is cleared for the frame, and `move_axis` asks
    /// about the frame the move *started* in, which is the same
    /// `was_grounded` that decides a step-up.
    fn afloat(&self, on_ground: bool) -> bool {
        self.in_water && !on_ground && !self.flying
    }

    /// How much of a jump survives the water the legs are in, 0..1: all of
    /// it at the waterline and `1 - WATER_JUMP_LOSS` from waist deep down.
    ///
    /// **A tenth, and the ford decides it.** Standing on the bottom of one
    /// cell of water the feet are 0.88 under the surface and the bank beside
    /// is a block up; a jump has to carry more than a block from there or a
    /// ford is a pit. A tenth off the take-off is a fifth off the height --
    /// 1.18 against 1.45 on land -- which is a jump that feels the water and
    /// still gets out of it. Rejected: the water's own drag on a wader. It is
    /// quadratic, so it takes most of an eight-block-a-second take-off in the
    /// first tenth of a second and the ford became a pit again.
    fn wade_jump(&self) -> f32 {
        1.0 - WATER_JUMP_LOSS * (self.submersion / SWIM_DEPTH).clamp(0.0, 1.0)
    }

    /// A swimmer at the surface, pressing jump and swimming at a bank, is
    /// thrown up onto it -- if a jump from here would carry them there.
    ///
    /// **The way out of a lake onto a bank a block high.** The ledge climb
    /// (`LEDGE_CLIMB_SPEED`) lifts a swimmer along a bank only while they are
    /// in the water, and stops at the surface on purpose; the step-up needs
    /// ground. So a bank whose top stood a block over the water was a wall:
    /// the swimmer bobbed at its foot for as long as they held the keys.
    ///
    /// What this hands out is exactly a jump and never more: the speed that
    /// puts the feet a hand over the lip, and only when that is no faster
    /// than `JUMP_VELOCITY` -- so nothing is reached from the water that
    /// could not be reached by jumping from a floor at the surface. Only in
    /// the band above `SWIM_DEPTH`, where nothing but gravity acts on the
    /// rise and the speed worked out here is the one the body flies at.
    /// Only once per rise: a body already moving up faster than a stroke is
    /// already on its way, and billing it again every frame would charge the
    /// stamina of ten jumps for one.
    ///
    /// Rejected: letting the ledge climb run past the surface. Any bank
    /// would then be climbed at any height, which is the cliff the climb was
    /// bounded to keep swimmers off.
    fn clamber(&mut self, chunks: &impl Solids, other_players: &[Vec3], wish_dir: Vec3) {
        /// How far ahead a bank is felt for: a hand, not a stride.
        const REACH: f32 = 0.1;
        /// How far over the lip the feet are thrown, so the body has a
        /// moment above it to move forward onto it.
        const CLEARANCE: f32 = 0.15;
        if self.velocity.y > SWIM_UP_SPEED {
            return;
        }
        let Some(ahead) = Vec3::new(wish_dir.x, 0.0, wish_dir.z).try_normalize() else {
            return;
        };
        let reached = self.at + ahead * REACH;
        let (min, max) = player_box(reached, UPRIGHT);
        let mut top = f32::NEG_INFINITY;
        for_each_solid_tagged(chunks, min, max, |bmin, bmax, bark| {
            let touched = min.x < bmax[0] - CONTACT_SKIN
                && max.x > bmin[0] + CONTACT_SKIN
                && min.z < bmax[2] - CONTACT_SKIN
                && max.z > bmin[2] + CONTACT_SKIN
                && min.y < bmax[1] - CONTACT_SKIN
                && max.y > bmin[1] + CONTACT_SKIN;
            if touched {
                top = top.max(if bark { f32::INFINITY } else { bmax[1] });
            }
        });
        let rise = top - self.at.y;
        if !rise.is_finite() || rise <= 0.0 {
            return;
        }
        // **Measured from the surface, not from the feet.** Measured from the
        // feet, a body falling back through the band after one clamber was
        // offered another from lower down, and two of them climbed a bank
        // two blocks over the water.
        let surface = self.at.y + self.submersion;
        if top - surface + CLEARANCE > JUMP_VELOCITY * JUMP_VELOCITY / (2.0 * -GRAVITY) {
            return; // out of a jump's reach: keep swimming up
        }
        // **Not for a wader.** A body that would touch the bottom before it
        // was waist deep can stand, and a standing body jumps off the bottom
        // (`wade_jump`) -- once, from the ground. Offered this too, a ford
        // was a place to jump again in mid-air on the way down.
        if aabb_intersects_solid(chunks, self.at - Vec3::new(0.0, (SWIM_DEPTH - self.submersion).max(0.0) + CONTACT_SKIN, 0.0), UPRIGHT) {
            return;
        }
        let needed = (2.0 * -GRAVITY * (rise + CLEARANCE)).sqrt();
        if needed > JUMP_VELOCITY {
            return;
        }
        let lifted = Vec3::new(0.0, rise + CONTACT_SKIN, 0.0);
        if overlaps_anything(chunks, other_players, self.at + lifted, UPRIGHT)
            || overlaps_anything(chunks, other_players, reached + lifted, UPRIGHT)
        {
            return; // no room over the lip, or none to rise into
        }
        self.velocity.y = needed;
        self.jumped = true;
    }

    /// Where the collider is over the feet this step: see
    /// [`Player::lying_along`] and [`Player::crouched`].
    fn span(&self) -> Span {
        if self.lying_along {
            LYING
        } else if self.crouched {
            CROUCHED
        } else {
            UPRIGHT
        }
    }

    /// **Crouches the body, or stands it up**, as [`Player::crouch_wanted`]
    /// and the room over it say, and eases the eye after it.
    ///
    /// Down at once -- a smaller box always fits where a bigger one was --
    /// and up only into room: where the standing box would be inside
    /// something, the body stays crouched, and the key let go under a slab
    /// is a crouch that comes up by itself the frame the slab is behind it.
    /// Never down in deep water or in flight (see [`Player::crouched`]).
    fn crouch_or_rise(&mut self, chunks: &impl Solids, other_players: &[Vec3], dt: f32) {
        let wanted = self.crouch_wanted && !self.swimming && !self.lying_along && !self.flying;
        if wanted {
            self.crouched = true;
        } else if self.crouched && !overlaps_anything(chunks, other_players, self.at, UPRIGHT) {
            self.crouched = false;
        }
        // A swimmer under a roof is lying along the water, not crouched in
        // it: the lying body is the one that collides.
        if self.lying_along {
            self.crouched = false;
        }
        let target = if self.crouched { 1.0 } else { 0.0 };
        let blend = 1.0 - (-dt.max(0.0) / CROUCH_EASE_SECONDS).exp();
        self.crouch_ease += (target - self.crouch_ease) * blend;
        if (self.crouch_ease - target).abs() < 1e-3 {
            self.crouch_ease = target;
        }
    }

    /// Lays the body along the water, or stands it up on the bed, as the
    /// depth over the bed says. See [`Player::lying_along`].
    ///
    /// **Getting up is a lift onto the bed, eased like a step**: the feet
    /// of a body lying along a shallow are under its sand, and they come up
    /// onto it in one frame -- the view follows a spring's length behind
    /// (`StepEase`), so it reads as standing up out of the water rather
    /// than as being thrown onto the beach. **Never into a roof**: where
    /// the body stood up would be inside something, it does not stand, and
    /// goes on lying along -- swimming on, or out of the water on its belly
    /// through whatever a block high it swam into.
    fn lie_or_stand(&mut self, chunks: &impl Solids, other_players: &[Vec3]) {
        if self.swimming && !self.flying && self.water_over_bed_is_deep(chunks) {
            self.lying_along = true;
            return;
        }
        if !self.lying_along {
            return;
        }
        let feet = self.at.y;
        let (min, max) = player_box(self.at, UPRIGHT);
        let mut floor = feet;
        for_each_solid_tagged(chunks, min, max, |_, bmax, bark| {
            if !bark && bmax[1] <= feet + LYING.low {
                floor = floor.max(bmax[1]);
            }
        });
        let stood = Vec3::new(self.at.x, floor, self.at.z);
        if overlaps_anything(chunks, other_players, stood, UPRIGHT) {
            return;
        }
        let lift = floor - feet;
        self.at = stood;
        self.lying_along = false;
        if lift > 0.0 {
            self.velocity.y = self.velocity.y.max(0.0);
            self.step_lag.feet_moved(lift);
        }
    }

    /// Whether the water here is over a wader's waist from the *bed*, which
    /// is what a body lies along: from the surface down `SWIM_DEPTH`, is the
    /// slab under the body's footprint still clear of anything solid?
    ///
    /// The surface is the true one even for a diver, read up the column
    /// past the crown: from inside the body's own span a diver a block off
    /// the bottom of a lake has "the surface" at the top of their head, the
    /// bed within a waist of it, and stood up on the bottom of the lake.
    fn water_over_bed_is_deep(&self, chunks: &impl Solids) -> bool {
        let surface = if self.submersion < PLAYER_HEIGHT {
            self.at.y + self.submersion
        } else {
            let Some(column) = chunks.column(self.at.x.floor() as i32, self.at.z.floor() as i32) else {
                return false;
            };
            let crown = (self.at.y + PLAYER_HEIGHT).floor() as i32;
            let mut surface = crown as f32;
            let (x, z) = (self.at.x.floor() as i32, self.at.z.floor() as i32);
            // A sea is as deep as anybody dives; past this the diver is
            // simply deep, and the bed is nowhere near the surface.
            for gy in (crown..).take(64) {
                let block = chunks.as_water(x, gy, z, column.block(gy));
                let above = chunks.as_water(x, gy + 1, z, column.block(gy + 1));
                if !primitive_shared::types::is_liquid(block) {
                    break;
                }
                surface = gy as f32 + primitive_shared::fluid::surface_height_with_above(block, above);
                if !primitive_shared::types::is_liquid(above) {
                    break;
                }
            }
            surface
        };
        let bed = surface - SWIM_DEPTH;
        let min = Vec3::new(self.at.x - PLAYER_HALF_WIDTH, bed, self.at.z - PLAYER_HALF_WIDTH);
        let max = Vec3::new(self.at.x + PLAYER_HALF_WIDTH, bed + 4.0 * CONTACT_SKIN, self.at.z + PLAYER_HALF_WIDTH);
        !collider::overlaps_any(chunks, &BodyBoxes, min.into(), max.into())
    }

    /// How much the water you are wading through slows you, 0..1.
    ///
    /// One at the waterline and `WADE_SPEED` at the depth where wading
    /// becomes swimming, so the two meet without a step: the last stride
    /// before you start swimming is the slowest one, and it is not
    /// suddenly slower than the first stroke.
    fn wade_drag(&self) -> f32 {
        if self.swimming || self.submersion <= 0.0 {
            return 1.0;
        }
        1.0 - (1.0 - WADE_SPEED) * (self.submersion / SWIM_DEPTH).clamp(0.0, 1.0)
    }

    /// Adds speed along `stroke`, but never past `target` *in that
    /// direction*.
    ///
    /// The same projection `accelerate` uses on the ground and for the
    /// same reason -- see the long note there. Three axes rather than
    /// two, because in water there is no privileged horizontal plane:
    /// diving is a move like any other, and the cap has to apply to the
    /// dive as well or looking down would be a way to go faster than
    /// swimming.
    fn swim(&mut self, stroke: Vec3, target: f32, dt: f32) {
        if stroke.length_squared() < 1e-6 || target <= 0.0 {
            return;
        }
        let along = self.velocity.dot(stroke);
        let missing = target - along;
        if missing <= 0.0 {
            return;
        }
        self.velocity += stroke * (SWIM_ACCEL * target * dt).min(missing);
    }

    /// Quadratic drag, in proportion to how much of the body is in the
    /// water.
    ///
    /// Two coefficients rather than one, because a body is not the same
    /// shape from every direction -- see [`WATER_DRAG_SIDEWAYS`]. And
    /// scaled by the submerged fraction, so wading out of a lake is a
    /// continuous thing rather than a cliff at the waist: half a body
    /// in the water is half the water pushing back on it.
    ///
    /// **The loss is clamped to the speed itself**, which is the whole
    /// of what makes an explicit integration of a v-squared law safe. A
    /// body arriving at twenty blocks a second inside one step would
    /// otherwise be handed a deceleration larger than its own velocity
    /// and come out of the frame travelling *backwards* -- fast. That is
    /// not a rounding error, it is a body fired back out of a lake, and
    /// it is the one failure mode this model has.
    fn apply_water_drag(&mut self, dt: f32) {
        let wet = (self.submersion / PLAYER_HEIGHT).clamp(0.0, 1.0);
        if wet <= 0.0 {
            return;
        }

        let sideways = Vec3::new(self.velocity.x, 0.0, self.velocity.z);
        let speed = sideways.length();
        if speed > 1e-4 {
            let resistance = WATER_LINEAR_SIDEWAYS * speed + WATER_DRAG_SIDEWAYS * speed * speed;
            let lost = (resistance * wet * dt).min(speed);
            let kept = (speed - lost) / speed;
            self.velocity.x *= kept;
            self.velocity.z *= kept;
        }

        let rising = self.velocity.y.abs();
        if rising > 1e-4 {
            let resistance = WATER_LINEAR_VERTICAL * rising + WATER_DRAG_VERTICAL * rising * rising;
            let lost = (resistance * wet * dt).min(rising);
            self.velocity.y -= lost * self.velocity.y.signum();
        }
    }

    /// Bleeds horizontal speed off, framerate-independently.
    ///
    /// **The exponential is the whole of that claim, and the claim used
    /// to be false.** This was `v * (1 - friction * dt)`, which is the
    /// first-order approximation of the same law -- and first order is
    /// not good enough for the thing a player actually feels here, which
    /// is *how far they slide after letting go*. That distance came out
    /// as `v / friction * (1 - friction * dt)`: 0.37 blocks at sixty
    /// frames a second against 0.46 at three hundred, on the same stone,
    /// from the same speed. A quarter of the stopping distance decided by
    /// the machine, and decided the wrong way round -- the worse the
    /// frame rate, the more abruptly the player stopped, so the game got
    /// *twitchier* exactly when it was struggling.
    ///
    /// Worse at the far end: past `1 / friction` seconds in one step the
    /// factor went negative and was clamped to zero, so on stone
    /// (friction 12) any frame longer than a twelfth of a second stopped
    /// a sprinter dead. `PHYSICS_STEP` in `lib.rs` keeps the shipped game
    /// off that cliff; the collider's own tests, which run frames of a
    /// tenth of a second on purpose, were over it.
    ///
    /// The construction is the one flight already uses for the same
    /// reason -- see [`FLY_RESPONSE_SECONDS`].
    ///
    /// The *top* speed is unaffected, and that is worth saying because it
    /// is the number the anti-cheat is calibrated against: walking is an
    /// acceleration fighting this friction, and the acceleration step is
    /// capped by how much speed is actually missing (see `accelerate`),
    /// so the balance still lands exactly on `move_speed` whatever `dt`
    /// is.
    fn apply_friction(&mut self, friction: f32, dt: f32) {
        let speed = self.horizontal_speed();
        if speed < 1e-4 {
            self.velocity.x = 0.0;
            self.velocity.z = 0.0;
            return;
        }
        let scale = (-friction * dt).exp();
        self.velocity.x *= scale;
        self.velocity.z *= scale;
    }

    /// Adds speed in `wish_dir`, but never past `wish_speed` *in that
    /// direction*.
    ///
    /// The projection is the whole mechanism. Because the cap applies to
    /// the component of velocity along `wish_dir` rather than to the
    /// total, a player already moving faster than the cap in the
    /// direction they are asking for gets nothing at all, while one
    /// moving across it can still turn. Ground movement sets the cap to
    /// full walking speed and air movement to almost nothing, and that
    /// single number is the difference between the two.
    fn accelerate(&mut self, wish_dir: Vec3, wish_speed: f32, accel: f32, dt: f32) {
        if wish_dir.length_squared() < 1e-6 || wish_speed <= 0.0 {
            return;
        }
        let before = self.horizontal_speed();
        let along = self.velocity.x * wish_dir.x + self.velocity.z * wish_dir.z;
        let missing = wish_speed - along;
        if missing <= 0.0 {
            return;
        }
        let step = (accel * wish_speed * dt).min(missing);
        self.velocity.x += wish_dir.x * step;
        self.velocity.z += wish_dir.z * step;

        // **Hitting a wall must never make you faster.**
        //
        // The cap above is on the component of velocity *along the
        // direction asked for*, which is exactly what makes momentum
        // work -- and it has a hole in it that a wall opens. Press
        // almost-parallel into a wall and the blocked axis is zeroed
        // every frame, so that projection reads far below the real
        // speed; the cap then keeps handing out acceleration, and the
        // component *along the wall* grows without limit. At a shallow
        // enough angle it reaches tens of blocks a second: the player
        // is flung along the wall, and on a server the anti-cheat
        // rightly reads that as speed hacking and rubber-bands them
        // back -- which is what "it teleports me when I hit a wall"
        // was.
        //
        // So the total is capped as well: acceleration may bring a
        // player up to their own top speed and never past it, while
        // anything they *arrived* with is theirs to keep (a running
        // jump has to stay a running jump).
        let cap = wish_speed.max(before);
        let after = self.horizontal_speed();
        if after > cap && after > 1e-6 {
            let scale = cap / after;
            self.velocity.x *= scale;
            self.velocity.z *= scale;
        }
    }

    /// Samples the world for water at the feet and at eye level.
    ///
    /// **How deep the cell is, not merely whether it holds water.** Both
    /// halves of that matter now that water flows: an eighth-deep film
    /// left behind by a receding puddle is not something to swim in, and
    /// even a *full* cell of water stops a little short of the top of
    /// its cell (see `fluid::SURFACE_DROP`) -- so asking `is_liquid`
    /// turned the underwater fog on a hand's breadth above the surface
    /// the mesher had drawn. `fluid::covers` is the line the mesher
    /// draws, which is the whole reason it lives in the shared crate.
    ///
    /// **And the cell above each one**, which is the half of that rule
    /// this used to be missing. `fluid::surface_height` is the
    /// *shoreline* answer; underneath a surface the drop belongs to the
    /// cell where the air starts and to nobody else, which is what
    /// `fluid::surface_height_with_above` says and what the server's
    /// drowning check and the anti-cheat have both read since the day a
    /// player drowned on the sea floor found it. See the note at the
    /// maximum below for what the client's copy of that mistake cost.
    /// What the flow simulation is moving past the body, in blocks a second
    /// as (x, z): `fluid::running` read at the cell the feet are in, or the
    /// one over it where the feet are below a full cell's water. Directions
    /// are the same in the local frame as in the world's, so nothing needs
    /// turning back.
    fn running_water(&self, chunks: &impl Solids) -> (f32, f32) {
        let (x, z) = (self.at.x.floor() as i32, self.at.z.floor() as i32);
        let feet = self.at.y.floor() as i32;
        for y in [feet, feet + 1] {
            let push = primitive_shared::fluid::running(x, y, z, &|x, y, z| chunks.block_at(x, y, z));
            if push != (0.0, 0.0) {
                return primitive_shared::fluid::running_velocity(push);
            }
        }
        (0.0, 0.0)
    }

    fn refresh_fluid_state(&mut self, chunks: &impl Solids) {
        let feet = self.at;
        let Some(column) = chunks.column(feet.x.floor() as i32, feet.z.floor() as i32) else {
            self.submersion = 0.0;
            self.in_water = false;
            self.swimming = false;
            self.submerged = false;
            return;
        };

        // The highest water surface anywhere inside the collider, which
        // is not always the cell the feet are in: a player standing in
        // a doorway of a flooded room has water over their head and air
        // around their ankles, and what they are in is the water.
        //
        // One column rather than three cell lookups. The block store is
        // a hash map keyed by chunk, and this runs twice per physics
        // step; finding the column once and reading down it is the same
        // move the collider makes for the same reason.
        let first = feet.y.floor() as i32;
        let last = (feet.y + PLAYER_HEIGHT).floor() as i32;
        let (x, z) = (feet.x.floor() as i32, feet.z.floor() as i32);
        let mut surface = f32::NEG_INFINITY;
        for gy in first..=last {
            // **Through the water a cell holds** (`Solids::as_water`): a
            // flooded campfire's ring under the feet is water to wade in.
            let block = chunks.as_water(x, gy, z, column.block(gy));
            if primitive_shared::types::is_liquid(block) {
                // **With the cell above in hand, which is the whole of
                // what `surface_height` alone gets wrong.** A full cell
                // of water stops `fluid::SURFACE_DROP` short of its
                // ceiling, and that drop belongs to the cell where the
                // air starts and to no other -- so asking
                // `surface_height` of a *submerged* cell put the top of
                // the water an eighth of a block below where the mesher
                // draws it and where the server's drowning check and the
                // anti-cheat both read it (`fluid::covers_with_above`,
                // which is where the same twelve per cent was found and
                // closed on the other side of the wire).
                //
                // Nothing about the *waterline* moved: the topmost wet
                // cell has air over it and still answers 0.88, and the
                // maximum below picks that cell whenever the player's
                // head is anywhere near it. What moved is a player
                // wholly under water, whose submersion used to swing
                // between 1.68 and 1.8 with nothing but the fraction of
                // a block their feet happened to be standing at -- and
                // buoyancy is a spring in that number (see `BUOYANCY`),
                // so the lift on a diver pulsed between 2.4 and 4.0
                // blocks a second squared, once a block, for as long as
                // they swam. It read as the water being lumpy.
                let above = chunks.as_water(x, gy + 1, z, column.block(gy + 1));
                surface = surface
                    .max(gy as f32 + primitive_shared::fluid::surface_height_with_above(block, above));
            }
        }

        self.submersion = (surface - feet.y).clamp(0.0, PLAYER_HEIGHT);
        self.in_water = self.submersion > 0.0;
        self.swimming = self.submersion >= SWIM_DEPTH;
        // Asked of the depth rather than of the eye's own cell, so the
        // one number decides all three. The answer is the same in every
        // case either would call ordinary.
        self.submerged = self.submersion > EYE_HEIGHT;
    }

    /// Moves along one axis, stopping *against* whatever is in the way
    /// rather than giving up on the whole step.
    ///
    /// **This used to revert the move entirely.** Reverting is the
    /// plan's suggested starting point and it was fine while every solid
    /// thing was a whole cell: the player ends the frame up to one
    /// frame's travel short of the surface, and the next frame closes a
    /// little more of the gap, so the error is invisible on a floor
    /// whose height is always an integer. It stops being fine the moment
    /// surfaces sit at eighths of a block -- the player hovers a
    /// centimetre or two above a drift of snow, the gap changes with
    /// frame rate, and the same drift reads as a different height
    /// depending on how fast the machine is. Sweeping to contact puts
    /// the feet exactly on the surface, whatever height it is.
    fn move_axis(
        &mut self,
        chunks: &impl Solids,
        other_players: &[Vec3],
        delta: f32,
        axis: usize,
        backing: bool,
        was_grounded: bool,
    ) {
        // **Backwards, the heels first** (`Heels::travel`): a move against
        // the way the body faces stops where the figure behind the eye meets
        // a wall, as a wall in front stops the collider -- and the speed into
        // it goes with it, as it does against a wall in front. Only on a step
        // back against the look (`backing`, `heels::backing`): a strafe is
        // never one.
        let mut delta = delta;
        if axis != Y && backing {
            if let Some(heels) = self.heels_now() {
                let allowed = heels.travel(chunks, self.at.into(), delta, axis);
                if allowed != delta {
                    delta = allowed;
                    self.velocity[axis] = 0.0;
                }
            }
        }
        if delta == 0.0 {
            return;
        }
        let hit = sweep_axis(chunks, other_players, self.at, self.span(), delta, axis);
        if !hit.blocked {
            self.at[axis] += hit.allowed;
            return;
        }

        // Blocked horizontally, on the ground, by something low: walk up
        // it instead of into it. Without this a single layer of ash
        // across a path stops a running player dead, which is not what
        // an ankle-deep drift does.
        //
        // **Not while rising.** A step is a walk-up, and a player on the
        // way up out of a jump is not walking. Letting it fire there
        // added half a block to a jump that hit a ledge -- and, worse,
        // it set `grounded` in the middle of a climb, which is the
        // client telling the server it is standing on something while
        // demonstrably ascending over air. That is the signature of a
        // flight cheat, the anti-cheat flags it, and the correction it
        // sends *is* the teleport players were seeing at walls.
        //
        // Tried before the partial move is applied, so the step starts
        // from where the player was rather than from where they were
        // stopped -- otherwise a successful step travels the blocked
        // distance twice.
        if axis != Y
            && was_grounded
            && self.velocity.y <= 0.0
            && self.try_step(chunks, other_players, delta, axis, hit.top)
        {
            return;
        }
        self.at[axis] += hit.allowed;

        // Zero the offending component so gravity doesn't keep trying to
        // push us through the floor every frame.
        if axis == Y {
            if self.velocity.y < 0.0 {
                self.grounded = true;
            }
            self.velocity.y = 0.0;
        } else {
            // A swimmer pressed against something climbs it instead of
            // stopping against it. See `LEDGE_CLIMB_SPEED`: this is the
            // step-up a swimmer cannot have, because a step-up needs
            // ground to have been standing on.
            //
            // Set to a floor rather than added, so it is a steady rise
            // along the obstacle and not an accumulating shove -- and
            // only while the player is actually asking to go that way,
            // which is what `hit.blocked` on a non-zero delta means.
            //
            // `afloat` and not `swimming`, for the reason written out
            // over the stroke in `update`: the climb used to stop where
            // the water stopped being waist deep, which left the player
            // pinned against the bank with their head out and no way up
            // it. It ends at the surface either way -- that is what
            // `in_water` means -- and `was_grounded` keeps it from
            // becoming a free ride up a cliff for somebody merely
            // *standing* in a ford.
            //
            // **Not for a diver.** A swimmer stroking down into the water at
            // a wall -- the face over the mouth of a flooded tunnel -- was
            // carried up it at the climb's pace, against the stroke, to the
            // surface: the climb took the wall for a bank, and the tunnel a
            // body lying along the water fits through could never be
            // reached. A stroke aimed down (`DIVING_SLOPE`) is going down
            // the wall, and slides down it.
            if self.afloat(was_grounded) && !self.diving {
                self.velocity.y = self.velocity.y.max(LEDGE_CLIMB_SPEED);
            }
            self.velocity[axis] = 0.0;
        }
    }

    /// [`Player::heels`] this step, or nothing where the figure is not stood
    /// behind the eye whatever the caller said: swimming, lying along the
    /// water, flying.
    fn heels_now(&self) -> Option<primitive_shared::heels::Heels> {
        self.heels.filter(|_| !self.swimming && !self.lying_along && !self.flying)
    }

    /// **Steps the body out of its heels' way** -- the figure behind the
    /// eye, which a turn with the back to a wall puts in it -- by the wall's
    /// side and never back against the facing (`Heels::way_out`), at
    /// [`HEELS_STEP_SPEED`] at most, as a push out of a collision.
    ///
    /// **Only where it can go all the way**: the collider where the push ends
    /// has to be in nothing and, for a body on the ground, on something. In
    /// a corridor too narrow for the figure to stand across it, or with the
    /// back to a wall and a ledge's lip in front, it does nothing at all, and
    /// the figure's heels are left where they were before there were heels
    /// -- in the wall, out of the world's draw and drawn over it
    /// (`OwnBody::leave_out_the_buried`). Rejected: going as far as there is
    /// room for, which in a corridor a block across walked a body into the
    /// wall it faced for a figure that still did not fit.
    ///
    /// **Swept, never set**: the way is walked by the collider's own sweep,
    /// so a post or another player between here and there stops it.
    ///
    /// **Never against the keys** (`wish`): a step out that goes back the way
    /// the player is walking waits until they stop. The figure faces where
    /// it faced a moment ago (`player_pose::TURN_FROM`), and a crouch
    /// strafing into a corridor too narrow for it to stand across, its body
    /// still half turned, had its heels in the corridor's end and a way out
    /// back along the strafe at two blocks a second -- faster than a crouch
    /// walks, so the player stood still at the corridor's mouth, holding the
    /// key, for as long as they held it.
    fn out_of_the_heels_way(&mut self, chunks: &impl Solids, other_players: &[Vec3], wish: Vec3, dt: f32) {
        let Some(heels) = self.heels_now() else {
            return;
        };
        let Some([wx, wz]) = heels.way_out(chunks, self.at.into()) else {
            return;
        };
        let way = Vec3::new(wx, 0.0, wz);
        if way.dot(Vec3::new(wish.x, 0.0, wish.z)) < 0.0 {
            return;
        }
        let there = self.at + way;
        if overlaps_anything(chunks, other_players, there, self.span()) {
            return;
        }
        let under = Vec3::new(0.0, 4.0 * CONTACT_SKIN, 0.0);
        let on_ground = aabb_intersects_solid(chunks, self.at - under, self.span());
        if on_ground && !aabb_intersects_solid(chunks, there - under, self.span()) {
            return;
        }
        let step = way * (HEELS_STEP_SPEED * dt.max(0.0) / way.length()).min(1.0);
        for axis in [X, Z] {
            if step[axis] != 0.0 {
                let hit = sweep_axis(chunks, other_players, self.at, self.span(), step[axis], axis);
                self.at[axis] += hit.allowed;
            }
        }
    }

    /// Tries to finish a blocked horizontal move by rising over what
    /// blocked it. Returns whether it worked.
    ///
    /// Three things have to hold, and each of them is a way this could
    /// otherwise become a cheat rather than a convenience: the obstacle
    /// has to be low enough to step onto, there has to be room for the
    /// player at the raised height (or a step into a one-block gap would
    /// push their head into the ceiling), and the move has to actually
    /// complete up there (or the player would be lifted for nothing and
    /// then walk into the same wall).
    fn try_step(
        &mut self,
        chunks: &impl Solids,
        other_players: &[Vec3],
        delta: f32,
        axis: usize,
        obstacle_top: f32,
    ) -> bool {
        let lift = obstacle_top - self.at.y;
        if lift <= 0.0 || lift > PLAYER_STEP_HEIGHT {
            return false;
        }
        let raised = self.at + Vec3::new(0.0, lift + CONTACT_SKIN, 0.0);
        if overlaps_anything(chunks, other_players, raised, self.span()) {
            return false;
        }
        let hit = sweep_axis(chunks, other_players, raised, self.span(), delta, axis);
        if hit.blocked {
            return false;
        }
        self.at = raised;
        self.at[axis] += hit.allowed;
        self.grounded = true;
        self.velocity.y = self.velocity.y.max(0.0);
        self.step_lag.feet_moved(lift);
        true
    }

    /// Pushes the player out of anything they are *already* inside.
    ///
    /// **The bug this fixes is being stuck in a wall.** Collision
    /// resolution answers "may I move there", and it answers it
    /// correctly -- but it has nothing to say about a player who is
    /// inside a block before the frame starts, and every direction they
    /// then try to move is blocked by the very block they are in. The
    /// player is welded in place, and since the floor of that block is
    /// under their feet the whole time, it reads exactly like having
    /// sunk into the wall.
    ///
    /// It is not a rare state. A block can appear around a player: sand
    /// lands on them, terrain arrives late while they are falling
    /// through where it will be, another player builds against them at
    /// the moment they step back, or the server rubber-bands them into
    /// geometry. Placement refuses to build *into* a player, which
    /// covers the deliberate case and none of the others.
    ///
    /// **Another player is one of the things you can be inside**, and
    /// the commonest one in a game with more than one person in it.
    /// A remote player's box is carried by the network rather than by
    /// this collider, so it walks straight through anybody standing
    /// still -- and this used to look only at blocks, so whoever it
    /// landed on was blocked on all six sides by the very box they were
    /// in. Not stuck in a wall: stuck in mid-air, unable to walk and
    /// unable to fall, until the other player wandered off.
    ///
    /// Up first, and by a wide margin: standing on the block that
    /// arrived is what a person would do, and it is the only escape
    /// that never drops anybody through a floor. Sideways is the
    /// fallback, shallowest side first. Somebody sealed in solid rock
    /// gets neither, and has to dig -- but they are not being dragged
    /// anywhere either.
    fn escape_solids(&mut self, chunks: &impl Solids, other_players: &[Vec3]) {
        let (min, max) = player_box(self.at, self.span());
        // How far to move along each direction to clear everything the
        // collider currently overlaps.
        let mut trapped = false;
        let mut up = 0.0f32;
        let mut push = [0.0f32; 4]; // +x, -x, +z, -z
        for_each_overlap(
            chunks,
            other_players,
            self.at,
            self.span(),
            |bmin, bmax, bark| {
                trapped = true;
                // **Never up out of bark.** A player a hair inside a palm's
                // lean is beside a trunk, not buried under it, and standing
                // them on the slice they touch is the quarter-cell ratchet
                // `for_each_solid_tagged` describes, by the rescue door.
                // Sideways is always the way out of a trunk.
                up = up.max(if bark { f32::INFINITY } else { bmax[1] - min[1] });
                push[0] = push[0].max(bmax[0] - min[0]);
                push[1] = push[1].max(max[0] - bmin[0]);
                push[2] = push[2].max(bmax[2] - min[2]);
                push[3] = push[3].max(max[2] - bmin[2]);
            },
        );
        if !trapped {
            return;
        }

        let clear = |player: &Self, offset: Vec3| {
            !overlaps_anything(chunks, other_players, player.at + offset, player.span())
        };
        let step = CONTACT_SKIN * 2.0;
        // Sideways, shallowest first, so the player leaves by the face
        // they are nearest to rather than crossing the block.
        let mut sides = [
            (push[0], Vec3::X),
            (push[1], -Vec3::X),
            (push[2], Vec3::Z),
            (push[3], -Vec3::Z),
        ];
        sides.sort_by(|a, b| a.0.total_cmp(&b.0));

        // Up first -- but only while it is *a way out*, rather than
        // merely *some* way out.
        //
        // Standing on the block that arrived is what a person would do
        // and it is the only escape that never drops anybody through a
        // floor, so it is worth going out of the way for: up to a
        // step's worth further than simply stepping aside would cost,
        // which is exactly the amount of climbing this game already
        // hands out for free. Sand landing at your feet is a metre up
        // against half a metre sideways, and up still wins.
        //
        // Past that it stops being a rescue. A player who has drifted a
        // fraction of a millimetre into the side of a block is not
        // buried in it, and putting them on its roof to resolve that is
        // the "выскакивает на них" half of the complaint -- a metre of
        // free climb, out of nowhere, for walking into a wall.
        let nearest_side = sides
            .iter()
            .map(|&(distance, _)| distance)
            .filter(|distance| *distance > 0.0)
            .fold(f32::INFINITY, f32::min);
        if up > 0.0 && up <= MAX_ESCAPE && up <= nearest_side + PLAYER_STEP_HEIGHT {
            let offset = Vec3::new(0.0, up + step, 0.0);
            if clear(self, offset) {
                self.at += offset;
                // **Paid for out of the jump, in the air** -- the block laid
                // under a rising player arrives from the server a frame or
                // two after the feet passed half way up it, and this is
                // the door it comes in by. See `settle_onto_step`: a lift
                // that left the rise as it was threw the jump the height of
                // the lift over its own top (1.76 against 1.45 in the
                // scenario that climbs a column). On the ground it is the
                // rescue it always was.
                let rise = self.velocity.y.max(0.0);
                self.velocity.y = if self.grounded {
                    rise
                } else {
                    (rise * rise + 2.0 * GRAVITY * offset.y).max(0.0).sqrt()
                };
                self.grounded = true;
                // **...and the view follows it the way it follows a step.**
                // A layer laid under a player standing still arrives in the
                // cell the feet are in, and this is the door it comes in by
                // -- before `settle_onto_step`, which eases its own lift and
                // so never saw it. The feet went up a quarter in one frame
                // and the eye with them: "ставлю под себя слои земли, игрока
                // резко ставит на новый слой", where a walked step glides.
                // Only a step's worth: past that this is a rescue from inside
                // a block, and a view trailing a whole block behind the feet
                // would be drawn from inside what buried them.
                if offset.y <= PLAYER_STEP_HEIGHT + step {
                    self.step_lag.feet_moved(offset.y);
                }
                return;
            }
        }
        for (distance, direction) in sides {
            if distance <= 0.0 || distance > MAX_ESCAPE {
                continue;
            }
            let offset = direction * (distance + step);
            if clear(self, offset) {
                self.at += offset;
                return;
            }
        }
        // Entombed. Leave them where they are: a player who cannot get
        // out by moving can get out by digging, and shoving them
        // through a wall to somewhere "free" is how someone ends up
        // inside a mountain.
    }

    /// Lifts the player out of anything shallow they are standing in.
    ///
    /// One case, and it is the commonest placement in the game: looking
    /// down and laying a layer of material on the ground you are
    /// standing on. The cell your feet are in is the cell it goes in, so
    /// for one frame the player is inside it. The placement check
    /// deliberately allows that (see `block_overlaps_player`) on the
    /// promise that physics resolves it, and this is where the promise
    /// is kept.
    fn settle_onto_step(&mut self, chunks: &impl Solids, other_players: &[Vec3], airborne: bool) {
        let (min, max) = player_box(self.at, self.span());
        let mut top = self.at.y;
        // Never onto bark: the ratchet `try_step` had on a palm (see
        // `Contact::top`) is the same ratchet here, a quarter slice at a time,
        // for a player who ends a frame a hair inside the lean.
        //
        // **Only a box the collider is actually inside.** `for_each_solid_tagged`
        // hands over every box in the cells the body spans, touched or not
        // (see `for_each_overlap` for why it is coarse), and this used to lift
        // onto any of them. While every solid filled its cell that was the
        // same question; a shaped block's boxes are not. A step's riser shares
        // its tread's cell, so the frame that stepped a player onto the tread
        // stood them on the riser five sixteenths behind them -- a whole block
        // in one frame, "у них нету ступени и меня сразу поднимает". A drying
        // rack's upper frame is two cells up, and a jump whose apex came
        // within half a block of it put the jumper on top of a thing two
        // blocks tall ("могу взбираться на любые не полные блоки, в том числе
        // на сушилку, за 1 прыжок") -- every model-shaped block the same way.
        // Rejected: settling only while not rising. That closes the jump and
        // leaves the step, which is walked.
        for_each_solid_tagged(chunks, min, max, |bmin, bmax, bark| {
            let inside = min.x < bmax[0] - CONTACT_SKIN
                && max.x > bmin[0] + CONTACT_SKIN
                && min.z < bmax[2] - CONTACT_SKIN
                && max.z > bmin[2] + CONTACT_SKIN
                && min.y < bmax[1] - CONTACT_SKIN
                && max.y > bmin[1] + CONTACT_SKIN;
            if inside && !bark && bmax[1] > top && bmax[1] - self.at.y <= PLAYER_STEP_HEIGHT {
                top = bmax[1];
            }
        });
        let lift = top - self.at.y;
        if lift <= 0.0 {
            return;
        }
        let raised = self.at + Vec3::new(0.0, lift + CONTACT_SKIN, 0.0);
        if overlaps_anything(chunks, other_players, raised, self.span()) {
            return; // no room above: leave them where they are
        }
        self.at = raised;
        self.grounded = true;
        // **The lift is paid for out of the jump.** A block laid under a
        // rising player -- the column climbed a jump at a time -- goes in as
        // soon as the feet are half a block up it (`block_overlaps_player`),
        // and this stands them on its top in one frame. It used to hand the
        // jump on untouched, so the body went on rising from half a block
        // higher than it was: every layer threw the player half a block
        // over their own jump ("ставлю блоки под себя -- резко дёргает
        // вверх"). Taking the lift off the rise as gravity would have
        // (v² - 2gh) tops the jump out exactly where it would have topped
        // out anyway; a body that was not rising is untouched, so a step
        // walked onto is what it was. Only in the air (`airborne`, off the
        // ground when the frame began): a body on its feet that is lifted
        // is climbing, and its rise is the climb's, not a jump's.
        let rise = self.velocity.y.max(0.0);
        self.velocity.y = if airborne {
            (rise * rise + 2.0 * GRAVITY * (lift + CONTACT_SKIN)).max(0.0).sqrt()
        } else {
            rise
        };
        self.step_lag.feet_moved(lift);
    }
}

/// Which way a swimmer actually moves, given what they pressed and
/// where they are looking.
///
/// **Swimming follows the view; walking does not.** On the ground the
/// move direction is deliberately flattened -- looking at your feet must
/// not make you walk into the floor -- and `wish_dir` arrives already
/// flattened for exactly that reason. In water that flattening is the
/// difference between a game you can dive in and one you cannot: there
/// is no crouch key here, so *pressing forward while looking down* is
/// the only way down there is, and without it a swimmer can rise (jump)
/// and stay level and nothing else.
///
/// So the horizontal part is what the keys asked for, and the vertical
/// part is how much of that ask was "forward" times how steeply the
/// player is looking. Strafing stays level however you look, which is
/// what a player expects from a key that means "sideways"; pressing
/// back while looking down swims *up*, which is what backing away from
/// something on the sea floor should do.
fn stroke_direction(wish_dir: Vec3, look: Vec3) -> Vec3 {
    let flat = Vec3::new(look.x, 0.0, look.z);
    let Some(flat) = flat.try_normalize() else {
        // Looking exactly along the vertical: there is no "forward" to
        // measure the input against. Cannot happen with the camera's
        // pitch limit, and answering "no dive" beats answering with a
        // divide by zero.
        return wish_dir;
    };
    // Rise per unit of horizontal travel along the view. Clamped
    // because it goes to infinity as the view approaches vertical, and
    // an infinity here would come back as a NaN position.
    let slope = (look.y / Vec3::new(look.x, 0.0, look.z).length().max(1e-3)).clamp(-64.0, 64.0);
    let forward = wish_dir.dot(flat);
    Vec3::new(wish_dir.x, forward * slope, wish_dir.z)
        .try_normalize()
        .unwrap_or(Vec3::ZERO)
}

/// Axis indices, matching `Vec3`'s own component order so a coordinate
/// can be addressed by number instead of by three near-identical
/// branches.
const X: usize = 0;
const Y: usize = 1;
const Z: usize = 2;

/// What a build/break ray found: the cell it stopped in, and the cell it
/// came from -- which is where a new block would go.
pub type BlockHit = ((i32, i32, i32), (i32, i32, i32));

/// A voxel raycast for breaking and placing blocks: returns the block
/// hit and the cell in front of it, which is where a new block would go.
///
/// **This used to sample the ray every five centimetres.** Two things
/// were wrong with that, and only one of them was speed. It cost 120
/// chunk lookups per cast at a six-block reach -- three casts a frame,
/// for mining, placing and checking whether a punch would land through a
/// wall -- against the ten or so cells a six-block ray actually crosses.
/// And it was *approximate*: the cell in front of the hit was whichever
/// cell the previous sample happened to be in, so a ray crossing two
/// boundaries within one step reported a placement cell diagonally
/// adjacent to the face the player clicked. Rare, unreproducible, and
/// exactly the sort of thing that reads as the game misbehaving.
///
/// This walks cell by cell (the standard grid traversal: keep the
/// distance to the next boundary on each axis, always advance the
/// nearest), so every cell the ray enters is visited exactly once, in
/// order, and the cell it came from is known rather than guessed.
///
/// Loose material is why the hit test is not simply "is this cell
/// targetable". A layer fills part of its cell, so a ray passing over
/// the top of a drift of snow must carry on to whatever is behind it
/// instead of stopping at a block of air the snow is not in.
pub fn raycast_block(
    chunks: &ChunkManager,
    origin: DVec3,
    dir: Vec3,
    max_distance: f32,
) -> Option<BlockHit> {
    raycast_block_for(chunks, origin, dir, max_distance, false)
}

/// **What stands between a blow and a body**: [`raycast_block`], passing
/// through what a fist or a haft goes through -- a plant of the cross shape
/// and a thing lying flat on the ground (`types::is_cross`, `is_flat`).
///
/// "проблема с коллизией травы". A tuft is something to *aim* at -- it is cut,
/// mown and picked by looking at it, so its box stays in the ray the hands
/// use -- but the line of sight a blow was checked against was that same
/// ray, and high grass is two cells of box a chest high. A sheep grazing in
/// it, or a friend standing in it, was behind a wall: every swing at them
/// landed on nothing, and nothing was cut either, because the swing was
/// spent on the body the crosshair was on. Measured: six blows of a stick at
/// a sheep in high grass, none landed (`grass_tests`).
///
/// Rejected: *giving the high grass a smaller aim box*, which is the box a
/// player cuts it by and outlines it with; the outline would stop at the
/// knee of a plant drawn to the chest. And *skipping every non-collidable
/// block*, which would let a blow through a crown of leaves -- a thicket is
/// pushed through, but a swing into one is a swing into branches. A shot is
/// already decided by what it collides with (the server's `arrows`), so a
/// blow and an arrow now agree about the grass.
pub fn raycast_blow(chunks: &ChunkManager, origin: DVec3, dir: Vec3, max_distance: f32) -> Option<BlockHit> {
    let passes = |block: primitive_shared::types::BlockId| {
        primitive_shared::types::is_cross(block) || primitive_shared::types::is_flat(block)
    };
    let mut start = 0.0f32;
    // A meadow is a cell of grass a block, and a blow reaches a few: the
    // bound is for a ray along a field, never for one that is met.
    for _ in 0..32 {
        let from = origin + dir.as_dvec3() * f64::from(start);
        let hit = raycast_block(chunks, from, dir, max_distance - start)?;
        let (cell, _) = hit;
        if !chunks.block_at(cell.0, cell.1, cell.2).is_some_and(passes) {
            return Some(hit);
        }
        // On from where the ray leaves that cell.
        let mut exit = f64::INFINITY;
        for (axis, d) in dir.to_array().into_iter().enumerate() {
            let (low, at) = (f64::from([cell.0, cell.1, cell.2][axis]), from.to_array()[axis]);
            let d = f64::from(d);
            if d > 0.0 {
                exit = exit.min((low + 1.0 - at) / d);
            } else if d < 0.0 {
                exit = exit.min((low - at) / d);
            }
        }
        start += exit.max(0.0) as f32 + 1e-4;
        if start >= max_distance {
            return None;
        }
    }
    None
}

/// The same ray, told whether water counts as something to stop at.
///
/// **Breaking and placing say no; the right click says yes.** Water is
/// not a target -- a ray that stopped at the surface of a lake could
/// never reach the sand under it -- and that rule made drinking from a
/// river impossible: the click found no cell, so the client sent
/// nothing and every rule the server had about mouthfuls, ponds and
/// salt was unreachable. See `geometry::block_box_for_aim`.
///
/// **Cast from beside the eye, not from the planet's origin**, for the
/// reason `Local` gives for the collider: an eye a million blocks out is a
/// number with sixteenths between its neighbours, and a ray that starts a
/// sixteenth off picks the block beside the one under the crosshair. The
/// walk is done in the frame of the eye's own block and the cells it finds
/// are handed back in the world.
pub fn raycast_block_for(
    chunks: &ChunkManager,
    origin: DVec3,
    dir: Vec3,
    max_distance: f32,
    include_liquid: bool,
) -> Option<BlockHit> {
    let frame = Local::around(chunks, origin);
    let ((hx, hy, hz), (px, py, pz)) = raycast_in(&frame, frame.local(origin), dir, max_distance, include_liquid)?;
    Some(((hx + frame.x, hy, hz + frame.z), (px + frame.x, py, pz + frame.z)))
}

fn raycast_in(
    chunks: &impl Solids,
    origin: Vec3,
    dir: Vec3,
    max_distance: f32,
    include_liquid: bool,
) -> Option<BlockHit> {
    // **A prickly pear's crown first** (`opuntia::crown_extent`): its pads
    // stand in cells of air up to three away from the clump that draws them,
    // which the walk below never asks about, so the crowns round the ray are
    // looked for and the nearest pad they put in its way is the distance the
    // walk has to beat. The walk itself passes crowned clumps by
    // (`ray_enters_block`), or it would stop on the clump's cell wherever the
    // pads in it were.
    let crown = crown_in_the_way(chunks, origin, dir, max_distance);
    let reach = crown.map_or(max_distance, |(distance, _)| distance);
    if let Some(hit) = walk_cells(chunks, origin, dir, reach, include_liquid) {
        return Some(hit);
    }
    let (distance, clump) = crown?;
    // Where a block put against the pad would go: the cell the ray was in
    // just before it met it, which is air -- the crown is laid where nothing
    // else is.
    let before = origin + dir * (distance - 1e-3);
    let place = (before.x.floor() as i32, before.y.floor() as i32, before.z.floor() as i32);
    Some((clump, place))
}

/// The nearest pad or limb of a prickly pear's crown on this ray, as (how
/// far, the clump that draws it). Looks for clumps on
/// their tree's wood in the box the ray crosses, widened by how far a crown
/// reaches (`opuntia::CROWN_REACH_CELLS`): a column lookup a column, and a
/// crown built only for a clump that is there, which in most of the world is
/// none.
/// How far from the eye the clump of a crown may be and still be cut by
/// aiming at its pads: half a block under the server's limit
/// (`combat::BLOCK_REACH` plus its slack), for the eye the server
/// measures from being a little off the one the ray left.
const CROWN_CUT_REACH: f32 =
    primitive_shared::combat::BLOCK_REACH + primitive_shared::combat::BLOCK_REACH_SLACK - 0.5;

fn crown_in_the_way(chunks: &impl Solids, origin: Vec3, dir: Vec3, max_distance: f32) -> Option<(f32, (i32, i32, i32))> {
    use primitive_shared::types::{block_kind, BLOCK_CACTUS};
    let (side, up) = primitive_shared::opuntia::CROWN_REACH_CELLS;
    let end = origin + dir * max_distance;
    let (lo, hi) = (origin.min(end).floor(), origin.max(end).floor());
    let mut best: Option<(f32, (i32, i32, i32))> = None;
    for x in lo.x as i32 - side..=hi.x as i32 + side {
        for z in lo.z as i32 - side..=hi.z as i32 + side {
            let Some(column) = chunks.column(x, z) else { continue };
            for y in lo.y as i32 - up..=hi.y as i32 {
                let block = column.block(y);
                if block_kind(block) != BLOCK_CACTUS {
                    continue;
                }
                let Some(size) = primitive_shared::opuntia::crown_size(column.block(y - 1)) else { continue };
                // A crown whose clump is past what the server lets a hand
                // reach (`AntiCheatSettings::max_reach`, five to the middle of
                // the cell) is not offered: the cut would be refused and the
                // crown drawn back a round trip later.
                let middle = Vec3::new(x as f32 + 0.5, y as f32 + 0.5, z as f32 + 0.5);
                if middle.distance(origin) > CROWN_CUT_REACH {
                    continue;
                }
                let (fx, fz) = chunks.frame();
                let hit = primitive_shared::geometry::crown_entry(
                    block,
                    (x + fx, y, z + fz),
                    (x, y, z),
                    size,
                    origin.to_array(),
                    dir.to_array(),
                    max_distance,
                );
                if let Some((distance, _)) = hit {
                    if best.is_none_or(|(nearest, _)| distance < nearest) {
                        best = Some((distance, (x, y, z)));
                    }
                }
            }
        }
    }
    best
}

fn walk_cells(
    chunks: &impl Solids,
    origin: Vec3,
    dir: Vec3,
    max_distance: f32,
    include_liquid: bool,
) -> Option<BlockHit> {
    let mut cell = [
        origin.x.floor() as i32,
        origin.y.floor() as i32,
        origin.z.floor() as i32,
    ];
    let origin = [origin.x, origin.y, origin.z];
    let dir = [dir.x, dir.y, dir.z];

    // Per axis: which way we are stepping, how far along the ray one
    // whole cell of that axis is, and how far to the first boundary.
    let mut step = [0i32; 3];
    let mut delta = [f32::INFINITY; 3];
    let mut next = [f32::INFINITY; 3];
    for axis in 0..3 {
        if dir[axis] > 0.0 {
            step[axis] = 1;
            delta[axis] = 1.0 / dir[axis];
            next[axis] = (cell[axis] as f32 + 1.0 - origin[axis]) / dir[axis];
        } else if dir[axis] < 0.0 {
            step[axis] = -1;
            delta[axis] = -1.0 / dir[axis];
            next[axis] = (cell[axis] as f32 - origin[axis]) / dir[axis];
        }
    }

    let mut travelled = 0.0f32;
    let mut previous = cell;
    loop {
        let mut hit = ray_enters_block(chunks, origin, dir, cell, travelled, max_distance, include_liquid)
            .map(|(distance, face)| (distance, face, cell));
        // **Snow on a lip is in the lip's cell to the eye** and in the cell
        // over it to the world (`types::rest_drop`), so a ray that comes into
        // the lip's cell through the side, over the lip, meets the snow
        // without ever passing through the cell the snow is in -- and took
        // the lip, turf and all, from under a player sweeping at the white.
        // The nearer of the two is what was hit.
        // ...and a thing set down on a lip, a slab or a step's tread
        // (`geometry::set_down_rest`), for the same reason: it lies in the
        // cell under its own.
        let ground = chunks.block_at(cell[0], cell[1], cell[2]);
        let lowered = ground.and_then(primitive_shared::types::coating_rests_at).is_some_and(|top| top < 1.0);
        let shelf = ground.and_then(primitive_shared::types::set_down_drop).is_some_and(|drop| drop > 0.0);
        if lowered || shelf {
            let above = [cell[0], cell[1] + 1, cell[2]];
            let lying = chunks.block_at(above[0], above[1], above[2]);
            // ...and a thing that stands on a lip or a slab
            // (`geometry::standing_rest`), whose legs are in the lip's cell,
            // and a body lying on one (`types::rests_on_its_ground`).
            if lying.is_some_and(|b| {
                (lowered && primitive_shared::types::is_flat(b))
                    || primitive_shared::types::is_set_down(b)
                    || primitive_shared::types::rests_on_its_ground(b)
            }) {
                if let Some((distance, face)) =
                    ray_enters_block(chunks, origin, dir, above, travelled, max_distance, include_liquid)
                {
                    if hit.is_none_or(|(nearest, _, _)| distance < nearest) {
                        hit = Some((distance, face, above));
                    }
                }
            }
        }
        if let Some((_, face, cell)) = hit {
            // Where a new block would go: across the face that was
            // actually hit, which for anything that fills its cell
            // *is* the cell the ray came from and for anything else
            // is not. Looking along the ground at a drift of snow
            // enters it through the top, and the cell the ray came
            // from is the drift next door -- which is where a block
            // placed on top of the drift used to end up, and why a
            // log built against it lay down instead of standing.
            let mut place = previous;
            if let Some(axis) = face {
                if step[axis] != 0 {
                    place = cell;
                    place[axis] -= step[axis];
                }
            }
            return Some((
                (cell[0], cell[1], cell[2]),
                (place[0], place[1], place[2]),
            ));
        }

        // Advance into the next cell across the nearest boundary.
        let axis = if next[0] < next[1] && next[0] < next[2] {
            0
        } else if next[1] < next[2] {
            1
        } else {
            2
        };
        if next[axis] > max_distance || !next[axis].is_finite() {
            return None;
        }
        previous = cell;
        travelled = next[axis];
        cell[axis] += step[axis];
        next[axis] += delta[axis];
    }
}

/// Does the ray actually pass through the *block* in this cell, rather
/// than merely through the cell?
///
/// It used to be enough to ask whether the cell held something
/// targetable, because everything targetable filled its cell. Now a
/// layer of snow is a slab on the floor, a tuft of grass is a pair of
/// planes inset from the walls, and a stone lying on the ground is
/// barely there at all -- so the ray is tested against the block's own
/// box (see `geometry::block_target_box`), and a ray that crosses the
/// empty part of the cell carries on to whatever is behind it.
///
/// `entered` is how far along the ray this cell begins, which is what
/// stops the test from finding a box the ray was already past: the
/// traversal visits cells in order, and a hit before the cell started is
/// a hit in some earlier cell that has already been ruled out.
///
/// Returns how far along the ray it hits, for the one caller that has two
/// cells to choose between (snow on a lip, in `raycast_in`), and *which
/// face* the ray came in through, since that -- and not the cell the ray
/// came from -- is what decides where a block placed against it goes. A
/// face of `None` is a ray that began inside the block, which has no face
/// to name.
fn ray_enters_block(
    chunks: &impl Solids,
    origin: [f32; 3],
    dir: [f32; 3],
    cell: [i32; 3],
    entered: f32,
    max_distance: f32,
    include_liquid: bool,
) -> Option<(f32, Option<usize>)> {
    if entered > max_distance {
        return None;
    }
    let block = chunks.block_at(cell[0], cell[1], cell[2])?;
    // A crowned prickly pear is met by its pads, which `raycast_in` asked
    // of every crown near the ray before this walk began.
    if primitive_shared::types::block_kind(block) == primitive_shared::types::BLOCK_CACTUS
        && primitive_shared::opuntia::crown_size(
            chunks.block_at(cell[0], cell[1] - 1, cell[2]).unwrap_or(primitive_shared::types::BLOCK_AIR),
        )
        .is_some()
    {
        return None;
    }
    // **With the world round it**, because a leaning palm is aimed at where
    // it leans (`geometry::block_box_for_aim_near`): its piece, seen alone,
    // is an upright post the bark has moved away from. Everything else is
    // the box it always was.
    let near = |dx: i32, dy: i32, dz: i32| {
        chunks.block_at(cell[0] + dx, cell[1] + dy, cell[2] + dz).unwrap_or(primitive_shared::types::BLOCK_AIR)
    };
    // **A step is aimed at its boxes, not at the box round them.** The
    // hull is the whole cell, and a ray that stopped there stopped on the
    // air over the tread: a click at the tread from in front of the step
    // entered the hull through its front face, so a block put "on the
    // step" went into the cell in front of it, on the ground; and a look
    // over a tread at whatever stood behind it hit nothing drawn. The outline is still the hull (`block_box_for_aim`) -- an
    // outline is one box -- and what is hit is what is drawn and walked
    // into (`geometry::step_boxes`).
    if primitive_shared::types::is_step(block) {
        let mut nearest: Option<(f32, Option<usize>)> = None;
        primitive_shared::geometry::for_each_block_box(block, cell[0], cell[1], cell[2], near, |min, max| {
            if let Some((distance, face)) = primitive_shared::geometry::ray_box_entry(origin, dir, min, max, max_distance) {
                if distance <= max_distance && nearest.is_none_or(|(best, _)| distance < best) {
                    nearest = Some((distance, face));
                }
            }
        });
        return nearest;
    }
    let (min, max) = primitive_shared::geometry::block_box_for_aim_near(
        block,
        cell[0],
        cell[1],
        cell[2],
        include_liquid,
        near,
    )?;
    match primitive_shared::geometry::ray_box_entry(origin, dir, min, max, max_distance) {
        Some((distance, face)) if distance <= max_distance => Some((distance, face)),
        _ => None,
    }
}

/// **Whether one box of the body drawn under the eye is in something
/// solid** (`own_body::OwnBody::leave_out_the_buried`): `corners` are the
/// box's eight, from `feet`, in the order `player_model::first_person_boxes`
/// gives them -- bit 0 across it, bit 1 up it, bit 2 along it.
///
/// **The ground under the feet is not something to be in**: a box whose top
/// is no higher than `floor` -- the collider's feet, a world height -- is
/// what the soles stand on, and a sole a hair into the turf mid-stride is
/// the stride's. The physics' feet and not the drawn ones: the body is drawn
/// a step's trail below them after a step up (`Player::view_step_lag`), and
/// the step it has just gone up is ground, not a wall.
///
/// **Touching is not inside** (`BURIED_SKIN`): a shoulder level with the
/// face of a wall beside it is beside it.
///
/// Exact for a box against a box, by the separating axes -- the three of the
/// world's, the three of the body's box and the nine crosses of them -- and
/// not by the corners: the corner of a wall pushed into the middle of a
/// shirt's back has no corner of the shirt inside it.
pub fn box_in_solid(chunks: &ChunkManager, feet: DVec3, floor: f64, corners: &[Vec3; 8]) -> bool {
    let frame = Local::around(chunks, feet);
    let at = frame.local(feet);
    let points = corners.map(|c| at + c);
    let (mut low, mut high) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
    for &p in &points {
        low = low.min(p);
        high = high.max(p);
    }
    let edges = [points[1] - points[0], points[2] - points[0], points[4] - points[0]].map(|e| e.normalize_or_zero());
    let mut axes: Vec<Vec3> = vec![Vec3::X, Vec3::Y, Vec3::Z];
    axes.extend(edges.iter().filter(|e| **e != Vec3::ZERO));
    for e in edges {
        for w in [Vec3::X, Vec3::Y, Vec3::Z] {
            let cross = e.cross(w);
            if cross.length_squared() > 1e-8 {
                axes.push(cross.normalize());
            }
        }
    }
    let floor = floor as f32;
    let mut inside = false;
    for_each_solid(&frame, low, high, |bmin, bmax| {
        let (bmin, bmax) = (Vec3::from(bmin), Vec3::from(bmax));
        if inside || bmax.y <= floor + FLOOR_UNDER_THE_SOLES {
            return;
        }
        let (middle, half) = ((bmin + bmax) * 0.5, (bmax - bmin) * 0.5);
        inside = axes.iter().all(|&a| {
            let (lo, hi) = points.iter().fold((f32::MAX, f32::MIN), |(lo, hi), p| (lo.min(p.dot(a)), hi.max(p.dot(a))));
            let reach = a.abs().dot(half);
            let centre = middle.dot(a);
            hi > centre - reach + BURIED_SKIN && lo < centre + reach - BURIED_SKIN
        });
    });
    inside
}

/// How deep into something a box of the body has to go to be in it
/// (`box_in_solid`): a hair, so a box flush with a face is beside it.
const BURIED_SKIN: f32 = 0.003;

/// How high over the collider's feet the top of something may stand and
/// still be the ground they stand on (`box_in_solid`): a fiftieth, the
/// sole's own give.
const FLOOR_UNDER_THE_SOLES: f32 = 0.02;

/// Every box the collider would walk into in `min`..`max`, as it gathers
/// them: a test's measure of what is solid, which is the collider's own.
#[cfg(test)]
pub fn solids_in(chunks: &impl Solids, min: Vec3, max: Vec3) -> Vec<(Vec3, Vec3)> {
    let mut boxes = Vec::new();
    for_each_solid(chunks, min, max, |bmin, bmax| boxes.push((Vec3::from(bmin), Vec3::from(bmax))));
    boxes
}

/// The player's collider as a world-space box, `span` over the feet:
/// [`UPRIGHT`] for a body on its feet, [`LYING`] for a swimmer,
/// [`CROUCHED`] for a crouch.
fn player_box(feet: Vec3, span: Span) -> (Vec3, Vec3) {
    (
        feet + Vec3::new(-PLAYER_HALF_WIDTH, span.low, -PLAYER_HALF_WIDTH),
        feet + Vec3::new(PLAYER_HALF_WIDTH, span.high, PLAYER_HALF_WIDTH),
    )
}

/// **The top of the highest thing something could rest on** in the region
/// `min`..`max`, or nothing, from the same boxes the collider stands on: a
/// test's measure of where the ground is.
///
/// A box whose top is above the region is a wall beside the point, not a
/// floor under it, and is passed over.
#[cfg(test)]
pub fn ground_under(chunks: &impl Solids, min: Vec3, max: Vec3) -> Option<f32> {
    let mut top: Option<f32> = None;
    for_each_solid(chunks, min, max, |_, bmax| {
        if bmax[1] >= min.y && bmax[1] <= max.y {
            top = Some(top.map_or(bmax[1], |t| t.max(bmax[1])));
        }
    });
    top
}

/// Hands every solid block box overlapping the world-space region to
/// `visit`.
///
/// **Every collision the player has comes through here**, which is why
/// the box itself is not computed here. `sweep_axis`, `escape_solids`,
/// `settle_onto_step`, the ground probe and the penetration assert all
/// call this and nothing else, so one shape written in one place is the
/// whole of what the client believes it can walk into -- and the server
/// believes the same thing because `geometry::block_box` is what
/// `block_overlaps_player` reads when it refuses a placement.
///
/// The walk over the cells -- column by column, the ring round the region
/// for a leaning palm, an unarrived chunk as nothing -- is the engine's
/// since Bad Engine step 7 (`bad_engine_voxel::collide::for_each_box`); what
/// a block's boxes are is this game's, in the shared crate
/// (`collider::BodyBoxes`), where the server reads the same answer.
fn for_each_solid(
    chunks: &impl Solids,
    min: Vec3,
    max: Vec3,
    mut visit: impl FnMut([f32; 3], [f32; 3]),
) {
    for_each_solid_tagged(chunks, min, max, |bmin, bmax, _bark| visit(bmin, bmax));
}

/// `for_each_solid`, saying of each box whether it is **bark** -- a slice of
/// a palm's trunk -- which is walked into like anything else and is never
/// stepped or lifted onto. Why a palm and nothing else, and the three ways
/// out that were weighed, are written at `collider::BodyBoxes`.
#[inline]
fn for_each_solid_tagged(
    chunks: &impl Solids,
    min: Vec3,
    max: Vec3,
    visit: impl FnMut([f32; 3], [f32; 3], bool),
) {
    collider::for_each_box(chunks, &BodyBoxes, min.into(), max.into(), visit);
}

/// Other players' colliders, as the engine's sweep takes boxes.
///
/// Upright whatever they are doing: a swimmer stands a column under the
/// water to everybody but themselves, because this client is told where
/// another player's feet are and not how they lie. Two swimmers meet
/// rarely enough that it has not been worth a field on the wire.
fn others_boxes(other_players: &[Vec3]) -> impl Iterator<Item = ([f32; 3], [f32; 3])> + '_ {
    other_players.iter().map(|&other_feet| {
        let (omin, omax) = player_box(other_feet, UPRIGHT);
        (omin.into(), omax.into())
    })
}

/// Hands every box the collider at `feet` is actually *inside* to
/// `visit` -- blocks and other players alike
/// (`bad_engine_voxel::collide::for_each_overlap`, whose note says why a
/// box the collider is only near is the wrong answer to "get me out of
/// here").
///
/// Each box comes with whether it is bark, as `for_each_solid_tagged` says;
/// another player never is.
fn for_each_overlap(
    chunks: &impl Solids,
    other_players: &[Vec3],
    feet: Vec3,
    span: Span,
    visit: impl FnMut([f32; 3], [f32; 3], bool),
) {
    let (min, max) = player_box(feet, span);
    collider::for_each_overlap(chunks, &BodyBoxes, min.into(), max.into(), others_boxes(other_players), visit);
}

/// How far the player may travel along one axis before something stops
/// them: the engine's sweep (`bad_engine_voxel::collide::sweep_axis`) over
/// this game's boxes and the other players'.
fn sweep_axis(
    chunks: &impl Solids,
    other_players: &[Vec3],
    feet: Vec3,
    span: Span,
    delta: f32,
    axis: usize,
) -> Contact {
    let (min, max) = player_box(feet, span);
    collider::sweep_axis(chunks, &BodyBoxes, min.into(), max.into(), delta, axis, others_boxes(other_players))
}

/// Would the player here, lying, crouched or standing as `span` says, be inside
/// anything at all?
fn overlaps_anything(
    chunks: &impl Solids,
    other_players: &[Vec3],
    feet: Vec3,
    span: Span,
) -> bool {
    aabb_intersects_solid(chunks, feet, span)
        || other_players
            .iter()
            .any(|&other_feet| aabb_overlaps_player(feet, span, other_feet))
}

/// True if the player's collider at `feet_pos` overlaps any solid block.
fn aabb_intersects_solid(chunks: &impl Solids, feet_pos: Vec3, span: Span) -> bool {
    let (min, max) = player_box(feet_pos, span);
    collider::overlaps_any(chunks, &BodyBoxes, min.into(), max.into())
}

/// "Хитбоксы игрокам": AABB-vs-AABB overlap between the local player at
/// `feet_pos` and another player standing at `other_feet` -- both using
/// the same PLAYER_HALF_WIDTH/PLAYER_HEIGHT box, so two players simply
/// can't occupy the same space.
fn aabb_overlaps_player(feet_pos: Vec3, span: Span, other_feet: Vec3) -> bool {
    let (min_a, max_a) = player_box(feet_pos, span);
    let (min_b, max_b) = player_box(other_feet, UPRIGHT);

    min_a.x < max_b.x
        && max_a.x > min_b.x
        && min_a.y < max_b.y
        && max_a.y > min_b.y
        && min_a.z < max_b.z
        && max_a.z > min_b.z
}

#[cfg(test)]
#[path = "physics_tests.rs"]
pub(crate) mod tests;

/// The one thing a collider must never do.
///
/// Everything else in physics is a matter of feel; being inside a wall
/// is a bug you can see from across the room, and the way it happens is
/// never the way anyone guessed. So this walks a player into walls,
/// corners, ledges and ceilings from every angle, at every speed, and
/// checks the one invariant after every single frame.
#[cfg(test)]
#[path = "physics_solidity_tests.rs"]
mod solidity_tests;

/// What the *server* makes of how this client moves.
///
/// A teleport in play is almost never the client moving someone: it is
/// the server deciding the client cheated and snapping it back. So the
/// invariant worth testing is not "does physics look sensible" but
/// **"does the anti-cheat accept what physics produces"** -- run against
/// the real `AntiCheat`, the real limits and the real world, because a
/// second copy of either would agree with itself and prove nothing.
#[cfg(test)]
#[path = "physics_anticheat_agreement_tests.rs"]
mod anticheat_agreement_tests;

/// Snow still slows you down -- that part was never a layer.
#[cfg(test)]
mod snow_tests {
    use super::tests::floor_world;
    use super::*;
    use primitive_shared::types::{BLOCK_SAND, BLOCK_SNOW};

    /// A floor made entirely of one block at y=10, over the usual stone.
    fn field_of(block: primitive_shared::types::BlockId) -> ChunkManager {
        let mut chunks = floor_world();
        let mut chunk = chunks
            .get(primitive_shared::types::ChunkPos::new(0, 0))
            .unwrap()
            .clone();
        for z in 0..16 {
            for x in 0..16 {
                chunk.set(x, 10, z, block);
            }
        }
        chunks.insert(chunk);
        chunks
    }

    /// How far the player gets in two seconds of walking.
    fn distance_in_two_seconds(chunks: &ChunkManager) -> f32 {
        let mut player = Player::new((Vec3::new(2.5, 13.0, 8.5)).as_dvec3(), DEFAULT_MOVE_SPEED);
        for _ in 0..60 {
            player.update(chunks, &[], Vec3::ZERO, Vec3::X, false, false, false, 1.0 / 60.0);
        }
        let start = player.position.x;
        for _ in 0..120 {
            player.update(chunks, &[], Vec3::X, Vec3::X, false, false, false, 1.0 / 60.0);
        }
        (player.position.x - start) as f32
    }

    #[test]
    fn walking_over_snow_is_slower_than_walking_over_sand() {
        // `types::surface_drag`, which is about what the surface is
        // rather than how deep it is -- so it outlived the layers.
        let over_snow = distance_in_two_seconds(&field_of(BLOCK_SNOW));
        let over_sand = distance_in_two_seconds(&field_of(BLOCK_SAND));
        assert!(
            over_snow < over_sand * 0.8,
            "snow ({over_snow}) barely slowed anyone against sand ({over_sand})"
        );
        assert!(over_snow > over_sand * 0.4, "snow read as being stuck");
    }

    #[test]
    fn a_field_of_snow_is_a_floor_at_a_whole_block() {
        // The point of the removal: snow is a block. You stand on top
        // of it, at a whole number, and you do not sink into it.
        let chunks = field_of(BLOCK_SNOW);
        let mut player = Player::new((Vec3::new(8.5, 14.0, 8.5)).as_dvec3(), DEFAULT_MOVE_SPEED);
        for _ in 0..300 {
            player.update(&chunks, &[], Vec3::ZERO, Vec3::X, false, false, false, 1.0 / 60.0);
        }
        assert!(player.grounded, "never landed");
        assert!(
            (player.position.y - 11.0).abs() < 0.01,
            "came to rest at {} rather than on top of the snow",
            player.position.y
        );
    }
}

/// A wall-clock measurement of the two things physics does every frame.
///
/// Same shape as the mesher's benchmark and run the same way -- an
/// ignored test rather than a nightly `#[bench]` or a criterion
/// dependency:
///
/// ```text
/// cargo test --release -p primitive_client --lib \
///     -- --ignored --nocapture bench
/// ```
///
/// Both of these are small next to meshing, and both are paid on the
/// main thread every single frame, several times: the interaction ray is
/// cast for mining, for placing and for checking whether a punch would
/// land through a wall, and the collider is swept once per axis.
#[cfg(test)]
mod bench {
    use super::*;
    use primitive_shared::types::ChunkPos;
    use primitive_shared::worldgen::WorldGen;
    use std::time::Instant;

    /// Nine chunks of real terrain around the origin, which is what the
    /// collider and the ray actually run against.
    fn world() -> ChunkManager {
        let generator = WorldGen::new(1337);
        let mut chunks = ChunkManager::new(4);
        for cx in -1..=1 {
            for cz in -1..=1 {
                chunks.insert(generator.generate_chunk(ChunkPos::new(cx, cz)));
            }
        }
        chunks
    }

    #[test]
    #[ignore = "a measurement, not an assertion -- run it explicitly"]
    fn bench_physics() {
        const ROUNDS: usize = 20_000;
        const BATCHES: usize = 7;

        let chunks = world();
        let generator = WorldGen::new(1337);
        let ground = generator.height_at(8, 8) as f32 + 1.0;

        // The fastest batch rather than the mean: interruptions only
        // ever make a batch slower, so the minimum is the closest thing
        // to the cost of the code itself.
        let time = |rounds: usize, f: &mut dyn FnMut()| {
            let mut best = f64::MAX;
            for _ in 0..BATCHES {
                let started = Instant::now();
                for _ in 0..rounds {
                    f();
                }
                best = best.min(started.elapsed().as_secs_f64() * 1e6 / rounds as f64);
            }
            best
        };

        // A ray at the angle a player actually looks at the ground, from
        // eye height, over the six blocks of interaction range.
        let eye = Vec3::new(8.5, ground + EYE_HEIGHT, 8.5);
        let dir = Vec3::new(0.4, -0.7, 0.35).normalize();
        let per_ray = time(ROUNDS, &mut || {
            std::hint::black_box(raycast_block(&chunks, eye.as_dvec3(), dir, 6.0));
        });

        // A frame of movement: three swept axes plus the settle pass and
        // the fluid checks, walking forward on the ground.
        let mut player = Player::new((Vec3::new(8.5, ground, 8.5)).as_dvec3(), DEFAULT_MOVE_SPEED);
        for _ in 0..120 {
            player.update(&chunks, &[], Vec3::X, Vec3::X, false, false, false, 1.0 / 60.0);
        }
        let start = player.position;
        let per_update = time(ROUNDS, &mut || {
            player.position = start;
            player.update(&chunks, &[], Vec3::X, Vec3::X, false, false, false, 1.0 / 60.0);
        });

        // **The same frame without the frame of reference**, as `update` was
        // before positions were `f64`: the collider run straight against the
        // world, with the feet an `f32` in it. Near zero that is the same
        // arithmetic, so the difference is the whole cost of `Local`.
        let at = player.position.as_vec3();
        let per_step = time(ROUNDS, &mut || {
            player.at = at;
            player.step(&chunks, &[], Vec3::X, Vec3::X, false, false, false, 1.0 / 60.0);
        });
        println!("
without the local frame  {per_step:.2} us/update");
        println!("\nray      {per_ray:.2} us/cast   (x3 per frame)");
        println!("collide  {per_update:.2} us/update (once per frame)");
    }
}

#[cfg(test)]
#[path = "physics_water_tests.rs"]
mod water_tests;

/// Physics against the *real* world generator, not a hand-built test
/// fixture. A synthetic lake can accidentally be shaped to pass; actual
/// terrain is what players walk on.
#[cfg(test)]
#[path = "physics_real_terrain_tests.rs"]
mod real_terrain_tests;

/// Where a thrown stack ends up, and whether the player who threw it
/// can see it there.
///
/// **Two crates and one question, which is why this is here rather than
/// beside either half.** The flight is the server's -- `logic::items`
/// integrates it, because where a thing in the world is is not the
/// client's opinion. The frame it has to land in is the client's:
/// `Camera` and the field of view out of the settings file. Neither
/// crate can state the property alone, and a test that lived in one of
/// them would have to hard-code the other's numbers and go stale
/// quietly. The anti-cheat agreement tests above are here for the same
/// reason.
#[cfg(test)]
#[path = "physics_thrown_item_tests.rs"]
mod thrown_item_tests;

/// "на больших координатах начинаются проблемы с движением". The same room,
/// the same keys and the same frames, at home and a long way out: see
/// [`Local`] for what an `f32` position did out there.
#[cfg(test)]
#[path = "physics_far_from_zero_tests.rs"]
mod far_from_zero_tests;

/// The collider held bit for bit to what it gave before Bad Engine step 7
/// moved it into `bad_engine_voxel::collide`, and the walk that times it.
#[cfg(test)]
#[path = "physics_sweep_identity_tests.rs"]
mod sweep_identity_tests;
