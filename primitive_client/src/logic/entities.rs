//! Entities: things in the world that aren't blocks and aren't players.
//!
//! Right now that means falling blocks. The server owns them; the client
//! receives a snapshot per tick and interpolates between snapshots, the
//! same arrangement remote players use — and for the same reason, since
//! snapshots arrive at the tick rate rather than once per frame.
//!
//! ## Motion
//!
//! Snapshots arrive at the server's tick rate (20 Hz); frames happen far
//! more often. The drawn position is therefore interpolated **between
//! the last two snapshots**, using the measured interval between them.
//!
//! The obvious-looking alternative -- easing the drawn position toward
//! the newest one at some fixed rate -- is what this did first, and it
//! is wrong for anything that moves steadily. An exponential chase
//! settles at a constant lag of `speed / rate`: sand at terminal
//! velocity (18 blocks/s) chased at 18 per second trails a **whole
//! block** behind where the server says it is, all the way down, and
//! then jumps that block when it lands. Interpolating between two known
//! samples has no such lag; it is one snapshot behind (50 ms), which is
//! not visible.
//!
//! ## Despawning
//!
//! The protocol has no despawn message, so there are three ways an
//! entity goes away, in order of how promptly they fire:
//!
//! * **It lands.** The block update that puts it back into the world
//!   also removes the entity, in the same frame. This is the one that
//!   matters: without it a landed block was drawn hovering above the
//!   real one it had just become, for as long as the timeout ran.
//! * **It is missing from a snapshot.** Each snapshot is the complete
//!   set of entities near the player, so anything absent from one is
//!   gone -- no waiting.
//! * **Nothing is heard for a while.** Only reachable when the *last*
//!   nearby entity disappears, since the server sends no message at all
//!   in that case. A backstop, not the normal path.
//!
//! Rendering reuses the chunk pipeline: a falling block is emitted as a
//! textured cube in world space with the same vertex format as terrain,
//! so it picks up the same lighting, fog and textures with no second
//! pipeline to keep in sync.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use glam::{DVec3, Vec3};

use primitive_shared::lighting::LightMap;
use primitive_shared::protocol::{EntityId, EntityKind, EntityState};
use primitive_shared::types::{BlockId, BLOCK_AIR, MAX_LIGHT};

use crate::engine::item_model::ItemVertex;
use crate::engine::mesh::{face_uv, faces, pack_light, Vertex};
use crate::engine::texture::FaceLayers;
use crate::logic::riding::{body_of, Glide, RaftPose, Steering};
use primitive_shared::raft::{Body, Oars, Wind};

/// How long an entity survives with no snapshot mentioning it at all.
///
/// **A backstop for silence, not the way things are removed.** Removal
/// is a snapshot that omits the entity -- the server sends the complete
/// set of what is nearby, including an empty one the moment the last
/// thing leaves, so a picked-up item disappears on the next tick rather
/// than when this expires.
///
/// It used to be 150 milliseconds, which is three ticks, and it was
/// doing both jobs: with removal resting on it, it had to be short. That
/// made it fragile in exactly the case it mattered -- a player streaming
/// chunks shares one outgoing queue with their entity updates, so three
/// dropped messages in a row made a dropped block *blink out of
/// existence* and back. "You cannot always see the block you dropped"
/// is what that looks like from the outside.
///
/// Two seconds now, because the only thing left for it to catch is a
/// connection that has stopped saying anything at all.
const STALE_AFTER: Duration = Duration::from_secs(2);
/// Fallback when two snapshots arrive suspiciously close together or
/// impossibly far apart; roughly one server tick.
const NOMINAL_INTERVAL: Duration = Duration::from_millis(50);

/// How far a glide's length may be pulled either side of the server's own
/// interval to keep the drawn motion on the server's rhythm. See
/// `playout_span`.
///
/// **This is the price of not twitching, and it is small.** Twenty
/// milliseconds against a fifty-millisecond tick is a body drawn crossing
/// its ground up to two fifths fast or slow for one tick when the network
/// wobbles -- against the old behaviour, which was the right speed and then
/// a dead stop for whatever the packet was late by. It covers the two things
/// that actually jitter: a server thread sleeping on a fifteen-millisecond
/// Windows timer, and a client that reads its socket once a frame.
///
/// Rejected: extrapolating past the newest snapshot rather than fitting the
/// glide to the time it has. It costs nothing in lag and it guesses; a
/// guessed position is a deer that slides through the tree it actually
/// stopped at, and this module already refuses to extrapolate for the
/// falling block that would go through its own landing site.
const PLAYOUT_SLACK: Duration = Duration::from_millis(20);

/// How long the glide a snapshot starts is given to cross, where the
/// snapshot arrived `now`, the one before it was due at `previous`, and the
/// server took `interval` between them.
///
/// **The server's rhythm, not the network's, and never a stop.** The glide
/// ends where the rhythm says this snapshot is due -- one interval after the
/// one before it -- so a packet that came late leaves its glide a little
/// less time and one that came early a little more. The body always has
/// somewhere to go, which is the whole point: the old scheme gave every
/// glide exactly one interval from whenever the packet landed, so a late
/// packet was a body that stood still until it came.
///
/// Clamped to `PLAYOUT_SLACK` either side of the interval, which is what
/// keeps the schedule honest: without it, a run of early packets walks the
/// glide further and further ahead of the arrivals and the animal is drawn
/// crawling a third of a second behind where it is.
///
/// A free function because it is the whole of the mechanism, and a test can
/// hand it a sequence of arrival times without a network. See
/// `a_snapshot_that_arrives_early_or_late_still_leaves_the_body_somewhere_to_go`.
fn playout_span(previous: Option<Instant>, now: Instant, rhythm: Duration) -> Duration {
    let low = rhythm.saturating_sub(PLAYOUT_SLACK).max(Duration::from_millis(1));
    let high = rhythm + PLAYOUT_SLACK;
    match previous {
        Some(previous) => (previous + rhythm).saturating_duration_since(now).clamp(low, high),
        None => rhythm,
    }
}

/// How fast a body comes over into its bank and back out of it, in radians
/// a second of turn per second. See `Entity::banked`.
///
/// Ten: a deer reaches a full turn's worth of lean in a third of a second,
/// which is about how long a running animal takes to get its weight over.
const BANK_RATE: f32 = 10.0;

/// The furthest anything may move in one snapshot and still count as
/// having *walked* there.
///
/// Three blocks in a twentieth of a second is sixty blocks a second --
/// five times the fastest thing in the game. Past that it is a
/// teleport, an entity re-entering the interest radius, or a reused id,
/// and none of those are strides. See `apply_snapshot`.
const MAX_STRIDE: f32 = 3.0;

/// ...and the same bound going up or down, in blocks a second: the fastest
/// anything in this world climbs or plunges (`animals::FLIGHT_SPEED` and a
/// gull's `DIVE_SPEED`) with room over it. See `Entity::rising`.
const MAX_RISE: f32 = 16.0;

/// How fast an animal goes into its own pose and out of it, in poses a
/// second: a quarter of a second in, the same out.
///
/// **Quick, because each of these is a reflex**: a turtle's head goes in as
/// the hand comes down, a cobra is up before the second step. The parts that
/// change (`animal_model::Gait::Posed`) swap at the half, so a pose snapped
/// in one frame would be a model that blinked into another; eased, the shell
/// is seen settling and the sand is seen closing over the viper.
const POSE_RATE: f32 = 4.0;

/// Is this animal in its own pose: hiding, warning or holding on? See
/// `animal_model::Motion::pose`.
fn posing(kind: &EntityKind) -> bool {
    use primitive_shared::protocol::Attitude;
    matches!(kind, EntityKind::Animal { attitude: Attitude::Hiding | Attitude::Warning | Attitude::Gripping, .. })
}

/// How long a bird takes to open its wings, and to fold them, in seconds.
///
/// **Opening is quicker than the server's wind-up** (`WINGS_OPEN_SECONDS`,
/// a third of a second) by more than a tick, so the wings are out before the
/// snapshot that lifts the feet is drawn -- the client hears of the wind-up a
/// tick late, because it draws a tick behind. Folding starts at the touch
/// (`Entity::flying_now`) and takes a little longer: the wings go up and come
/// in, as a bird's do when it lands.
const WINGS_OPEN: f32 = 0.18;
const WINGS_FOLD: f32 = 0.25;

/// How fast the legs change gait, in gaits a second: a walk to a gallop in
/// a little over a second, which is how long an animal takes to get into
/// its stride. See `Entity::gait`.
const GAIT_RATE: f32 = 1.6;

/// How fast an animal goes down to lie and gets up again, in lyings a
/// second: most of a second either way. The server holds a lying animal
/// still for `woods::RISING_SECONDS` when something makes it get up, and
/// the body comes up over the same time.
const LIE_RATE: f32 = 1.5;

/// How fast a head comes round to what it heard, in radians a second: a
/// deer's head turns before its body does, and quickly.
const GLANCE_RATE: f32 = 4.0;

/// How fast a body settles into the water or comes out of it, in swims a
/// second.
const SWIM_RATE: f32 = 2.5;

/// How fast an animal settles on its feet after it stops, and unsettles when
/// it moves, in settlings a second: see `animal_model::Motion::settled`.
const SETTLE_RATE: f32 = 1.2;

/// How fast a stride's reach comes in and goes out, in whole reaches a
/// second: a full stride to a stand in a third of a second. See
/// `Entity::reach`.
const REACH_RATE: f32 = 3.0;

/// How long a body takes to come over into a lean and back out of it, in
/// seconds: the time constant `Entity::leaning` follows `ground_lean` with.
///
/// **The lean is eased as an angle, not only as a turn rate.** `BANK_RATE`
/// eases the turn, but the lean is full at about a tenth of a radian a second
/// of turn for anything cantering (`animal_model::LEAN_MOST`), so every small
/// correction of a heading -- one snapshot of a tenth of a radian -- tipped a
/// running deer all the way over and back inside two frames. A quarter of a
/// second is how long a running animal takes to get its weight across, and
/// what a correction that short leaves of a lean is a hair.
const LEAN_EASE: f32 = 0.25;

/// How fast a blow's stagger comes on, and how fast it goes, in seconds of
/// easing: see `Entity::struck`.
///
/// **A struck animal twitched.** The stagger is drawn from the snapshot's
/// `hurt` (`animal_model::STAGGER_ROLL`), and that number arrives twenty
/// times a second: the body was thrown a quarter of a radian in the one frame
/// the blow's snapshot landed, and came back in eight stairs a twentieth of a
/// second apart -- a jerk, a shudder, and not a body rocked by a blow. Eased,
/// the throw takes a few frames and the return is one movement. Quick in,
/// because a blow is sudden, and slower out, because what follows it is a
/// body finding its feet.
const HURT_RISE: f32 = 0.06;
const HURT_FALL: f32 = 0.1;
/// ...and the second easing over the first. **Twice, because once still
/// jerked**: an eased value starts at its fastest, so the frame of the blow
/// was still a throw out of a standing start; a value that follows an eased
/// one starts from rest and gathers.
const HURT_FOLLOW: f32 = 0.04;

/// The fastest an animal is drawn turning, in radians a second: half a turn
/// in a quarter of a second.
///
/// **A struck animal is turned on the server in a tick** -- prey snapped to
/// face away from the blow, a boar to face it, by design: a flinch is not a
/// considered turn. Interpolated over one snapshot that was half a turn in a
/// twentieth of a second, which on screen is not a flinch but a body that
/// blinks round. Twelve is above anything an animal turns at on its own
/// (`TURN_RATE` with the hare's agility and a fright's urgency is under nine)
/// so a walk, a run and a swerve are drawn exactly as before; only the snap is
/// spread, into a whirl a player can see happen.
const WHIRL: f32 = 12.0;

/// The stride clock wraps after this many blocks of stride: a whole number
/// of leg cycles (`animal_model::STRIDE` is two radians a block, so pi
/// blocks is one cycle), for `animal_model::BEAT_WRAP`'s reason -- a float
/// that only grows stops being able to tell one step from the next.
const STRIDE_WRAP: f32 = std::f32::consts::PI * 64.0;

/// An entity's id, scattered over nought to one: where its own clocks start.
///
/// A hash and not the id scaled, because ids come in runs -- a herd is
/// spawned one after another -- and a run scaled is a run: animals that
/// arrived together would keep time together (`Entity::age`). The mixer is
/// the one the server spreads its per-animal phases with (`animals::spread`),
/// so the two sides scatter a herd the same way.
fn scatter(id: EntityId) -> f32 {
    let mut h = id.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    h ^= h >> 29;
    h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h ^= h >> 32;
    (h % 10_000) as f32 / 10_000.0
}

struct Entity {
    kind: EntityKind,
    /// Where the previous snapshot put it, and where the latest one did.
    /// Where it was and where the server now has it, in `f64` -- the wire's
    /// type (`PROTOCOL_VERSION`'s fifty-seven). An `f32` here put every animal
    /// a million blocks out on a grid of sixteenths, and the glide between two
    /// snapshots stepped across it: a deer walking past shivered.
    previous: DVec3,
    current: DVec3,
    /// When `current` arrived, and how long it took to arrive after
    /// `previous`. Measured rather than assumed, so a server running at
    /// a different tick rate interpolates correctly.
    updated_at: Instant,
    interval: Duration,
    /// When the glide from `previous` to `current` *starts on screen* --
    /// which is not when the packet arrived.
    ///
    /// **This is the whole of the twitch.** The glide used to be given
    /// exactly one server tick to cross, whenever the packet happened to
    /// land, so a packet that arrived five milliseconds late left the animal
    /// standing on its target for five milliseconds -- a whole frame at
    /// sixty -- and then covering the next tick's ground in what was left of
    /// it. Nothing is wrong with the arithmetic and everything is wrong with
    /// the clock it is on: snapshots are *made* on a rhythm and *arrive*
    /// with the jitter of a server thread sleeping on a fifteen-millisecond
    /// timer and a client that reads its socket once a frame. Measured on a
    /// scripted deer: a stalled frame in eight, on every animal at once,
    /// which is exactly "они дёргаются".
    ///
    /// So a glide is given the time it actually has: it starts where the
    /// body is being drawn and ends when `Entities::due` -- a playout clock
    /// kept on the server's own rhythm -- says this snapshot is due. A
    /// packet that ran late leaves its glide a little less time and the body
    /// crosses a little faster; one that came early, a little more. What
    /// varies is a fraction of the speed instead of the whole of it, and the
    /// body never stops.
    ///
    /// Rejected: a deeper buffer that plays whole segments a snapshot behind.
    /// It is the textbook answer and it keeps the drawn speed exact, but it
    /// needs three samples per entity and a promotion step, and it pays
    /// another tick of lag on where a deer is when a spear is thrown at it.
    plays_from: Instant,
    /// How long this glide has to cross, which is not `interval`: see
    /// `plays_from`. The interval is what the *server* took, and the gait
    /// and the turn rate are measured against that.
    span: Duration,
    /// Whether the server has it lying still, how far over it was drawn
    /// when that last changed, and when. See `tipped_over`.
    ///
    /// **Two snapshots in the same place, and no third opinion.** The server
    /// already decides when a drop has landed (`items::step`, which parks
    /// the velocity and sets `resting`), and it is not on the wire -- so
    /// this reads the consequence instead of the flag: an item in the same
    /// place, to a millimetre (`STILL_ENOUGH`), in the last two snapshots is
    /// one that stopped. Reading it rather than adding a protocol field is
    /// the cheap half of the trade; the expensive half would be a version
    /// bump for a fact both sides can already see.
    lying: bool,
    tip_from: f32,
    tip_since: Instant,
    /// How far this thing had walked along the ground when `previous`
    /// was taken, and how much further `current` is.
    ///
    /// The legs are swung from *distance covered* rather than from the
    /// clock, which is what makes a standing animal stand still and a
    /// bolting hare take its strides faster -- and it costs nothing on
    /// the wire, because the positions the swing is measured from were
    /// already being sent.
    walked: f32,
    step: f32,
    /// Which way it was facing when `previous` was taken.
    ///
    /// **The facing is interpolated for the same reason the position
    /// is.** A snapshot lands five times a second and the server turns
    /// an animal at about two hundred degrees a second, so between two
    /// snapshots a fleeing deer can swing forty degrees -- and drawing
    /// the number as it arrives makes that one instant jump per
    /// snapshot. The body slides smoothly to its new place while facing
    /// a direction that ratchets, which reads as the animal skidding.
    ///
    /// Only animals have one; everything else is a cube or a sprite with
    /// no opinion about which way it is round.
    previous_yaw: f32,
    /// Which way it is drawn facing: `drawn_yaw`, followed no faster than
    /// `WHIRL`. See there.
    facing: f32,
    /// How far this animal's head is carried off level right now, in radians:
    /// negative is down. See `animal_model::head_carried`.
    ///
    /// **The one thing about an animal this client remembers between two
    /// frames, and it exists because a head cannot teleport.** The attitude
    /// arrives on a snapshot and changes in a single step -- level one
    /// snapshot, in the grass the next -- and the mesh is rebuilt from
    /// nothing every frame, so without somewhere to keep a partly-lowered
    /// head there is nowhere for the movement to happen. Eased here at
    /// `animal_model::HEAD_RATE`, once per entity per frame, which is one
    /// subtract and one clamp for each animal on screen.
    head: f32,
    /// How hard the body is banked into its turn right now, in radians a
    /// second of turn -- the number `Motion::turning` is handed.
    ///
    /// **Eased, for the reason the head is.** What `turning` measures is a
    /// step function: it is one number for a whole snapshot and another the
    /// instant the next one lands, so a deer that began a turn snapped from
    /// upright to its full bank between two frames and snapped back when it
    /// stopped. A body has mass; it takes a moment to come over and a moment
    /// to come back, and `BANK_RATE` is that moment.
    banked: f32,
    /// How far the body leans into its turn right now, in radians: the angle
    /// `Motion::lean` is handed, following `animal_model::ground_lean` with a
    /// lag of `LEAN_EASE`.
    leaning: f32,
    /// Which way the last blow threw it: `+1` to its right, `-1` to its
    /// left. See `animal_model::STAGGER_ROLL`.
    ///
    /// **Rolled per blow, because the flinch used to be one-sided.** The
    /// wire does not say which side a hit came from, so the body always
    /// rolled the same way -- every animal in the world tipping right, every
    /// time anything touched it. A side drawn on the rising edge of `hurt`
    /// from the animal's own id and how many blows it has taken costs
    /// nothing and is never the same twice running.
    flinch_side: f32,
    /// How many blows this client has seen land, for `flinch_side`.
    blows: u32,
    /// How hard the last blow still shows, 0..1: the snapshot's `hurt`,
    /// eased twice (`HURT_RISE`, `HURT_FALL`, then `HURT_FOLLOW`). What the
    /// stagger and the red are drawn from.
    struck: f32,
    /// ...and the first of the two easings, which `struck` follows.
    struck_lead: f32,
    /// Seconds this entity has been on screen: the clock the idle motions
    /// run on. See `animal_model::Motion::age`.
    age: f32,
    /// Where a bird is in its wingbeat, in whole beats: see
    /// `animal_model::Motion::beat`.
    ///
    /// **Kept here, like `head` and for the same reason**, and it is the
    /// only way a beat can answer to the effort of the flight at all: the
    /// rate has to change with the climb (`animal_model::CLIMB_BEATS`), and
    /// a rate multiplied into the argument of a sine snaps the wing to a
    /// different part of the beat the instant it changes. A phase that is
    /// integrated, a frame at a time, changes rate without moving. Nought
    /// and untouched for everything that does not fly.
    beat: f32,
    /// **The legs' own clock**, in blocks of stride: what the model's
    /// `walked` is handed.
    ///
    /// It was the distance walked, and a stride is a fixed length of ground
    /// only while the gait is fixed -- a gallop covers more ground a stride
    /// than a walk (`animal_model::stride_factor`). So the distance is
    /// counted in here a frame at a time at the rate the gait allows, for the
    /// wingbeat's reason (`beat`): a rate may only change a phase that is
    /// integrated, or the legs jump to a new part of the stride the moment an
    /// animal breaks into a run. Starts at a different place for every
    /// animal, so a herd that sets off together is not in step.
    strode: f32,
    /// How far it had walked when `strode` was last counted.
    walked_before: f32,
    /// Which gait the legs are in, eased: see `animal_model::Motion::gait`.
    gait: f32,
    /// How far down it is lying, eased: see `animal_model::Motion::lie`.
    lie: f32,
    /// Where its head is turned, eased: see `animal_model::Motion::glance`.
    glance: f32,
    /// How far it is swimming, eased: see `animal_model::Motion::swim`.
    swim: f32,
    /// How settled it is on its feet, eased: see
    /// `animal_model::Motion::settled`.
    settled: f32,
    /// **How far the legs reach**, eased: see `animal_model::reach_of`.
    ///
    /// The speed is one number a snapshot, and a leg's reach answers to it:
    /// an animal pulling up from a gallop shortened its stride in steps of a
    /// tenth of a radian twenty times a second -- a shudder down the legs --
    /// and faded the last of it out in three frames. Eased at `REACH_RATE`,
    /// the stride comes in and goes out as a stride does.
    reach: f32,
    /// Which hip it lies on: see `animal_model::Motion::hip`.
    hip: f32,
    /// Seconds since the snapshot first said it was dying
    /// (`Attitude::Dying`), for the roll onto its side: see
    /// `animal_model::Motion::fallen`. Nought for everything alive.
    ///
    /// **Counted here, not sent**, for the reason `head` is eased here: the
    /// server says *that* it is going down, once, and how far through the
    /// fall it is follows from when this client heard -- a byte of progress a
    /// tick for a second of animation would be twenty snapshots saying what
    /// one does.
    dying: f32,
    /// Whether the snapshot before the last said its wings were out
    /// (`Attitude::Flying`): what is true of the body while it is still being
    /// drawn gliding toward the last one. See `flying_now`.
    flying_before: bool,
    /// **How far its wings are open**, 0..1, eased: see
    /// `animal_model::Motion::wings`, and `WINGS_OPEN` for how fast.
    spread: f32,
    /// **How far into its own pose it is**, 0..1, eased: see
    /// `animal_model::Motion::pose`, and `POSE_RATE` for how fast.
    pose: f32,
}

