//! **What a person's body is doing, as joint angles**: one pure function of
//! one moment (`rig`), and the clocks that say which moment it is
//! (`Animator`).
//!
//! ## What this replaced, and the two faults it was written for
//!
//! The owner's words: "анимации игрока странные, ломает блоки и чуть ли не на
//! 360 крутит рукой с огромной скоростью, и старая проблема -- анимация
//! работает будто в 30 фпс и с задержками". Both were measured before
//! anything here was written, and both had a number:
//!
//! * **The arm.** Another player digging threw a straight arm from 67 to 147
//!   degrees and back three and a half times a second, up to 25 degrees in
//!   one frame at sixty, and at the top of every blow the haft in the hand
//!   pointed 217 degrees from straight down -- past the vertical, behind the
//!   head. A single strike went from 24 to 159 degrees with the haft at 229.
//!   From across a clearing a haft sweeping from in front of somebody to
//!   behind their head and back three times a second *is* a hand being
//!   spun round (`remote_players::what_another_player_s_arm_does_while_they_dig`).
//!   The arm was one box that turned only at the shoulder, so every blow
//!   had to be made by the whole arm, and a haft fixed square to it went
//!   wherever the arm went and seventy degrees further.
//! * **The thirty frames.** Another player's place reached the screen in
//!   lumps: over a connection with the walker's own frame rate, the server's
//!   twenty ticks and a network's jitter in it, the figure stood still on 8
//!   to 22 frames of every second and covered up to two and a half times a
//!   frame's walk on the next (`remote_players::what_another_player_s_walk_looks_like_over_the_wire`).
//!   The walker sends its place on the first frame a twentieth of a second
//!   has gone by -- every 50 to 67 ms -- and the server samples it on a
//!   clock of its own at exactly 50, so some ticks carry nothing new and
//!   the next carries two sends' worth. Played back tick by tick, that is a
//!   figure that stops and lurches, and an eye reads a figure that stops
//!   twenty times a second as a figure drawn twenty times a second. The
//!   wire half of that fix is in `remote_players` (`Sample::at`); this file
//!   is the half that makes the body move on every frame whatever the
//!   snapshots do.
//!
//! ## The shape of it, and the two that were rejected
//!
//! * **Keyframed clips, cross-faded** -- what most games do. A clip is a
//!   table of poses against time, and every one of them has to be authored
//!   twice (a walk at a walk, a walk at a sprint) and blended by a weight
//!   nobody can see in the table. There is no animation tool in this
//!   repository and there should not need to be one to make a stride longer.
//! * **A spring on every joint, chasing a target.** It smooths everything,
//!   which is the trouble: a blow is *meant* to be fast, and a spring that
//!   lets the strike through lets the flicker through with it.
//! * **A pure function of a few named numbers, with the clocks kept
//!   separately (chosen).** `Pose` is everything a moment is -- where in the
//!   stride, how far off the ground, which blow and how far into it -- and
//!   `rig` turns it into angles with arithmetic a person can read: the
//!   stride is a sine, the blow is three eased stretches, the crouch is the
//!   one bend of a hip and a knee that keeps the foot under the hip. The
//!   clocks live in `Animator`, which is stepped once a frame from the
//!   frame's own time, and every clock is *integrated* -- so a change of
//!   tool, a late snapshot or a long frame changes how fast the next moment
//!   arrives and never which moment this one is. The one thing kept from
//!   the springs is a limit on how far any joint may turn in one frame
//!   (`MAX_TURN_PER_FRAME`): after a 200 ms stall the arm catches up over a
//!   few frames instead of being somewhere else.
//!
//! ## The body it moves
//!
//! Ten boxes (`player_model::PARTS`): a head, a torso, and two boxes to each
//! limb, so a knee and an elbow bend. A limb of one box was the root of the
//! spinning arm -- there is no way to lift a pick to the shoulder with an arm
//! that does not bend except to lift the whole arm over the head -- and of
//! the sliding feet, because a leg that cannot bend cannot be short enough
//! to swing forward under a body that has not dropped.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use primitive_shared::protocol::{Action, Outfit, Posture};
use primitive_shared::types::{BlockId, BLOCK_AIR};

/// The speed of the game's walk, in blocks a second: where the stride stops
/// growing longer and starts growing quicker.
pub const WALKING: f32 = 4.3;

/// Below this, in blocks a second, a body is standing still.
///
/// A dead zone, and it is the whole of the fix for the fidgeting a figure
/// did while the playback eased it the last centimetre onto a snapshot.
pub const STANDING: f32 = 0.35;

/// How long a leg is, hip to sole, in blocks: twelve sixteenths.
const LEG_BLOCKS: f32 = 0.75;

/// ...and in model units (sixteenths), thigh and shin each half of it.
pub(crate) const LEG: f32 = 12.0;

/// How far a foot reaches forward of the hip and back behind it while it is
/// on the ground, in radians of a straight leg: longer with speed, as far as
/// a leg reaches at a sprint.
fn reach(speed: f32) -> f32 {
    let walk = smoothstep(speed / WALKING);
    let run = smoothstep((speed - WALKING) / (WALKING * 0.5));
    0.22 + 0.36 * walk + 0.12 * run
}

/// How much of a stride each foot spends on the ground: three fifths at a
/// stroll, so both feet are down at every footfall, and under two at a
/// sprint, so there is a moment with neither.
///
/// **The game's walk is a jog**: 4.3 blocks a second is fifteen kilometres
/// an hour on a body 1.8 blocks tall, and a leg twelve sixteenths long can
/// only cover the ground at that pace without its feet sliding by leaving it
/// -- a third of a stride in the air. Slower than that -- a limp, a load, a
/// shield up -- is a walk.
pub(crate) fn duty(speed: f32) -> f32 {
    lerp(0.62, 0.3, smoothstep((speed - 1.2) / (WALKING * 1.4 - 1.2)))
}

/// **Whole strides a block, at a speed: the rate at which feet do not slide.**
///
/// A foot on the ground travels back under the hip by `2 L sin(reach)` while
/// the body goes over it, and it is on the ground `duty` of every stride; so
/// a stride a block is the duty over that travel. Taken at that rate, the
/// foot moves back at exactly the speed the ground goes by -- planted.
///
/// It was `0.5 / 2.2` whatever the speed, read off the footsteps' length:
/// two footfalls a second at a walk, each of which carried the planted foot
/// a block and a half across the grass. "Ноги не скользят по земле" is this
/// number, worked out rather than chosen. The footsteps keep their own
/// length (`STEP_BLOCKS`): they are heard only from the player's own feet,
/// which nobody sees.
pub fn cycles_per_block(speed: f32) -> f32 {
    duty(speed) / (2.0 * LEG_BLOCKS * reach(speed).sin())
}

/// How far a player walks between footfalls, in blocks -- the soundscape's
/// rhythm for the player's own feet (`audio::soundscape`), which the
/// figure's legs no longer read: see `cycles_per_block`.
pub const STEP_BLOCKS: f32 = 2.2;

/// How far the arms hang forward when nothing is happening, in radians.
///
/// **A rest pose is not attention.** Arms dead straight against the sides
/// are a soldier on parade, the first thing that makes a figure read as a
/// prop rather than a person. The elbows are straight at rest all the same.
/// That was once because a bent one folded the forearm's corner into the
/// upper arm's side, where the two fought; the elbow is mitred now
/// (`player_model::Figure::place_corner`) and a resting bend would draw
/// clean -- it is still straight because nobody has asked for one.
const REST_LEAN: f32 = 0.12;

/// How far the breath moves the arms, in radians, and how often: small
/// enough that nobody can point at it, slow enough not to be a fidget.
const BREATH: f32 = 0.035;
const BREATHS_PER_SECOND: f32 = 0.2;

/// How a limp bends the walk cycle: the phase skew, the share of the step the
/// bad leg gives up, and how far the body drops onto it, in model units. See
/// the note on `stride_phase`.
const LIMP_SKEW: f32 = 0.9;
const LIMP_SHORT: f32 = 0.45;
const LIMP_DIP: f32 = 1.6;

/// The shoulder's natural range, in radians of the upper arm swung forward
/// from hanging: a little behind the body to straight up, which a swimmer's
/// stroke and a crawler's reach do get to.
///
/// **A ceiling every pose is held under, and half the test of the spinning
/// arm** (`no_blow_ever_leaves_the_shoulder_s_natural_arc`): an arm cannot go
/// further, so nothing drawn of one may. The other half, and the tighter, is
/// `HAFT_REACH`.
pub const SHOULDER_ARC: (f32, f32) = (-0.9, PI);

/// ...and how far behind straight up the haft in the hand may ever point, in
/// radians from straight down: a pick drawn back over the shoulder, its head
/// a hand's breadth behind the crown, and no further.
pub const HAFT_REACH: f32 = 3.45;

/// The most any joint turns in one frame, in radians, and the fastest it
/// turns in a second.
///
/// **The second is the blow's, the first is the stall's.** A strike comes
/// down at about fifteen radians a second, which `MAX_TURN_PER_SEC` lets
/// through; a 200 ms frame in the middle of one would put the arm three
/// radians on, and `MAX_TURN_PER_FRAME` holds that to a quarter of a turn
/// and lets the next frames catch it up. See `Animator::shown`.
pub const MAX_TURN_PER_SEC: f32 = 26.0;
pub const MAX_TURN_PER_FRAME: f32 = 0.45;

/// How long another player's one-off gestures are on screen, in seconds.
///
/// Long enough to be seen at the snapshot rate and no longer than the thing
/// takes: a placement is a flick, a mouthful a second and a bit, a drink a
/// little longer because tipping a jug is slower than biting. None of them
/// gates anything -- the server has already eaten the food.
pub const PLACE_SECONDS: f32 = 0.3;
pub const EAT_SECONDS: f32 = 1.2;
pub const DRINK_SECONDS: f32 = 1.4;
/// The string let go, and a mow: the drawing hand thrown back, the blade swept
/// low across.
pub const LOOSE_SECONDS: f32 = 0.35;
pub const MOW_SECONDS: f32 = 0.45;

/// How long a blow struck at somebody is on another screen, at the least.
///
/// **A blow arrives at the watcher already landed.** For everything but a
/// spear and a club the hit is sent on the click (`hand::impact_seconds`), so
/// the count on the wire moves when the head is already down; the watcher's
/// figure has to wind up, strike and recover in what is left, and at the
/// digging rhythm's 0.28 s that was an arm whipped through a full turn in a
/// tenth of a second. A blow drawn over at least this is a blow an eye can
/// follow; the next one cannot come sooner than the server allows anyway.
pub const BLOW_SECONDS: f32 = 0.42;

/// One thing the right arm does once, and how far through it, 0..1.
///
/// **Separate shapes, not one blow at several speeds**, because each is a
/// movement an eye tells apart across a clearing.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Arm {
    /// A blow at somebody: a short wind-up, the strike, a recovery.
    Swing(f32),
    /// A spear's thrust: drawn back, driven out along the arm, brought home.
    Thrust(f32),
    /// A block set down: a reach forward and back.
    Place(f32),
    /// To the mouth, chewing, and down.
    Eat(f32),
    /// To the lips with the head tipped back.
    Drink(f32),
    /// Working at a block: chopping, `phase` through one blow of the digging
    /// rhythm, `raised` how far into the work (0 at rest, 1 working).
    ///
    /// **Its own compact shape, and not a blow played over and over**: at
    /// the digging rhythm (`hand::dig_seconds`, three blows a second) a blow
    /// from rest is an arm windmilling. Chopping is the elbow and the wrist
    /// working with the upper arm held up -- see `chop`.
    Chop { phase: f32, raised: f32 },
    /// A rod drawn back over the shoulder for a cast, how far (0..1).
    Wind(f32),
    /// The throw off a wind-up.
    Cast(f32),
    /// The string let go: the drawing hand flies back past the cheek.
    Loose(f32),
    /// A blade swept low across the body: grass mown.
    Mow(f32),
    /// A spear drawn back over the shoulder to be thrown, how far (0..1):
    /// the wind-up `Gesture::digging` carries while the thrower holds it.
    Poise(f32),
    /// Something thrown (`Action::Throw`): the arm whipped over from behind
    /// the shoulder, down through the release and across.
    Hurl(f32),
}

/// Which side of the body a limb is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Right,
    Left,
}

impl Side {
    pub fn index(self) -> usize {
        match self {
            Side::Right => 0,
            Side::Left => 1,
        }
    }
    /// +1 for the right, -1 for the left: which way "out" is along x.
    pub fn sign(self) -> f32 {
        match self {
            Side::Right => 1.0,
            Side::Left => -1.0,
        }
    }
}