impl Entity {
    /// How far along the interval between the last two snapshots we
    /// are, 0 to 1.
    ///
    /// Clamped, not extrapolated: overshooting on a late snapshot would
    /// push a block through the floor it is about to land on.
    /// Which way it is facing right now, eased between the last two
    /// snapshots.
    ///
    /// **The short way round.** An animal that turns from 350 degrees to
    /// 10 has turned twenty degrees, and interpolating the numbers
    /// directly spins it the other three hundred and forty -- which is
    /// the one failure mode this is guaranteed to hit, because it
    /// happens every time something crosses due east.
    fn drawn_yaw(&self, now: Instant) -> f32 {
        use std::f32::consts::{PI, TAU};
        // A raft turns as an animal does, and is eased the same way.
        let (EntityKind::Animal { yaw, .. } | EntityKind::Raft { yaw, .. }) = self.kind else {
            return 0.0;
        };
        let mut delta = (yaw - self.previous_yaw).rem_euclid(TAU);
        if delta > PI {
            delta -= TAU;
        }
        self.previous_yaw + delta * self.progress(now)
    }

    /// How far along the glide we are, 0 to 1.
    ///
    /// Against `span`, the time this glide was given, and not against the
    /// server's interval: see `plays_from`.
    fn progress(&self, now: Instant) -> f32 {
        let elapsed = now.saturating_duration_since(self.plays_from).as_secs_f32();
        let span = self.span.as_secs_f32().max(1e-4);
        (elapsed / span).clamp(0.0, 1.0)
    }

    /// Position to draw at, `now`.
    fn drawn(&self, now: Instant) -> DVec3 {
        self.previous.lerp(self.current, f64::from(self.progress(now)))
    }

    /// How far it has walked and how fast it is going -- the two
    /// numbers a gait needs.
    ///
    /// The distance runs on through the interval rather than stepping
    /// once a snapshot: at 20 snapshots a second, legs that only moved
    /// when one arrived would strobe.
    fn gait(&self, now: Instant) -> (f32, f32) {
        let interval = self.interval.as_secs_f32().max(1e-4);
        (
            self.walked + self.step * self.progress(now),
            self.step / interval,
        )
    }

    /// How fast it is rising, in blocks a second: negative is coming down.
    ///
    /// **From the two heights the snapshots already carry**, for the reason
    /// `turning` is measured here and not sent. Clamped at what nothing in
    /// this world can climb or dive at, so the one interval in which an
    /// entity is teleported -- or reuses an id, or re-enters the interest
    /// radius -- does not hand the wings a rise of two hundred blocks a
    /// second. That is `MAX_STRIDE`'s argument in the other axis.
    fn rising(&self) -> f32 {
        let interval = self.interval.as_secs_f32().max(1e-4);
        (((self.current.y - self.previous.y) as f32) / interval).clamp(-MAX_RISE, MAX_RISE)
    }

    /// How fast it is turning, in radians a second, **positive to its
    /// right**.
    ///
    /// Right, because that is what a growing yaw is everywhere else in this
    /// game: `Camera::right_horizontal` is `forward × Y`, which at a yaw of
    /// nought is `+Z`, and the heading `(cos yaw, sin yaw)` swings toward
    /// `+Z` as the yaw grows. This doc-comment said "left" and the lean was
    /// built on it, so every animal banked *out* of every turn -- the
    /// player's "наклоняются в одну сторону". See `animal_model`'s `lean`.
    ///
    /// **Measured from the two facings the client is already easing between**,
    /// not sent: the server turns an animal at a rate the snapshots describe
    /// exactly, and asking for a third number to say what two already say is
    /// four bytes an animal a tick for nothing. Same short way round as
    /// `drawn_yaw`, for the same reason -- a deer crossing due east turns a
    /// few degrees and not three hundred and fifty.
    fn turning(&self) -> f32 {
        use std::f32::consts::{PI, TAU};
        let (EntityKind::Animal { yaw, .. } | EntityKind::Raft { yaw, .. }) = self.kind else {
            return 0.0;
        };
        let mut delta = (yaw - self.previous_yaw).rem_euclid(TAU);
        if delta > PI {
            delta -= TAU;
        }
        delta / self.interval.as_secs_f32().max(1e-4)
    }

    /// Whether its wings are out at the moment being drawn.
    ///
    /// **Not the last snapshot's word, the word of the one being drawn**: a
    /// body is drawn gliding from where it was to where the last snapshot put
    /// it, and the last snapshot's "the feet are down" is true of the end of
    /// that glide, not of its start. Folded on arrival, a landing bird shut its
    /// wings a tick above the ground; folded when the glide ends, it shuts
    /// them as it touches -- "ровно при касании".
    fn flying_now(&self, now: Instant) -> bool {
        if self.progress(now) < 1.0 {
            self.flying_before
        } else {
            matches!(self.kind, EntityKind::Animal { attitude: primitive_shared::protocol::Attitude::Flying, .. })
        }
    }

    /// Where its head wants to be, from what the last snapshot said it was
    /// doing. See `head`.
    fn head_wanted(&self) -> f32 {
        match self.kind {
            EntityKind::Animal { attitude, .. } => {
                crate::logic::animal_model::head_carried(attitude)
            }
            _ => 0.0,
        }
    }

    /// What the model needs to know about how this animal is moving.
    fn motion(&self, now: Instant) -> crate::logic::animal_model::Motion {
        // The legs run on their own clock (`strode`), not on the ground
        // covered; the speed is still the ground's.
        let (_, speed) = self.gait(now);
        let (hurt, growth, tack) = match self.kind {
            EntityKind::Animal { growth, tack, .. } => ((self.struck > 1e-3).then_some(self.struck), growth, tack),
            _ => (None, u8::MAX, 0),
        };
        crate::logic::animal_model::Motion {
            walked: self.strode,
            speed,
            rise: self.rising(),
            beat: self.beat,
            hurt,
            head: self.head,
            // The eased bank, not the raw measurement: see `banked`.
            turning: self.banked,
            flinch_side: self.flinch_side,
            age: self.age,
            youth: 1.0 - primitive_shared::youth::from_wire(growth),
            fallen: (self.dying / crate::logic::animal_model::FALL_SECONDS).clamp(0.0, 1.0),
            // The saddle, the bags and the halter are drawn from this byte and
            // nothing else: the client keeps no idea of its own about whose
            // horse is saddled.
            tack,
            gait: Some(self.gait),
            lie: self.lie,
            glance: self.glance,
            swim: self.swim,
            settled: self.settled,
            hip: self.hip,
            reach: Some(self.reach),
            wings: Some(self.spread),
            pose: self.pose,
            lean: Some(self.leaning),
            steady: false,
        }
    }
}

/// A horse with somebody on it, as it is drawn this frame
/// (`Entities::ridden_horses`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Saddled {
    pub feet: DVec3,
    pub yaw: f32,
    /// How far its back is lifted by its stride, in blocks.
    pub heave: f32,
    /// Where its legs are in their stride, in whole strides: nothing for
    /// the horse this client rides, drawn steady.
    pub stride: Option<f32>,
}

#[derive(Default)]
pub struct Entities {
    entities: HashMap<EntityId, Entity>,
    /// **The shapes dropped things are drawn as**, the texture manager's own
    /// table shared (`TextureManager::item_models_shared`): what the reaching
    /// hand aims at (`aimed_pickup`). Empty where nothing has drawn a picture
    /// -- a scenario without a GPU -- and there a drop is reached by the box
    /// it was reached by before it had a shape.
    item_shapes: std::sync::Arc<HashMap<BlockId, crate::engine::item_model::ItemModel>>,
    /// **The prints in the ground** the server has sent (`logic::tracks`):
    /// here because this is where everything the server says about the
    /// world that is not a block lives, and the frame already hands this to
    /// everything that draws.
    pub tracks: crate::logic::tracks::Prints,
    /// The world's clock as the sky last told it, in days: where a newly
    /// seen animal's own clock starts (`Entity::age`). See `set_world_clock`.
    world_clock: f32,
    /// The frame's clock, sampled once in `tick`, so every entity in one
    /// frame is drawn at the same instant.
    now: Option<Instant>,
    last_snapshot: Option<Instant>,
    /// The server tick the last snapshot was built on.
    ///
    /// What the interval is measured in now -- see `apply_snapshot` for
    /// why the wall clock is the wrong ruler for it.
    last_tick: Option<u64>,
    /// How long one server tick is, out of the handshake.
    ///
    /// Kept here rather than threaded through the message handler,
    /// which already takes twenty-odd arguments: it is a fact about the
    /// session that only this module uses, and the session is what sets
    /// it. `None` until a server says, which is what the fallback in
    /// `tick_duration` is for.
    tick_duration: Option<Duration>,
    /// How long a server tick's worth of snapshot actually takes to arrive
    /// here, smoothed: the rhythm the glides are cut to.
    ///
    /// **Not the tick duration, and the difference is the twitch coming
    /// back.** The handshake says what the server *aims* at; what a client
    /// sees is that rate through a sleeping server thread, a socket read
    /// once a frame and two clocks that do not agree to the millisecond. A
    /// glide cut to the nominal fifty milliseconds while the packets really
    /// come every fifty-five finishes early every time and the body stands
    /// still for the difference -- which is the stall this module was
    /// rewritten to be rid of, arriving by a slower road. Smoothed hard
    /// (a seventh of each measurement) so a single late packet moves it
    /// almost not at all.
    rhythm: Option<Duration>,
    /// When the newest snapshot's state is due on screen: the playout
    /// clock.
    ///
    /// **A snapshot arrives when the network feels like it and is drawn on
    /// the server's rhythm.** Each snapshot is scheduled one interval after
    /// the one before, so the glides are laid end to end with no seam and no
    /// stall, however the packets themselves were bunched. See
    /// `Entity::plays_from` for what that fixed, and `PLAYOUT_SLACK` for how
    /// far behind the arrivals the schedule is kept.
    due: Option<Instant>,
    /// When this world started, so the item bob and spin have a clock
    /// that does not restart every frame.
    started: Option<Instant>,
    /// Where an animal was struck since the last frame looked, in world
    /// coordinates.
    ///
    /// **The server's own account of it, not the client's guess.** The
    /// client already knows when it *asked* to hit something -- see
    /// `hand::Strikes` and `send_blow` -- and that is a different fact: the swing may
    /// be refused, it may kill nothing, and it says nothing at all
    /// about the wolf that is eating a deer on the other side of the
    /// clearing. The snapshot's `hurt` going up is the server saying a
    /// blow landed, whoever threw it, so that is what the blood is
    /// drawn from.
    ///
    /// Drained by the frame, which is why it is a list and not a flag:
    /// one snapshot can carry several animals being hit at once.
    blows: Vec<Vec3>,
    /// Where something has just let go since this was last asked, and
    /// what it was: a roof dug out from under, a column of sand peeling
    /// away, a board that burned through.
    ///
    /// **A falling block first seen is a block that has just started
    /// falling.** A fall lasts well under a second (`logic::falling` on
    /// the server turns the block into an entity and lands it again), so
    /// an entity this table has not seen before is the moment it gave
    /// way -- which is the moment there is a sound for and the moment the
    /// player wants a warning. The one exception is walking into view of
    /// a fall already in progress, and that is a crumble played where
    /// something really is coming down.
    ///
    /// Drained like `blows`, for the same reason: several columns can let
    /// go in one snapshot.
    gave_way: Vec<(DVec3, BlockId)>,
    /// The raft this client is rowing, ahead of the server. See
    /// `riding::Steering`.
    ///
    /// **Here, beside the entities, rather than in the frame loop**, because
    /// the raft it predicts *is* one of them: it is drawn from here, stood on
    /// from here, and corrected from the snapshots this table applies. The
    /// server's `Oars` message sets it, and that handler already has this
    /// table and nothing else of the frame's.
    steering: Option<Steering>,
    /// Every other raft in sight, drawn ahead of its snapshots rather than
    /// behind them. See `riding::Glide`.
    glides: HashMap<EntityId, Glide>,
    /// The wind this frame, for the sails. `None` until the frame says.
    wind: Option<Wind>,
    /// The sail angle this client's own hand is asking for, and for which
    /// raft: `riding::Riding::held_trim`, handed in every frame.
    ///
    /// **Applied where a raft is drawn rather than waited for**, and that is
    /// the same argument the rower's prediction makes one field up. A yard
    /// that only moved when the server's snapshot came round would lag the
    /// mouse by a round trip, and a control you drag and watch arrive late
    /// is a control that feels broken however right it is.
    trim: Option<(EntityId, f32)>,
    /// The current of the river under the raft this client is rowing, in
    /// blocks a second: `WorldGen::river_current` at the raft, handed in
    /// every frame by whoever holds the generator (`set_river_current`).
    ///
    /// **Handed in, not looked up**, because the entity list has no world:
    /// the frame does, and the prediction only needs the one number at the
    /// one raft it steps. A frame late is a raft's length in a minute.
    river: (f32, f32),
    /// The horse this client is riding, where its prediction has it: the id,
    /// its feet and its yaw (`horseback::Horseback`), handed in every frame.
    ///
    /// **Drawn from here rather than from its snapshots**, for the rower's
    /// raft's reason: the rider's eye is on the predicted saddle, and a horse
    /// drawn a round trip behind it would be a horse sliding out from under
    /// the camera at every gallop.
    ridden: Option<(EntityId, DVec3, f32)>,
    /// The ridden horse's feet when the gait was last counted, and how fast
    /// they were going then, blocks a second.
    ///
    /// **The legs of the horse under the eye run on the prediction too**,
    /// not on its snapshots. A gait off snapshots runs its clock through
    /// each interval and waits at the end of it for the next one, so a
    /// snapshot that came late -- a busy server, a frame that drained two
    /// at once -- held the stride and then let it go: the neck and head in
    /// front of the eye stopped and lurched by up to twenty pixels a frame
    /// on a loaded machine, a shake no smoothing of the body could reach.
    /// The prediction moves every frame by what the frame was.
    ridden_gait: Option<(EntityId, DVec3, f32)>,
    /// Animals just struck, for their flinch: where, and when. See `flinch`.
    flinches: HashMap<EntityId, (primitive_shared::injury::Part, Instant)>,
    /// This player's own arrows, flown here ahead of the server
    /// (`logic::arms`), as they are drawn this frame: which shot, where,
    /// which way, what, and whether it has come down. See `set_own_arrows`.
    own_arrows: Vec<(u32, DVec3, Vec3, BlockId, bool)>,
    /// **Which of the server's arrows is which of this player's shots**:
    /// shot (`arms::Predicted::shot`) to the entity that is its copy. The
    /// copy is not drawn while its shot is. See `set_own_arrows`.
    copies: HashMap<u32, EntityId>,
    /// Arrows already heard going past, so each whistles once.
    whistled: std::collections::HashSet<EntityId>,
    /// The horse this client rides, ahead of the server (`horseback`).
    ///
    /// **Here for the rower's reason** (`steering` above): the handler that
    /// hears `ServerMessage::Mounted` and the snapshots that correct it has
    /// this table and nothing else of the frame's. Public, because the frame
    /// is what steps it with the keys.
    pub horseback: Option<crate::logic::horseback::Horseback>,
    /// Felled trees in the air (`tree_fall`): drawn with the rest of what
    /// moves, and kept here because the frame that steps the entities is the
    /// frame that has the messages, the chunks and the mesher's word.
    pub falls: crate::logic::tree_fall::TreeFalls,
}