/// What the player is doing, as far as the body needs to know: one moment.
///
/// Every field is a value, not a clock: the clocks that move them are
/// `Animator`'s, and a pose built by hand -- a test, a photograph, the
/// preview in the menu -- is drawn exactly as one the animator stepped to.
#[derive(Debug, Clone, Copy)]
pub struct Pose {
    /// Which way the body faces, in radians. Zero looks along +X, the
    /// convention `Camera::forward` uses.
    pub yaw: f32,
    /// How far the head is turned from the body, in radians, left positive:
    /// the look less the body, held inside the neck's reach by `Animator`.
    pub head_yaw: f32,
    /// Where they are looking, positive upward. The head takes it, and a
    /// blow is aimed by it.
    pub pitch: f32,
    /// Where in the walk cycle they are, in whole strides. Advanced by
    /// distance, at the rate that keeps a planted foot planted
    /// (`cycles_per_block`).
    pub phase: f32,
    /// How fast they are going, in blocks a second, eased.
    pub speed: f32,
    /// Off the ground, eased 0..1, and how fast they are rising (negative
    /// falling), in blocks a second.
    pub air: f32,
    pub rise: f32,
    /// A landing just taken, 1 on the frame the feet came down and easing to
    /// nought: the knees giving and coming back.
    pub land: f32,
    /// Crouched, eased 0..1: down at a plant digging it up whole.
    pub crouch: f32,
    /// What the right arm is doing besides walking, and how far into it.
    pub arm: Option<Arm>,
    /// How heavy what is in the hand is, 0..1 (`hand::heft`): a heavy head is
    /// drawn back further and comes down later in its blow.
    pub heft: f32,
    /// Seconds this figure has been on screen, for the breath.
    pub age: f32,
    /// What they have on and what is in their hand.
    pub outfit: Outfit,
    /// On their feet, on a seat, lying down, swimming...
    pub posture: Posture,
    /// The posture this one is easing out of, and how far into the new one
    /// the body is, 0..1: sitting down takes a quarter of a second, it does
    /// not happen between two frames.
    pub from: Option<(Posture, f32)>,
    /// How badly they are limping, 0 sound to 1 barely walking, and on
    /// which leg.
    pub limp: f32,
    pub limp_left: bool,
    /// A shield held up in the left hand, eased 0..1, and which one.
    pub guard: f32,
    pub shield: Option<BlockId>,
    /// A bow drawn, 0..1.
    pub draw: f32,
    /// An arrow on the string: the last word was that the bow is being
    /// drawn, and not that it was let go -- which `draw`, eased, still is
    /// for a moment after the shot, while the arm comes down.
    pub nocked: bool,
    /// A blow just taken: where, and 0..1 of the way through the flinch.
    pub flinch: Option<(primitive_shared::injury::Part, f32)>,
    /// Going backwards: the stride runs the other way.
    pub backward: bool,
    /// Which of the skins they wear (`player_model::SKINS`).
    pub skin: u8,
    /// **Stepping round on the spot**, eased 0..1: the feet shuffling while
    /// the body turns to catch up with the head (`Animator::step`).
    pub shuffle: f32,
}

impl Default for Pose {
    fn default() -> Self {
        Pose {
            yaw: 0.0,
            head_yaw: 0.0,
            pitch: 0.0,
            phase: 0.0,
            speed: 0.0,
            air: 0.0,
            rise: 0.0,
            land: 0.0,
            crouch: 0.0,
            arm: None,
            heft: 0.0,
            age: 0.0,
            outfit: Outfit::BARE,
            posture: Posture::Standing,
            from: None,
            limp: 0.0,
            limp_left: false,
            guard: 0.0,
            shield: None,
            draw: 0.0,
            nocked: false,
            flinch: None,
            backward: false,
            skin: 0,
            shuffle: 0.0,
        }
    }
}

/// **The pose a dead body is drawn in**: the fall's own (`Posture::Fallen`),
/// turned to `yaw`, with nothing of the living left on it -- no look, no blow,
/// no bow, no tool half swung. The box the body is walked into was measured
/// round exactly this (`corpse::FIGURE`), so a head still turned the way the
/// player last looked would be a head out of the box. `from` is kept: the
/// fall is still eased out of whatever they were doing.
pub fn lying_dead(pose: Pose, yaw: f32) -> Pose {
    Pose {
        yaw,
        head_yaw: 0.0,
        pitch: 0.0,
        arm: None,
        flinch: None,
        draw: 0.0,
        nocked: false,
        guard: 0.0,
        crouch: 0.0,
        posture: Posture::Fallen,
        ..pose
    }
}

/// Every angle of the body, in radians, and the two distances, in model
/// units: what one moment of a figure *is*.
///
/// **Angles are relative to the parent**: the head and the arms ride the
/// torso, the forearm the upper arm, the shin the thigh. Positive turns the
/// far end of a limb *forward* (to -Z, the way the figure faces); a knee
/// bends the shin back, an elbow brings the hand up.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rig {
    /// The whole body, before anything else: lowered (positive drops the
    /// hips), and turned about its middle onto its back (negative) or its
    /// face (positive), a quarter turn each -- lying, swimming, crawling.
    pub drop: f32,
    pub incline: f32,
    /// The torso about the hips: leaned forward, turned (left positive),
    /// tilted to the side (right shoulder down positive).
    pub lean: f32,
    pub twist: f32,
    pub tilt: f32,
    /// The head on the neck: nodded up, turned left.
    pub head: [f32; 2],
    /// Each shoulder, right then left: swung forward, spread out to the side,
    /// and turned across the chest.
    pub shoulder: [[f32; 3]; 2],
    pub elbow: [f32; 2],
    /// How far the hand is cocked back from the forearm, which turns what it
    /// holds: a pick drawn back hinges at the wrist.
    pub wrist: [f32; 2],
    /// Each hip, right then left: swung forward, spread out, and turned out
    /// -- the thigh rolled so its front faces outward, which is what puts a
    /// rider's knee out over a horse's flank with the shin hanging down it.
    /// A knee bends only one way, so a thigh spread out sideways would fold
    /// its shin back along the horse's back instead.
    pub hip: [[f32; 3]; 2],
    pub knee: [f32; 2],
    /// Each shin turned back in under its knee, about the line from the
    /// front of the knee to the back -- the one way a spread thigh's shin
    /// can hang straight down beside it. A rider's thigh goes out round the
    /// horse's barrel and the shin has to come back down the flank to the
    /// stirrup; with the knee alone the shin carried the thigh's spread on
    /// out, and the feet stood off the horse's sides in a V.
    pub shin_in: [f32; 2],
}

impl Rig {
    /// Every number in the rig, in a fixed order, for the arithmetic that
    /// treats them all alike: blending two rigs, and limiting how far one
    /// moves in a frame.
    pub fn values(&self) -> [f32; 27] {
        let s = &self.shoulder;
        [
            self.drop,
            self.incline,
            self.lean,
            self.twist,
            self.tilt,
            self.head[0],
            self.head[1],
            s[0][0],
            s[0][1],
            s[0][2],
            s[1][0],
            s[1][1],
            s[1][2],
            self.elbow[0],
            self.elbow[1],
            self.wrist[0],
            self.wrist[1],
            self.hip[0][0],
            self.hip[0][1],
            self.hip[0][2],
            self.hip[1][0],
            self.hip[1][1],
            self.hip[1][2],
            self.knee[0],
            self.knee[1],
            self.shin_in[0],
            self.shin_in[1],
        ]
    }

    pub fn from_values(v: [f32; 27]) -> Rig {
        Rig {
            drop: v[0],
            incline: v[1],
            lean: v[2],
            twist: v[3],
            tilt: v[4],
            head: [v[5], v[6]],
            shoulder: [[v[7], v[8], v[9]], [v[10], v[11], v[12]]],
            elbow: [v[13], v[14]],
            wrist: [v[15], v[16]],
            hip: [[v[17], v[18], v[19]], [v[20], v[21], v[22]]],
            knee: [v[23], v[24]],
            shin_in: [v[25], v[26]],
        }
    }

    /// `self` moved `t` of the way to `other`, every number alike.
    pub fn lerp(&self, other: &Rig, t: f32) -> Rig {
        let (a, b) = (self.values(), other.values());
        Rig::from_values(std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t))
    }

    /// Whether a number of the rig is a distance (`drop`) rather than an
    /// angle -- the frame limit is in radians.
    fn is_distance(index: usize) -> bool {
        index == 0
    }

    /// `self` moved toward `target` by no more than a frame's worth: see
    /// `MAX_TURN_PER_FRAME`. A distance is held to a block a second and a
    /// sixteenth of a block a frame, for the same reason.
    pub fn toward(&self, target: &Rig, dt: f32) -> Rig {
        let dt = dt.max(0.0);
        let turn = (MAX_TURN_PER_SEC * dt).min(MAX_TURN_PER_FRAME);
        let shift = (16.0 * dt * 3.0).min(3.0);
        let (a, b) = (self.values(), target.values());
        let mut shown = Rig::from_values(std::array::from_fn(|i| {
            let most = if Rig::is_distance(i) { shift } else { turn };
            a[i] + (b[i] - a[i]).clamp(-most, most)
        }));
        // **The haft's reach holds between two rigs as well as in each.**
        // Every target keeps it (`rig`), but each joint is moved toward its
        // own on its own clock -- and an arm coming out of a stroke over the
        // head, the shoulder at half a turn, has its wrist a whole radian to
        // lay forward again while the elbow is already there. For those
        // frames the arm drawn was past what an arm reaches: "the arm went
        // 198 degrees round" as a swimmer stood up, and 200 getting into bed.
        // What it is over by is taken back out of what the arm gained this
        // frame -- the wrist's, the elbow's, the shoulder's -- so no joint
        // moves further than a frame allows, and since the last rig drawn was
        // in reach, what was gained is always enough.
        let mut over = haft_angle(&shown) - HAFT_REACH;
        if over > 0.0 {
            let mut take_back = |value: &mut f32, was: f32| {
                let back = (*value - was).max(0.0).min(over);
                *value -= back;
                over -= back;
            };
            take_back(&mut shown.wrist[0], self.wrist[0]);
            take_back(&mut shown.elbow[0], self.elbow[0]);
            take_back(&mut shown.shoulder[0][0], self.shoulder[0][0]);
        }
        shown
    }

    /// The forearm's own angle from straight down, swung forward: the
    /// shoulder and the elbow together. What a blow is measured by.
    pub fn forearm(&self, side: Side) -> f32 {
        self.shoulder[side.index()][0] + self.elbow[side.index()]
    }
}

/// How the haft of a tool leaves the fist, in radians forward of the forearm,
/// before the wrist cocks it back.
///
/// **Fifty degrees, not seventy.** It was square to the arm less a fifth of
/// a right angle, and every radian of arm went into the haft at that offset:
/// an arm at 147 degrees put the haft at 217, behind the head. A hand holds a
/// haft at about this angle to its forearm, and it is the wrist, not the
/// offset, that lays a pick back over the shoulder (`Rig::wrist`).
pub const HAFT_OFFSET: f32 = 0.87;

/// How far forward a carried thing brings the shoulder and the elbow, in
/// radians.
const CARRY_SHOULDER: f32 = 0.12;
const CARRY_ELBOW: f32 = 0.5;

/// **A haft is carried up, as the eye's own fist carries it**
/// (`player_model::HAFT_UP`): the wrist cocked back -- a quarter of a right
/// angle -- until, on a still standing figure, the haft stands forward and
/// up at `player_model::haft_carried`, the head leading. It hung at the
/// forearm's fifty degrees before, level ahead of the hip: an axe pointed
/// at whoever was in front, a quarter turn from the screen's ("топор в ней
/// держится не так, как в обычной").
///
/// Not the elbow: bent until the haft stood, the forearm came up level and
/// put the fist at the chest, and with the figure stood behind the eye
/// (`own_body`) the head of an upright axe was in the eye itself -- a black
/// wall across half the frame looking down.
fn haft_carry_wrist() -> f32 {
    crate::logic::player_model::haft_carried() - (REST_LEAN + CARRY_SHOULDER + CARRY_ELBOW) - HAFT_OFFSET
}

/// The haft's angle from straight down, swung forward, for a rig: the
/// forearm, the grip and the wrist. What `HAFT_REACH` bounds.
pub fn haft_angle(rig: &Rig) -> f32 {
    rig.forearm(Side::Right) + HAFT_OFFSET + rig.wrist[0]
}