/// An arrow as this client draws it (`Entities::arrows_seen`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SeenArrow {
    pub at: DVec3,
    pub velocity: Vec3,
    pub block: BlockId,
    /// Come down: in something, by the server's word, or this player's own
    /// landed where this side's world stopped it.
    pub stuck: bool,
    /// This player's own, flown here ahead of the server.
    pub own: bool,
    /// **How far a thrown thing has turned over**, in radians, about the
    /// level line across its flight: a stone or a stick spins end over end,
    /// by how far along its way it is (`turned_over`). Nought on an arrow,
    /// which flies point first and is drawn along its velocity.
    pub turned: f32,
}

impl SeenArrow {
    /// Whether this is a thrown thing rather than an arrow: drawn turning
    /// over, not laid along its flight.
    pub fn is_thrown(&self) -> bool {
        !primitive_shared::arms::is_arrow(self.block)
    }
}

impl Entities {
    /// An animal was struck (`ServerMessage::Flinch`): it jerks from where.
    pub fn flinch(&mut self, id: EntityId, part: primitive_shared::injury::Part) {
        self.flinches.insert(id, (part, self.now.unwrap_or_else(Instant::now)));
    }

    /// This player's own arrows, flown ahead of the server, for this frame's
    /// drawing -- each paired with the server's copy of it, so that one shot
    /// is one arrow on the screen from the string to the ground.
    ///
    /// **Paired shot by shot, not hidden by who shot them.** The server's
    /// copies of this player's arrows were hidden while any arrow of ours
    /// was still *flying*. Ours comes down first -- it left a round trip
    /// earlier, and the server's is drawn a snapshot behind on top of that
    /// -- so for the last few tenths of a second of every shot the copy
    /// came into view still in the air, flew in behind the one already in
    /// the ground and stuck beside it: "из лука летит 2 стрелы". Hiding
    /// every arrow of ours while one of ours was anywhere would have hidden
    /// the arrows from the last shot still standing in a tree.
    ///
    /// So each new flying arrow of ours the server sends is taken, oldest
    /// first, as the copy of the oldest shot that has none; the copy is not
    /// drawn while its shot is; and the moment the server says the copy is
    /// *in something*, the shot gives way to it -- the server's is where
    /// the arrow really is, in the deer the shot flew through or the wall
    /// it reached a frame sooner. Exactly one of the two is drawn at every
    /// frame. A copy whose shot is gone (landed and shown its second) is
    /// drawn as any arrow is.
    pub fn set_own_arrows(&mut self, arms: &crate::logic::arms::Arms, me: primitive_shared::protocol::PlayerId) {
        self.copies.retain(|shot, _| arms.flights.iter().any(|p| p.shot == *shot));
        let mut free: Vec<EntityId> = self
            .entities
            .iter()
            .filter(|(id, e)| {
                matches!(e.kind, EntityKind::Arrow { stuck: false, shooter, .. } if shooter == me)
                    && !self.copies.values().any(|claimed| claimed == *id)
            })
            .map(|(id, _)| *id)
            .collect();
        free.sort_unstable();
        let mut free = free.into_iter();
        for predicted in &arms.flights {
            if let std::collections::hash_map::Entry::Vacant(slot) = self.copies.entry(predicted.shot) {
                match free.next() {
                    Some(id) => {
                        slot.insert(id);
                    }
                    None => break,
                }
            }
        }
        self.own_arrows.clear();
        for predicted in &arms.flights {
            let v = predicted.flight.velocity;
            self.own_arrows.push((
                predicted.shot,
                predicted.drawn_at(),
                Vec3::new(v.0, v.1, v.2),
                predicted.block,
                predicted.landed.is_some(),
            ));
        }
    }

    /// Whether the server's copy of `shot` was paired and is gone: a thrown
    /// thing's copy is not stuck anywhere when it lands -- it leaves the air
    /// and the stack it became is on the ground in the same snapshot -- so
    /// the shot that has come down gives way to *that*, and the one thrown
    /// stone is never two on the grass.
    fn copy_gone(&self, shot: u32) -> bool {
        self.copies.get(&shot).is_some_and(|id| !self.entities.contains_key(id))
    }

    /// Whether the server's copy of `shot` is in something: the shot gives
    /// way to it (`set_own_arrows`). Asked when drawing, not when pairing, so
    /// a snapshot that lands between the two cannot show both for a frame.
    fn copy_landed(&self, shot: u32) -> bool {
        self.copies
            .get(&shot)
            .and_then(|id| self.entities.get(id))
            .is_some_and(|copy| matches!(copy.kind, EntityKind::Arrow { stuck: true, .. }))
    }

    /// **Every arrow this client draws**, its own and the server's: where,
    /// which way it points, and what it is. An arrow is drawn pointing the
    /// way it flies -- or flew, stuck in something -- the picture given
    /// thickness, laid along its velocity with the point at its position.
    ///
    /// One list, read by `build_meshes_as` and by the scenarios that count
    /// what a player sees: a count taken anywhere else is a count of an
    /// arrow nobody draws.
    ///
    /// **A thrown thing is in this list too** (`SeenArrow::is_thrown`): it
    /// flies the arrow's flight and is paired with its copy the same way, and
    /// it is drawn turning over rather than point first.
    pub fn arrows_seen(&self) -> Vec<SeenArrow> {
        let now = self.now.unwrap_or_else(Instant::now);
        let mut seen: Vec<SeenArrow> = self
            .own_arrows
            .iter()
            .filter(|own| !self.copy_landed(own.0))
            .filter(|own| primitive_shared::arms::is_arrow(own.3) || !(own.4 && self.copy_gone(own.0)))
            .map(|&(_, at, velocity, block, stuck)| SeenArrow {
                at,
                velocity,
                block,
                stuck,
                own: true,
                turned: turned_over(block, at, velocity),
            })
            .collect();
        for (id, entity) in &self.entities {
            if let EntityKind::Arrow { block, velocity, stuck, lodged, .. } = entity.kind {
                // A copy of a shot still drawn from its own flight.
                if !stuck && self.copies.values().any(|copy| copy == id) {
                    continue;
                }
                // **In an animal: on the part it is in, as it is drawn**
                // (`animal_model::arrow_in_drawn`) -- through its walk, its
                // grazing, its turn and its death fall -- and where the
                // snapshot says only while this client has no animal to put
                // it on.
                let (at, velocity) = match lodged.and_then(|l| self.in_animal_drawn(l, now)) {
                    Some(drawn) => drawn,
                    None => (entity.drawn(now), Vec3::from_array(velocity)),
                };
                seen.push(SeenArrow { at, velocity, block, stuck, own: false, turned: turned_over(block, at, velocity) });
            }
        }
        seen
    }

    /// The arrows in the air near `ear` that have not whistled yet: one sound
    /// each, the first time one is seen within a few blocks of the listener.
    pub fn arrows_passing(&mut self, ear: DVec3) -> Vec<DVec3> {
        let mut passing = Vec::new();
        for (id, entity) in &self.entities {
            // A thrown stone does not hiss past like a shaft with feathers
            // on it; the arm's rush was its sound.
            if let EntityKind::Arrow { stuck: false, block, .. } = entity.kind {
                if !primitive_shared::arms::is_arrow(block) {
                    continue;
                }
                let at = entity.current;
                if at.distance_squared(ear) < 8.0 * 8.0 && self.whistled.insert(*id) {
                    passing.push(at);
                }
            }
        }
        let live: std::collections::HashSet<EntityId> = self.entities.keys().copied().collect();
        self.whistled.retain(|id| live.contains(id));
        passing
    }

    /// Where the arrow `lodged` in an animal is drawn this frame, point and
    /// shaft: see `animal_model::arrow_in_drawn`. `None` if this client does
    /// not have the animal.
    fn in_animal_drawn(&self, lodged: primitive_shared::protocol::Lodged, now: Instant) -> Option<(DVec3, Vec3)> {
        let entity = self.entities.get(&lodged.animal)?;
        let EntityKind::Animal { species, .. } = entity.kind else { return None };
        let (centre, yaw, motion) = self.animal_placed(lodged.animal, entity, now)?;
        let (tip, shaft) = crate::logic::animal_model::arrow_in_drawn(
            crate::logic::animal_model::parts(species),
            species,
            yaw,
            motion,
            lodged.offset,
            lodged.heading,
        )?;
        Some((centre + tip.as_dvec3(), shaft))
    }

    /// The stuck arrows the snapshots sent, drawn where the snapshot puts
    /// them -- the server's rigid place in the animal -- as every arrow in an
    /// animal was drawn before `in_animal_drawn`: what a scenario measures
    /// the old drawing by, beside the new, on the same frames.
    #[cfg(test)]
    pub(crate) fn arrows_as_sent(&self) -> Vec<SeenArrow> {
        let now = self.now.unwrap_or_else(Instant::now);
        self.entities
            .values()
            .filter_map(|entity| match entity.kind {
                EntityKind::Arrow { block, velocity, stuck: true, .. } => {
                    let (at, velocity) = (entity.drawn(now), Vec3::from_array(velocity));
                    Some(SeenArrow { at, velocity, block, stuck: true, own: false, turned: 0.0 })
                }
                _ => None,
            })
            .collect()
    }

    /// Every box of the animal `id` as this client draws it this frame, in
    /// the world (`animal_model::drawn_boxes`): what a scenario holds an
    /// arrow in it against.
    #[cfg(test)]
    pub(crate) fn animal_boxes(&self, id: EntityId) -> Option<Vec<[DVec3; 8]>> {
        let entity = self.entities.get(&id)?;
        let EntityKind::Animal { species, .. } = entity.kind else { return None };
        let now = self.now.unwrap_or_else(Instant::now);
        let (centre, yaw, motion) = self.animal_placed(id, entity, now)?;
        let boxes = crate::logic::animal_model::drawn_boxes(crate::logic::animal_model::parts(species), species, yaw, motion);
        Some(boxes.into_iter().map(|b| b.map(|v| centre + v.as_dvec3())).collect())
    }