fn smoothstep(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// 0 at the start and the end of a gesture held up somewhere, 1 in between:
/// up over the first sixth and down over the last quarter, so the hand
/// arrives with a little snap and goes back without one.
pub fn held_up(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    smoothstep(t / 0.15).min(smoothstep((1.0 - t) / 0.25))
}

// Food travels more slowly than a thrust. Keep the same beat in both views.
pub(crate) fn mouth_raise(t: f32) -> f32 {
    smoothstep(t / 0.36) * smoothstep((1.0 - t) / 0.34)
}

pub(crate) fn bite(t: f32) -> f32 {
    (t * 4.0 * TAU).sin() * mouth_raise(t)
}

/// **The hip and the knee that put a sole `forward` of the hip and `down`
/// below it**, in model units -- the one leg of the figure as it is built,
/// not an idealised one.
///
/// The knee turns about the *front* of the leg (`player_model::knee`), so
/// the shin's sole swings on a lever two units longer and a little off the
/// line of the thigh; an ideal hinge on the leg's centre line put a running
/// figure's planted sole a tenth of a block off the ground at the bottom of
/// every stride. So the knee is found by halving the interval until the
/// leg as built is as long as the reach, and the hip turns that leg onto it.
///
/// **What keeps a stride, a crouch and a landing on the ground**: a body
/// lowered on straight legs puts its feet through the floor, and bent any
/// other way puts them in front of it or behind.
pub fn leg_reaching(forward: f32, down: f32) -> (f32, f32) {
    // At full extension +/-0 may give opposite sides of atan2's branch
    // cut. A planted, vertical leg has no rotation on either side.
    if forward == 0.0 && down >= LEG {
        return (0.0, 0.0);
    }
    // The sole relative to the hip, as built, with the knee bent `k`: the
    // hip at 12, the knee's pivot at the front of the leg (z -2) at 6, the
    // sole's middle at 0. (y, z), -z forward.
    let built = |k: f32| {
        let (s, c) = k.sin_cos();
        (-6.0 - 6.0 * c + 2.0 * s, -2.0 + 6.0 * s + 2.0 * c)
    };
    let want = (-down, -forward);
    let reach = (want.0 * want.0 + want.1 * want.1).sqrt();
    let (mut lo, mut hi) = (0.0f32, 2.6f32);
    let length = |k: f32| {
        let (y, z) = built(k);
        (y * y + z * z).sqrt()
    };
    let knee = if reach >= length(0.0) {
        0.0
    } else {
        for _ in 0..24 {
            let mid = (lo + hi) * 0.5;
            if length(mid) > reach {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        (lo + hi) * 0.5
    };
    let (y, z) = built(knee);
    // A turn about x carries (y, z) round as a complex number: the hip is
    // the angle between where the leg points and where the sole is wanted.
    let hip = (want.1.atan2(want.0) - z.atan2(y) + PI).rem_euclid(TAU) - PI;
    (hip, knee)
}

/// The bend of a hip and a knee that lowers a hip by `drop` model units with
/// the foot still straight under it.
pub fn bend_for_drop(drop: f32) -> (f32, f32) {
    leg_reaching(0.0, LEG - drop.max(0.0))
}

/// Where in the walk cycle they are, in radians, limp and all.
///
/// **A limp is uneven timing before it is anything else**: the sound leg
/// holds the weight and the bad one is got over and put down quickly. A sine
/// added to the phase runs the cycle fast through one half and slow through
/// the other without a second clock and without the legs ever leaving each
/// other's opposite -- two phases, one per leg, drift until both are forward
/// at once, which is a figure falling over rather than one limping.
fn stride_phase(pose: &Pose) -> f32 {
    let raw = pose.phase * TAU;
    let side = if pose.limp_left { -1.0 } else { 1.0 };
    raw + side * LIMP_SKEW * pose.limp.clamp(0.0, 1.0) * raw.sin()
}

/// The right arm, out of everything it might be doing: what one call of
/// `rig` reads for the upper body. Public because the hand's own blow and a
/// watcher's picture of it must be the same blow.
///
/// Returns the shoulder (forward, out, across), the elbow, the wrist, the
/// torso's lean and twist it adds, and how much of the pose under it it
/// replaces (0 nothing, 1 all of it).
struct Upper {
    shoulder: [f32; 3],
    elbow: f32,
    wrist: f32,
    lean: f32,
    twist: f32,
    weight: f32,
    /// The left arm comes onto the haft: two hands on a pick.
    both: f32,
}

/// How a blow is aimed: the look's pitch, held to the reach of an arm.
fn aim(pose: &Pose) -> f32 {
    pose.pitch.clamp(-1.0, 0.8)
}

/// **One blow of the digging rhythm**, `phase` 0..1 of it: the blow struck
/// at somebody (`swing`), over and over, the arm held up between them.
///
/// It was a compact shape of its own -- the elbow and the wrist working with
/// the upper arm held up, drawn up over sixty per cent and down over the
/// rest -- because at the digging rhythm of the time, three blows a second,
/// a whole blow from rest was an arm windmilling. The blows are as long as
/// what is swung now (`hand::dig_seconds`: a fist six tenths of a second, a
/// log a second and a half), and "для ломания блока и для удара по существу
/// одно и то же движение": the watcher sees the same blow the striker's own
/// arm makes at a block (`own_body::Swing`), drawn back and brought down.
///
/// **The arm never stops between two blows**: off the struck pose it comes
/// a third of the way back up over the recovery, and the
/// next wind-up takes it from there. The blow's own recovery is a weight
/// going out of a still pose, and played over and over it held the haft
/// still for over half of every blow -- a watcher saw the arm move on
/// twenty-nine frames of fifty-nine.
fn chop(phase: f32, heft: f32, aim: f32) -> Upper {
    const BETWEEN: f32 = 0.3;
    let t = phase.rem_euclid(1.0);
    let up = if t < SWING_WIND {
        lerp(BETWEEN, 1.0, smoothstep(t / SWING_WIND))
    } else if t < SWING_DOWN {
        let u = (t - SWING_WIND) / (SWING_DOWN - SWING_WIND);
        1.0 - u * u
    } else {
        BETWEEN * smoothstep((t - SWING_DOWN) / (1.0 - SWING_DOWN))
    };
    swung(up, heft, aim)
}

/// **A blow at somebody**, 0..1: a quick wind-up, the strike, a long
/// recovery. Wider than a chop -- it is one blow, not a rhythm -- and written
/// the same way, as the haft's angle held under the same reach.
fn swing(t: f32, heft: f32, aim: f32) -> Upper {
    let t = t.clamp(0.0, 1.0);
    let up = if t < SWING_WIND {
        smoothstep(t / SWING_WIND)
    } else if t < SWING_DOWN {
        let u = (t - SWING_WIND) / (SWING_DOWN - SWING_WIND);
        1.0 - u * u
    } else {
        0.0
    };
    Upper {
        // In over the first tenth, out over the recovery.
        weight: smoothstep(t / 0.1).min(smoothstep((1.0 - t) / (1.0 - SWING_DOWN))),
        ..swung(up, heft, aim)
    }
}

/// **Where in a blow the head comes down**: at the end of the wind-up the
/// server times (`combat::WINDUP_SHARE`) -- the figure starts its blow when
/// the striker does (`fight::wind_up` on the server) and lands it when the
/// server takes it -- drawn back over most of the wind-up and brought down
/// in the rest.
const SWING_DOWN: f32 = primitive_shared::combat::WINDUP_SHARE;
const SWING_WIND: f32 = SWING_DOWN * 0.7;

/// How far the trunk still leans forward at the top of a wind-up, in
/// radians: a few degrees, so the body straightens to draw the blow back and
/// stays over the work.
const SWUNG_UPRIGHT: f32 = 0.05;

/// The arm in a blow `up` of the way toward the top of it: 0 struck, 1
/// drawn back -- written as the haft's angle held under the reach.
fn swung(up: f32, heft: f32, aim: f32) -> Upper {
    let heft = heft.clamp(0.0, 1.0);
    let strike = 1.8 + 0.5 * aim;
    let top = (strike + 1.5 + 0.3 * heft).min(HAFT_REACH - 0.02);
    let haft = lerp(strike, top, up);
    let wrist = lerp(-0.15, 0.35, up);
    let elbow = lerp(0.2, 0.95, up);
    let forearm = haft - HAFT_OFFSET - wrist;
    Upper {
        shoulder: [forearm - elbow, 0.1, 0.15],
        elbow,
        wrist,
        // **Drawn up straighter for the wind-up, and never back past
        // upright** ("игрок почему-то сгибается назад, когда ломает"). The
        // top of the wind-up was two hundredths behind the hips, from a
        // tenth and a half in front at the blow: the trunk rocked back eleven
        // degrees on every blow, three a second at a block, and ended each
        // rock leaning back -- read from the side as the body bending away
        // from the work. Somebody raising a pick straightens; they do not
        // lean back from what they are about to hit.
        lean: lerp(0.18, SWUNG_UPRIGHT, up),
        twist: lerp(0.12, -0.2, up),
        weight: 1.0,
        both: 0.0,
    }
}

/// **The arm of a spear drawn back to be thrown**: how far the upper arm is
/// swung up (radians from hanging), how far out from the side, and how far
/// the elbow folds the fist back behind it. Swung up to a little short of
/// straight up and folded back, the fist is behind the top of the head; out a
/// fifth of a right angle, the spear laid along the look from it passes
/// beside the head and not through it.
const SPEAR_POISE: (f32, f32, f32) = (3.0, 0.9, 1.25);

/// A spear's thrust, 0..1: drawn back with the elbow folded, driven out
/// straight, brought home. With an elbow the hand moves *along* the line of
/// the spear, which a one-box arm could only fake by turning at the shoulder.
fn thrust(t: f32, aim: f32) -> Upper {
    use crate::logic::hand::{LUNGE_COCK, LUNGE_HIT};
    let t = t.clamp(0.0, 1.0);
    let out = if t < LUNGE_COCK {
        -0.4 * smoothstep(t / LUNGE_COCK)
    } else if t < LUNGE_HIT {
        -0.4 + 1.4 * smoothstep((t - LUNGE_COCK) / (LUNGE_HIT - LUNGE_COCK))
    } else {
        1.0 - smoothstep((t - LUNGE_HIT) / (1.0 - LUNGE_HIT))
    };
    let level = 1.35 + 0.5 * aim;
    let elbow = (1.3 - 1.25 * out).clamp(0.05, 1.8);
    Upper {
        shoulder: [level - elbow * 0.35 + 0.1 * out, 0.05, 0.1],
        elbow,
        wrist: 0.0,
        lean: 0.12 * out.max(0.0),
        twist: -0.25 * out,
        weight: held_up(t),
        both: 0.0,
    }
}

/// The pose of the upper body for a one-off, or `None` for nothing.
fn one_off(arm: Arm, pose: &Pose, rig: &Rig) -> Option<Upper> {
    let aim = aim(pose);
    let reach = |shoulder: f32, elbow: f32, weight: f32| Upper {
        shoulder: [shoulder, 0.05, 0.2],
        elbow,
        wrist: 0.0,
        lean: 0.0,
        twist: 0.0,
        weight,
        both: 0.0,
    };
    Some(match arm {
        Arm::Chop { .. } => return None,
        Arm::Swing(t) => swing(t, pose.heft, aim),
        Arm::Thrust(t) => thrust(t, aim),
        Arm::Place(t) => {
            if crate::logic::player_model::compact_material(pose.outfit.holding) {
                let out = mouth_raise(t);
                return Some(Upper { shoulder: [0.86 + 0.4 * aim.min(0.0), 0.04, 0.15], ..reach(0.0, 0.28, out) });
            }
            let out = (PI * t.clamp(0.0, 1.0)).sin();
            reach(0.55 + 0.6 * out + 0.4 * aim.min(0.0), 0.35, out)
        }
        // **The hand at the mouth**: the upper arm up level with the
        // shoulder and the elbow folding the forearm back to the face. An
        // arm with no elbow could only lift a mouthful by swinging its whole
        // length up past the chin, and it was once lifted over the head.
        Arm::Eat(t) | Arm::Drink(t) => {
            let drink = matches!(arm, Arm::Drink(_));
            let height = if drink { 1.39 } else { 1.35 + 0.013 * bite(t) };
            let target = glam::Vec3::new(0.075, height, -0.416) / crate::logic::player_model::SCALE;
            let (shoulder, elbow) = crate::logic::player_model::reach_for(rig, Side::Right, target);
            Upper { shoulder, elbow, wrist: if drink { 0.36 } else { -0.12 }, ..reach(0.0, 0.0, mouth_raise(t)) }
        }
        Arm::Wind(raised) => Upper { shoulder: [2.25, 0.15, 0.1], elbow: 0.7, wrist: 0.3, ..reach(0.0, 0.0, raised.clamp(0.0, 1.0)) },
        Arm::Cast(t) => {
            let t = t.clamp(0.0, 1.0);
            let out = crate::logic::hand::ROD_WHIP_OUT;
            let (shoulder, weight) = if t < out {
                let k = t / out;
                (lerp(2.25, 1.15, k * k), 1.0)
            } else {
                (1.15, 1.0 - smoothstep((t - out) / (1.0 - out)))
            };
            Upper { shoulder: [shoulder, 0.1, 0.1], elbow: lerp(0.7, 0.1, (t / out).min(1.0)), ..reach(0.0, 0.0, weight) }
        }
        // **A javelin's wind-up**: the upper arm raised up beside the head and
        // a little out, the elbow folded so the fist is behind it at the top
        // of the head, the trunk turned away -- the spear is laid along the
        // look over the shoulder by the hold (`SPEAR_AIMED` in
        // `player_model`).
        Arm::Poise(raised) => Upper {
            shoulder: [SPEAR_POISE.0, SPEAR_POISE.1, 0.0],
            elbow: SPEAR_POISE.2,
            wrist: 0.0,
            lean: -0.02,
            twist: -0.15,
            weight: raised.clamp(0.0, 1.0),
            both: 0.0,
        },
        // ...and let go: whipped over and down, quick out of the wind-up and
        // gathering to the release (`hand::HURL_RELEASE`), on across in front
        // of the body, and home -- the trunk turning into the throw.
        Arm::Hurl(t) => {
            let t = t.clamp(0.0, 1.0);
            let release = crate::logic::hand::HURL_RELEASE;
            let (k, weight) = if t < release {
                let u = t / release;
                (0.6 * u * u, 1.0)
            } else {
                let u = ((t - release) / (1.0 - release)).clamp(0.0, 1.0);
                (0.6 + 0.4 * smoothstep(u / 0.5), 1.0 - smoothstep((u - 0.4) / 0.6))
            };
            Upper {
                shoulder: [lerp(SPEAR_POISE.0, 0.9, k), lerp(SPEAR_POISE.1, 0.1, k), lerp(0.0, 0.35, k)],
                elbow: lerp(SPEAR_POISE.2, 0.15, k),
                wrist: 0.0,
                lean: lerp(-0.02, 0.2, k),
                twist: lerp(-0.15, 0.3, k),
                weight,
                both: 0.0,
            }
        }
        Arm::Loose(t) => {
            let back = 1.0 - smoothstep(t.clamp(0.0, 1.0));
            Upper { shoulder: [1.2, 0.35, -0.2], elbow: 2.3 * back, ..reach(0.0, 0.0, back) }
        }
        Arm::Mow(t) => {
            // Low and across, from the right hip to the left foot.
            let t = t.clamp(0.0, 1.0);
            let sweep = smoothstep(t / 0.55);
            Upper {
                shoulder: [0.7, 0.2, lerp(-0.5, 0.9, sweep)],
                elbow: 0.25,
                wrist: 0.0,
                lean: 0.3,
                twist: lerp(-0.3, 0.35, sweep),
                weight: smoothstep(t / 0.12).min(smoothstep((1.0 - t) / 0.3)),
                both: 0.0,
            }
        }
    })
}

/// **The body, at one moment.** See the module note for the shape of it.
pub fn rig(pose: &Pose) -> Rig {
    let now = posture_rig(pose, pose.posture);
    let mut rig = match pose.from {
        Some((from, t)) if t < 1.0 && from != pose.posture => posture_rig(pose, from).lerp(&now, smoothstep(t)),
        _ => now,
    };
    if !matches!(pose.posture, Posture::Lying | Posture::Fallen | Posture::Swimming | Posture::Crawling) {
        upper_body(pose, &mut rig);
    }
    head(pose, &mut rig);
    draw_bow(pose, &mut rig);
    flinch(pose, &mut rig);
    for side in 0..2 {
        rig.shoulder[side][0] = rig.shoulder[side][0].clamp(SHOULDER_ARC.0, SHOULDER_ARC.1);
    }
    // The haft's reach is the wrist's to keep: what an arm cannot lay back
    // further, the hand does not.
    let over = haft_angle(&rig) - HAFT_REACH;
    if over > 0.0 {
        rig.wrist[0] -= over;
    }
    rig
}

/// The legs, the body's height and lean, and the arms' swing, for a posture.
fn posture_rig(pose: &Pose, posture: Posture) -> Rig {
    let mut rig = Rig::default();
    match posture {
        Posture::Standing => standing(pose, &mut rig),
        Posture::Crouching => sneaking(pose, &mut rig),
        Posture::Fallen => {
            // **Dead where the crawl stopped, face down as it was**: the
            // crawl's own body (`Crawling` below) gone still and slack -- one
            // arm left where it reached, the other fallen to the side, a leg
            // drawn up, the face turned to lie on its cheek. It was a
            // different figure entirely (`player_model::append_lying`, on
            // its side at a turn hashed from the cell): the crawl vanished
            // and a stranger lay down in another skin -- "при смерти модель
            // резко меняется, хотя до этого игрок ползал". This is the
            // crawl's pose's own neighbour, so the death eases out of it
            // (`DYING_SECONDS`) rather than cutting.
            //
            // **The arms lie close enough to the body that it fits its cell
            // across** (`corpse::FIGURE`, a block wide): the box a body is
            // walked into is this figure, and with the arms flung out at four
            // and three tenths the hands were a block and a fifth apart -- in a
            // tunnel one wide, or along a wall, the fingers went a tenth into
            // the stone on whichever side, and no way of laying it down along
            // its cell kept them out.
            //
            // **On the chest and the hips, not held off them** ("тело лицом
            // вниз висит над землёй"): the head on its cheek is eight
            // sixteenths across where the chest is four deep, so it is the
            // head that the shoulders rest on, a little raised (`lean`), and
            // the hips go down to the ground behind them. Before, the head was
            // turned only part of the way onto the cheek and stood on the edge
            // of its cube, the arm at the side went down hand first into the
            // ground, and the drawn-up leg was drawn up off it -- three props
            // that held the trunk three sixteenths over the turf it lay on.
            rig.incline = FRAC_PI_2;
            rig.drop = LYING_MIDDLE - LYING_LIFT;
            rig.lean = FALLEN_LEAN;
            rig.shoulder[0] = [PI - 0.45, 0.15, 0.0];
            rig.elbow[0] = 0.35;
            rig.shoulder[1] = [0.0, 0.12, 0.0];
            rig.elbow[1] = 0.15;
            rig.hip[0] = [-0.05, 0.1, 0.0];
            rig.hip[1] = [0.1, 0.15, 0.0];
            rig.knee = [0.15, 0.7];
        }
        Posture::Sitting => {
            // Thighs level on the seat, shins hanging: a knee at last, where
            // the one-box leg sat like a doll with its feet in the air.
            rig.drop = SEAT_DROP;
            for side in 0..2 {
                rig.hip[side] = [FRAC_PI_2 - 0.05, 0.0, 0.0];
                rig.knee[side] = FRAC_PI_2 - 0.1;
            }
            rig.lean = -0.04;
            rest_arms(pose, &mut rig, 0.0);
        }
        Posture::Mounted => {
            // Astride: the thigh down and out round the barrel and a little
            // forward, the knee a little bent, the shin turned back in to
            // hang down the flank with the foot in the iron under the hip.
            // See `RIDER_HIP` and `player_model::rider_foot`.
            rig.drop = crate::logic::player_model::mount_drop();
            for side in 0..2 {
                rig.hip[side] = [RIDER_HIP, RIDER_SPREAD, 0.0];
                rig.knee[side] = RIDER_KNEE;
                rig.shin_in[side] = RIDER_SHIN_IN;
            }
            // **The horse's gait in the seat.** At a walk the hips go with
            // the stride, side to side; from a trot up the rider is lifted
            // out of the saddle and let down twice a stride and leans into
            // the pace. Both read off the pace the figure is going at, which
            // is the horse's: the rider is carried, and their own stride
            // clock is the clock there is.
            let (walk, trot) = (primitive_shared::horse::WALK, primitive_shared::horse::TROT);
            let quick = ((pose.speed - walk) / (trot - walk)).clamp(0.0, 1.0);
            let walking = (pose.speed / walk).clamp(0.0, 1.0) * (1.0 - quick);
            let stride = pose.phase * TAU;
            rig.drop -= RIDER_RISE * quick * stride.sin().abs();
            rig.tilt = RIDER_SWAY * walking * stride.sin();
            rig.lean = RIDER_LEAN + RIDER_LEAN_FAST * quick;
            for side in 0..2 {
                rig.shoulder[side] = [0.6, 0.12, 0.25];
                rig.elbow[side] = 0.75;
            }
        }
        Posture::Lying => {
            // On the back, the arms at the sides and the legs straight; the
            // breath is the one thing that moves.
            rig.incline = -FRAC_PI_2;
            rig.drop = LYING_MIDDLE - LYING_LIFT;
            let breath = (pose.age * BREATHS_PER_SECOND * TAU).sin() * BREATH;
            for side in 0..2 {
                rig.shoulder[side] = [0.05 + breath, 0.12, 0.0];
                rig.elbow[side] = 0.15;
                rig.hip[side] = [0.0, 0.05, 0.0];
            }
        }
        Posture::Swimming => {
            // **A dolphin, not a windmill.** "Игрок слишком быстро машет
            // руками... сделать плавание похожим на плавание дельфина". It
            // was a crawl -- the arms turning over against each other once a
            // stride, on the walking clock, and the legs fluttering at three
            // times that: a body thrashing at the surface. Now the two arms
            // work as one, the way a dolphin's flippers do: stretched out
            // ahead through a long glide, pulled back under the chest to the
            // hips together, and thrown forward again wide and over the
            // water. The legs are one fluke, and the body is the wave that
            // drives it (`swim_wave`). The clock is the stroke's own
            // (`swim_strokes_per_second`), so a swimmer holding still sculls
            // slowly at the same motion, smaller -- treading water, not a
            // statue.
            let moving = (pose.speed / SWIM_STROKE_TOP_SPEED).clamp(0.0, 1.0);
            let size = 0.35 + 0.65 * moving;
            let f = pose.phase.rem_euclid(1.0);
            let ease = |t: f32| t * t * (3.0 - 2.0 * t);
            // How far out ahead the arms are, 1 stretched to 0 at the hips;
            // how far into the pull and the recovery.
            let (reach, pull, recover) = if f < SWIM_GLIDE {
                (1.0, 0.0, 0.0)
            } else if f < SWIM_PULL_ENDS {
                let t = (f - SWIM_GLIDE) / (SWIM_PULL_ENDS - SWIM_GLIDE);
                (1.0 - ease(t), t, 0.0)
            } else {
                let t = (f - SWIM_PULL_ENDS) / (1.0 - SWIM_PULL_ENDS);
                (ease(t), 0.0, t)
            };
            let ahead = PI - 0.12;
            let swept = ahead - (ahead - 0.3) * size;
            // **Back over the water, not back the way they came.** The pull
            // is under the chest, a little out (the spread its own sine); the
            // recovery swings the arms out wide to the sides and round, which
            // is what a butterfly's arms do and what keeps a hand going
            // forward from being the same picture as a hand going back -- the
            // first version brought them forward under the body, and frozen
            // mid-stroke nobody could say which way they were going.
            //
            // **A shoulder's width apart through the glide**, not together:
            // stretched out ahead at a spread of 0.15 the forearms went a
            // third of a texel into a hood or a helmet on the head between
            // them (`a_garment_stands_off_the_body_in_every_posture`).
            let spread = 0.3 + 0.3 * size * (pull * PI).sin() + 1.0 * size * (recover * PI).sin();
            rig.shoulder = [[swept + (ahead - swept) * reach, spread, 0.0]; 2];
            rig.elbow = [0.1 + 0.35 * (pull * PI).sin() + 0.3 * size * (recover * PI).sin(); 2];
            let wave = swim_wave(f, size);
            rig.incline = FRAC_PI_2 + wave.chest;
            rig.hip = [[wave.hips, 0.04, 0.0]; 2];
            rig.knee = [wave.knees; 2];
            rig.drop = LYING_MIDDLE - SWIM_LIFT;
            // The head rides the wave and comes up for a breath as the pull
            // ends, as a swimmer's does, going back down into the glide.
            rig.head[0] = wave.head + 0.25 * size * (pull * PI).sin();
        }
        Posture::Crawling => {
            // **Down, and dragging themselves**: on the belly, the arms
            // reaching ahead in turn and pulling, the legs trailing -- they
            // are what is broken, frozen or spent, and a body kicking them
            // would be a body that could stand. From the ground covered and
            // nothing else, so somebody lying still is still, which is the
            // difference a helper running up needs to see.
            rig.incline = FRAC_PI_2;
            rig.drop = LYING_MIDDLE - LYING_LIFT;
            let pull = pose.phase * TAU;
            for (side, sign) in [(0usize, 1.0f32), (1, -1.0)] {
                // Reaching out along the ground ahead and drawing back to the
                // shoulder: over the head, a hair short of level, so the hand
                // is on the turf and not in it.
                let reach = (pull + if sign > 0.0 { 0.0 } else { PI }).sin();
                rig.shoulder[side] = [PI - 0.12 - 0.22 * (1.0 - reach) * 0.5, 0.3, 0.0];
                rig.elbow[side] = 0.1 + 0.25 * (1.0 - reach) * 0.5;
                rig.hip[side] = [-0.05, 0.1, 0.0];
                rig.knee[side] = 0.15 + 0.1 * (1.0 + reach);
            }
        }
    }
    rig
}

/// How far a dead body's shoulders are raised off the line of its hips,
/// face down: the head on its cheek is what they rest on. See
/// `Posture::Fallen` in `posture_rig`.
pub const FALLEN_LEAN: f32 = -0.1;

/// How far a dead body's head is nodded, on its cheek: a little toward the
/// chest, which takes a helmet's brim out of the forearm reached out beside
/// it -- nodded as the crawl had it, the brim went half a sixteenth into it.
pub const FALLEN_CHIN: f32 = -0.25;

/// How far a seated figure is let down, in model units: a leg's length
/// less its depth, so the thighs rest on the seat the server put the feet on.
pub const SEAT_DROP: f32 = 10.0;

/// **A rider's leg: astride, not on a chair.** "игрок сидит на лошади в L
/// позе": the thigh was raised nearly level and turned out, so it ran out
/// over the horse's back with the shin dropped off the end of it -- a man
/// on a chair with a horse under it.
///
/// Now the thigh goes *down* from the seat, a little forward (`RIDER_HIP`)
/// and out round the barrel (`RIDER_SPREAD`), the knee a little bent, and
/// the shin turned back in (`RIDER_SHIN_IN`) to hang down the flank to the
/// iron, the foot a fifth of a block ahead of the hip and well under it.
///
/// **Why the spread is so wide**: the horse's barrel is eight units across
/// and square, its top corner a unit and a half under the seat, and the
/// rider's hips are six. A thigh that went out less than this, from hips
/// that close over a corner that near, put its knee and its shin inside
/// the horse; a real barrel is round at the top, and a real rider's thigh
/// lies down the curve of it. The numbers were searched for against the
/// horse model's own boxes: the shin's inner face a texel clear of the
/// barrel the whole of its length, the shin within ten degrees of plumb
/// across the horse, the sole level with the stirrup leathers' foot.
/// `a_rider_s_feet_hang_either_side_of_a_horse_and_not_through_it` holds
/// them to it.
pub const RIDER_HIP: f32 = 0.45;
pub const RIDER_SPREAD: f32 = 1.05;
pub const RIDER_KNEE: f32 = 0.35;
pub const RIDER_SHIN_IN: f32 = 1.0;

/// How far a rider is lifted out of the saddle at a trot and faster, in
/// model units at the top of the rise; how far they sway with a walking
/// horse's stride, in radians; and how far they lean, at a stand and at a
/// trot and over.
pub const RIDER_RISE: f32 = 1.0;
pub const RIDER_SWAY: f32 = 0.06;
pub const RIDER_LEAN: f32 = 0.04;
pub const RIDER_LEAN_FAST: f32 = 0.18;

/// A lying figure's middle, in model units up from its feet -- the hip,
/// which the server lays at the middle of the bed -- and how far it is
/// lifted so the back of the head rests on the mattress: half the head's
/// depth, the deepest part of the figure.
pub const LYING_MIDDLE: f32 = 12.0;
pub const LYING_LIFT: f32 = 4.0;

/// How far a swimmer's body is lifted off their feet, in model units: to
/// the water line a floating body rides at (a block and a half over the
/// feet), less half the torso, so the back is at the surface.
pub const SWIM_LIFT: f32 = 22.0;

/// **A stroke is a stroke's length, not a stride's.** The swimmer's arms
/// used to read the walking clock (`cycles_per_block`) plus a third of a
/// cycle a second besides, and a body that walks at a stride a second
/// swims at a stroke a second -- with the legs at three. A swimmer gliding
/// between strokes goes nearer one every two seconds: half a stroke a
/// second at the top of a swim, a quarter treading water.
pub const SWIM_STROKES_RESTING: f32 = 0.25;
pub const SWIM_STROKES_SWIMMING: f32 = 0.55;
/// The speed at which the stroke is at its quickest and fullest: a swim's
/// top speed (`physics`: walking speed times `WATER_MOVE_FACTOR`).
pub const SWIM_STROKE_TOP_SPEED: f32 = 1.6;
/// Where in a stroke the glide ends and the pull, and where the pull ends
/// and the recovery: the glide is most of it, which is what makes it a
/// dolphin's stroke and not a dog's paddle.
pub const SWIM_GLIDE: f32 = 0.4;
pub const SWIM_PULL_ENDS: f32 = 0.65;

/// **The dolphin's wave**, what a swimmer's body does under its arms: one
/// bend, travelling from the head to the feet, twice a stroke.
///
/// A dolphin does not kick its tail; it rolls a wave down its body and the
/// tail is where the wave leaves it. On a figure of four rigid pieces that
/// is the same swing on each, each a fixed lag behind the one in front:
/// the head, then the chest (the whole body's incline), then the thighs from
/// the hips, then the shins -- so the kick is seen *arriving* at the feet
/// rather than starting there. Twice a stroke because a butterfly swimmer
/// kicks twice to an arm cycle, once as the hands go in and once as they
/// leave the water (`SWIM_GLIDE`, `SWIM_PULL_ENDS`), and the beats here land
/// there: the down-beats peak at an eighth and five eighths of the stroke.
///
/// Weighed:
/// * *One swing for the whole body* (a rocking plank): no wave, and the legs
///   and the chest going up together reads as a seesaw, not a swim.
/// * *The legs alone*, a flutter: what it was, and the windmill the owner
///   named.
/// * **A wave with a lag a piece** (chosen): four sines, one clock.
///
/// The knee bends one way only, so it is a bend that comes and goes rather
/// than a swing: most bent as the legs come up, straightened by the beat
/// down -- the snap a dolphin kick is.
pub struct SwimWave {
    pub head: f32,
    pub chest: f32,
    pub hips: f32,
    pub knees: f32,
}

/// How far behind the piece in front of it each piece swings, in radians of
/// the wave: a quarter of a beat over head-to-feet's three steps -- enough
/// to be seen running down the body, not so much that the thighs are
/// against the chest.
pub const SWIM_WAVE_LAG: f32 = 0.7;

pub fn swim_wave(phase: f32, size: f32) -> SwimWave {
    // Set so the thighs' beat down (forward, for a body face down) peaks at
    // an eighth and five eighths, the head two lags before it.
    let beat = phase * 2.0 * TAU + 2.0 * SWIM_WAVE_LAG;
    SwimWave {
        head: 0.08 * size * beat.sin(),
        chest: 0.06 * size * (beat - SWIM_WAVE_LAG).sin(),
        hips: 0.3 * size * (beat - 2.0 * SWIM_WAVE_LAG).sin(),
        knees: 0.12 + 0.5 * size * (0.5 - 0.5 * (beat - 3.0 * SWIM_WAVE_LAG).sin()),
    }
}

/// Strokes a second for a swimmer going `speed` blocks a second.
pub fn swim_strokes_per_second(speed: f32) -> f32 {
    let moving = (speed / SWIM_STROKE_TOP_SPEED).clamp(0.0, 1.0);
    SWIM_STROKES_RESTING + (SWIM_STROKES_SWIMMING - SWIM_STROKES_RESTING) * moving
}

/// How far a foot reaches forward and back, and how high it is lifted,
/// stepping round on the spot, in model units: a third of a walking stride
/// and most of its lift, so the feet are seen to be picked up and put down.
const SHUFFLE_REACH: f32 = 1.6;
const SHUFFLE_LIFT: f32 = 1.8;

/// The arms at rest, with the breath in them and `swing` of a stride.
fn rest_arms(pose: &Pose, rig: &mut Rig, still: f32) {
    let breath = (pose.age * BREATHS_PER_SECOND * TAU).sin() * BREATH * still;
    rig.shoulder[0] = [REST_LEAN * still + breath, 0.04, 0.0];
    rig.shoulder[1] = [REST_LEAN * still - breath, 0.04, 0.0];
    rig.elbow = [0.0, 0.0];
}

/// On their feet: standing, walking, running, in the air, landing, crouched.
fn standing(pose: &Pose, rig: &mut Rig) {
    let speed = pose.speed.max(0.0);
    let air = pose.air.clamp(0.0, 1.0);
    let ground = 1.0 - air;
    let moving = smoothstep((speed - STANDING) / 1.2) * ground;
    let run = smoothstep((speed - WALKING * 1.1) / (WALKING * 0.4)) * moving;
    let still = 1.0 - moving;
    let a = stride_phase(pose) * if pose.backward { -1.0 } else { 1.0 };
    let limp = pose.limp.clamp(0.0, 1.0);
    let short = 1.0 - LIMP_SHORT * limp;
    let (right_short, left_short) = if pose.limp_left { (1.0, short) } else { (short, 1.0) };

    // **The legs, placed by where their feet are.** Each foot is on the
    // ground for `duty` of the stride, travelling back under the hip from a
    // `reach` in front to the same behind at exactly the ground's speed, and
    // in the air for the rest, swung forward and lifted; the hip sits as
    // high as the planted leg lets it, and each leg is a thigh and a shin of
    // six reaching from the hip to its foot. So the planted foot stays where
    // it was put, the knee bends as the leg goes under the body, and the body
    // rides down onto each footfall -- none of it chosen separately.
    //
    // **Turning on the spot is two short steps, not a statue on a turntable**
    // (`Pose::shuffle`): the same stride, short and low, on a clock the turn
    // winds (`Animator::step`).
    let shuffle = pose.shuffle.clamp(0.0, 1.0) * still * ground;
    let half = LEG * reach(speed).sin() * moving + SHUFFLE_REACH * shuffle;
    let d = duty(speed);
    // A crouch's feet are put down, not set down: half the lift, so the
    // step is felt for before the weight goes onto it (`sneaking`).
    let soft = if pose.posture == Posture::Crouching { SNEAK_LIFT } else { 1.0 };
    let lift = (lerp(2.2, 3.8, run) * moving + SHUFFLE_LIFT * shuffle) * soft;
    let yielding = 1.0 * run;
    // Phase 0 is the right foot coming down in front; the left is half a
    // stride on.
    let foot = |u: f32, stride: f32| {
        let u = u.rem_euclid(1.0);
        if u < d {
            let k = u / d;
            // On the ground: front to back, and a running knee giving a
            // little under the weight in the middle of it.
            (half * stride * (1.0 - 2.0 * k), 0.0, yielding * (PI * k).sin(), true)
        } else {
            let k = (u - d) / (1.0 - d);
            (half * stride * (2.0 * smoothstep(k) - 1.0), lift * (PI * k).sin(), 0.0, false)
        }
    };
    let phase = a / TAU;
    let feet = [foot(phase, right_short), foot(phase + 0.5, left_short)];
    let mut hip_height = LEG;
    let mut down = false;
    for &(x, _, give, planted) in &feet {
        if planted {
            hip_height = hip_height.min(((LEG - give).powi(2) - x * x).max(0.0).sqrt());
            down = true;
        }
    }
    if !down {
        hip_height = (LEG * LEG - half * half).max(0.0).sqrt() + 0.6 * run;
    }
    for (side, &(x, up, _, _)) in feet.iter().enumerate() {
        let (hip, knee) = leg_reaching(x, (hip_height - up).max(0.5));
        rig.hip[side] = [hip, 0.0, 0.0];
        rig.knee[side] = knee;
    }
    rig.drop = LEG - hip_height;
    // How far forward the right foot is, -1 behind to 1 in front: what the
    // arms swing against and the limp dips by.
    let s = if half > 1e-4 { (feet[0].0 / half).clamp(-1.0, 1.0) } else { 0.0 };
    // A limp drops the body onto the bad leg as the weight goes onto it.
    if limp > 0.0 && moving > 0.0 {
        let side = if pose.limp_left { -1.0 } else { 1.0 };
        rig.drop += LIMP_DIP * limp * moving * (0.5 - 0.5 * side * s);
    }

    // The arms opposite their own side's leg -- what a walk is; in phase is a
    // march -- swinging further and bending more at a run.
    let arm = lerp(0.42, 0.85, run) * moving * soft;
    rest_arms(pose, rig, still);
    rig.shoulder[0][0] += -arm * s;
    rig.shoulder[1][0] += arm * s;
    let bent = lerp(0.12, 1.15, run) * moving;
    rig.elbow[0] += bent + 0.3 * moving * (-s).max(0.0);
    rig.elbow[1] += bent + 0.3 * moving * s.max(0.0);
    rig.lean = 0.04 * moving + 0.2 * run;
    rig.twist = -0.07 * moving * s;

    // **Off the ground**: the legs drawn up as the body rises and let down
    // to meet the ground as it falls, the arms out for balance. A figure
    // that kept pedalling through a jump is a cartoon.
    if air > 0.0 {
        let rising = smoothstep(pose.rise / 3.0);
        // In the air no foot is reaching for the ground.
        let mut jump = Rig { drop: 0.0, lean: 0.06, ..*rig };
        jump.hip[0] = [lerp(0.25, 0.65, rising), 0.08, 0.0];
        jump.hip[1] = [lerp(-0.1, 0.15, rising), 0.08, 0.0];
        jump.knee = [lerp(0.35, 1.2, rising), lerp(0.2, 0.7, rising)];
        jump.shoulder[0] = [-0.2 + 0.5 * rising, 0.45, 0.0];
        jump.shoulder[1] = [-0.3 + 0.4 * rising, 0.45, 0.0];
        jump.elbow = [0.45, 0.45];
        *rig = rig.lerp(&jump, air);
    }

    // **Down onto a crouch**, from a landing or on purpose: the hips lowered
    // and the knees bent by exactly what keeps the feet under them.
    let low = 2.6 * pose.land.clamp(0.0, 1.0) + 3.0 * pose.crouch.clamp(0.0, 1.0);
    if low > 0.0 {
        let (hip, knee) = bend_for_drop(low);
        for side in 0..2 {
            rig.hip[side][0] += hip;
            rig.knee[side] += knee;
        }
        rig.drop += low;
        rig.lean += 0.06 * low;
        for side in 0..2 {
            rig.shoulder[side][1] += 0.04 * low;
        }
    }
}

/// How far a crouched body's hips are lowered, in model units (sixteen a
/// block): with [`SNEAK_LEAN`] it brings the crown from the standing 1.8
/// to about the crouch's 1.4 (`geometry::CROUCH_HEIGHT`), so the figure
/// another player sees under a low roof is not in it.
pub const SNEAK_DROP: f32 = 3.6;
/// How far forward a crouched back is bowed, in radians: the head and
/// shoulders out over the knees, which is what keeps a body that low on
/// its feet and what a stalker looks like from a hundred paces.
pub const SNEAK_LEAN: f32 = 0.55;
/// How much of a step's lift and arm swing a crouch keeps: half. Short,
/// soft steps -- the foot felt for the ground, the arms held in.
const SNEAK_LIFT: f32 = 0.5;

/// **Crouched, on the crouch key** (`Posture::Crouching`): the walk with
/// the knees bent, the back bowed and the arms in.
///
/// **Built on the walk and not beside it**, the way the dig's squat is
/// (`Pose::crouch`): the feet are still placed by the stride so a planted
/// foot stays planted, and the stride is already short at a crouch's pace
/// (`reach` by the speed). What a crouch adds is the bend, which the
/// squat's own `bend_for_drop` gives exactly -- the hips lowered by what
/// keeps the feet under them -- and the lean and the arms, which are its
/// own. A separate figure would have been one more gait to keep in step
/// with every change to the walk.
fn sneaking(pose: &Pose, rig: &mut Rig) {
    standing(pose, rig);
    let (hip, knee) = bend_for_drop(SNEAK_DROP);
    for side in 0..2 {
        rig.hip[side][0] += hip;
        rig.knee[side] += knee;
        // The arms in close and a little forward, the forearms bent up --
        // nothing swinging out to be seen or to brush a branch.
        rig.shoulder[side][0] += 0.3;
        rig.shoulder[side][1] = rig.shoulder[side][1].min(0.05);
        rig.elbow[side] += 0.7;
    }
    rig.drop += SNEAK_DROP;
    rig.lean += SNEAK_LEAN;
}

/// The upper body's own layer: what is carried, the shield, the bow, the
/// digging and the one-offs, each over what the legs left.
fn upper_body(pose: &Pose, rig: &mut Rig) {
    // Carrying something: the forearm brought forward to hold it clear of
    // the thigh, which is what somebody carrying a tool does.
    if pose.outfit.holding != BLOCK_AIR {
        let haft = crate::logic::player_model::Grip::of(pose.outfit.holding, true) == crate::logic::player_model::Grip::Haft;
        // A bow in the hand that will hold it out (`held_sprite_transform_on`).
        let side = if primitive_shared::arms::is_bow(pose.outfit.holding) { 1 } else { 0 };
        if crate::logic::player_model::compact_material(pose.outfit.holding) {
            rig.shoulder[side][0] += 0.29 - REST_LEAN;
            rig.shoulder[side][2] += 0.15;
            rig.elbow[side] += 0.86;
        } else {
            rig.shoulder[side][0] += CARRY_SHOULDER;
            rig.elbow[side] += CARRY_ELBOW;
        }
        if haft {
            rig.wrist[side] += haft_carry_wrist();
        }
    }
    let aim = aim(pose);
    // The work, and a one-off over it: a blow struck while digging is the
    // rarer thing and the one to see.
    let work = match pose.arm {
        Some(Arm::Chop { phase, raised }) => Some((chop(phase, pose.heft, aim), raised.clamp(0.0, 1.0))),
        Some(other) => one_off(other, pose, rig).map(|upper| {
            let weight = upper.weight;
            (upper, weight)
        }),
        None => None,
    };
    if let Some((upper, weight)) = work {
        apply(rig, Side::Right, &upper, weight);
        if upper.both > 0.0 {
            // The left hand comes onto the haft below the right: the same
            // swing, a little behind it, turned in across the body.
            let left = Upper {
                shoulder: [upper.shoulder[0] * 0.92, 0.0, 0.55],
                elbow: upper.elbow * 0.9 + 0.2,
                ..upper
            };
            apply(rig, Side::Left, &left, weight * upper.both);
        }
    }
    // The shield up in front of the chest, the forearm across it.
    let guard = pose.guard.clamp(0.0, 1.0);
    if guard > 0.0 {
        let left = &mut rig.shoulder[1];
        *left = lerp3(*left, [1.0, 0.05, 0.5], guard);
        rig.elbow[1] = lerp(rig.elbow[1], 1.35, guard);
    }
    // A bow drawn: the bow arm out straight along the arrow, the drawing hand
    // at the cheek, the body turned side-on to the shot.
    //
    // **Up at once, drawn by the draw.** All of it went by the draw, so a
    // bow a quarter drawn was held a quarter of the way up -- raising the
    // bow and drawing the string, which an archer does one after the
    // other, done as one slow lift. With an arrow on the string the bow arm
    // and the body are where a shot is taken from (the rig's own turn limit
    // brings them there over a few frames), and only the drawing arm's elbow
    // follows the draw; coming down after a shot, it all goes by the ease.
    //
    // Here only the body turns side-on, the chest to the right and the bow
    // shoulder forward, before the head takes the turn back out; the arms
    // are solved for where the hands go once the head has had its say
    // (`draw_bow`), since a look past the neck turns the shoulders further.
    let draw = pose.draw.clamp(0.0, 1.0);
    if draw > 0.0 {
        let up = if pose.nocked { 1.0 } else { draw };
        rig.twist = lerp(rig.twist, ARCHER_TWIST, up);
    }
}

/// How far a drawn bow turns the body side-on, in radians: the chest to the
/// right and the bow shoulder towards the shot, as far as the neck still
/// turns the face back to it (`NECK`). At the 0.45 it was, the bow fist
/// could not reach out ahead of the face and the drawing fist had nowhere
/// to come back to but into it.
pub const ARCHER_TWIST: f32 = -1.1;

/// **The arms of a drawn bow: each fist where the bow and the string are**
/// (`player_model::archer_hands`), the angles solved for them
/// (`player_model::reach_for`) rather than chosen. Over whatever the arms
/// were doing, by how far up the bow is; an arrow on the string is up at
/// once (see `upper_body`).
fn draw_bow(pose: &Pose, rig: &mut Rig) {
    let draw = pose.draw.clamp(0.0, 1.0);
    if draw <= 0.0 || matches!(pose.posture, Posture::Lying | Posture::Fallen | Posture::Swimming | Posture::Crawling) {
        return;
    }
    let up = if pose.nocked { 1.0 } else { draw };
    let (bow, string) = crate::logic::player_model::archer_hands(pose, rig);
    let solved = [
        (Side::Left, crate::logic::player_model::reach_for(rig, Side::Left, bow)),
        (Side::Right, crate::logic::player_model::reach_for(rig, Side::Right, string)),
    ];
    for (side, (shoulder, elbow)) in solved {
        let i = side.index();
        rig.shoulder[i] = lerp3(rig.shoulder[i], shoulder, up);
        rig.elbow[i] = lerp(rig.elbow[i], elbow, up);
        rig.wrist[i] = lerp(rig.wrist[i], 0.0, up);
    }
}

fn lerp3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [lerp(a[0], b[0], t), lerp(a[1], b[1], t), lerp(a[2], b[2], t)]
}

/// One arm's part of an upper-body pose, `weight` of the way over what is
/// there; the torso's lean and turn go on top.
fn apply(rig: &mut Rig, side: Side, upper: &Upper, weight: f32) {
    let i = side.index();
    rig.shoulder[i] = lerp3(rig.shoulder[i], upper.shoulder, weight);
    rig.elbow[i] = lerp(rig.elbow[i], upper.elbow, weight);
    rig.wrist[i] = lerp(rig.wrist[i], upper.wrist, weight);
    if side == Side::Right {
        rig.lean += upper.lean * weight;
        rig.twist += upper.twist * weight;
    }
}

/// The head: where they are looking, inside the neck's reach, with the
/// torso's lean and turn taken back out so the eyes stay on what they look
/// at however the body moves under them.
fn head(pose: &Pose, rig: &mut Rig) {
    let tilt = match pose.arm {
        Some(Arm::Drink(t)) => mouth_raise(t) * 0.24,
        Some(Arm::Eat(t)) => 0.055 * bite(t),
        _ => 0.0,
    };
    let lying = pose.posture == Posture::Lying;
    let face_down = matches!(pose.posture, Posture::Swimming | Posture::Crawling);
    if pose.posture == Posture::Fallen {
        // Face down and not looking anywhere: the head let down from the
        // crawl's lift and turned onto its cheek, as the body goes slack.
        let slack = match pose.from {
            Some((_, t)) if t < 1.0 => smoothstep(t),
            _ => 1.0,
        };
        rig.head = [lerp(0.55, FALLEN_CHIN, slack), FRAC_PI_2 * slack];
        return;
    }
    rig.head[0] = if lying {
        // The chin a little to the chest: the back of the head on the
        // pillow, not in it.
        -0.12
    } else if face_down {
        // Lifted to look where they are going: a nod up, which on a body
        // face down turns the face from the ground toward the way ahead.
        0.55
    } else {
        (pose.pitch + rig.lean + tilt).clamp(-1.25, 1.3)
    };
    if lying || face_down {
        rig.head[1] = 0.0;
        return;
    }
    // **A look past the neck's reach turns the shoulders under it**, as far
    // as `SHOULDERS` -- the look over the shoulder a free look is
    // (`FREE_LOOK`). Without it a head turned a hundred degrees was a head
    // stopped at seventy and looking at something else.
    //
    // In the saddle the hips cannot come round after them, so the shoulders
    // go further on them (`SADDLE_TWIST`) -- the whole of a rider's look
    // over the shoulder.
    let shoulders = if pose.posture == Posture::Mounted { SADDLE_TWIST } else { SHOULDERS };
    //
    // **In the figure's own turn, which is the yaw's the other way round**:
    // the figure is faced by a turn of minus its yaw (`Figure::new`), and
    // the neck and the hips turn the same way it does, so a look a quarter
    // to the left of the body is a turn of minus a quarter on the neck. It
    // was handed the yaw's sign, and every head that glanced aside glanced
    // the other way -- unseen while the hips came round after it within a
    // neck's turn, and plain the moment a rider's could not: a rider
    // looking at somebody beside the horse showed them the back of their
    // head, and one drawing a bow off one side faced the other.
    let look = -pose.head_yaw;
    let wanted = look - rig.twist;
    let over = (wanted.abs() - NECK).clamp(0.0, shoulders);
    rig.twist += wanted.signum() * over;
    rig.head[1] = (look - rig.twist).clamp(-NECK, NECK);
}

/// How far a head turns on its neck, either way, in radians: a little under
/// a right angle. Past it the body turns too (`Animator`).
pub const NECK: f32 = 1.2;

/// How far the shoulders turn on the hips to carry a look further round
/// than the neck does, in radians.
pub const SHOULDERS: f32 = 0.55;

/// **How far a free look turns from the body** (`logic::free_look`): the
/// neck and the shoulders, a hundred degrees -- over the shoulder, never
/// behind. The player asked for it limited ("ограничив, чтобы игрок не
/// крутил 360"), and a limit that is the body's own reach is one nobody
/// sees the figure break.
pub const FREE_LOOK: f32 = NECK + SHOULDERS;

/// **How far a rider's shoulders turn on hips the saddle holds**, in
/// radians: fifty degrees, the number FirstPersonModel's `calculateBodyRot`
/// lets a rider's body come round from the horse after the head. Further
/// than `SHOULDERS` because on foot the hips follow a look and astride they
/// cannot -- the twist at the waist is all a rider has.
pub const SADDLE_TWIST: f32 = 0.87;

/// **How far a rider's look goes round from the horse's way**, either side:
/// the neck and the saddle's twist, a hundred and nineteen degrees -- over
/// the shoulder and a little behind, never through the back
/// (`Horseback::carry_look`). The figure's own reach, so a look the camera
/// is allowed is a look the figure others see can make.
pub const RIDER_LOOK: f32 = NECK + SADDLE_TWIST;

/// What a blow just taken does to the body: **the whole of it rocks back
/// from the blow**, and the part struck gives a little more -- a head snapped
/// back, an arm knocked down, a knee giving.
///
/// **One movement of the body, not a twitch of the limb.** It was the part
/// alone, thrown hard: an arm swung seven tenths of a radian, a knee kicked
/// six, and a blow on the chest threw *both* arms forward together. Two
/// people trading blows were two figures jerking their limbs where they
/// stood, and the one struck in the chest looked like the one shoving with
/// both hands -- the owner: "они лишь дрыгают ногами да руками, а
/// атакующий будто толкает двумя руками". The body is moved by the blow
/// now (`combat::KNOCKBACK`), and what the rig adds is the recoil: the
/// trunk leaning back off the hips, the head going with it, the arms
/// trailing, and the struck part's own share a third of what it was. The
/// struck player's own view jolts the same way (`logic::arms`).
fn flinch(pose: &Pose, rig: &mut Rig) {
    use primitive_shared::injury::Part;
    let Some((part, t)) = pose.flinch else { return };
    let t = t.clamp(0.0, 1.0);
    // Back fast, home slower: the first fifth of the flinch is the blow.
    let k = if t < 0.2 { smoothstep(t / 0.2) } else { 1.0 - smoothstep((t - 0.2) / 0.8) };
    rig.lean -= RECOIL * k;
    rig.head[0] -= 0.15 * k;
    for side in 0..2 {
        rig.shoulder[side][0] -= 0.12 * k;
    }
    match part {
        Part::Head => rig.head[0] -= 0.3 * k,
        Part::RightArm => rig.shoulder[0][0] -= 0.25 * k,
        Part::LeftArm => rig.shoulder[1][0] -= 0.25 * k,
        Part::RightLeg => rig.knee[0] += 0.25 * k,
        Part::LeftLeg => rig.knee[1] += 0.25 * k,
        Part::Torso => rig.lean -= 0.1 * k,
    }
}

/// How far a blow rocks the trunk back off the hips at the height of the
/// flinch, in radians: a seventh of a right angle, enough to be read from
/// across a clearing and not so much that a figure folds.
pub const RECOIL: f32 = 0.22;

/// The main angle of a joint, for the tests and the tools that ask "how far
/// is the arm up": a limb's forward swing at the shoulder or the hip, the
/// head's nod. See `Rig` for everything else.
#[cfg(test)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Joint {
    Head,
    ArmRight,
    ArmLeft,
    LegRight,
    LegLeft,
}

#[cfg(test)]
pub fn joint_angle(joint: Joint, pose: &Pose) -> f32 {
    let rig = rig(pose);
    match joint {
        Joint::Head => rig.head[0],
        Joint::ArmRight => rig.shoulder[0][0],
        Joint::ArmLeft => rig.shoulder[1][0],
        Joint::LegRight => rig.hip[0][0],
        Joint::LegLeft => rig.hip[1][0],
    }
}

/// What one frame tells the animator about somebody: what the snapshots say,
/// played back to this frame's moment.
#[derive(Debug, Clone, Copy)]
pub struct Drive {
    /// Where they are looking.
    pub look_yaw: f32,
    pub pitch: f32,
    /// How fast they are moving across the ground, world blocks a second, and
    /// up.
    pub velocity: glam::Vec2,
    pub rise: f32,
    pub on_ground: bool,
    pub posture: Posture,
    pub outfit: Outfit,
    /// Working what is in the hand (`Gesture::digging`).
    pub working: bool,
    /// A shield up, and a bow drawn 0..1 -- states, eased here.
    pub guard: bool,
    pub shield: Option<BlockId>,
    pub draw: f32,
    pub limp: f32,
    pub limp_left: bool,
    pub crouch: bool,
    pub skin: u8,
    /// **Looking about without turning** (`logic::free_look`): the head goes
    /// where the look does, as far as `FREE_LOOK`, and the body turns to
    /// `steer` -- the way the keys walk -- or, with no `steer`, stays where
    /// it is. Another player's client knows the flag (`PlayerState::free_look`)
    /// and not the steering, and holding the body still is what the player
    /// doing it sees their own body do.
    pub free_look: bool,
    pub steer: Option<f32>,
    /// **The horse under a rider**, if they are on one: the way it faces,
    /// and where its legs are in their stride, in whole strides. The hips
    /// face the horse's way exactly and the look turns the shoulders and the
    /// neck on them (`RIDER_LOOK`); the seat goes up and down to the horse's
    /// stride, not to a clock of the rider's own (`Seat`).
    pub seat: Option<Seat>,
}

/// The horse under a rider, as `Drive::seat` hands it to the animator.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Seat {
    pub yaw: f32,
    /// Where the horse's legs are in their stride, in whole strides, or
    /// nothing if the horse's clock is not known (the rider's own horse,
    /// drawn steady under the eye: `animal_model::Motion::steady`).
    pub stride: Option<f32>,
}

impl Default for Drive {
    fn default() -> Self {
        Drive {
            look_yaw: 0.0,
            pitch: 0.0,
            velocity: glam::Vec2::ZERO,
            rise: 0.0,
            on_ground: true,
            posture: Posture::Standing,
            outfit: Outfit::BARE,
            working: false,
            guard: false,
            shield: None,
            draw: 0.0,
            limp: 0.0,
            limp_left: false,
            crouch: false,
            skin: 0,
            free_look: false,
            steer: None,
            seat: None,
        }
    }
}

/// How fast, as a share of the way a second, the eased numbers follow what
/// they are told: the speed of the gait, the air, the crouch, the arms.
const SPEED_EASE: f32 = 10.0;
const AIR_EASE: f32 = 14.0;
const CROUCH_EASE: f32 = 8.0;
const ARMS_EASE: f32 = 12.0;
/// How fast the arm comes up into the work and goes back down: a fifth of a
/// second either way. It was a sixth of a second *after* a snapshot had
/// said so, and it is now the same on a frame the snapshot arrives.
const WORK_RAISE_PER_SEC: f32 = 7.0;
/// A landing's give, how long it takes to come back up, in seconds.
const LAND_SECONDS: f32 = 0.28;
/// How long a posture takes to settle into, in seconds.
const POSTURE_SECONDS: f32 = 0.25;
/// ...and dying, which is slower: a body going slack, not a person sitting
/// down. A quarter of a second from a crawl to a corpse read as a cut.
const DYING_SECONDS: f32 = 0.7;
/// How fast the body comes round to where the head is looking while
/// walking, a share of the way a second: briskly, because the feet are
/// going that way.
const BODY_FOLLOWS_WALKING: f32 = 9.0;