    /// **Where an animal is drawn this frame, which way it faces and how it
    /// moves**: what `build_meshes_as` hands the model, and what an arrow in
    /// the animal is put on (`arrows_seen`) -- one answer for both, so the
    /// arrow is on the body that is drawn and not on a second guess at it.
    fn animal_placed(&self, id: EntityId, entity: &Entity, now: Instant) -> Option<(DVec3, f32, crate::logic::animal_model::Motion)> {
        let EntityKind::Animal { species, growth, .. } = entity.kind else { return None };
        let predicted = self.ridden.filter(|(ridden, _, _)| *ridden == id);
        let centre = match predicted {
            Some((_, feet, _)) => {
                let size = primitive_shared::youth::size(primitive_shared::youth::from_wire(growth));
                feet + DVec3::Y * f64::from(species.height() * size * 0.5)
            }
            None => entity.drawn(now),
        };
        // ...and its back held still under the eye that rides
        // it (`animal_model::Motion::steady`).
        let motion = match (predicted, self.ridden_gait) {
            (Some(_), Some((_, _, speed))) => {
                crate::logic::animal_model::Motion { steady: true, speed, ..entity.motion(now) }
            }
            (Some(_), None) => crate::logic::animal_model::Motion { steady: true, ..entity.motion(now) },
            _ => entity.motion(now),
        };
        // **A body going down turns toward the carcass it is about
        // to be.** The carcass is drawn in the middle of its cell,
        // along the quarter its block lies on (`carcass`), and the
        // body lies wherever and however it fell -- so
        // without this the last frame of the fall and the first of
        // the carcass were two animals, a hand's breadth and a
        // quarter turn apart. Eased in with the roll, so it is part
        // of going down rather than a jump at the end of it.
        let (centre, yaw) = if motion.fallen > 0.0 {
            let size = primitive_shared::youth::size(primitive_shared::youth::from_wire(growth));
            let feet = centre.y - f64::from(species.height() * size * 0.5);
            let cell = (centre.x.floor(), (feet + 0.01).floor(), centre.z.floor());
            // ...along the quarter nearest the way it faced, which
            // is where the server lays it unless a wall is in the
            // way (`carcass::choose`): at most an eighth of a turn.
            let yaw = entity.facing;
            let lie = primitive_shared::carcass::lie_yaw(primitive_shared::carcass::nearest_quarter(yaw));
            let turn = (lie - yaw + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
            let f = f64::from(motion.fallen);
            (
                DVec3::new(
                    centre.x + (cell.0 + 0.5 - centre.x) * f,
                    centre.y,
                    centre.z + (cell.2 + 0.5 - centre.z) * f,
                ),
                yaw + turn * motion.fallen,
            )
        } else {
            (centre, predicted.map_or(entity.facing, |(_, _, yaw)| yaw))
        };
        // **The flinch, where it was struck**: a head blow jerks
        // the head side of the body round, a leg blow buckles it
        // down, a blow on the body knocks it sideways. Moved
        // here, as a whole, rather than in the model's joints:
        // the models are being rebuilt voxel by voxel, and a
        // jolt of the whole body reads at thirty blocks where a
        // twitch of a leg would not.
        let (centre, yaw) = match self.flinch_of(id, now) {
            Some((part, t)) => {
                use primitive_shared::injury::Part;
                let k = (std::f32::consts::PI * t).sin();
                let (sin, cos) = yaw.sin_cos();
                let side = DVec3::new(f64::from(-sin), 0.0, f64::from(cos));
                match part {
                    Part::Head => (centre, yaw + 0.25 * k),
                    Part::LeftLeg | Part::RightLeg | Part::LeftArm | Part::RightArm => {
                        (centre - DVec3::Y * f64::from(0.08 * k), yaw)
                    }
                    Part::Torso => (centre + side * f64::from(0.07 * k), yaw),
                }
            }
            None => (centre, yaw),
        };
        Some((centre, yaw, motion))
    }

    /// How far into its flinch an animal is, 0..1, and where it was struck.
    fn flinch_of(&self, id: EntityId, now: Instant) -> Option<(primitive_shared::injury::Part, f32)> {
        let (part, at) = *self.flinches.get(&id)?;
        let t = now.saturating_duration_since(at).as_secs_f32() / crate::logic::arms::FLINCH_SECONDS;
        (t < 1.0).then_some((part, t))
    }

    /// Seconds since the first frame of this session.
    /// Which way a dropped thing is turned, in radians: spinning while it
    /// moves, and **stopped where the spin had got to when it stopped**
    /// (`Entity::tip_since`), so two loaves dropped together still lie two
    /// ways, each as it came down.
    ///
    /// It used to lie at an angle hashed from its id (`settled_yaw`), which
    /// is fixed and has nothing to do with where the spin was: a thing that
    /// came to rest snapped round in one frame to some other heading -- part
    /// of a landing the owner called "странная и не реалистичная".
    fn item_yaw(&self, id: u64, entity: &Entity, now: Instant) -> f32 {
        let at = if entity.lying { entity.tip_since } else { now };
        (id as f32 * 0.7 + self.age(at)) * ITEM_SPIN
    }

    /// Where and how a dropped thing with a model of its own is drawn: the
    /// one answer the picture (`build_meshes_as`) and the hand reaching for
    /// it (`aimed_pickup`) both read, so what is clicked is what is seen.
    fn item_pose(&self, id: u64, entity: &Entity, block: BlockId, model: &crate::engine::item_model::ItemModel, now: Instant) -> ItemPose {
        let phase = id as f32 * 0.7 + self.age(now);
        // **It lies as soon as it is down, and it falls lying.** A plate
        // used to be drawn upright while it moved and to tip over a quarter
        // second after the server parked it (`tipped_over`) -- so every
        // knife thrown down stood up on its point first and then fell flat,
        // and every drop that came into view did the same, because a drop
        // first heard of has not been seen to stop yet. «Предметы сначала
        // встают, а потом ложатся.» A thing let go of does not stand up on
        // the way down. Rejected: **easing the stand-up away only for drops
        // first heard of** -- a dropped knife still stood on landing. A pot
        // still stands on its foot (`ItemModel::stands`).
        let tip = if model.stands { 0.0 } else { 1.0 };
        // The hover goes as it comes to rest: a thing on its side resting a
        // finger's width above the ground is the fault `item_bob` was
        // written to prevent, wearing a different hat.
        let bob = item_bob(phase) * (1.0 - tipped_over(entity, now));
        let scale = if primitive_shared::types::is_weapon(block) {
            // Two metres of it on the grass, as in the hand.
            crate::engine::item_model::spear_scale(model)
        } else {
            dropped_scale(model) * dropped_boost(block)
        };
        // **Standing on the box, not centred in it.** The server's position
        // is the middle of the collision cube, and its bottom face is the
        // surface the item came to rest on; where the drawing sits inside
        // its own frame is a margin the artist chose. Putting the frame's
        // middle at the box's middle therefore let the margin decide how the
        // thing met the ground: ash, drawn to the bottom edge of its tile,
        // stood five centimetres inside the floor, and a flint pick head,
        // drawn in the middle of its tile, hovered two thirds of its own
        // height above it. Both were photographed. Lifting by the model's
        // own foot puts the lowest drawn texel on the resting surface for
        // every picture, whatever its margins.
        //
        // **The lift is the pose's.** `dropped_lift` raises the drawing until
        // its lowest *upright* texel sits on the box's floor; tipped flat,
        // that height is gone and the lift with it, or the thing hovers --
        // which is what a player reported. Lying, the plate sits on the floor
        // of the box by its back (`lying_lift`).
        let lift = dropped_lift(model, scale) * (1.0 - tip) + lying_lift(model, scale) * tip;
        ItemPose {
            centre: entity.drawn(now) + DVec3::new(0.0, f64::from(lift + bob), 0.0),
            scale,
            yaw: self.item_yaw(id, entity, now),
            tip,
        }
    }

    /// A dropped block with a model of its own, built into `mesh` as it is
    /// drawn, and the transform that stands it on the ground, measured from
    /// `from`: the picture's (`build_meshes_as`) and the reaching hand's
    /// (`aimed_pickup`), for the reason `item_pose` gives.
    #[allow(clippy::too_many_arguments)]
    fn carried_placed(
        &self,
        id: u64,
        entity: &Entity,
        block: BlockId,
        now: Instant,
        layers: &FaceLayers,
        mesh: &mut (Vec<Vertex>, Vec<u32>),
        from: DVec3,
    ) -> glam::Mat4 {
        mesh.0.clear();
        mesh.1.clear();
        // A lump of rubble lies as the shape its own id picks
        // (`mesh::dropped_lump_shape`), not the one a hand holds its rock
        // in: a dig's four lumps are four stones.
        if primitive_shared::types::block_kind(block) == primitive_shared::types::BLOCK_STONE_CHIPS {
            let shape = crate::engine::mesh::dropped_lump_shape(id);
            crate::engine::mesh::lump_block([0.0; 3], block, shape, layers, 0x0F, &mut mesh.0, &mut mesh.1);
        } else {
            crate::engine::mesh::carried_model(block, layers, &mut mesh.0, &mut mesh.1);
        }
        // A torch lies on its side (`mesh::lies_down_when_dropped`).
        let laid = if crate::engine::mesh::lies_down_when_dropped(block) {
            glam::Mat4::from_rotation_z(std::f32::consts::FRAC_PI_2)
        } else {
            glam::Mat4::IDENTITY
        };
        let (low, high) = crate::engine::mesh::extent_through(&mesh.0, laid);
        let phase = id as f32 * 0.7 + self.age(now);
        // It stands and does not tip over: a barrel has a floor to stand on,
        // which a plate does not. The hover goes as it comes to rest, over
        // the quarter second a cube takes.
        let bob = item_bob(phase) * (1.0 - tipped_over(entity, now));
        let scale = MODEL_DRAWN / (high - low).max_element().max(1.0 / 16.0);
        // **On its foot, on the floor of the box the server moves** -- the
        // rule `dropped_lift` keeps for a sprite, for the reason given there.
        let floor = (entity.drawn(now) - from).as_vec3() + Vec3::new(0.0, -ITEM_SCALE * 0.5 + bob, 0.0);
        glam::Mat4::from_translation(floor)
            * glam::Mat4::from_rotation_y(-self.item_yaw(id, entity, now))
            * glam::Mat4::from_scale(Vec3::splat(scale))
            * glam::Mat4::from_translation(-Vec3::new((low.x + high.x) * 0.5, low.y, (low.z + high.z) * 0.5))
            * laid
    }

    fn age(&self, now: Instant) -> f32 {
        match self.started {
            Some(started) => now.duration_since(started).as_secs_f32(),
            None => 0.0,
        }
    }

    pub fn len(&self) -> usize {
        self.entities.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entities.is_empty()
    }

    /// Which animal a look ray meets first, and how far off it is.
    ///
    /// The same shape `RemotePlayers::aimed_at` has, and deliberately:
    /// the two answer the same question about two kinds of target, and
    /// the caller picks whichever is nearer. What is tested is the box
    /// the animal is *drawn* as -- `extents` measures it off the model
    /// itself -- so what you can hit is what you can see.
    ///
    /// **In the animal's frame, not the world's.** A boar is twice as
    /// long as it is wide; a world-aligned box big enough to hold it
    /// end to end is also that wide, so half of what a swing connected
    /// with was the air beside the animal. Turning the ray by the
    /// animal's yaw first costs four multiplies and makes the box the
    /// silhouette.
    pub fn aimed_at(&self, eye: DVec3, dir: Vec3, range: f32) -> Option<(EntityId, f32)> {
        self.entities
            .iter()
            .filter_map(|(&id, entity)| {
                let (species, yaw, growth) = match entity.kind {
                    // A body going down is not a thing to swing at: it is
                    // already dead, and the server no longer has it among
                    // the living to be struck (`Animals::falling`).
                    EntityKind::Animal { attitude: primitive_shared::protocol::Attitude::Dying, .. } => return None,
                    EntityKind::Animal { species, yaw, growth, .. } => (species, yaw, growth),
                    // A raft is struck the same way an animal is, and the
                    // server sorts the two apart by the id (`rafts::strike`).
                    EntityKind::Raft { .. } => {
                        return self.raft_hit(id, entity, eye, dir, range, false).map(|distance| (id, distance));
                    }
                    _ => return None,
                };
                let centre = entity.drawn(self.now.unwrap_or_else(Instant::now));
                let (sin, cos) = (-yaw).sin_cos();
                let turn = |v: Vec3| Vec3::new(v.x * cos - v.z * sin, v.y, v.x * sin + v.z * cos);
                // **The shared box, not the model's own.** Both are
                // measured from the same animal, but only one of them
                // the server can see: it validates a blow against
                // `Species::half_extents`, so aiming at anything else
                // means swings that land on screen and miss on the wire.
                // A test in `animal_model` keeps the drawn model inside
                // this box, which is what makes it honest to aim with.
                // **The axes are turned, and that was the bug.** After
                // `turn` the ray is in the animal's own frame at yaw
                // zero, where the *front* is +X and the animal's side is
                // +Z (see `animal_model::append_part`, which maps the
                // model's -Z front onto +X). The box was being passed
                // straight from the model, whose own x is across and
                // whose z is along -- so a deer was tested as though it
                // were 0.6 long and 1.7 wide, and a swing at its flank
                // passed through it.
                let (across, up, along) = species.half_extents();
                // ...at its size, which is what the server checks a blow
                // against: a fawn is a fawn's box (`youth::size`).
                let size = primitive_shared::youth::size(primitive_shared::youth::from_wire(growth));
                let (across, up, along) = (across * size, up * size, along * size);
                ray_hits_box(
                    turn((eye - centre).as_vec3()),
                    turn(dir),
                    Vec3::ZERO,
                    Vec3::new(along, up, across),
                    range,
                )
                .map(|distance| (id, distance))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
    }

    // ---- rafts ----

    /// Where a raft is this frame: the rower's prediction for the raft this
    /// client is rowing, the raft carried on from its snapshots for any other
    /// (`riding::Glide`), and the snapshots eased only for a raft no frame has
    /// carried on yet.
    fn raft_pose(&self, id: EntityId, entity: &Entity, now: Instant) -> Option<Body> {
        let mut body = if let Some(steering) = self.steering.filter(|steering| steering.id == id) {
            steering.body
        } else if let Some(glide) = self.glides.get(&id) {
            glide.body
        } else {
            let mut body = body_of(entity.kind, entity.drawn(now))?;
            body.yaw = entity.drawn_yaw(now);
            body
        };
        // ...and this client's own hand on the sheets, over whatever the
        // server last said. See `trim`. One place rather than three, because
        // the sail's angle changes nothing about where the deck is: the
        // prediction, the glide and a raft nobody has carried on yet all
        // want the same override and none of them wants a different one.
        if let Some((_, angle)) = self.trim.filter(|(trimmed, _)| *trimmed == id) {
            body.sail_angle = angle;
        }
        Some(body)
    }

    /// What this client's own hand is asking the sail to do, if anything.
    ///
    /// Handed in every frame rather than remembered here, because what
    /// decides it is where the player's feet are, which is the frame's
    /// business and not the entity list's.
    pub fn set_trim(&mut self, trim: Option<(EntityId, f32)>) {
        self.trim = trim;
    }

    /// The river's current under the rowed raft, for this frame's
    /// prediction. See `river`.
    /// Tells the entities what time it is in the world, in days
    /// (`Sky::world_days`), once a frame before `tick`.
    ///
    /// **What an animal's idle clock starts from.** A tail's swish, an ear's
    /// flick and a standing animal's scratch all run on the animal's own
    /// clock (`animal_model::Motion::age`), and that clock used to start at
    /// nought -- give or take the id -- when this client first saw the animal:
    /// every animal that came into view in one snapshot started its idle life
    /// together. Started from the world's clock and the id, it is a place in
    /// the world's day and the same place on every client that sees it.
    pub fn set_world_clock(&mut self, world_days: f32) {
        self.world_clock = world_days;
    }

    pub fn set_river_current(&mut self, river: (f32, f32)) {
        self.river = river;
    }

    /// The horse this client rides, where the prediction has it this frame:
    /// see `ridden`.
    pub fn set_ridden(&mut self, ridden: Option<(EntityId, DVec3, f32)>) {
        self.ridden = ridden;
    }

    /// Where an entity is drawn at the last frame's moment: the position
    /// between its last two snapshots the mesh is built at. What a scenario
    /// reads to say how a body moves *on the screen*, frame by frame, rather
    /// than how the server stepped it.
    #[cfg(test)]
    pub fn drawn_at(&self, id: EntityId) -> Option<DVec3> {
        Some(self.entities.get(&id)?.drawn(self.now?))
    }

    /// What kind of animal an entity is, if it is one this table has seen.
    /// What a right click asks before it is a leg up or a feed.
    pub fn species_of(&self, id: EntityId) -> Option<primitive_shared::animals::Species> {
        match self.entities.get(&id)?.kind {
            EntityKind::Animal { species, .. } => Some(species),
            _ => None,
        }
    }

    /// An animal's tack byte (`horse::TACK_*`), if it is one this table has
    /// seen: what the glass asks to know whether a horse wears bags.
    pub fn tack_of(&self, id: EntityId) -> Option<u8> {
        match self.entities.get(&id)?.kind {
            EntityKind::Animal { tack, .. } => Some(tack),
            _ => None,
        }
    }

    /// Every horse with somebody on it, as it is drawn this frame: its feet,
    /// its yaw, and its back's heave and stride (`animal_model::saddle_heave`).
    /// What `RemotePlayers::mount` sits the riders on.
    ///
    /// **Drawn, not latest**, for the raft's reason (`rafts`): a rider put on
    /// the horse's newest snapshot sits a tick ahead of the horse under them,
    /// and at a gallop a tick is half a block of saddle. The one this client
    /// rides is where its prediction is, as the horse itself is drawn.
    pub fn ridden_horses(&self, now: Instant) -> Vec<Saddled> {
        self.entities
            .iter()
            .filter_map(|(id, entity)| {
                let EntityKind::Animal { species, growth, tack, .. } = entity.kind else {
                    return None;
                };
                if tack & primitive_shared::horse::TACK_RIDDEN == 0 {
                    return None;
                }
                if let Some((_, feet, yaw)) = self.ridden.filter(|(ridden, _, _)| ridden == id) {
                    // Held steady under this client's own eye: no heave.
                    return Some(Saddled { feet, yaw, heave: 0.0, stride: None });
                }
                let size = primitive_shared::youth::size(primitive_shared::youth::from_wire(growth));
                let feet = entity.drawn(now) - DVec3::Y * f64::from(species.height() * size * 0.5);
                let (heave, stride) = crate::logic::animal_model::saddle_heave(&entity.motion(now));
                Some(Saddled { feet, yaw: entity.facing, heave, stride })
            })
            .collect()
    }

    /// How far along a look ray a raft is, if the ray meets it.
    ///
    /// The deck and the hull under it, in the raft's own frame for the reason
    /// `aimed_at` turns into an animal's: a raft three blocks long is not a
    /// three-block square. With `rigging`, the yard and the sail as well
    /// (`raft_model::rig_box`), for a click rather than a blow -- and not when
    /// the eye is already among them, where every click at anything would be a
    /// click on the raft.
    fn raft_hit(&self, id: EntityId, entity: &Entity, eye: DVec3, dir: Vec3, range: f32, rigging: bool) -> Option<f32> {
        use primitive_shared::raft::{DRAFT, FREEBOARD, HALF_LENGTH, HALF_WIDTH};
        let body = self.raft_pose(id, entity, self.now.unwrap_or_else(Instant::now))?;
        let (sin, cos) = (-body.yaw).sin_cos();
        let turn = |v: Vec3| Vec3::new(v.x * cos - v.z * sin, v.y, v.x * sin + v.z * cos);
        let (eye, dir) = (turn((eye - DVec3::new(body.x, f64::from(body.y), body.z)).as_vec3()), turn(dir));
        let hull = ray_hits_box(
            eye,
            dir,
            Vec3::new(0.0, (FREEBOARD - DRAFT) * 0.5, 0.0),
            Vec3::new(HALF_LENGTH, (FREEBOARD + DRAFT) * 0.5, HALF_WIDTH),
            range,
        );
        if !rigging {
            return hull;
        }
        let (centre, half) = crate::logic::raft_model::rig_box();
        let among = (eye - centre).abs().cmple(half).all();
        let rig = if among { None } else { ray_hits_box(eye, dir, centre, half, range) };
        match (hull, rig) {
            (Some(hull), Some(rig)) => Some(hull.min(rig)),
            (hull, rig) => hull.or(rig),
        }
    }

    /// How many of what `wanted` accepts are lying in one block cell.
    ///
    /// For the one gesture that is about things on the ground rather than
    /// a block: flint struck at a cell with sticks and a log lying on it is
    /// a firepit (`primitive_shared::pit`), and flint struck at bare grass
    /// sets a nodule down. The server counts again from its own store; this
    /// only decides which of the two messages to send.
    pub fn count_lying_in(
        &self,
        cell: (i32, i32, i32),
        wanted: impl Fn(primitive_shared::types::BlockId) -> bool,
    ) -> u32 {
        self.entities
            .values()
            .filter_map(|entity| match entity.kind {
                EntityKind::Item { block, count } if wanted(block) => Some((entity.current, count)),
                _ => None,
            })
            // The server's own test, spill over the edge and all
            // (`pit::lies_in`): asked differently here, a stick that slid a
            // hand's width off the heap into the next cell was a strike the
            // client never sent.
            .filter(|(at, _)| primitive_shared::pit::lies_in((at.x, at.y, at.z), cell))
            .map(|(_, count)| count)
            .sum()
    }

    /// **The thing a hand would reach for**: the drop on the ground, or the
    /// arrow stuck in a block, that a look ray meets first, and how far
    /// along it -- what the pick-up key and the use button aimed at the
    /// ground take (`frame::interact::pick_up_aimed`).
    ///
    /// A drop is aimed at by the box its picture is drawn in -- a block's
    /// cube, and the half again wider a sprite is drawn (`ITEM_DRAWN`) --
    /// because a player aims at what they see, and a knife lying flat is
    /// wider than the box it is moved in. An arrow by a box round the
    /// middle of its shaft, the part of it outside what it hit: its point
    /// is inside the trunk (`ARROW_LENGTH`'s note on the light says why).
    pub fn aimed_pickup(&self, eye: DVec3, dir: Vec3, range: f32) -> Option<(EntityId, f32)> {
        let now = self.now.unwrap_or_else(Instant::now);
        self.entities
            .iter()
            .filter_map(|(&id, entity)| {
                let (middle, half) = match entity.kind {
                    // A tumbleweed by the ball it is drawn as.
                    EntityKind::Item { block, .. } if primitive_shared::types::block_kind(block) == primitive_shared::types::BLOCK_TUMBLEWEED => {
                        (entity.drawn(now), Vec3::splat(crate::logic::tumbleweed_model::RADIUS))
                    }
                    // **A drop by the shape it is drawn as**, wherever it has
                    // one (`drawn_item_hit`): «при попытке поднять предмет
                    // нужно навестись на центр, а не на модель». The box that
                    // was here was the middle of the collision cube, a
                    // forearm wide and a hand high, the same for everything:
                    // a spear two metres long on the grass took a click only
                    // at its middle, a barrel only at its foot, and a plate
                    // drawn off the middle of its own tile not where it lay.
                    EntityKind::Item { block, .. } => {
                        if let Some(hit) = self.drawn_item_hit(id, entity, block, now, eye, dir, range) {
                            return hit.map(|distance| (id, distance));
                        }
                        (entity.drawn(now), Vec3::new(ITEM_DRAWN * 0.5, ITEM_SCALE * 0.5, ITEM_DRAWN * 0.5))
                    }
                    EntityKind::Arrow { stuck: true, velocity, block, .. } if primitive_shared::arms::is_arrow(block) => {
                        let heading = Vec3::from_array(velocity).normalize_or_zero();
                        (entity.drawn(now) - (heading * ARROW_LENGTH * 0.5).as_dvec3(), Vec3::splat(ARROW_LENGTH * 0.25))
                    }
                    // A spear standing in a trunk or the turf, by a box round
                    // the middle of the haft that stands out of it: two
                    // blocks of it (`throwing::SPEAR_LENGTH`), where a knife
                    // is a drop's length.
                    EntityKind::Arrow { stuck: true, velocity, block, .. } if primitive_shared::types::is_weapon(block) => {
                        let heading = Vec3::from_array(velocity).normalize_or_zero();
                        let length = primitive_shared::throwing::SPEAR_LENGTH;
                        (entity.drawn(now) - (heading * length * 0.5).as_dvec3(), Vec3::splat(length * 0.3))
                    }
                    // A knife or an axe in a trunk, by a box round the part
                    // of it that stands out: its drawn length is a drop's
                    // (`STUCK_BLADE_LENGTH`), and the point is inside.
                    EntityKind::Arrow { stuck: true, velocity, block, .. } if primitive_shared::throwing::is_stuck_blade(block) => {
                        let heading = Vec3::from_array(velocity).normalize_or_zero();
                        (entity.drawn(now) - (heading * STUCK_BLADE_LENGTH * 0.5).as_dvec3(), Vec3::splat(STUCK_BLADE_LENGTH * 0.35))
                    }
                    _ => return None,
                };
                let centre = (middle - eye).as_vec3();
                ray_hits_box(Vec3::ZERO, dir, centre, half, range).map(|distance| (id, distance))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
    }

    /// Where a look ray meets a drop drawn as a model, as it is drawn
    /// (`build_meshes_as`): `None` for one drawn as a cube, or as a picture
    /// whose shape this side has not been given (`know_item_shapes`) -- the
    /// caller's box is the answer there.
    #[allow(clippy::too_many_arguments)]
    fn drawn_item_hit(&self, id: u64, entity: &Entity, block: BlockId, now: Instant, eye: DVec3, dir: Vec3, range: f32) -> Option<Option<f32>> {
        if crate::engine::mesh::has_carried_model(block) {
            // A barrel or a bed: its own mesh, stood where it is drawn, by
            // the box round what it is drawn with -- it is a block's shape,
            // which fills its box.
            let mut mesh = (Vec::new(), Vec::new());
            let placed = self.carried_placed(id, entity, block, now, carried_shape_layers(), &mut mesh, eye);
            let (low, high) = crate::engine::mesh::extent_through(&mesh.0, placed);
            let slack = Vec3::splat(PICK_SLACK * MODEL_DRAWN);
            return Some(ray_hits_box(Vec3::ZERO, dir, (low + high) * 0.5, (high - low) * 0.5 + slack, range));
        }
        let model = self.item_shapes.get(&primitive_shared::types::block_kind(block))?;
        Some(ray_hits_model(model, &self.item_pose(id, entity, block, model, now), eye, dir, range))
    }

    /// Hands this side the shapes dropped things are drawn as, for the hand
    /// that reaches for them: see `Entities::item_shapes`.
    pub fn know_item_shapes(&mut self, shapes: std::sync::Arc<HashMap<BlockId, crate::engine::item_model::ItemModel>>) {
        self.item_shapes = shapes;
    }

    /// The raft a look ray meets first, and how far off it is: what a right
    /// click or a tap on the timber or the sail uses (`ClientMessage::UseRaft`).
    pub fn aimed_raft(&self, eye: DVec3, dir: Vec3, range: f32) -> Option<(EntityId, f32)> {
        self.entities
            .iter()
            .filter(|(_, entity)| matches!(entity.kind, EntityKind::Raft { .. }))
            .filter_map(|(&id, entity)| self.raft_hit(id, entity, eye, dir, range, true).map(|distance| (id, distance)))
            .min_by(|a, b| a.1.total_cmp(&b.1))
    }

    /// Every raft in sight this frame. See `riding::RaftPose`.
    pub fn rafts(&self) -> Vec<RaftPose> {
        let now = self.now.unwrap_or_else(Instant::now);
        self.entities
            .iter()
            .filter_map(|(&id, entity)| {
                Some(RaftPose {
                    id,
                    now: self.raft_pose(id, entity, now)?,
                    latest: body_of(entity.kind, entity.current)?,
                })
            })
            .collect()
    }

    /// The server gave this client the oars of a raft, or took them back.
    ///
    /// **Handed over where the raft is drawn, both ways.** The oars used to
    /// start from the latest snapshot, which is a tick and a round trip from
    /// the raft on the screen, so taking them jumped the deck -- and everybody
    /// on it -- to there, and letting go of them put it back. The prediction
    /// now starts from the raft as it is drawn and, let go, becomes the raft as
    /// it is drawn
    /// (`taking_and_leaving_the_oars_of_a_raft_under_way_leaves_it_where_it_is_drawn`).
    pub fn steer(&mut self, raft: Option<EntityId>) {
        if self.steering.is_some_and(|steering| Some(steering.id) == raft) {
            return;
        }
        if let Some(steering) = self.steering.take() {
            self.glides.insert(steering.id, Glide::new(steering.body));
        }
        self.steering = raft.and_then(|id| {
            let entity = self.entities.get(&id)?;
            let from = match self.glides.remove(&id) {
                Some(glide) => glide.body,
                None => body_of(entity.kind, entity.current)?,
            };
            Some(Steering::new(id, from))
        });
    }

    /// The raft this client is rowing, if it is rowing one.
    pub fn steering(&self) -> Option<&Steering> {
        self.steering.as_ref()
    }

    /// One frame of the wind, of the rower's raft ahead of the server, and of
    /// every other raft carried on from its snapshot (`riding::Glide`).
    pub fn predict(
        &mut self,
        oars: Oars,
        wind: Wind,
        // The hour of the world, which the sea's circulation is read from
        // on both sides of the wire. See `fluid::current_at`.
        world_days: f32,
        chunks: &crate::logic::chunk_manager::ChunkManager,
        dt: f32,
    ) {
        self.wind = Some(wind);
        let now = self.now.unwrap_or_else(Instant::now);
        let tick = self.tick_duration().as_secs_f32();
        let rowed = self.steering.map(|steering| steering.id);
        let entities = &self.entities;
        self.glides.retain(|id, _| entities.contains_key(id) && Some(*id) != rowed);
        for (&id, entity) in &self.entities {
            if Some(id) == rowed {
                continue;
            }
            let Some(server) = body_of(entity.kind, entity.current) else {
                continue;
            };
            let age = now.saturating_duration_since(entity.updated_at).as_secs_f32() + tick;
            self.glides
                .entry(id)
                .or_insert_with(|| Glide::new(server))
                .advance(server, age, dt, &|x, y, z| chunks.block_at(x, y, z));
        }
        let Some(id) = rowed else {
            return;
        };
        let server = self.entities.get(&id).and_then(|entity| {
            body_of(entity.kind, entity.current)
                .map(|body| (body, now.saturating_duration_since(entity.updated_at).as_secs_f32() + tick))
        });
        // The raft went -- broken up, or out of sight -- and there is
        // nothing to row.
        let Some((server, age)) = server else {
            self.steering = None;
            return;
        };
        // The rower's own hand on the sheets goes into the prediction as well
        // as into the picture: the angle is what the wind is measured
        // against, so a rower whose raft was drawn braced and *pushed*
        // square would watch the sail come round and feel nothing change
        // until the server's answer arrived.
        let trim = self.trim.filter(|(trimmed, _)| *trimmed == id).map(|(_, angle)| angle);
        if let Some(steering) = self.steering.as_mut() {
            steering.predict(server, age, oars, trim, wind, world_days, self.river, &|x, y, z| chunks.block_at(x, y, z), dt);
        }
    }

    /// Takes one `Entities` message.
    ///
    /// ## Why the tick number matters more than the clock
    ///
    /// This used to measure the interval between snapshots with
    /// `Instant::now()`, and that is wrong in a way that is invisible
    /// until the network hiccups: **the client drains its whole message
    /// queue in one frame**. Two `Entities` messages that were sent a
    /// twentieth of a second apart and arrived together are applied
    /// microseconds apart, so the measured interval is nearly zero --
    /// clamped up to five milliseconds, which is still ten times too
    /// small.
    ///
    /// Everything downstream then goes wrong at once. `progress` runs
    /// from 0 to 1 in five milliseconds, so the animal *teleports*
    /// between snapshots instead of easing; the eased facing lands on
    /// its target instantly and the next snapshot starts a fresh turn,
    /// so it spins; and `speed` is `step / interval`, so the legs run
    /// at ten times the pace of an animal that is barely moving. What a
    /// player sees is exactly what was reported: animals whirling on the
    /// spot shaking their legs.
    ///
    /// The fix is to stop asking the clock. The message carries the
    /// server `tick` it was built on, and the tick rate is in the
    /// handshake, so the interval a snapshot *represents* is arithmetic
    /// rather than a measurement -- and it is immune to when the message
    /// happened to be read.
    ///
    /// The clock is still used for *drawing* (`progress` counts from
    /// when the snapshot was applied), which is right: that is a
    /// question about this frame, not about the server.
    /// Records how fast the server this session is connected to ticks.
    ///
    /// Called once, from the handshake. A rate that is not a sane
    /// positive number is ignored rather than believed -- it comes off a
    /// socket, and a tick duration of zero would divide the gait by
    /// nothing.
    pub fn set_tick_rate(&mut self, hz: f32) {
        if hz.is_finite() && hz > 0.0 {
            self.tick_duration = Some(Duration::from_secs_f32((1.0 / hz).clamp(0.001, 1.0)));
        }
    }

    /// How long one server tick is: what the rider's prediction measures
    /// the server's pace in (`Horseback::server_saw`).
    pub(crate) fn tick_duration(&self) -> Duration {
        self.tick_duration.unwrap_or(NOMINAL_INTERVAL)
    }

    pub fn apply_snapshot(&mut self, tick: u64, states: &[EntityState]) {
        self.apply_snapshot_at(tick, states, Instant::now());
    }

    /// The same, told when the packet arrived.
    ///
    /// **The arrival time is an argument so that a test can be a network.**
    /// What this module is for is drawing smoothly through a ragged
    /// delivery, and a test that cannot say "this one came fifteen
    /// milliseconds late" cannot test that at all -- it can only sleep and
    /// hope, which is how a timing bug survives a suite.
    pub(crate) fn apply_snapshot_at(&mut self, tick: u64, states: &[EntityState], now: Instant) {
        self.started.get_or_insert(now);

        // How many server ticks this snapshot is past the last one.
        //
        // Zero or negative means a duplicate or a message that overtook
        // its predecessor; both are dropped rather than applied, because
        // applying one would restart the interpolation from a position
        // the entity has already left.
        let ticks = match self.last_tick {
            Some(last) if tick <= last => return,
            Some(last) => tick - last,
            None => 1,
        };
        self.last_tick = Some(tick);
        // Clamped at both ends. A gap of one tick is the normal case; a
        // gap of fifty is a client that was not being served, and
        // stretching one snapshot's motion over two and a half seconds
        // would draw an animal gliding rather than admitting it lost
        // touch.
        let steps = ticks.min(u32::MAX as u64) as u32;
        let interval = (self.tick_duration() * steps)
            .clamp(Duration::from_millis(5), Duration::from_millis(500));

        // The rhythm the packets really keep, a tick at a time. Measured
        // before `last_snapshot` is moved on, and only believed when it is
        // somewhere near the rate the server claims -- a gap of two seconds
        // is a client that was not being served, and averaging that in would
        // draw the next second of every animal in slow motion.
        if let Some(last) = self.last_snapshot {
            let measured = now.saturating_duration_since(last) / steps.max(1);
            let tick = self.tick_duration();
            if measured > tick / 4 && measured < tick * 4 {
                self.rhythm = Some(match self.rhythm {
                    Some(rhythm) => (rhythm * 6 + measured) / 7,
                    None => measured,
                });
            }
        }
        self.last_snapshot = Some(now);

        // **When this snapshot is due on screen**, on the server's rhythm
        // rather than on the packet's: one interval after the snapshot
        // before it, so the glides meet exactly. See `PLAYOUT_SLACK` for the
        // two ways the schedule is re-laid -- a packet so late that the
        // buffer is spent, and a client that has drifted further behind
        // than it needs to be.
        // How long the glide this snapshot starts is given, and when it
        // therefore ends: the playout clock, cut to the rhythm the packets
        // are really keeping. See `playout_span` and `rhythm`.
        let span = playout_span(self.due, now, self.rhythm.map_or(interval, |r| r * steps));
        self.due = Some(now + span);

        // Collected here and moved into `self.blows` after the loop: the
        // closure below already holds `self.entities` mutably, and a
        // second field of `self` borrowed inside it is a borrow the
        // checker will not have.
        let mut struck: Vec<Vec3> = Vec::new();
        // ...and the same for what has just let go. Asked before the
        // entry below, which is what creates the row this is testing for.
        let mut fell: Vec<(DVec3, BlockId)> = Vec::new();
        let world_clock = self.world_clock;
        for state in states {
            let current = DVec3::new(state.x, state.y, state.z);
            if let EntityKind::FallingBlock { block } = state.kind {
                if !self.entities.contains_key(&state.id) {
                    fell.push((current, block));
                }
            }
            self.entities
                .entry(state.id)
                .and_modify(|e| {
                    // **A blow is the flash going *up*.** The server
                    // sends `hurt` as a level that decays, so it is
                    // above zero for a fraction of a second after every
                    // hit and arrives that way in several consecutive
                    // snapshots. Drawing blood whenever it is non-zero
                    // would be a fountain for as long as the flash
                    // lasts; the rising edge is the one snapshot that
                    // is news.
                    //
                    // At `current` with no offset because that is the
                    // animal's own centre -- see `animal_model`, whose
                    // origin is the same point.
                    if let (
                        EntityKind::Animal { hurt: before, .. },
                        EntityKind::Animal { hurt: after, .. },
                    ) = (e.kind, state.kind)
                    {
                        if after > before {
                            struck.push(current.as_vec3());
                            // Which way this one throws it. See `flinch_side`.
                            e.blows = e.blows.wrapping_add(1);
                            let spun = (state.id ^ 0x9E37_79B9_7F4A_7C15)
                                .wrapping_mul(0x2545_F491_4F6C_DD1D)
                                .wrapping_add(u64::from(e.blows).wrapping_mul(0xD1B5_4A32_D192_ED03));
                            e.flinch_side = if spun >> 60 & 1 == 0 { 1.0 } else { -1.0 };
                        }
                    }
                    // Continue from where it is being drawn, not from the
                    // last snapshot's position: the glide it was on may not
                    // have finished -- see `plays_from` -- and restarting
                    // from either end of it would be a jump.
                    e.previous = e.drawn(now);
                    // **An arrow out of a dying animal and into its carcass
                    // starts there**, not on a glide from where the server
                    // last had it: the server holds an arrow still while
                    // the body it is in falls (`arrows::Where::InAnimal`),
                    // and it was drawn on the falling body, not there -- a
                    // glide from the server's place was the arrow flying
                    // back to where the animal had stood and down into the
                    // carcass, in the tenth of a second the body is
                    // replaced by the block.
                    if matches!(e.kind, EntityKind::Arrow { lodged: Some(_), .. })
                        && matches!(state.kind, EntityKind::Arrow { lodged: None, .. })
                    {
                        e.previous = current;
                    }
                    // One interval of walking is finished, and the next
                    // one is however far this snapshot moves it.
                    // Horizontal only: falling is not walking, and a
                    // hare dropped off a ledge should not paddle on the
                    // way down.
                    //
                    // **As far as the glide had got at `plays_from`**, which
                    // is a whole interval in the ordinary case and less when
                    // the schedule had to be re-laid. Billing the whole
                    // interval either way would jump the walk phase forward
                    // by whatever was left of the old glide, and a leg that
                    // jumps once a packet is the strobe the phase is
                    // measured from distance to avoid.
                    e.walked += e.step * e.progress(now);
                    let moved = Vec3::new((current.x - e.current.x) as f32, 0.0, (current.z - e.current.z) as f32)
                        .length();
                    // **A jump is not a stride.** An entity that moved
                    // further in one interval than anything alive can
                    // run has not walked there -- it was teleported, or
                    // it left the interest radius and came back, or this
                    // is a fresh entity that reused an id. Billing that
                    // distance to the gait spins the legs for the next
                    // second; the position still eases, because a smooth
                    // slide to the right place is better than a snap
                    // either way.
                    e.step = if moved > MAX_STRIDE { 0.0 } else { moved };
                    e.current = current;
                    // Continue from the facing being *drawn*, for the
                    // reason the position does.
                    e.previous_yaw = e.drawn_yaw(now);
                    e.flying_before = e.flying_now(now);
                    e.kind = state.kind;
                    // **When it stopped, not whether it is stopped.**
                    // `updated_at` is refreshed by every snapshot,
                    // including the ones that say "it is still where it
                    // was", so it cannot time anything that happens
                    // *after* a thing settles -- and a dropped item
                    // tipping over on the ground is exactly that. This
                    // is stamped once, on the first snapshot that does
                    // not move it, and again the first one that does --
                    // each time from wherever the pose had got to.
                    let still = (current - e.previous).length_squared() < f64::from(STILL_ENOUGH);
                    if still != e.lying {
                        e.tip_from = tipped_over(e, now);
                        e.lying = still;
                        e.tip_since = now;
                    }
                    e.updated_at = now;
                    e.plays_from = now;
                    e.span = span;
                    e.interval = interval;
                })
                .or_insert(Entity {
                    lying: false,
                    tip_from: 0.0,
                    tip_since: now,
                    kind: state.kind,
                    // A newly seen entity starts where it is rather than
                    // easing in from wherever the last one happened to
                    // be -- otherwise a block that starts falling appears
                    // to fly in from somewhere else.
                    previous: current,
                    current,
                    updated_at: now,
                    plays_from: now,
                    span,
                    interval,
                    walked: 0.0,
                    step: 0.0,
                    // A newly seen animal faces where it faces rather
                    // than turning into position from north.
                    previous_yaw: match state.kind {
                        EntityKind::Animal { yaw, .. } | EntityKind::Raft { yaw, .. } => yaw,
                        _ => 0.0,
                    },
                    facing: match state.kind {
                        EntityKind::Animal { yaw, .. } | EntityKind::Raft { yaw, .. } => yaw,
                        _ => 0.0,
                    },
                    // ...and with its head already where the attitude says,
                    // for the same reason the facing is: an animal that comes
                    // into view grazing is grazing, not standing up straight
                    // and then lowering its head over the next half second.
                    head: match state.kind {
                        EntityKind::Animal { attitude, .. } => {
                            crate::logic::animal_model::head_carried(attitude)
                        }
                        _ => 0.0,
                    },
                    // ...and from a different point of the swish than the one
                    // beside it, so a herd's tails do not keep time. The id is
                    // what every other per-animal phase in this game is spread
                    // by (the server's `spread`); the world's clock is where
                    // the day is, so two clients that see the same deer see it
                    // scratch at the same moment (`set_world_clock`).
                    //
                    // **Scattered, not stepped.** It was the id times a fiftieth,
                    // and a herd is spawned with ids one apart: three deer that
                    // came into view together swished their tails a fiftieth of
                    // a second apart, which is together.
                    age: scatter(state.id) * 600.0 + world_clock.fract() * 977.0,
                    // ...and the legs from a different place in the stride, so
                    // a herd that sets off together is not in step.
                    strode: scatter(state.id ^ 0x5BD1_E995) * STRIDE_WRAP,
                    walked_before: 0.0,
                    // In the gait it is moving at, lying if it is lying, its
                    // head where the server says, in the water if it is in it:
                    // a newly seen animal is as it is, not easing into it.
                    gait: 0.0,
                    lie: match state.kind {
                        EntityKind::Animal { attitude: primitive_shared::protocol::Attitude::Resting, .. } => 1.0,
                        _ => 0.0,
                    },
                    glance: match state.kind {
                        EntityKind::Animal { glance, .. } => f32::from(glance) / 100.0,
                        _ => 0.0,
                    },
                    swim: match state.kind {
                        EntityKind::Animal { attitude: primitive_shared::protocol::Attitude::Swimming, .. } => 1.0,
                        _ => 0.0,
                    },
                    settled: 1.0,
                    reach: 0.0,
                    hip: if scatter(state.id ^ 0x2545_F491) < 0.5 { 1.0 } else { -1.0 },
                    // ...and from a different point of the wingbeat, for
                    // exactly the reason `age` is spread: a covey that came
                    // into view together and beat in unison would be one
                    // bird drawn three times. The server spreads its own
                    // climb-and-glide from the same id (`Animal::air_phase`).
                    beat: (state.id % 331) as f32 * 0.037,
                    // Upright and untouched: an animal that comes into view
                    // is not mid-turn and has not been hit here.
                    banked: 0.0,
                    leaning: 0.0,
                    flinch_side: 1.0,
                    blows: 0,
                    struck: 0.0,
                    struck_lead: 0.0,
                    dying: 0.0,
                    // A bird that comes into view flying is flying.
                    flying_before: matches!(state.kind, EntityKind::Animal { attitude: primitive_shared::protocol::Attitude::Flying, .. }),
                    // A turtle that comes into view in its shell is in it.
                    pose: if posing(&state.kind) { 1.0 } else { 0.0 },
                    spread: match state.kind {
                        EntityKind::Animal { attitude: primitive_shared::protocol::Attitude::Flying, .. } => 1.0,
                        _ => 0.0,
                    },
});
        }

        self.blows.append(&mut struck);
        self.gave_way.append(&mut fell);

        // A snapshot is the complete set of nearby entities, so anything
        // it doesn't mention has gone.
        self.entities
            .retain(|id, _| states.iter().any(|state| state.id == *id));
    }

    /// Where animals have been struck since this was last asked, and
    /// forgets them.
    ///
    /// Draining rather than reading, because the caller turns each one
    /// into a burst of particles and a blow drawn twice is a blow that
    /// bleeds twice. Several snapshots can land in one frame (see
    /// `apply_snapshot` on why the queue is drained in a batch), so this
    /// is what makes "one blow, one burst" hold whatever the network
    /// did.
    pub fn take_blows(&mut self) -> Vec<Vec3> {
        std::mem::take(&mut self.blows)
    }

    /// What has let go since this was last asked, and forgets it.
    ///
    /// Drained rather than read, on `take_blows`'s reasoning: a collapse
    /// heard twice is a collapse the player looks round for twice.
    pub fn take_gave_way(&mut self) -> Vec<(DVec3, BlockId)> {
        std::mem::take(&mut self.gave_way)
    }

    /// Every animal, as the soundscape needs it: who, what, where it is drawn
    /// this frame, how fast, and what its body is doing.
    ///
    /// **Read off what was drawn, not what was sent**, so a gull's call comes
    /// from the gull on the screen and a frog's croak from the frog on the
    /// bank -- and so a take-off is heard on the frame the wings open
    /// (`animal_model::AIRBORNE_SPEED` and `soundscape::in_the_air` read the
    /// same speed).
    pub fn heard(&self) -> Vec<crate::audio::soundscape::Heard> {
        let now = self.now.unwrap_or_else(Instant::now);
        self.entities
            .iter()
            .filter_map(|(id, entity)| match entity.kind {
                EntityKind::Animal { species, hurt, attitude, .. } => Some(crate::audio::soundscape::Heard {
                    id: *id,
                    species,
                    at: entity.drawn(now),
                    speed: entity.gait(now).1,
                    hurt,
                    // The body language the head is already drawn by
                    // (`animal_model::head_carried`), heard as well: a
                    // hunter on the ring, and a frog the server has hushed.
                    attitude,
                }),
                _ => None,
            })
            .collect()
    }

    /// A block has appeared in the world at this cell.
    ///
    /// If a falling entity was occupying it, that entity just landed and
    /// *is* this block -- so it stops being drawn now, rather than
    /// hovering over its own landing site until the stale timeout.
    ///
    /// **Falling blocks and nothing else.** This used to remove
    /// whatever was standing in the cell, of any kind, and the cell is
    /// matched with a block of slack in either direction -- so putting
    /// a torch down beside a deer, or a landing block coming to rest
    /// where a stack had been dropped, deleted the animal or the stack
    /// until the next snapshot put it back. A dropped item that blinks
    /// every time somebody builds near it is the same complaint this
    /// module's `STALE_AFTER` was widened for, arriving by a different
    /// road. A falling block is the only thing a new block can *be*.
    pub fn on_block_placed(&mut self, gx: i32, gy: i32, gz: i32, block: BlockId) {
        if block == BLOCK_AIR {
            return;
        }
        let now = self.now.unwrap_or_else(Instant::now);
        self.entities.retain(|_, entity| {
            if !matches!(entity.kind, EntityKind::FallingBlock { .. }) {
                return true;
            }
            let at = entity.drawn(now);
            !(at.x.floor() as i32 == gx
                && at.z.floor() as i32 == gz
                // A little vertical slack: the entity is drawn one
                // snapshot behind, so at the moment it lands it can
                // still be up to a cell above its resting place.
                && (at.y.floor() as i32 - gy).abs() <= 1)
        });
    }

    pub fn tick(&mut self, dt: f32) {
        self.tick_at(Instant::now(), dt);
    }

    /// `tick`, at a moment the caller names: a test drives frames on its own
    /// clock against snapshots that land on another (`apply_snapshot_at`).
    pub(crate) fn tick_at(&mut self, now: Instant, dt: f32) {
        self.now = Some(now);
        if let Some(last) = self.last_snapshot {
            if now.duration_since(last) >= STALE_AFTER {
                self.entities.clear();
            }
        }
        // **Heads go down and come up in their own time.** The only piece of
        // per-entity state this client keeps across a frame, and the reason
        // `dt` is read here at all: see `Entity::head`.
        let dt = dt.max(0.0);
        let step = crate::logic::animal_model::HEAD_RATE * dt;
        // **...and the bank comes over with the body.** The measured turn
        // rate is a step function -- one value for a whole snapshot -- so a
        // lean taken straight off it snapped on and off in single frames.
        // See `Entity::banked` and `BANK_RATE`.
        let over = BANK_RATE * dt;
        // How far the ridden horse went this frame, by its prediction.
        let ridden_step = match (self.ridden, self.ridden_gait) {
            (Some((id, feet, _)), Some((was_id, was, _))) if id == was_id && dt > 0.0 => {
                let moved = (feet.x - was.x).hypot(feet.z - was.z) as f32;
                // A snap onto the server's horse is not a stride.
                let moved = if moved > crate::logic::horseback::SNAP_BEYOND { 0.0 } else { moved };
                Some((id, moved, moved / dt))
            }
            _ => None,
        };
        self.ridden_gait = self.ridden.map(|(id, feet, _)| (id, feet, ridden_step.map_or(0.0, |(_, _, speed)| speed)));
        for (id, entity) in self.entities.iter_mut() {
            let wanted = entity.head_wanted();
            entity.head += (wanted - entity.head).clamp(-step, step);
            let turning = entity.turning();
            entity.banked += (turning - entity.banked).clamp(-over, over);
            entity.age += dt;
            if let EntityKind::Animal { hurt, .. } = entity.kind {
                let target = entity.drawn_yaw(now);
                let turn = (target - entity.facing + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
                entity.facing = (entity.facing + turn.clamp(-WHIRL * dt, WHIRL * dt)).rem_euclid(std::f32::consts::TAU);
                let ease = if hurt > entity.struck_lead { HURT_RISE } else { HURT_FALL };
                entity.struck_lead += (hurt - entity.struck_lead) * (1.0 - (-dt / ease).exp());
                entity.struck += (entity.struck_lead - entity.struck) * (1.0 - (-dt / HURT_FOLLOW).exp());
                if hurt <= 0.0 && entity.struck_lead < 1e-3 && entity.struck < 1e-3 {
                    (entity.struck_lead, entity.struck) = (0.0, 0.0);
                }
            }
            // **The wingbeat, turned by the flight rather than by the
            // ground covered.** See `Entity::beat`: the rate answers to how
            // hard the bird is climbing, which is a rate that changes, and
            // only an integrated phase may change rate without jumping.
            // Wrapped into whole beats so it stays a small number for the
            // life of the entity -- the same precision argument the
            // server's `turn_towards` makes about an accumulated yaw.
            let flier = match &entity.kind {
                EntityKind::Animal { species, .. } if species.flies() => Some(*species),
                _ => None,
            };
            if let Some(species) = flier {
                let rate = crate::logic::animal_model::beat_rate(
                    species,
                    entity.gait(now).1,
                    entity.rising(),
                );
                entity.beat =
                    (entity.beat + rate * dt).rem_euclid(crate::logic::animal_model::BEAT_WRAP);
            }
            if matches!(entity.kind, EntityKind::Animal { attitude: primitive_shared::protocol::Attitude::Dying, .. }) {
                entity.dying += dt;
            }
            // **The wings, out and in at the body's own pace**: see
            // `flying_now` for when, and `WINGS_OPEN` for how fast.
            let (target, rate) = if entity.flying_now(now) { (1.0, dt / WINGS_OPEN) } else { (0.0, dt / WINGS_FOLD) };
            entity.spread += (target - entity.spread).clamp(-rate, rate);
            // ...and the species' own pose, at its own pace: a turtle going
            // into its shell, a cobra rearing. See `POSE_RATE`.
            let target = if posing(&entity.kind) { 1.0 } else { 0.0 };
            let rate = dt * POSE_RATE;
            entity.pose += (target - entity.pose).clamp(-rate, rate);
            // **The gait, the lying, the glance and the water, eased** --
            // every one of them arrives on a snapshot as a step, and a body
            // does not change gait, lie down or turn its head in a frame.
            if let EntityKind::Animal { species, attitude, glance, .. } = entity.kind {
                use primitive_shared::protocol::Attitude;
                let (walked, speed) = entity.gait(now);
                let moved = (walked - entity.walked_before).max(0.0);
                entity.walked_before = walked;
                // The horse under the eye by its prediction (`ridden_gait`).
                let (moved, speed) = match ridden_step {
                    Some((ridden, moved, speed)) if ridden == *id => (moved, speed),
                    _ => (moved, speed),
                };
                entity.strode = (entity.strode + moved * crate::logic::animal_model::stride_advance(species, entity.gait))
                    .rem_euclid(STRIDE_WRAP);
                let gait = crate::logic::animal_model::gait_of(species, speed);
                entity.gait += (gait - entity.gait).clamp(-GAIT_RATE * dt, GAIT_RATE * dt);
                let lying = if attitude == Attitude::Resting { 1.0 } else { 0.0 };
                entity.lie += (lying - entity.lie).clamp(-LIE_RATE * dt, LIE_RATE * dt);
                let turned = f32::from(glance) / 100.0;
                entity.glance += (turned - entity.glance).clamp(-GLANCE_RATE * dt, GLANCE_RATE * dt);
                // A duck dabbling is on the water as much as one paddling.
                let wet = attitude == Attitude::Swimming || (species == primitive_shared::animals::Species::Duck && attitude == Attitude::Feeding);
                let wet = if wet { 1.0 } else { 0.0 };
                entity.swim += (wet - entity.swim).clamp(-SWIM_RATE * dt, SWIM_RATE * dt);
                let reach = crate::logic::animal_model::reach_of(speed);
                entity.reach += (reach - entity.reach).clamp(-REACH_RATE * dt, REACH_RATE * dt);
                // The lean follows the eased turn with a lag of its own: see
                // `LEAN_EASE` for why easing the turn alone was not enough.
                let lean = crate::logic::animal_model::ground_lean(species, speed, entity.banked);
                entity.leaning += (lean - entity.leaning) * (1.0 - (-dt / LEAN_EASE).exp());
                // Settled: standing, at its ease -- not grazing, not alert.
                let still = speed < crate::logic::animal_model::STANDING && attitude == Attitude::Easy;
                let still = if still { 1.0 } else { 0.0 };
                entity.settled += (still - entity.settled).clamp(-SETTLE_RATE * dt, SETTLE_RATE * dt);
            }
        }
    }

    /// Builds one mesh for every entity, in the terrain vertex format.
    /// Convenience wrapper that allocates. The frame loop uses
    /// `build_mesh_into` with buffers it keeps; this is for tests, which
    /// care about the geometry and not about the allocation.
    #[cfg(test)]
    pub fn build_mesh(&self, layers: &FaceLayers, light: &LightMap) -> (Vec<Vertex>, Vec<u32>) {
        let mut vertices = Vec::new();
        let mut indices = Vec::new();
        self.build_mesh_into(layers, light, &mut vertices, &mut indices);
        (vertices, indices)
    }

    /// The same mesh, appended to buffers the caller keeps.
    ///
    /// The frame loop rebuilds this every frame because the entities
    /// move every frame; reusing the storage means it does not also
    /// allocate every frame.
    #[cfg(test)]
    pub fn build_mesh_into(
        &self,
        layers: &FaceLayers,
        light: &LightMap,
        vertices: &mut Vec<Vertex>,
        indices: &mut Vec<u32>,
    ) {
        self.build_meshes_into(
            Vec3::ZERO,
            layers,
            light,
            None,
            vertices,
            indices,
            &mut Vec::new(),
            &mut Vec::new(),
        )
    }

    /// Everything the entity list draws, split by what shape it is.
    ///
    /// Two output pairs because there are two vertex formats. A falling
    /// block, and a dropped block, are cubes and go in the terrain's; a
    /// dropped *item* is a sprite with a thickness and goes in the item
    /// pipeline's. Which is which is asked of `models`: a block that has
    /// no model of its own is a cube, and that is the whole rule.
    #[allow(clippy::too_many_arguments)]
    /// `origin` is the point the frame is drawn around -- see
    /// `engine::renderer::FrameParams::render_origin`. Every position
    /// that reaches a vertex is measured from it; the *world* position
    /// is still what the light is sampled at, because the light map is
    /// indexed by where things actually are.
    #[allow(clippy::too_many_arguments)]
    pub fn build_meshes_into(
        &self,
        origin: Vec3,
        layers: &FaceLayers,
        light: &LightMap,
        models: Option<&crate::engine::texture::TextureManager>,
        vertices: &mut Vec<Vertex>,
        indices: &mut Vec<u32>,
        item_vertices: &mut Vec<ItemVertex>,
        item_indices: &mut Vec<u32>,
    ) {
        self.build_meshes_as(origin, layers, light, models, true, vertices, indices, item_vertices, item_indices);
    }

    /// `build_meshes_into`, told whether a dropped block with a model of its
    /// own is drawn as that model.
    ///
    /// **`false` is how such a block was drawn before it was**, kept
    /// reachable so one binary can photograph both (`model_light_repro`):
    /// the arms it falls through to are the ones every other dropped thing
    /// still takes, so what it draws is the old picture and not a copy of
    /// it that could drift.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn build_meshes_as(
        &self,
        origin: Vec3,
        layers: &FaceLayers,
        light: &LightMap,
        models: Option<&crate::engine::texture::TextureManager>,
        carried_models: bool,
        vertices: &mut Vec<Vertex>,
        indices: &mut Vec<u32>,
        item_vertices: &mut Vec<ItemVertex>,
        item_indices: &mut Vec<u32>,
    ) {
        let now = self.now.unwrap_or_else(Instant::now);
        // The trees in the air, first: they are the frame's to draw until the
        // mesh has their logs (`tree_fall`).
        self.falls.build_into(now, origin, layers, light, vertices, indices);
        // One model's worth of scratch for the whole list, so a floor of
        // dropped barrels does not allocate per barrel per frame.
        let mut model: (Vec<Vertex>, Vec<u32>) = (Vec::new(), Vec::new());

        // Every arrow, from the one list a test can count (`arrows_seen`) --
        // and every thrown thing, turning over as it goes.
        for seen in self.arrows_seen() {
            // **A spear is laid along its way, point first**, in the air and
            // standing where it went in alike (`append_spear`).
            if primitive_shared::types::is_weapon(seen.block) {
                if let Some(spear) = models.and_then(|m| m.item_model(seen.block)) {
                    append_spear(spear, &seen, origin, layers, light, item_vertices, item_indices);
                    continue;
                }
            }
            // **A blade that has stuck is in the wood point first**, not
            // turning over on the grass: laid along its flight like an
            // arrow, by its own drawn corner.
            if seen.stuck && primitive_shared::throwing::is_stuck_blade(seen.block) {
                if let Some(blade) = models.and_then(|m| m.item_model(seen.block)) {
                    append_stuck_blade(blade, &seen, origin, layers, light, item_vertices, item_indices);
                    continue;
                }
            }
            // **A tumbleweed flies as the ball it rolls as**, turning over
            // along its way: «если кинуть с замахом перекати-поле, оно станет
            // 2D-текстурой на время полёта» -- it took the arm below, which
            // cuts a flat picture from its icon for a thrown stone or stick.
            if seen.is_thrown() && primitive_shared::types::block_kind(seen.block) == primitive_shared::types::BLOCK_TUMBLEWEED {
                let along = Vec3::new(seen.velocity.x, 0.0, seen.velocity.z).try_normalize().unwrap_or(Vec3::X);
                let across = Vec3::Y.cross(along);
                crate::logic::tumbleweed_model::append(
                    (seen.at - origin.as_dvec3()).as_vec3(),
                    glam::Quat::from_axis_angle(across, -seen.turned),
                    layers.layer_for_face(seen.block, 0),
                    sampled_light(seen.at, light),
                    vertices,
                    indices,
                );
                continue;
            }
            if seen.is_thrown() {
                match models.and_then(|m| m.item_model(seen.block)) {
                    Some(model) => append_thrown(model, &seen, origin, layers, light, item_vertices, item_indices),
                    // A thing with no picture of its own to cut a silhouette
                    // from is drawn as the small cube a drop of it is.
                    None => append_cube(vertices, indices, seen.at, origin, seen.block, ITEM_SCALE, layers, light),
                }
                continue;
            }
            if let Some(arrow) = models.and_then(|m| m.item_model(seen.block)) {
                append_arrow(arrow, seen.at, seen.velocity, origin, layers, light, seen.block, item_vertices, item_indices);
            }
        }

        for (id, entity) in self.entities.iter() {
            match entity.kind {
                EntityKind::FallingBlock { block } => {
                    append_cube(
                        vertices,
                        indices,
                        entity.drawn(now),
                        origin,
                        block,
                        1.0,
                        layers,
                        light,
                    );
                }
                // **A tumbleweed rolls as a ball**, turned by how far it has
                // gone (`tumbleweed_model`), at the size the server rolls it:
                // not the spinning sprite of a drop, which read as a coin.
                EntityKind::Item { block, .. }
                    if primitive_shared::types::block_kind(block) == primitive_shared::types::BLOCK_TUMBLEWEED =>
                {
                    let middle = entity.drawn(now);
                    crate::logic::tumbleweed_model::append(
                        (middle - origin.as_dvec3()).as_vec3(),
                        crate::logic::tumbleweed_model::turned(middle, *id),
                        layers.layer_for_face(block, 0),
                        sampled_light(middle, light),
                        vertices,
                        indices,
                    );
                }
                // **A block with a model of its own lies as that model**: a
                // barrel on the grass is staves round a floor, a bed is a bed.
                // It was a sprite cut from the barrel's icon or, with no icon,
                // a cube of planks -- see `mesh::carried_model` for the report.
                // In the terrain's vertex format, so it goes down the pipeline
                // the animals do: the ground's light at every step, the
                // shadows when they are on, and a shadow of its own.
                EntityKind::Item { block, .. } if carried_models && crate::engine::mesh::has_carried_model(block) => {
                    let transform = self.carried_placed(*id, entity, block, now, layers, &mut model, origin.as_dvec3());
                    crate::engine::mesh::place_carried(
                        &model.0,
                        &model.1,
                        transform,
                        sampled_light(entity.drawn(now), light),
                        vertices,
                        indices,
                    );
                }
                EntityKind::Item { block, .. }
                    if models.and_then(|m| m.item_model(block)).is_some() =>
                {
                    // Not a cube. Same bob and spin as one -- see below
                    // for why they are there at all -- but the shape
                    // comes out of the texture.
                    let textures = models.expect("guarded by the match");
                    let model = textures.item_model(block).expect("guarded by the match");
                    let pose = self.item_pose(*id, entity, block, model, now);
                    let (sky, block_light) = sampled_light(pose.centre, light);
                    let at = (pose.centre - origin.as_dvec3()).as_vec3();
                    model.append_tipped(
                        item_vertices,
                        item_indices,
                        [at.x, at.y, at.z],
                        pose.scale,
                        pose.yaw,
                        pose.tip,
                        // The *carried* picture where a block has one,
                        // and the face only as a fallback -- because
                        // that is the picture the silhouette was cut
                        // from. Taking the face regardless put a paving
                        // slab of ash on a model shaped like a handful
                        // of it: the outline said one thing and the
                        // texture on it said another.
                        layers
                            .layer_for_item(block)
                            .unwrap_or_else(|| layers.layer_for_face(block, 0)),
                        sky,
                        block_light,
                    );
                }
                EntityKind::Animal { species, .. } => {
                    // Everything about the shape lives in a table -- see
                    // `logic::animal_model`, which is the one file to
                    // edit to change what an animal looks like. This arm
                    // works out where it is, how far it has walked and
                    // how fast it is going, and hands those over.
                    //
                    // **The horse under this client is drawn where its
                    // prediction is** (see `ridden`), placed by its feet the
                    // way the server places an animal by its middle. Its legs
                    // and head still run on the snapshots: they are how it
                    // moves, not where it is.
                    let Some((centre, yaw, motion)) = self.animal_placed(*id, entity, now) else { continue };
                    let (sky, block_light) = sampled_light(centre, light);
                    crate::logic::animal_model::build(
                        species,
                        (centre - origin.as_dvec3()).as_vec3(),
                        yaw,
                        motion,
                        layers,
                        (sky, block_light),
                        vertices,
                        indices,
                    );
                }
                EntityKind::Raft { stroke, sail, hurt, .. } => {
                    // `sail` comes off the snapshot and the angle off the
                    // pose, because the pose is where this client's own hand
                    // on the sheets is already applied (`raft_pose`) -- the
                    // yard has to be drawn where the player is dragging it,
                    // not a round trip behind.
                    let Some(body) = self.raft_pose(*id, entity, now) else {
                        continue;
                    };
                    // The rower's own oars move with their own keys; anyone
                    // else's with what the server says they are doing.
                    let stroke = self
                        .steering
                        .filter(|steering| steering.id == *id)
                        .map_or(stroke, |steering| steering.oars.stroke);
                    /// Strokes a second at a full pull, in radians of the
                    /// oars' cycle: a stroke every second and a half.
                    const OAR_RATE: f32 = 4.2;
                    let phase = (stroke.abs() > 0.05).then(|| self.age(now) * OAR_RATE * stroke.signum());
                    let lit = sampled_light(DVec3::new(body.x, f64::from(body.deck_top() + 0.5), body.z), light);
                    crate::logic::raft_model::build(
                        &body,
                        &crate::logic::raft_model::Rigging {
                            sail,
                            angle: body.sail_angle,
                            wind: self.wind.unwrap_or(Wind::CALM),
                            stroke: phase,
                            hurt: (hurt > 0.0).then_some(hurt),
                        },
                        origin,
                        layers,
                        lit,
                        vertices,
                        indices,
                    );
                }
                // An arrow: drawn above, from `arrows_seen`.
                EntityKind::Arrow { .. } => {}
                EntityKind::Item { block, .. } => {
                    // The server's position is the item's *centre*, so
                    // the cube is built back from it. Plus a slow bob
                    // and spin: without them a dropped block is
                    // indistinguishable from a very small block someone
                    // left lying around, which is exactly how it read.
                    // Offset per entity, so a pile does not bob and
                    // turn as one object.
                    let phase = *id as f32 * 0.7 + self.age(now);
                    // A cube has no pose to tip into -- it is the same
                    // shape whichever way up it is -- so it only stops
                    // turning and stops hovering, and it does both over
                    // the same quarter second the sprites take.
                    let bob = item_bob(phase) * (1.0 - tipped_over(entity, now));
                    let centre = entity.drawn(now) + DVec3::new(0.0, f64::from(bob), 0.0);
                    append_spinning_cube(
                        vertices,
                        indices,
                        centre,
                        origin,
                        block,
                        ITEM_SCALE,
                        self.item_yaw(*id, entity, now),
                        layers,
                        light,
                    );
                }
            }
        }
    }
}

/// How a dropped thing with a model is drawn: see `Entities::item_pose`.
#[derive(Debug, Clone, Copy)]
struct ItemPose {
    /// The middle of the model's frame, in the world.
    centre: DVec3,
    scale: f32,
    yaw: f32,
    /// 0 upright, 1 on its back (`ItemModel::append_tipped`).
    tip: f32,
}

impl ItemPose {
    /// What `ItemModel::append_tipped` does to a point of the model's own
    /// frame, measured from `from` rather than from the render origin.
    fn transform(&self, from: DVec3) -> glam::Mat4 {
        glam::Mat4::from_translation((self.centre - from).as_vec3())
            * glam::Mat4::from_rotation_y(-self.yaw)
            * glam::Mat4::from_rotation_x(-std::f32::consts::FRAC_PI_2 * self.tip.clamp(0.0, 1.0))
            * glam::Mat4::from_scale(Vec3::splat(self.scale))
    }
}

/// How far past its drawn edge a dropped picture still takes a click, in
/// the units of its own frame: a texel of a sixteen-texel picture. A spear's
/// haft is one texel across, and a ray that has to land inside a line that
/// thin is a haft nobody picks up.
const PICK_SLACK: f32 = 1.0 / 16.0;

/// Where a look ray meets the drawn model of a drop, if it does: the ray
/// taken into the model's own frame and asked of every face it is drawn
/// with, each grown by `PICK_SLACK`. The parameter along the ray is the
/// same in both frames, since the map between them is linear, so the
/// distance comes back in blocks.
fn ray_hits_model(model: &crate::engine::item_model::ItemModel, pose: &ItemPose, eye: DVec3, dir: Vec3, range: f32) -> Option<f32> {
    let into = pose.transform(eye).inverse();
    let (from, along) = (into.transform_point3(Vec3::ZERO), into.transform_vector3(dir));
    model
        .quads
        .iter()
        .filter_map(|quad| {
            let (low, high) = quad.corners.iter().fold((Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)), |(low, high), corner| {
                let corner = Vec3::from_array(*corner);
                (low.min(corner), high.max(corner))
            });
            ray_hits_box(from, along, (low + high) * 0.5, (high - low) * 0.5 + Vec3::splat(PICK_SLACK), range)
        })
        .min_by(|a, b| a.total_cmp(b))
}

/// The picture table a carried model is asked for its shape with when only
/// the shape is wanted: the empty one, whose layers no vertex position reads
/// (`mining::model_layers` does the same for the outline).
fn carried_shape_layers() -> &'static FaceLayers {
    static LAYERS: std::sync::OnceLock<FaceLayers> = std::sync::OnceLock::new();
    LAYERS.get_or_init(FaceLayers::empty_for_test)
}

/// Side of a dropped item, as a fraction of a block. Must match
/// `primitive_server::items::ITEM_SIZE`, which is what collides.
const ITEM_SCALE: f32 = 0.3;
/// How big the longest side of a dropped *sprite* is drawn.
///
/// Sprites read smaller than a cube of the same measurement -- a plate
/// has no bulk -- so they get half again, which is the same trade
/// `logic::hand` makes in the other direction for a held block.
const ITEM_DRAWN: f32 = ITEM_SCALE * 1.5;
/// How long the longest side of a dropped *model* is drawn -- a barrel, a
/// jug, a bed (see `mesh::carried_model`).
///
/// The sprites' size, for the reason a sprite is sized by its silhouette: a
/// row of things emptied from a pack should be one size, whatever each of
/// them is drawn as.
const MODEL_DRAWN: f32 = ITEM_DRAWN;
/// How far a dropped item rises above where it is resting, in blocks.
const ITEM_BOB: f32 = 0.06;

/// How far above its resting height an item is drawn, at `phase`.
///
/// **Always at or above, never below**, and that is the fix rather than
/// a preference. The server rests an item exactly on the surface that
/// stopped it -- its centre half a side up, so the bottom face touches
/// the ground -- and the bob used to be `sin(phase) * BOB`, which is
/// *negative* for half of every cycle. A dropped block therefore spent
/// half its life a fifth of its own height inside the ground it was
/// lying on, which on a dark floor or against a matching texture is a
/// block you cannot see.
///
/// A raised sine costs the same arithmetic and hovers instead.
fn item_bob(phase: f32) -> f32 {
    (phase.sin() * 0.5 + 0.5) * ITEM_BOB
}
/// Radians of spin per second, while it is still moving.
const ITEM_SPIN: f32 = 1.1;

/// How still is still: a millimetre squared. Well under the smallest
/// step a falling item takes in a tick, well over float noise in a
/// position that was copied rather than computed.
const STILL_ENOUGH: f32 = 1e-6;


/// How far a drop has come to rest, 0 (moving) to 1 (still): what stills
/// its hover. It also tipped a plate over once, upright to flat; a plate
/// lies flat from the start now (`Entities::item_pose`), and what is said
/// below is about the hover, which still goes this way.
///
/// **A quarter of a second of falling over, not a switch.** The first
/// version chose the pose from the stop alone, and the pose changed
/// between one frame and the next: a spinning plate became a plate lying
/// flat with nothing in between, which reads as a glitch rather than as
/// an object coming to rest. It is the same complaint as a bob that
/// jumps -- an instantaneous change to something the eye is already
/// tracking is the one thing it always notices.
///
/// **And back up the same way, from wherever it had got to.** Only the
/// lying down was eased: the first snapshot that moved a flat item again
/// stood it upright in one frame, and one that stopped it half way over
/// started the fall from upright. Anything nudged on and off -- a stack
/// on the water, a drop a block landed beside -- flicked between the two
/// poses, which is the same complaint again.
fn tipped_over(entity: &Entity, now: Instant) -> f32 {
    const TIP_SECONDS: f32 = 0.25;
    let t = (now.saturating_duration_since(entity.tip_since).as_secs_f32() / TIP_SECONDS)
        .clamp(0.0, 1.0);
    let to = if entity.lying { 1.0 } else { 0.0 };
    entity.tip_from + (to - entity.tip_from) * t
}


/// The turn a thing set down lies at, from the facing its cell was written
/// with (`types::BLOCK_SET_DOWN`), in `ItemModel::append_tipped`'s yaw.
///
/// **The top of the picture points the way the player was looking**, less
/// an eighth of a turn. The server writes the facing `Facing::toward_viewer`
/// gives, whose front is toward the player; lying flat, a picture's top goes
/// to -z before the yaw (`append_tipped`), so a quarter turn plus a half
/// brings it round to the look. The eighth is how the pictures are drawn: a
/// knife, an axe, a bone or a stick runs corner to corner of its tile, handle
/// low on the left, and laid with the tile square to the look it lay at an
/// angle to it. With the eighth it lies along the look, point away, the way
/// a hand puts a knife down in front of itself.
pub(crate) fn set_down_yaw(block: BlockId) -> f32 {
    use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, PI};
    primitive_shared::types::block_facing(block).quarters() as f32 * FRAC_PI_2 + PI - FRAC_PI_4
}

/// Every thing set down by hand, drawn lying where it was put: the item
/// model a dropped stack of it settles as, on the floor of its cell and
/// turned the way it was laid (`set_down_yaw`).
///
/// **Here, beside the dropped stacks, and not in the terrain mesh.** An item
/// model is its own vertex format and its own pass (`ItemVertex`), and a
/// thing that is drawn like a dropped knife in one place and like a block in
/// another is two knives. What is not a stack of anything -- the cell -- is
/// drawn by the mesher as nothing.
///
/// `things` is `ChunkManager::set_down_laid`: cell, the cell's id, the item,
/// and where in the cell it lies (`geometry::set_down_rest`) -- on a lip or a
/// slab it lies on that top, not on the floor of its own cell over it.
#[allow(clippy::too_many_arguments)]
pub fn build_set_down_into(
    things: impl Iterator<Item = ((i32, i32, i32), BlockId, BlockId, [f32; 3])>,
    origin: Vec3,
    layers: &FaceLayers,
    light: &LightMap,
    models: Option<&crate::engine::texture::TextureManager>,
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
    item_vertices: &mut Vec<ItemVertex>,
    item_indices: &mut Vec<u32>,
) {
    for (cell, block, item, rest) in things {
        let yaw = set_down_yaw(block);
        // Lit by its own cell, which is air, and not by where it lies: half
        // a cell down on a slab is inside the slab's cell, whose light is the
        // dark of a solid block.
        let own = DVec3::new(f64::from(cell.0) + 0.5, f64::from(cell.1), f64::from(cell.2) + 0.5);
        let floor = own + DVec3::new(f64::from(rest[0]), f64::from(rest[1]), f64::from(rest[2]));
        match models.and_then(|models| models.item_model(item)) {
            Some(model) => {
                // Lit by the cell it lies in, as a dropped one is; drawn a
                // hair over the floor, the settled stack's own height.
                let (sky, block_light) = sampled_light(own, light);
                // **Wet clay lying out is drawn darker** (`clay::shade`), and
                // by the light it is given rather than by a tint: an item
                // vertex has a layer and a light word and no colour, and a
                // colour channel for one shade on one kind of thing is a
                // vertex format change for every item drawn. A pot drying in
                // the sun reads as wet, then leather-hard, then pale. Light
                // levels off rather than a share of them, because the light
                // curve is steep: two levels is the shade the icon wears,
                // and six tenths of the level was a pot in a cave.
                let off = ((1.0 - primitive_shared::clay::shade(item)[0]) * 5.0).round() as u8;
                let (sky, block_light) = (sky.saturating_sub(off), block_light.saturating_sub(off));
                // On the floor by its back, not by its plane: see
                // `lying_lift`.
                // A pot stands on its foot instead (`ItemModel::stands`).
                let scale = dropped_scale(model) * dropped_boost(item);
                let (lift, tip) = if model.stands { (-model.foot() * scale, 0.0) } else { (model.back() * scale, 1.0) };
                let at = (floor - origin.as_dvec3()).as_vec3() + Vec3::Y * lift;
                model.append_tipped(
                    item_vertices,
                    item_indices,
                    [at.x, at.y, at.z],
                    scale,
                    yaw,
                    tip,
                    layers.layer_for_item(item).unwrap_or_else(|| layers.layer_for_face(item, 0)),
                    sky,
                    block_light,
                );
            }
            // Nothing to cut a silhouette from: the cube a dropped one is.
            None => append_spinning_cube(
                vertices,
                indices,
                floor + DVec3::new(0.0, f64::from(ITEM_SCALE * 0.5), 0.0),
                origin,
                item,
                ITEM_SCALE,
                yaw,
                layers,
                light,
            ),
        }
    }
}

/// How much a dropped sprite is scaled by.
///
/// **Measured across the silhouette, not across the frame.** A model's
/// coordinates run -0.5..0.5 over the whole PNG, so one scale applied to
/// every model hands the artist's margins the job of deciding how big
/// the object is: a handful of fibre fills its tile and came out 0.45 of
/// a block, a flint pick head is drawn eight texels by five and came out
/// a speck of 0.14 -- three times smaller, for no reason a player could
/// see or a designer chose. `ItemModel::silhouette` exists for exactly
/// this question and `logic::hand::held_scale` was the only thing asking
/// it; the same lump of ore was being sized properly in the hand and by
/// its margins on the ground.
///
/// The target is the size the *largest* dropped items were already drawn
/// at rather than a new number, so this evens the row up instead of
/// growing it.
///
/// A one-texel sliver would divide by a sixteenth and come out sixteen
/// times life size; the floor is one texel of a 16x16 sprite, which is
/// the smallest silhouette that can exist.
fn dropped_scale(model: &crate::engine::item_model::ItemModel) -> f32 {
    let [width, height] = model.silhouette();
    ITEM_DRAWN / width.max(height).max(1.0 / 16.0)
}

/// How much bigger than the common size a few things are drawn on the
/// ground. Every silhouette is fitted to `ITEM_DRAWN`, which is right for a
/// knife and a loaf and made a bow -- a thing as long as an arm -- the size
/// of a knife at the player's feet («размер лука увеличь немного в виде
/// предмета»). The box the server moves is unchanged; this is the picture.
fn dropped_boost(item: primitive_shared::types::BlockId) -> f32 {
    match item {
        primitive_shared::arms::BLOCK_BOW | primitive_shared::arms::BLOCK_COMPOSITE_BOW => 1.35,
        // Long and thin like the bow: a twig on the ground otherwise
        // reads as a chip of flint until the player picks it up.
        primitive_shared::types::BLOCK_STICK => 1.5,
        _ => 1.0,
    }
}

/// How far the middle of a dropped sprite's *frame* sits above the
/// middle of the box the server moves.
///
/// The one line that makes an item stand on the ground rather than in
/// it -- see the arm that calls it for what the two failures looked
/// like. Its own function so the property can be tested without a GPU:
/// what has to hold is that the model's lowest drawn texel lands on the
/// bottom face of the collision box, for every picture.
fn dropped_lift(model: &crate::engine::item_model::ItemModel, scale: f32) -> f32 {
    -ITEM_SCALE * 0.5 - model.foot() * scale
}

/// ...and lying flat: the box's floor plus what the thing has behind its
/// picture's plane.
///
/// **By its back, because a model is centred on its picture's plane**
/// (`item_parts`). Laid on its back the plane is level, and a plate a
/// thirty-second of a frame either side of it was "on the floor" at the
/// plane to within a hair -- which is what this used to say. A loaf of boxes
/// five texels deep laid at its plane is half a loaf under the grass.
fn lying_lift(model: &crate::engine::item_model::ItemModel, scale: f32) -> f32 {
    -ITEM_SCALE * 0.5 + model.back() * scale
}

/// Where a ray enters an axis-aligned box, if it does at all.
///
/// The slab method, which is four lines and no trigonometry: for each
/// axis, the interval of `t` in which the ray is inside that pair of
/// planes; the box is hit where all three intervals overlap. Written
/// here rather than reached for because the one other thing in the
/// client that does this -- `geometry::ray_hits_player` -- tests a
/// *player's* box, which is a fixed size and rooted at the feet, and
/// generalising it would mean changing a function the anti-cheat also
/// reads.
fn ray_hits_box(eye: Vec3, dir: Vec3, centre: Vec3, half: Vec3, range: f32) -> Option<f32> {
    let (mut near, mut far) = (0.0f32, range);
    for axis in 0..3 {
        let (origin, direction) = (eye[axis], dir[axis]);
        let (low, high) = (centre[axis] - half[axis], centre[axis] + half[axis]);
        if direction.abs() < 1e-6 {
            // Parallel to this pair of planes: either always between
            // them or never.
            if origin < low || origin > high {
                return None;
            }
            continue;
        }
        let (mut t0, mut t1) = ((low - origin) / direction, (high - origin) / direction);
        if t0 > t1 {
            std::mem::swap(&mut t0, &mut t1);
        }
        near = near.max(t0);
        far = far.min(t1);
        if near > far {
            return None;
        }
    }
    Some(near)
}

/// Which world direction a face of a spinning cube points, snapped to
/// the nearest axis.
///
/// The light word holds one of six directions and the spin is
/// continuous, so the nearest is the most that can be said -- exact at
/// the quarter turns, a little off between them, which is all a lambert
/// term needs. The top and the bottom never move: the spin is about Y.
fn spun_face(face_index: usize, sin: f32, cos: f32) -> u8 {
    if face_index <= 1 {
        return face_index as u8;
    }
    // The mesher's face order: 2 +X, 3 -X, 4 +Z, 5 -Z.
    let (nx, nz) = match face_index {
        2 => (1.0, 0.0),
        3 => (-1.0, 0.0),
        4 => (0.0, 1.0),
        _ => (0.0, -1.0),
    };
    let (wx, wz) = (nx * cos - nz * sin, nx * sin + nz * cos);
    if wx.abs() >= wz.abs() {
        if wx >= 0.0 { 2 } else { 3 }
    } else if wz >= 0.0 {
        4
    } else {
        5
    }
}

/// A cube centred on a point and turned about its vertical axis.
///
/// Separate from `append_cube` because falling blocks want neither: a
/// block in mid-fall is a block, aligned to the grid it came from and
/// going back into one.
///
/// Reachable from `logic::player_model`, which draws the block in
/// another player's hand: a block somebody is carrying and a block lying
/// on the floor are the same cube in the same light, and two builders
/// for that would be two answers about one picture.
#[allow(clippy::too_many_arguments)]
pub(crate) fn append_spinning_cube(
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
    centre: DVec3,
    origin: Vec3,
    block: primitive_shared::types::BlockId,
    scale: f32,
    yaw: f32,
    layers: &FaceLayers,
    light: &LightMap,
) {
    let (sin, cos) = yaw.sin_cos();
    // Lit by where it *is*; drawn from where the frame's origin is.
    let (sky, block_light) = sampled_light(centre, light);
    let centre = (centre - origin.as_dvec3()).as_vec3();

    for (face_index, face) in faces().iter().enumerate() {
        let layer = layers.layer_for_face(block, face_index);
        let base = vertices.len() as u32;
        for corner in face.corners.iter() {
            // Corner in the cube's own space, centred on the origin.
            let local = Vec3::new(
                (corner[0] - 0.5) * scale,
                (corner[1] - 0.5) * scale,
                (corner[2] - 0.5) * scale,
            );
            vertices.push(Vertex::new(
                [
                    centre.x + local.x * cos - local.z * sin,
                    centre.y + local.y,
                    centre.z + local.x * sin + local.z * cos,
                ],
                face_uv(face_index, *corner),
                layer,
                // The face index *after* the spin, not before. The
                // shader turns it into a normal, so writing the
                // model-space one welds the shading to the cube: a
                // dropped block turned on the spot with every side
                // holding its brightness, which reads as a lamp rather
                // than as an object catching the light.
                pack_light(sky, block_light, 3, spun_face(face_index, sin, cos)),
            ));
        }
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
}

/// How lit something floating in the world is.
///
/// The brightest of the cell it is in and the one above it, for two
/// reasons that both show. An entity only just out of the grid can be
/// sampled in the cell it vacated before the light there has been
/// recomputed, which reads as a black object for a frame or two. And a
/// chunk whose lighting has not been computed yet answers 0 everywhere,
/// so anything at the streaming frontier rendered as a silhouette.
/// Neither is a case where darkness is the honest answer: the thing is
/// in mid-air, and the air above it is lit.
///
/// Public because the first-person hand asks the same question about the
/// player's own head, and for the same reasons: it is a thing floating
/// in the world that must not turn black because the chunk under it has
/// not been lit yet.
pub fn sampled_light(at: DVec3, light: &LightMap) -> (u8, u8) {
    let (cx, cy, cz) = (at.x.floor() as i32, at.y.floor() as i32, at.z.floor() as i32);
    let sky = light.sky(cx, cy, cz).max(light.sky(cx, cy + 1, cz));
    let block_light = light.block(cx, cy, cz).max(light.block(cx, cy + 1, cz));
    let sky = if light.is_lit(primitive_shared::types::ChunkPos::from_world(at.x, at.z)) {
        sky
    } else {
        MAX_LIGHT
    };
    (sky, block_light)
}

#[allow(clippy::too_many_arguments)]
fn append_cube(
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
    at: DVec3,
    origin: Vec3,
    block: primitive_shared::types::BlockId,
    scale: f32,
    layers: &FaceLayers,
    light: &LightMap,
) {
    // Light is sampled once at the entity's centre rather than per face.
    // A falling block is in the air and in motion; per-face sampling
    // would make it flicker as it crosses cell boundaries.
    let sample = at + DVec3::splat(f64::from(scale * 0.5));
    // Same split as above: the light comes from the world, the geometry
    // from the frame's origin.
    let origin = (at - origin.as_dvec3()).as_vec3();
    let (cx, cy, cz) = (
        sample.x.floor() as i32,
        sample.y.floor() as i32,
        sample.z.floor() as i32,
    );

    // Take the brightest of the cell it is in and the one above it.
    //
    // Two reasons, both visible. A block only *just* out of the grid can
    // still be sampled in the cell it vacated before the light there has
    // been recomputed, which reads as a black cube for a frame or two.
    // And a chunk whose lighting has not been computed yet answers 0 for
    // every cell -- so sand falling at the streaming frontier rendered
    // as a silhouette. Neither is a case where darkness is the honest
    // answer: the block is in mid-air, and the air above it is lit.
    let sky = light.sky(cx, cy, cz).max(light.sky(cx, cy + 1, cz));
    let block_light = light.block(cx, cy, cz).max(light.block(cx, cy + 1, cz));
    let sky = if light.is_lit(primitive_shared::types::ChunkPos::from_world(sample.x, sample.z)) {
        sky
    } else {
        // Nothing is known about this column at all. Full sky is the
        // better guess than none: the frontier reads slightly bright
        // rather than as a hole.
        MAX_LIGHT
    };

    // A falling drift is as deep in the air as it was on the ground.
    // Drawing it as a full cube would show a block of sand collapsing
    // and an eighth of one landing.
    let height = primitive_shared::types::block_height(block);

    for (face_index, face) in faces().iter().enumerate() {
        let layer = layers.layer_for_face(block, face_index);
        let base = vertices.len() as u32;
        for corner in face.corners.iter() {
            vertices.push(Vertex::new(
                [
                    origin.x + corner[0],
                    origin.y + corner[1] * height,
                    origin.z + corner[2],
                ],
                face_uv(face_index, *corner),
                layer,
                // Full ambient occlusion (3 = unoccluded): an entity is
                // surrounded by air by definition.
                pack_light(sky, block_light, 3, face_index as u8),
            ));
        }
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
}

/// How long an arrow is drawn, point to fletching, in blocks.
pub(crate) const ARROW_LENGTH: f32 = 0.85;

/// Where an arrow pointing along `forward` with its point at `at` takes its
/// light: the middle of its shaft, not its point.
///
/// **The point of a stuck arrow is inside what it hit.** The server lodges
/// it `archery::BITES_IN` into the cell along its flight, and the light was
/// read there -- in a wall or a trunk a cell whose sky and block light are
/// both nought, and the cell above it (`sampled_light` takes the brighter of
/// the two) as often as not the same wall. So an arrow in the side of
/// anything was lit like the inside of a stone: black by a fire, black in a
/// tree's shade, black at noon, and the report was "стрелы в любой тени
/// чернеют очень сильно". An arrow in the ground escaped only because the
/// cell above the turf is air. The middle of the shaft is what a player
/// sees of it and is in the cell the arrow flew in through: half its length
/// back is far more than the bite, so it is out of the block whatever the
/// angle it struck at.
pub(crate) fn arrow_light_point(at: DVec3, forward: Vec3) -> DVec3 {
    at - (forward * (ARROW_LENGTH * 0.5)).as_dvec3()
}

/// An arrow's picture laid along `velocity` with its point at `at`.
///
/// The picture is drawn on the diagonal, fletching bottom left and point top
/// right, like every haft in the pack: a quarter-turn's half about the
/// picture's own normal lays it along +x, and a frame whose x is the flight
/// carries it there. The plate is stood on edge (its face to the side), so an
/// arrow seen from behind the archer is a line and one seen from the side is
/// the whole shaft -- which is what an arrow is.
#[allow(clippy::too_many_arguments)]
fn append_arrow(
    model: &crate::engine::item_model::ItemModel,
    at: DVec3,
    velocity: Vec3,
    origin: Vec3,
    layers: &FaceLayers,
    light: &primitive_shared::lighting::LightMap,
    block: BlockId,
    item_vertices: &mut Vec<ItemVertex>,
    item_indices: &mut Vec<u32>,
) {
    let forward = velocity.try_normalize().unwrap_or(Vec3::X);
    let side = forward.cross(Vec3::Y).try_normalize().unwrap_or(Vec3::Z);
    let up = side.cross(forward);
    let frame = glam::Mat4::from_cols(forward.extend(0.0), up.extend(0.0), side.extend(0.0), glam::Vec4::W);
    // The picture's diagonal is about 1.3 of its side; the point sits a
    // texel in from the top-right corner.
    let tip = 0.44 * std::f32::consts::SQRT_2;
    let scale = ARROW_LENGTH / (2.0 * tip);
    let (sky, block_light) = sampled_light(arrow_light_point(at, forward), light);
    let transform = glam::Mat4::from_translation((at - origin.as_dvec3()).as_vec3())
        * frame
        * glam::Mat4::from_scale(Vec3::splat(scale))
        * glam::Mat4::from_translation(Vec3::new(-tip, 0.0, 0.0))
        * glam::Mat4::from_rotation_z(-std::f32::consts::FRAC_PI_4);
    let layer = layers.layer_for_item(block).unwrap_or_else(|| layers.layer_for_face(block, 0));
    model.append_transformed(item_vertices, item_indices, transform, layer, sky, block_light);
}

/// How far a thrown `block` at `at`, going `velocity`, has turned over, in
/// radians: **by how far along its way it is**, at
/// `throwing::TURNS_PER_BLOCK`, the way a tumbleweed is turned by how far it
/// has rolled (`tumbleweed_model::turned`). Nought for an arrow.
///
/// **Read off the place, not off a clock**, so every client turns the same
/// stone the same way at the same spot -- the thrower's own shot and the
/// server's copy of it agree where the one gives way to the other -- and a
/// picture built from one snapshot (`scenario::shots`) turns it as the game
/// does. Measured across the ground along the way it is going: a thing
/// dropping straight down does not turn, and nothing thrown does that.
fn turned_over(block: BlockId, at: DVec3, velocity: Vec3) -> f32 {
    if primitive_shared::arms::is_arrow(block) || primitive_shared::throwing::throwable(block).is_none() {
        return 0.0;
    }
    let flat = glam::DVec2::new(f64::from(velocity.x), f64::from(velocity.z));
    let Some(heading) = flat.try_normalize() else { return 0.0 };
    // In `f64` and folded into one turn before it is narrowed: a stone a
    // million blocks out is a million radians along, and `f32` has no
    // fraction of a turn left at that size.
    let along = at.x * heading.x + at.z * heading.y;
    (along * f64::from(primitive_shared::throwing::TURNS_PER_BLOCK)).rem_euclid(std::f64::consts::TAU) as f32
}

/// How long a stuck knife or axe is drawn, point to the end of its haft: the
/// longest side of a drop, along the diagonal it is drawn on.
const STUCK_BLADE_LENGTH: f32 = ITEM_DRAWN * std::f32::consts::SQRT_2;

/// A knife or an axe stuck in a block: its picture laid along the way it
/// flew with its **drawn corner, the top right, at the point where it went
/// in**.
///
/// The arrow's pose (`append_arrow`) with the arrow's two constants taken
/// from the picture instead: every haft in the pack is drawn on the diagonal,
/// head top right, so the same quarter-turn's half lays it along the flight --
/// but a knife's blade does not reach the corner by a texel and an axe's head
/// by three, and a constant for the arrow would stand one of them off the
/// wood or sink it. `ItemModel::drawn_box` has the corner. Rejected: *the
/// thrown thing's own pose* (`append_thrown`), which turns it end over end;
/// a knife tumbling in a tree trunk is the one thing a stuck knife is not.
fn append_stuck_blade(
    model: &crate::engine::item_model::ItemModel,
    seen: &SeenArrow,
    origin: Vec3,
    layers: &FaceLayers,
    light: &primitive_shared::lighting::LightMap,
    item_vertices: &mut Vec<ItemVertex>,
    item_indices: &mut Vec<u32>,
) {
    let forward = seen.velocity.try_normalize().unwrap_or(Vec3::X);
    let side = forward.cross(Vec3::Y).try_normalize().unwrap_or(Vec3::Z);
    let up = side.cross(forward);
    let frame = glam::Mat4::from_cols(forward.extend(0.0), up.extend(0.0), side.extend(0.0), glam::Vec4::W);
    let (_, corner) = model.drawn_box();
    // Along the diagonal, the picture's corner is this far from its middle.
    let tip = (corner[0] + corner[1]) * std::f32::consts::FRAC_1_SQRT_2;
    let scale = dropped_scale(model) * dropped_boost(seen.block);
    // Lit where the haft stands out of the wood, not where the point is in it
    // (`arrow_light_point`'s reason, at a blade's length).
    let (sky, block_light) = sampled_light(seen.at - (forward * (STUCK_BLADE_LENGTH * 0.5)).as_dvec3(), light);
    let transform = glam::Mat4::from_translation((seen.at - origin.as_dvec3()).as_vec3())
        * frame
        * glam::Mat4::from_scale(Vec3::splat(scale))
        * glam::Mat4::from_translation(Vec3::new(-tip, 0.0, 0.0))
        * glam::Mat4::from_rotation_z(-std::f32::consts::FRAC_PI_4);
    let layer = layers.layer_for_item(seen.block).unwrap_or_else(|| layers.layer_for_face(seen.block, 0));
    model.append_transformed(item_vertices, item_indices, transform, layer, sky, block_light);
}

/// **A spear in the air or standing where it went in**: its model at its
/// whole length (`item_model::spear_scale`), laid along `seen.velocity` with
/// its point at `seen.at` -- the flight's point (`archery::Flight::at`), and
/// for a stuck one the point in the wood -- and the haft trailing back the way
/// it came.
///
/// **A spear does not turn over**: it is thrown along itself and flies point
/// first, the way an arrow does, and the drawn axis *is* the velocity
/// (`a_flying_spear_is_drawn_along_its_flight`). It was drawn as any thrown
/// thing (`append_thrown`), tumbling end over end at the size of a knife on
/// the ground -- and stuck, as a thing lying where it came back off the wood.
///
/// Rejected, **the stuck blade's pose** (`append_stuck_blade`): it puts the
/// picture's *box* corner at the point, which for a knife is where the blade
/// is, and for a spear whose head is narrower than the box is a texel and a
/// half of air in front of the point -- a spear standing off the trunk. The
/// spear is measured along its own line instead (`ItemModel::diagonal_tip`).
fn append_spear(
    model: &crate::engine::item_model::ItemModel,
    seen: &SeenArrow,
    origin: Vec3,
    layers: &FaceLayers,
    light: &primitive_shared::lighting::LightMap,
    item_vertices: &mut Vec<ItemVertex>,
    item_indices: &mut Vec<u32>,
) {
    let transform = spear_transform(model, seen.at - origin.as_dvec3(), seen.velocity);
    let forward = seen.velocity.try_normalize().unwrap_or(Vec3::X);
    // Lit at the middle of the haft, which is what is seen: the point is in
    // the wood (`arrow_light_point`'s reason).
    let middle = seen.at - (forward * (primitive_shared::throwing::SPEAR_LENGTH * 0.5)).as_dvec3();
    let (sky, block_light) = sampled_light(middle, light);
    let layer = layers.layer_for_item(seen.block).unwrap_or_else(|| layers.layer_for_face(seen.block, 0));
    model.append_transformed(item_vertices, item_indices, transform, layer, sky, block_light);
}

/// The transform of `append_spear`: the model's frame to the world less the
/// origin, its point at `tip` and its butt back along `velocity`. Its own
/// function so a test can ask where the drawing's two ends went.
fn spear_transform(model: &crate::engine::item_model::ItemModel, tip: DVec3, velocity: Vec3) -> glam::Mat4 {
    let forward = velocity.try_normalize().unwrap_or(Vec3::X);
    let side = forward.cross(Vec3::Y).try_normalize().unwrap_or(Vec3::Z);
    let up = side.cross(forward);
    let frame = glam::Mat4::from_cols(forward.extend(0.0), up.extend(0.0), side.extend(0.0), glam::Vec4::W);
    glam::Mat4::from_translation(tip.as_vec3())
        * frame
        * glam::Mat4::from_scale(Vec3::splat(crate::engine::item_model::spear_scale(model)))
        * glam::Mat4::from_translation(Vec3::new(-model.diagonal_tip(), 0.0, 0.0))
        * glam::Mat4::from_rotation_z(-std::f32::consts::FRAC_PI_4)
}

/// A thrown thing in the air, or at rest where it came down: its picture at
/// the size a drop of it is drawn (`dropped_scale`), standing across its
/// flight and **turned over about the level line across it** by `turned` --
/// end over end, the way a stick thrown overarm goes.
///
/// Rejected: **the drop's own spin about the vertical** (`ITEM_SPIN`). A
/// thing turning like a coin on a table while it flies looks hung on a
/// string; one going end over end looks thrown.
fn append_thrown(
    model: &crate::engine::item_model::ItemModel,
    seen: &SeenArrow,
    origin: Vec3,
    layers: &FaceLayers,
    light: &primitive_shared::lighting::LightMap,
    item_vertices: &mut Vec<ItemVertex>,
    item_indices: &mut Vec<u32>,
) {
    let flat = Vec3::new(seen.velocity.x, 0.0, seen.velocity.z);
    let forward = flat.try_normalize().unwrap_or(Vec3::X);
    // The picture's plane is upright along the flight, so it is seen side
    // on by the thrower behind it as well as by anyone beside it.
    let yaw = forward.z.atan2(forward.x);
    let scale = dropped_scale(model) * dropped_boost(seen.block);
    let (sky, block_light) = sampled_light(seen.at, light);
    let transform = glam::Mat4::from_translation((seen.at - origin.as_dvec3()).as_vec3())
        * glam::Mat4::from_rotation_y(-yaw)
        * glam::Mat4::from_rotation_z(-seen.turned)
        * glam::Mat4::from_scale(Vec3::splat(scale));
    let layer = layers.layer_for_item(seen.block).unwrap_or_else(|| layers.layer_for_face(seen.block, 0));
    model.append_transformed(item_vertices, item_indices, transform, layer, sky, block_light);
}

#[cfg(test)]
#[path = "entities_tests.rs"]
mod tests;