/// **Standing, the head turns first and the body only when it must.**
///
/// "поворот какой-то казуальный": the body used to ease toward every look
/// at two-tenths of the way a second, whatever the angle -- a glance of ten
/// degrees swung the whole figure ten degrees on its heels, at once and
/// without a step, a turntable rather than a person. Now a head turned less
/// than `TURN_FROM` turns alone; past it the body commits to a turn, eases
/// round at up to `TURN_RATE` until it is within `TURN_DONE` of the look,
/// and the feet step round under it (`Pose::shuffle`). The neck still drags
/// the body past its reach at once (`NECK`), because a head does not come
/// off.
///
/// Weighed: *the body always facing the look, as the camera does* -- the
/// figure everybody else sees spun with every flick of a mouse, the fault
/// this replaces at its worst; *a turn on a timer after the head has been
/// held aside a while* -- a player looking round at a wolf for half a second
/// is not turning to it, but one who has looked at it for that long is a
/// player whose body should already be coming round, and a timer cannot
/// tell the two apart where an angle can.
const TURN_FROM: f32 = 0.9;
const TURN_DONE: f32 = 0.08;
const TURN_EASE: f32 = 7.0;
const TURN_RATE: f32 = 4.0;

/// How many strides the feet take turning on the spot, a radian: a quarter
/// turn is about one, a step with each foot.
const SHUFFLE_STRIDES_PER_RADIAN: f32 = 0.6;
/// How fast the shuffle comes and goes, a share of the way a second.
const SHUFFLE_EASE: f32 = 10.0;

/// The short way round from one facing to another, in radians.
pub fn shortest_turn(from: f32, to: f32) -> f32 {
    let delta = (to - from).rem_euclid(TAU);
    if delta > PI {
        delta - TAU
    } else {
        delta
    }
}

/// **The clocks of one figure, stepped once a frame.**
///
/// Everything here is integrated by the frame's own `dt`: the stride by the
/// ground covered at the rate feet do not slide, a blow by its own length
/// fixed when it began, the digging rhythm by what is in the hand *now*. So a
/// change of tool changes how fast the next blow comes and never where this
/// one is, a late snapshot changes nothing at all, and a long frame moves
/// every clock by its own length and then hands the result to `shown`,
/// which will not let it jump.
#[derive(Debug, Clone, Default)]
pub struct Animator {
    body_yaw: Option<f32>,
    /// A turn on the spot under way: the body coming round to the head.
    turning: bool,
    shuffle: f32,
    phase: f32,
    speed: f32,
    backward: bool,
    air: f32,
    rise: f32,
    land: f32,
    was_down: bool,
    crouch: f32,
    posture: Option<Posture>,
    from: Option<(Posture, f32)>,
    work: f32,
    work_phase: f32,
    /// Where the work's blow is, given from outside for the next step
    /// (`lead_work`), instead of counted by the animator's own clock.
    work_clock: Option<f32>,
    /// A one-off under way: what, seconds into it, how long it lasts, how
    /// heavy what was in the hand when it began, and whether that was a spear
    /// -- a blow begun as a thrust is a thrust to the end of it.
    action: Option<(Action, f32, f32, f32, bool)>,
    guard: f32,
    draw: f32,
    shield: Option<BlockId>,
    flinch: Option<(primitive_shared::injury::Part, f32)>,
    age: f32,
    shown: Option<Rig>,
    drive: Option<Drive>,
}

/// How long a one-off lasts on a watcher's screen, with `held` in the hand.
///
/// **A blow is as long as it is in the hand of the player striking it**, or
/// `BLOW_SECONDS` if that is shorter -- see there.
pub fn gesture_seconds(action: Action, held: Option<BlockId>) -> f32 {
    match action {
        Action::Strike => crate::logic::hand::blow_seconds(held).max(BLOW_SECONDS),
        Action::Place => PLACE_SECONDS,
        Action::Eat => EAT_SECONDS,
        Action::Drink => DRINK_SECONDS,
        Action::Cast => crate::logic::hand::ROD_WHIP_SECONDS,
        Action::Loose => LOOSE_SECONDS,
        Action::Mow => MOW_SECONDS,
        Action::Throw => crate::logic::hand::HURL_SECONDS,
        Action::Nothing => 0.0,
    }
}

impl Animator {
    pub fn new() -> Self {
        Self::default()
    }

    /// **The work's blow put where somebody else's clock has it**, for the
    /// next `step`: `phase` 0..1 through it, the head down at
    /// `SWING_DOWN` -- `hand::IMPACT`, the same share. The player's own
    /// figure works on the hand's blow (`own_body::OwnBody::follow_hand`);
    /// everybody else's counts its own from the snapshot's dig.
    pub fn lead_work(&mut self, phase: f32) {
        self.work_clock = Some(phase);
    }

    /// A one-off has begun: the snapshot's count moved on. Its length and
    /// the weight of what it is struck with are fixed now, so a tool put
    /// away half way through does not move the arm to another blow's phase.
    pub fn begin(&mut self, action: Action, held: Option<BlockId>) {
        if action == Action::Nothing {
            return;
        }
        let spear = held.is_some_and(primitive_shared::types::is_weapon);
        self.action = Some((action, 0.0, gesture_seconds(action, held).max(1e-3), crate::logic::hand::heft(held), spear));
    }

    /// **Turned by what the body stands on**: a deck coming about turns the
    /// feet on it by as much, before the body is asked to follow the look.
    ///
    /// Without it a raft that swung through a quarter turn left the figure
    /// facing where it had faced -- the feet skating round on the planks, the
    /// legs then stepping round to catch up as if the player had turned on
    /// the spot -- because the body only ever follows the head, and the head
    /// had been carried round with the deck (`Riding::carry_player`) while
    /// the body had not. The owner: "игрок должен поворачиваться вместе с
    /// плотом".
    pub fn carried_round(&mut self, turn: f32) {
        if !turn.is_finite() || turn == 0.0 {
            return;
        }
        if let Some(body) = self.body_yaw.as_mut() {
            *body = (*body + turn).rem_euclid(std::f32::consts::TAU);
        }
    }

    /// A blow taken, somewhere.
    pub fn flinch(&mut self, part: primitive_shared::injury::Part) {
        self.flinch = Some((part, 0.0));
    }

    /// One frame.
    pub fn step(&mut self, dt: f32, drive: &Drive) {
        let dt = dt.max(0.0);
        let ease = |rate: f32| 1.0 - (-rate * dt).exp();
        self.age += dt;

        // The body turns toward the look, never letting the neck past its
        // reach: briskly on the move; standing, only once the head is well
        // round, and then with the feet (`TURN_FROM`). A free look turns the
        // body to the way the keys steer, or not at all (`Drive::free_look`).
        let body = self.body_yaw.get_or_insert(drive.look_yaw);
        let ground = drive.velocity.length();
        let target = if drive.free_look { drive.steer.unwrap_or(*body) } else { drive.look_yaw };
        let behind = shortest_turn(*body, target);
        let mut turned = if ground > STANDING {
            self.turning = false;
            behind * ease(BODY_FOLLOWS_WALKING)
        } else {
            if behind.abs() > TURN_FROM {
                self.turning = true;
            }
            if self.turning {
                let step = (behind * ease(TURN_EASE)).clamp(-TURN_RATE * dt, TURN_RATE * dt);
                if (behind - step).abs() < TURN_DONE {
                    self.turning = false;
                }
                step
            } else {
                0.0
            }
        };
        // Past the neck, the body is dragged round with the head -- past the
        // neck and the shoulders, for a free look.
        let reach = if drive.free_look { FREE_LOOK } else { NECK };
        let left = shortest_turn(*body + turned, drive.look_yaw);
        if left.abs() > reach {
            turned += left - left.signum() * reach;
        }
        // **Astride, the hips are the horse's**, at once and whatever the
        // look: the neck and the shoulders take the look on them
        // (`RIDER_LOOK`). They followed the look as a walker's do, and a
        // rider who glanced aside was drawn sitting the horse sideways with a
        // leg through its neck -- looking behind, sitting it backwards.
        if let Some(seat) = drive.seat {
            self.turning = false;
            turned = shortest_turn(*body, seat.yaw);
        }
        *body += turned;
        let body = *body;
        // The feet step round under a turn on the spot, a stride a turn's
        // worth, and stop when it does -- not a rider's, whose feet are in
        // the irons.
        let shuffling = self.turning && ground <= STANDING && drive.on_ground;
        self.shuffle += (f32::from(u8::from(shuffling)) - self.shuffle) * ease(SHUFFLE_EASE);
        if ground <= STANDING && drive.on_ground && drive.seat.is_none() {
            self.phase = (self.phase + turned.abs() * SHUFFLE_STRIDES_PER_RADIAN).rem_euclid(1.0);
        }

        // The gait, from the ground covered at the rate feet stay planted --
        // and backwards when the body is going the way its back faces.
        self.speed += (ground - self.speed) * ease(SPEED_EASE);
        let forward = glam::Vec2::new(body.cos(), body.sin());
        if ground > STANDING {
            self.backward = drive.velocity.dot(forward) < -0.3 * ground;
        }
        if matches!(drive.posture, Posture::Swimming) {
            self.phase = (self.phase + dt * swim_strokes_per_second(self.speed)).rem_euclid(1.0);
        } else {
            let moving_ground = if drive.on_ground { 1.0 } else { 0.0 };
            self.phase = (self.phase + self.speed * dt * cycles_per_block(self.speed) * moving_ground).rem_euclid(1.0);
        }
        // **A rider goes up and down to the horse's stride**, not to one of
        // their own (`Seat::stride`): the rise out of the saddle and the sway
        // at a walk read the phase, and on a clock of the rider's own they
        // came and went across the horse's bob -- a rider sinking into the
        // saddle as the back came up and floating off it as it went down.
        if let Some(stride) = drive.seat.and_then(|seat| seat.stride) {
            self.phase = stride.rem_euclid(1.0);
        }

        // Off the ground and back on it.
        let airborne = !drive.on_ground && matches!(drive.posture, Posture::Standing | Posture::Crouching);
        self.air += (f32::from(u8::from(airborne)) - self.air) * ease(AIR_EASE);
        self.rise += (drive.rise - self.rise) * ease(AIR_EASE);
        if drive.on_ground && !self.was_down && self.air > 0.3 {
            // A landing from a fall, not a step down: the harder, the more
            // the knees give, as far as a crouch.
            self.land = (-self.rise / 6.0).clamp(0.35, 1.0);
        }
        self.was_down = drive.on_ground;
        self.land = (self.land - dt / LAND_SECONDS).max(0.0);
        let crouch = f32::from(u8::from(drive.crouch));
        self.crouch += (crouch - self.crouch) * ease(CROUCH_EASE);

        // A posture is settled into, not jumped to -- except dying, which is
        // drawn by the body it leaves.
        if self.posture != Some(drive.posture) {
            // **Dying is eased into, from whatever the body was doing**; only
            // coming back from it is a cut, because that is a respawn
            // somewhere else. It was a cut both ways, and the crawl that went
            // before a death jumped to a body on its side.
            self.from = match (self.posture, drive.posture) {
                (Some(from), _) if from != Posture::Fallen => Some((from, 0.0)),
                _ => None,
            };
            self.posture = Some(drive.posture);
        }
        let settling = if drive.posture == Posture::Fallen { DYING_SECONDS } else { POSTURE_SECONDS };
        if let Some((_, t)) = self.from.as_mut() {
            *t += dt / settling;
        }
        self.from = self.from.filter(|(_, t)| *t < 1.0);

        // The work: up into it and down out of it, and the rhythm read off
        // what is in the hand now -- integrated, so a heavier pick picked up
        // mid-dig slows the next blow and does not jump this one.
        let held = (drive.outfit.holding != BLOCK_AIR).then_some(drive.outfit.holding);
        let wanted = f32::from(u8::from(drive.working));
        let step = WORK_RAISE_PER_SEC * dt;
        self.work += (wanted - self.work).clamp(-step, step);
        if let Some(phase) = self.work_clock.take() {
            self.work_phase = phase.rem_euclid(1.0);
        } else if self.work > 0.0 {
            self.work_phase = (self.work_phase + dt / crate::logic::hand::dig_seconds(held)).rem_euclid(1.0);
        } else {
            self.work_phase = 0.0;
        }

        if let Some((action, elapsed, length, heft, spear)) = self.action {
            let elapsed = elapsed + dt;
            self.action = (elapsed < length).then_some((action, elapsed, length, heft, spear));
        }

        let k = ease(ARMS_EASE);
        self.guard += (f32::from(u8::from(drive.guard)) - self.guard) * k;
        if drive.shield.is_some() {
            self.shield = drive.shield;
        }
        self.draw += (drive.draw.clamp(0.0, 1.0) - self.draw) * k;
        if let Some((part, t)) = self.flinch {
            let t = t + dt;
            self.flinch = (t < crate::logic::arms::FLINCH_SECONDS).then_some((part, t));
        }
        self.drive = Some(*drive);
    }

    /// **The horse under a rider, as it is drawn this frame**, after `step`:
    /// the hips put on its way and the seat on its stride at once, so the
    /// figure drawn is on the horse drawn and not on last frame's
    /// (`RemotePlayers::mount`). See `Drive::seat`.
    pub fn sit(&mut self, seat: Seat) {
        self.body_yaw = Some(seat.yaw);
        if let Some(stride) = seat.stride {
            self.phase = stride.rem_euclid(1.0);
        }
    }

    /// The moment the clocks are at, as a pose.
    pub fn pose(&self) -> Pose {
        let drive = self.drive.unwrap_or_default();
        let body = self.body_yaw.unwrap_or(drive.look_yaw);
        let held = (drive.outfit.holding != BLOCK_AIR).then_some(drive.outfit.holding);
        let rod = held.map(primitive_shared::types::block_kind) == Some(primitive_shared::types::BLOCK_FISHING_ROD);
        let arm = match self.action {
            Some((action, elapsed, length, _, spear)) => {
                let t = (elapsed / length).clamp(0.0, 1.0);
                match action {
                    Action::Strike if spear => Some(Arm::Thrust(t)),
                    Action::Strike => Some(Arm::Swing(t)),
                    Action::Place => Some(Arm::Place(t)),
                    Action::Eat => Some(Arm::Eat(t)),
                    Action::Drink => Some(Arm::Drink(t)),
                    Action::Cast => Some(Arm::Cast(t)),
                    Action::Loose => Some(Arm::Loose(t)),
                    Action::Mow => Some(Arm::Mow(t)),
                    Action::Throw => Some(Arm::Hurl(t)),
                    Action::Nothing => None,
                }
            }
            // **Working a spear is drawing it back to throw** (the client
            // says so while the throw is held, `frame::hands`): chopping with
            // one was what a watcher saw of a throw being wound up.
            None if self.work > 0.0 && held.is_some_and(primitive_shared::types::is_weapon) => Some(Arm::Poise(self.work)),
            // **Working a rod is drawing it back**, not chopping with it.
            None if self.work > 0.0 && rod => Some(Arm::Wind(self.work)),
            None if self.work > 0.0 => Some(Arm::Chop { phase: self.work_phase, raised: self.work }),
            None => None,
        };
        let heft = match self.action {
            Some((_, _, _, heft, _)) => heft,
            None => crate::logic::hand::heft(held),
        };
        Pose {
            yaw: body,
            head_yaw: shortest_turn(body, drive.look_yaw),
            pitch: drive.pitch,
            phase: self.phase,
            speed: self.speed,
            air: self.air,
            rise: self.rise,
            land: self.land,
            crouch: self.crouch,
            arm,
            heft,
            age: self.age,
            outfit: drive.outfit,
            posture: drive.posture,
            from: self.from,
            limp: drive.limp,
            limp_left: drive.limp_left,
            guard: self.guard,
            shield: self.shield.filter(|_| self.guard > 0.01),
            draw: self.draw,
            nocked: drive.draw > 0.0,
            flinch: self.flinch.map(|(part, t)| (part, t / crate::logic::arms::FLINCH_SECONDS)),
            backward: self.backward,
            skin: drive.skin,
            shuffle: self.shuffle,
        }
    }

    /// The body to draw this frame: the rig of `pose()`, moved toward from the
    /// last one drawn by no more than a frame may move it
    /// (`MAX_TURN_PER_FRAME`). The first frame is drawn as it is.
    pub fn shown(&mut self, dt: f32) -> Rig {
        let target = rig(&self.pose());
        let shown = match self.shown {
            Some(last) => last.toward(&target, dt),
            None => target,
        };
        self.shown = Some(shown);
        shown
    }
}

#[cfg(test)]
#[path = "player_pose_tests.rs"]
mod tests;
