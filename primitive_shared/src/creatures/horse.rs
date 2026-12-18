//! A horse under a rider: the body the rider's keys move, and the rules both
//! ends move it by.
//!
//! ## Why this is shared, and what it is the twin of
//!
//! **The raft's rower, said again on land** (`raft`, the client's `riding`,
//! the server's `rafts`). The rider's client moves its horse on the frame a
//! key is pressed, through [`step`]; the server moves *its* horse through the
//! same [`step`] with the reins the rider last sent (`ClientMessage::Rein`),
//! and the client eases its prediction toward the server's horse rather than
//! snapping to it. A rule written twice is a rule the two sides disagree
//! about, and a horse the client gallops one way and the server another is a
//! horse that rubber-bands on every snapshot.
//!
//! What the server does *not* do is take the rider's word for where they
//! are. The rider is put on the server's horse every tick (the saddle,
//! [`RIDER_LIFT`] above its back), exactly as a rower is put on the seat of
//! the server's raft -- so a modified client can send whatever reins it likes
//! and still only ever goes where a horse can go. The anti-cheat's part is the
//! rider's own transforms, which it still reads with a mounted allowance
//! (`anticheat::Mount`): a galloping rider is inside it, a flying one is not.
//!
//! ## The decision a horse is
//!
//! **Distance and weight, for a mouth and a roof.** On foot a player walks at
//! four blocks a second and carries ninety kilos; on a horse they cross the
//! plain at eleven and the saddlebags carry the ore home. What that costs is
//! everything a horse needs: a gallop spends its wind ([`GALLOP_SECONDS`]),
//! the load in the bags slows it ([`load_factor`]), a hungry horse will not
//! gallop at all and a horse kept out in the rain loses condition
//! (`husbandry`), and a river is a slow swim ([`SWIMMING`]) where a ford is a
//! wade ([`WADING`]).
//! A horse is the fastest way anywhere that has grass and a ford -- and the
//! slowest way up a mountain, because a slope takes its pace a step at a time
//! ([`CLIMB_KEEPS`]).

use serde::{Deserialize, Serialize};

use crate::fluid;
use crate::geometry::block_box;
use crate::types::{is_liquid, BlockId, BLOCK_AIR};

// ---- the tack byte (`EntityKind::Animal::tack`) ----

/// Wearing a saddle.
pub const TACK_SADDLE: u8 = 1;
/// Wearing saddlebags.
pub const TACK_BAGS: u8 = 2;
/// Somebody is on it.
pub const TACK_RIDDEN: u8 = 4;
/// Tame: a halter on its head, which is what tells a player's horse from a
/// wild one across a field.
pub const TACK_HALTER: u8 = 8;
/// The stallion of a wild herd (the server's `stallion`): drawn with the
/// heavier neck and the darker mane, because the herd's keeper is the one a
/// player should be able to pick out.
pub const TACK_STALLION: u8 = 16;
/// **A sheep whose fleece is not ready for the knife** (`husbandry::Keeping::
/// fleece_ready`): drawn close-cropped, in the hide under the wool.
///
/// On the tack byte although a sheep wears no tack, because the byte is on
/// every animal already and a sheep's is otherwise always nought: a second
/// field on `EntityKind::Animal` for one bit of one species would be a
/// protocol change for nothing. It was invisible before -- a sheep sheared
/// yesterday looked exactly like one ready today, so the only way to find
/// the one to shear was to try the knife on each. Shown until the coat is
/// *ready*, not until it is a little grown, because "which of these can I
/// shear" is the question the picture answers.
pub const TACK_SHORN: u8 = 32;

/// **A fox with something in its jaws**: the kill it is taking away, or meat
/// it took off the ground (the server's `woods::Carried`). The fox's bit, on
/// the byte every animal carries for the horse's sake, read before the byte
/// is narrowed to the horse's as the sheep's is -- see `TACK_SHORN`. What it
/// buys a player is the sight of the grouse going off into the wood, which is
/// the one chance to get it back.
pub const TACK_CARRYING: u8 = 64;

// ---- the gaits ----

/// Blocks a second at a walk: under a walking player, the pace of a horse
/// that is being led or picking its way.
pub const WALK: f32 = 3.0;
/// At a trot: a little under a sprinting player, and a pace the horse holds
/// all day ([`STAMINA_BACK_TROTTING`] is more than nothing).
pub const TROT: f32 = 6.0;
/// **At a gallop: well over anything on foot in this world**, the bear
/// included (`Species::run_speed`, 7.0), which is the one number that makes
/// a horse a way out as well as a way across. Paid for in wind.
pub const GALLOP: f32 = 11.0;

/// Seconds of gallop in a fresh, well-kept horse.
///
/// **Half a minute, then a trot.** Three hundred blocks at a gallop is a
/// long way to be chased and a short way to cross a country, so the gallop is
/// something a rider *spends* -- on the wolves, on the last stretch home --
/// and the trot is how distance is covered. Longer and the trot would never be
/// chosen; shorter and the gallop would be a sprint key with a horse drawn
/// round it.
pub const GALLOP_SECONDS: f32 = 30.0;
/// Wind back a second at a walk or standing.
pub const STAMINA_BACK_WALKING: f32 = 0.5;
/// ...and at a trot, a little: a trot is the pace a horse *rests* at on the
/// move, which is what makes it the pace a journey is made at.
pub const STAMINA_BACK_TROTTING: f32 = 0.15;
/// What a jump costs in wind, in seconds of gallop.
pub const JUMP_COST: f32 = 1.0;
/// Wind a blown horse needs back before it will gallop again.
///
/// **Three seconds, so blown means blown.** Without it a horse whose wind
/// ran out galloped again the moment a tenth of a second came back, and a
/// rider holding the gallop got a horse lurching between a trot and a gallop
/// five times a second -- the gauge flickering at empty rather than a horse
/// that has to be walked.
pub const GALLOP_RESUME: f32 = 3.0;

// ---- how it answers the reins ----
//
// **"Её управление слишком казуальное."** The horse got up to any pace at
// five blocks a second a second and pulled up from a gallop at nine, from
// whatever the key said that frame; it spun on the spot at seventy degrees a
// second and turned at a trot about as tight as at a walk. Every answer was
// right and every one came at once, which is a vehicle. What a horse is
// instead is a body with its own momentum that the rider *asks*, and three
// things say so here, each a decision rather than a delay:
//
// * **It goes up a gait at a time** ([`gait_acceleration`]): into a walk at
//   once, into a trot over a second, and the gallop is built over two more
//   -- so a rider who wants to be at full stretch at the ford starts asking
//   before it, and one fleeing a bear has a moment to have seen it coming.
// * **It comes down by being asked** ([`EASE_DOWN`], [`REIN_IN`]): reins let
//   go, it drops through its gaits over a dozen blocks; pulled up with the
//   back key, in half that. Only standing does the back key back it, at a
//   creep ([`BACKING`]). The gate is a choice of where to start slowing.
// * **The faster, the wider** ([`turn_radius`]): a walk turns inside a
//   block and a half, a trot inside four, a gallop needs twelve -- so a
//   galloping horse cannot be swung round in a lane, and the rider who has
//   to turn short comes down to a walk first, which is what a rider does.
//   On the spot it turns slowly, a leg at a time ([`TURN_STANDING`]).
//
// Weighed against two others:
//
// * *Gaits stepped by key presses* -- a tap of forward up a gait and a tap
//   of back down one, the horse holding its pace with no key down --
//   rejected: the walk, trot and gallop each already have a key a rider
//   holds (`Horseback::reins_from_keys`) and a phone's stick has them in
//   its push and its rim, and a horse that kept galloping when the hand let
//   go of everything would be the one thing here that does not stop when
//   nobody asks it anything.
// * *Speed shed in a hard turn* (a gallop held at full lock slowing itself)
//   -- rejected for now: with the radius it is a second way of saying the
//   same thing, and the one a rider cannot see coming; the radius is seen
//   in the line the horse draws.
//
// What is kept is that the answer *starts* at once: the first frame of a
// push is a horse leaning into it, never a horse ignoring it -- the rider is
// never waiting on the horse to begin, only on the horse to arrive.

/// How fast it gets up to a walk, in blocks a second a second: under a
/// second from a stand, because a horse that would not step off at once
/// would be a key that did not work.
pub const ACCEL_WALK: f32 = 4.0;
/// ...from a walk up to a trot: a second.
pub const ACCEL_TROT: f32 = 3.0;
/// ...and from a trot into a full gallop: two seconds, the gallop built
/// stride by stride. Nought to eleven is three and three quarter seconds,
/// a little over twenty blocks of ground.
pub const ACCEL_GALLOP: f32 = 2.5;
/// How fast it comes down by itself, reins let go or a lower gait asked
/// for: a gallop to a stand in under three seconds, about fifteen blocks.
pub const EASE_DOWN: f32 = 4.0;
/// ...and pulled up with the back key: half the ground.
pub const REIN_IN: f32 = 8.0;
/// Its pace backing, in blocks a second: a step at a time.
pub const BACKING: f32 = 1.2;
/// How fast backing comes on and goes off.
pub const BACKING_EASE: f32 = 1.5;
/// Under this, blocks a second, the back key backs it rather than pulls it
/// up: **only from a stand**, because a horse is not put into reverse.
pub const BACKS_UNDER: f32 = 0.3;

/// How fast it is getting up to pace at `speed` blocks a second: see
/// [`ACCEL_WALK`] and the note above it.
pub fn gait_acceleration(speed: f32) -> f32 {
    let speed = if speed.is_finite() { speed.abs() } else { 0.0 };
    if speed < WALK - 0.05 {
        ACCEL_WALK
    } else if speed < TROT - 0.05 {
        ACCEL_TROT
    } else {
        ACCEL_GALLOP
    }
}

/// How fast it turns standing, in radians a second: under sixty degrees.
///
/// **A standing horse turns about its forehand, a leg at a time**, and it
/// used to turn at the walking rate from a standstill -- a horse spun on the
/// spot at a hundred and forty degrees a second, which is a turret and not an
/// animal. Under the walk's rate, so the turn a horse makes best is the one it
/// makes moving, which is where a rider steers it.
pub const TURN_STANDING: f32 = 1.0;
/// The tightest circle it walks, in blocks across from its middle.
pub const RADIUS_WALK: f32 = 1.5;
/// ...trots,
pub const RADIUS_TROT: f32 = 4.0;
/// ...and gallops. **A horse turns wide**, and at eleven blocks a second it
/// has to: a rider who could spin a galloping horse on the spot would be
/// steering a cursor.
pub const RADIUS_GALLOP: f32 = 12.0;

/// The tightest circle a horse going `speed` blocks a second can turn on,
/// in blocks: [`RADIUS_WALK`] at a walk and under, out to [`RADIUS_TROT`]
/// at a trot and [`RADIUS_GALLOP`] at a gallop, in a straight line between.
pub fn turn_radius(speed: f32) -> f32 {
    let speed = if speed.is_finite() { speed.abs() } else { 0.0 };
    if speed <= WALK {
        RADIUS_WALK
    } else if speed <= TROT {
        RADIUS_WALK + (RADIUS_TROT - RADIUS_WALK) * (speed - WALK) / (TROT - WALK)
    } else {
        let past = ((speed - TROT) / (GALLOP - TROT)).min(1.0);
        RADIUS_TROT + (RADIUS_GALLOP - RADIUS_TROT) * past
    }
}
/// How fast a turn comes on, in radians a second a second.
///
/// **A turn is a weight shifted, not a wheel turned.** The yaw used to answer
/// the rein on the frame it was asked: the turn key down, and the horse was
/// turning at its whole rate that instant; let go, and it was straight that
/// instant -- which is a car's steering, the owner's word for it. Eight brings
/// a walking horse to its full turn in a quarter of a second and a galloping
/// one in an eighth, short enough that a rider is never waiting on it and long
/// enough that a tap of the key is a lean rather than a jolt.
pub const TURN_EASE: f32 = 8.0;
/// ...and how fast it goes off: quicker, because a horse straightens sooner
/// than it bends. At a walk the turn carries on a dozen degrees past the
/// rider's letting go, at a gallop a couple; slower than this and a rider
/// lining up on a gate overshoots it every time.
pub const TURN_SETTLE: f32 = 14.0;

/// The most a horse going `speed` blocks a second turns, in radians a
/// second: [`TURN_STANDING`] at a stand, up to a walk's circle
/// ([`RADIUS_WALK`]) at a walk, and past it whatever keeps it on its circle
/// ([`turn_radius`]) -- the speed over the radius.
///
/// **Speed decides it, both ways.** A horse that is barely moving has no
/// stride to turn on, and one at full stretch has too much ground going under
/// it to turn tightly; the walk is where it is handiest, which is why a rider
/// comes down to one for a gate.
pub fn turn_rate(speed: f32) -> f32 {
    let speed = if speed.is_finite() { speed.abs() } else { 0.0 };
    if speed <= WALK {
        let walking = WALK / RADIUS_WALK;
        TURN_STANDING + (walking - TURN_STANDING) * (speed / WALK)
    } else {
        speed / turn_radius(speed)
    }
}
/// How much of any sideways slide is gone each second: the hooves grip.
pub const GRIP: f32 = 10.0;

/// How high a jump lifts its feet, in blocks: a block and a bit, so a
/// one-block wall or bank is cleared and a two-block wall is not.
///
/// **A block and a third, and it was a block and a quarter.** The country
/// is laid in lips: turf three quarters high beside a whole block of rock or
/// turf is a rise of a block and a quarter, and a jump of exactly that
/// reaches the top with nothing to spare -- floating-point nothing, so the
/// forelegs met the face at the top of every jump and a ridden horse stood
/// at a boulder in a meadow, jumping, for as long as the rider held the key.
/// A wall two blocks over that lip is still a wall
/// (`a_horse_standing_on_a_lip_jumps_onto_the_block_beside_it_at_any_frame_rate`).
pub const JUMP_HEIGHT: f32 = 1.35;
/// Gravity, the animals' own (the server's `logic::animals::GRAVITY`).
pub const GRAVITY: f32 = -22.0;
/// The fastest it falls.
pub const TERMINAL: f32 = -30.0;
/// The highest rise it walks up without a jump, in blocks.
///
/// **A block, like every animal here** (`logic::animals::STEP_HEIGHT`): the
/// ground in this world is a staircase, and a horse that needed a jump for
/// every step of a hillside would be a jump key held down all the way up a
/// hill. What a step costs instead is pace -- see [`CLIMB_KEEPS`].
pub const STEP_UP: f32 = 1.05;
/// What is left of its pace after walking up a step.
///
/// **This is the slope.** Each block of rise takes a third of the speed off,
/// so a gallop up a hill is a trot by the third step and a walk by the fifth,
/// and a horse that is asked to gallop up it spends wind it does not turn
/// into ground. A jump does not pay this: that is what a jump is for.
///
/// **A block of rise, not a step of any height.** It was taken whole at
/// every step, and the generator lays its slopes a quarter of a block at a
/// time: a hill of lips cost a horse its third four times a block, so a
/// gallop up the gentlest rise lurched -- a third off, two seconds to get
/// it back, a third off -- and the pace and the legs shuddered with it.
/// Charged by the rise (`CLIMB_KEEPS` to the power of it), four quarters
/// cost what one block does.
pub const CLIMB_KEEPS: f32 = 0.65;

/// Water deeper than this, bed to surface, and a horse in it swims.
///
/// **A ford is waded and a river is swum.** It used to be a river refused:
/// water past this was a bank the horse stopped at the edge of whatever the
/// rider asked, so that a river was a detour to a ford or the raft. "Лошадь
/// в воде не работает никак" -- and the generator's rivers and lakes are
/// nearly all deeper than a horse's belly, so in a world as it is made the
/// refusal was every water there is, and a horse that would not go into any
/// of it read as a horse that did not work. A river is still a decision,
/// made by the pace: at [`SWIMMING`] a crossing a raft makes in seconds
/// takes a horse the best part of a minute, and the ford a little way
/// along the bank is waded at half a trot ([`WADING`]).
pub const SWIMS_DEEPER: f32 = 1.1;
/// How far under the surface a swimming horse's hooves are, in blocks: its
/// back -- the saddle, [`RIDER_LIFT`] over them -- at the surface, the head
/// and neck out, the rider in the water to the seat and no further.
pub const DRAFT: f32 = 0.95;
/// Its pace wading, as a fraction.
pub const WADING: f32 = 0.45;
/// Its pace swimming, in blocks a second.
pub const SWIMMING: f32 = 1.2;
/// **How far above its floating hooves a swimming horse gets out**, in
/// blocks: the draft and half a block, a bank half a block over the water.
///
/// A swimming horse is not on the ground, and the step up was only ever
/// tried from the ground -- so a horse that swam was a horse that stayed in
/// the water, its hooves under the surface and the bank a block and more
/// above them, swimming along the foot of it for good. Out of the water a
/// horse puts its fores on the bank and heaves itself up, which is a step
/// from where it floats.
pub const SWIM_CLIMB: f32 = DRAFT + 0.5;

/// Half its footprint, in blocks: `Species::Horse.width()` over two.
pub const HALF_WIDTH: f32 = 0.4;
/// Its collider's height: `Species::Horse.height()`.
pub const HEIGHT: f32 = 1.6;
/// **Where a rider's feet are put, above the horse's**: the saddle is at
/// about a block and a half, and a seated figure's hips are
/// `player_model::SEAT_DROP` under a standing one's. A rider's position is
/// therefore the horse's plus this, and the eye is where a seated eye is
/// above that -- a little over two blocks up, which is half of what a horse
/// is for on a plain.
pub const RIDER_LIFT: f32 = 0.95;
/// How far a player may be from a horse and still get on it, in blocks,
/// measured by the server from where it has them to the horse's middle.
pub const MOUNT_REACH: f32 = 3.0;

// ---- the bags ----

/// Slots in a pair of saddlebags.
///
/// **Twelve, not forty.** A chest's forty on a horse would make the horse a
/// chest that walks, and then the trip is made once; twelve stacks is a
/// trip's ore and some food, and the weight ([`load_factor`]) is what
/// decides how much of it the horse carries at a pace worth riding.
pub const BAGS_SLOTS: usize = 12;
/// Kilos in the bags a horse carries without noticing.
pub const EASY_LOAD_KG: f32 = 40.0;
/// Kilos at which it is down to a walk, whatever it is asked.
///
/// A hundred and sixty: half as much again as a person can move under at
/// all (`load::CARRY_CAPACITY_KG`), and four times what they can carry at a
/// walk without stopping, so a laden horse still brings home more than its
/// rider could -- slowly.
pub const HEAVY_LOAD_KG: f32 = 160.0;

/// How much of its pace a horse keeps under `kg` in its bags: one up to
/// [`EASY_LOAD_KG`], then down in a straight line to a walk's share of a
/// gallop at [`HEAVY_LOAD_KG`].
///
/// **Pace, and not a refusal.** A horse that would not move at a hundred and
/// sixty-one kilos would be an inventory rule with a horse drawn round it; a
/// horse at a walk under a load of copper is a choice about how much copper.
pub fn load_factor(kg: f32) -> f32 {
    if !kg.is_finite() || kg <= EASY_LOAD_KG {
        return 1.0;
    }
    let floor = WALK / GALLOP;
    let over = ((kg - EASY_LOAD_KG) / (HEAVY_LOAD_KG - EASY_LOAD_KG)).clamp(0.0, 1.0);
    1.0 - over * (1.0 - floor)
}

/// What a kept horse wears and carries, and how far its breaking has got.
///
/// **The server's to keep and the save file's to hold** (the herd file's
/// `KeptRecord`), here rather than on the server so the rules that read it --
/// what the tack byte says, what the bags weigh, what a dead horse leaves --
/// are one set of rules for both ends and the tests.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Gear {
    /// A saddle on its back. Without one a broken horse carries a rider at a
    /// walk and a trot and is never asked to gallop: bareback at eleven blocks
    /// a second is a rider on the ground.
    pub saddle: bool,
    /// Its saddlebags and what is in them, if it wears a pair. An inventory
    /// of the pack's shape, of which only the first [`BAGS_SLOTS`] are ever
    /// filled (the server's `Roles::Bags`).
    pub bags: Option<crate::inventory::Inventory>,
    /// Times it has been got on while gentled, for `husbandry::thrown`.
    pub rides: u8,
}

impl Gear {
    /// The `TACK_*` bits it shows, without the rider, halter or stallion,
    /// which are not gear.
    pub fn tack(&self) -> u8 {
        (if self.saddle { TACK_SADDLE } else { 0 }) | (if self.bags.is_some() { TACK_BAGS } else { 0 })
    }

    /// Kilos in the bags.
    pub fn load_kg(&self) -> f32 {
        self.bags.as_ref().map_or(0.0, |bags| bags.total_weight())
    }

    /// What it leaves on the ground when it dies: the saddle, the bags, and
    /// everything that was in them.
    ///
    /// **All of it, and not a share.** The load is the thing the player
    /// risked by leaving the horse where a pack could reach it, and a horse
    /// that took half the copper with it into the grass would be a tax on
    /// dying rather than a loss somebody can go back for -- which is the
    /// bargain a player's own body already keeps (the bones).
    ///
    /// **Each as `(block, count, damage)`, the stack's whole word.** It was
    /// `(block, count)`, and the word is three facts (`Stack::damage`): a
    /// worn axe carried in the bags came out of a dead horse unworn, a
    /// fine-made knife came out plain, and a jug of milk came out an empty
    /// jug.
    pub fn left_behind(&self) -> Vec<(BlockId, u32, u32)> {
        let mut left = Vec::new();
        if self.saddle {
            left.push((crate::types::BLOCK_SADDLE, 1, 0));
        }
        if let Some(bags) = &self.bags {
            left.push((crate::types::BLOCK_SADDLEBAGS, 1, 0));
            left.extend(bags.slots().iter().flatten().map(|stack| (stack.block, stack.count, stack.damage)));
        }
        left
    }
}

/// What the rider is asking for.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Reins {
    /// -1 (backing) to 1 (on).
    pub forward: f32,
    /// -1 (left) to 1 (right).
    pub turn: f32,
    /// The pace asked for while `forward` is held. See [`Gait`].
    pub gait: Gait,
    /// Jump, if it has its feet under it.
    pub jump: bool,
}

impl Reins {
    /// Nobody asking for anything: it stands.
    pub const SLACK: Reins = Reins { forward: 0.0, turn: 0.0, gait: Gait::Walk, jump: false };

    /// The same, within what a rider's hands can ask. Off a socket, for the
    /// reason `raft::Oars::clamped` gives: a forward of ten is a horse at a
    /// hundred blocks a second.
    pub fn clamped(self) -> Reins {
        let tame = |v: f32| if v.is_finite() { v.clamp(-1.0, 1.0) } else { 0.0 };
        Reins { forward: tame(self.forward), turn: tame(self.turn), gait: self.gait, jump: self.jump }
    }
}

/// How fast the rider has asked it to go.
///
/// Three, and the rider picks: the walk key held with the sneak key walks, on
/// its own trots, with the sprint key gallops. **Three rather than a speed
/// that rises the longer the key is held**, because each is a different
/// promise -- the walk is quiet, the trot is free, the gallop costs wind --
/// and a rider has to be able to *choose* which one they are making.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Gait {
    #[default]
    Walk,
    Trot,
    Gallop,
}

impl Gait {
    /// Its pace, in blocks a second.
    pub fn speed(self) -> f32 {
        match self {
            Gait::Walk => WALK,
            Gait::Trot => TROT,
            Gait::Gallop => GALLOP,
        }
    }

    /// One byte on the wire.
    pub fn to_wire(self) -> u8 {
        self as u8
    }

    /// ...and back; anything unknown is a walk, the one reading that cannot
    /// run a horse into a river.
    pub fn from_wire(byte: u8) -> Gait {
        match byte {
            1 => Gait::Trot,
            2 => Gait::Gallop,
            _ => Gait::Walk,
        }
    }
}

/// A horse's body while somebody rides it: where it is and how it moves.
///
/// `x`, `y`, `z` are its feet, at the middle of its footprint, in `f64` for
/// the reason every body here is (`raft::Body`, the server's `Animal`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Mount {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    /// Which way its nose points, in the `Camera::forward` convention.
    pub yaw: f32,
    pub vx: f32,
    pub vy: f32,
    pub vz: f32,
    pub on_ground: bool,
    /// Seconds of gallop left.
    pub wind: f32,
    /// How fast it is turning now, in radians a second: what the rein eases
    /// toward ([`TURN_EASE`]) rather than sets. Defaulted on reading, so a
    /// body written before it existed is a horse going straight.
    #[serde(default)]
    pub turning: f32,
}

/// What the horse brings to a ride that is not the ride itself: how much
/// wind it has at best, whether it will gallop, and what it carries.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Fettle {
    /// Its most wind, in seconds of gallop: [`GALLOP_SECONDS`] for a horse in
    /// condition, less for one that has gone without (`husbandry`).
    pub most_wind: f32,
    /// Whether it will gallop at all: a hungry horse will not.
    pub will_gallop: bool,
    /// Kilos in its bags.
    pub load_kg: f32,
}

impl Fettle {
    /// A fresh horse with empty bags.
    pub const FRESH: Fettle = Fettle { most_wind: GALLOP_SECONDS, will_gallop: true, load_kg: 0.0 };

    /// Off a socket: in range, and a number.
    pub fn clamped(self) -> Fettle {
        let most_wind = if self.most_wind.is_finite() { self.most_wind.clamp(0.0, GALLOP_SECONDS) } else { 0.0 };
        let load_kg = if self.load_kg.is_finite() { self.load_kg.max(0.0) } else { 0.0 };
        Fettle { most_wind, will_gallop: self.will_gallop, load_kg }
    }
}

impl Mount {
    /// Standing still where it is.
    pub fn standing(x: f64, y: f64, z: f64, yaw: f32, wind: f32) -> Mount {
        Mount { x, y, z, yaw, vx: 0.0, vy: 0.0, vz: 0.0, on_ground: true, wind, turning: 0.0 }
    }

    /// Its speed over the ground, in blocks a second.
    pub fn speed(&self) -> f32 {
        self.vx.hypot(self.vz)
    }

    /// Where a rider's feet are.
    pub fn saddle(&self) -> [f64; 3] {
        [self.x, self.y + f64::from(RIDER_LIFT), self.z]
    }

    /// The unit vector its nose points along, as (x, z).
    #[inline]
    pub fn forward(&self) -> (f32, f32) {
        let (sin, cos) = self.yaw.sin_cos();
        (cos, sin)
    }

    /// Everything about it is a number, checked on anything off a socket.
    pub fn is_sane(&self) -> bool {
        self.x.is_finite()
            && self.y.is_finite()
            && self.z.is_finite()
            && [self.yaw, self.vx, self.vy, self.vz, self.wind, self.turning].iter().all(|v| v.is_finite())
    }
}

/// Whether a horse's box fits with its feet at this point: nothing solid
/// anywhere in it.
///
/// **A cell nobody has loaded is solid.** On the server that stops a horse at
/// the edge of the world anyone has seen, and on the client it stops the
/// prediction there rather than galloping it into terrain the server will
/// then find it inside -- the raft's rule (`raft::fits`).
pub fn fits<F>(x: f64, y: f64, z: f64, block: &F) -> bool
where
    F: Fn(i32, i32, i32) -> Option<BlockId>,
{
    box_clear(x, z, HALF_WIDTH, y, y + f64::from(HEIGHT), block)
}

/// **Where the top of a rider's head is, over the horse's hooves**: the
/// seat (`animal_model::saddle_top`, a block and a half), a seated eye over
/// it (`posture::SEATED_EYE`) and the crown of the head over that. Pinned
/// against the drawn rider by the client's
/// `a_riders_head_is_inside_the_height_the_horse_keeps_clear_for_it`.
pub const RIDER_HEAD: f32 = 2.55;
/// Half the width of the rider's head and shoulders, the column over the
/// horse's back that has to be clear for them.
pub const RIDER_HALF_WIDTH: f32 = 0.25;

/// Whether a rider's head and shoulders have room over a horse standing
/// here: the column over its back up to `RIDER_HEAD`.
///
/// **Separate from `fits`, and asked only of a move.** The horse's own box
/// is the horse; a rider made part of it would make a horse mounted in a
/// low stable a horse that does not fit where it stands, and `step` freezes
/// one of those -- "лошадь не двигается вообще" was that once already. So a
/// horse may not carry its rider *into* a lintel (`step`), and one mounted
/// under a roof still walks out from under it.
///
/// Without it the horse fitted a door two blocks high, being a block and
/// six tenths, and its rider's head went into the wall over it: the eye in
/// the stone, and through the stone the caves under the world.
pub fn rider_clear<F>(x: f64, y: f64, z: f64, block: &F) -> bool
where
    F: Fn(i32, i32, i32) -> Option<BlockId>,
{
    box_clear(x, z, RIDER_HALF_WIDTH, y + f64::from(HEIGHT), y + f64::from(RIDER_HEAD), block)
}

/// Whether a box `half` either side of (x, z), from `bottom` to `top`, has
/// nothing solid in it. `fits` and `rider_clear` both.
fn box_clear<F>(x: f64, z: f64, half: f32, bottom: f64, top: f64, block: &F) -> bool
where
    F: Fn(i32, i32, i32) -> Option<BlockId>,
{
    let y = bottom;
    let lo = [x - f64::from(half), y, z - f64::from(half)];
    let hi = [x + f64::from(half), top, z + f64::from(half)];
    for cx in lo[0].floor() as i32..=(hi[0] - 1e-6).floor() as i32 {
        for cz in lo[2].floor() as i32..=(hi[2] - 1e-6).floor() as i32 {
            for cy in (lo[1] + 1e-6).floor() as i32 - 1..=(hi[1] - 1e-6).floor() as i32 {
                let Some(cell) = block(cx, cy, cz) else {
                    return false;
                };
                // Asked in the cell's own frame, for
                // `geometry::for_each_block_box_f64`'s reason: a box built out
                // in the world has no halves left far away.
                let Some((bl, bh)) = block_box(cell, 0, 0, 0) else {
                    continue;
                };
                let (ox, oy, oz) = (f64::from(cx), f64::from(cy), f64::from(cz));
                let overlaps = |l: f64, h: f64, bl: f32, bh: f32, o: f64| l < o + f64::from(bh) - 1e-4 && h > o + f64::from(bl) + 1e-4;
                if overlaps(lo[0], hi[0], bl[0], bh[0], ox)
                    && overlaps(lo[1], hi[1], bl[1], bh[1], oy)
                    && overlaps(lo[2], hi[2], bl[2], bh[2], oz)
                {
                    return false;
                }
            }
        }
    }
    true
}

/// How deep the water is over a horse's hooves standing at this point, in
/// blocks: nought on dry ground.
///
/// Read off the column at the middle of its footprint, to the drawn surface
/// (`fluid::surface_height_with_above`) -- the same line the mesher draws and
/// the swimmer swims at, so the depth a horse refuses is the depth a player
/// can see.
pub fn water_over<F>(x: f64, y: f64, z: f64, block: &F) -> f32
where
    F: Fn(i32, i32, i32) -> Option<BlockId>,
{
    let (ix, iz) = (x.floor() as i32, z.floor() as i32);
    // A hair up, because hooves resting on a bed are at a whole number and
    // the settling that put them there can leave them a hair under it.
    let foot = (y + 0.05).floor() as i32;
    let mut surface = None;
    for cy in foot..foot + 4 {
        let here = block(ix, cy, iz).unwrap_or(BLOCK_AIR);
        if !is_liquid(here) {
            break;
        }
        let above = block(ix, cy + 1, iz).unwrap_or(BLOCK_AIR);
        surface = Some(cy as f64 + f64::from(fluid::surface_height_with_above(here, above)));
    }
    surface.map_or(0.0, |top| (top - y).max(0.0) as f32)
}

/// How deep the water is in the column at this point, bed to surface, looking
/// round `near_y`: nought where there is none.
///
/// **The whole column, and not what is over the hooves**, because the bank of
/// a river is higher than its water: a horse standing on the grass has no
/// water over its hooves at the edge, and a rule that measured from its feet
/// walked it off the bank into a river over its head.
pub fn water_depth<F>(x: f64, near_y: f64, z: f64, block: &F) -> f32
where
    F: Fn(i32, i32, i32) -> Option<BlockId>,
{
    let (ix, iz) = (x.floor() as i32, z.floor() as i32);
    let top = near_y.floor() as i32 + 1;
    for cy in (top - 3..=top).rev() {
        let here = block(ix, cy, iz).unwrap_or(BLOCK_AIR);
        if !is_liquid(here) {
            continue;
        }
        let above = block(ix, cy + 1, iz).unwrap_or(BLOCK_AIR);
        let surface = cy as f32 + fluid::surface_height_with_above(here, above);
        let mut bed = cy;
        while bed > cy - 8 && block(ix, bed - 1, iz).is_some_and(is_liquid) {
            bed -= 1;
        }
        return surface - bed as f32;
    }
    0.0
}

/// **Whether a horse at this point is swimming**: in the water, over a
/// column deeper than [`SWIMS_DEEPER`]. By the column, bed to surface, and
/// not by the water over its hooves, because a swimming horse floats -- its
/// hooves held [`DRAFT`] under the surface -- and a rule that measured the
/// water over them would put it back on its feet the moment it floated.
/// What `step` moves by and what the server draws the animal doing
/// (`Attitude::Swimming`), so the two agree on which water is swum.
pub fn swimming<F>(x: f64, y: f64, z: f64, block: &F) -> bool
where
    F: Fn(i32, i32, i32) -> Option<BlockId>,
{
    water_over(x, y, z, block) > 0.0 && water_depth(x, y, z, block) > SWIMS_DEEPER
}

/// **The height a horse at `from` stands at once it has stepped up onto
/// what is at `to`**, if what is there is a step it walks up: higher than
/// its feet by no more than `reach`, with room for the horse both on top of
/// it and over where it stands. `None` for a wall, a bank too high, or level
/// ground.
///
/// `step`'s own rule for a step, and the client's easing's
/// (`Horseback::predict`): the prediction pulled toward a server's horse that
/// had walked up a step has to come up it the way a horse does, and not be
/// lifted beside it into the air.
pub fn step_up_to<F>(from: (f64, f64, f64), to: (f64, f64), reach: f32, block: &F) -> Option<f64>
where
    F: Fn(i32, i32, i32) -> Option<BlockId>,
{
    let (x, y, z) = from;
    let (nx, nz) = to;
    ground_at(nx, y + f64::from(reach), nz, block)
        .filter(|&top| top > y && top - y <= f64::from(reach))
        .filter(|&top| fits(nx, top, nz, block) && fits(x, top, z, block))
}

/// Where the ground is under a point a horse might step to, as the height its
/// feet would stand at, looking from `from_y` down a few blocks. `None` if
/// there is nothing to stand on that near.
fn ground_at<F>(x: f64, from_y: f64, z: f64, block: &F) -> Option<f64>
where
    F: Fn(i32, i32, i32) -> Option<BlockId>,
{
    let mut y = from_y;
    for _ in 0..16 {
        if !fits(x, y - 0.25, z, block) {
            // Settle onto it: the last quarter by halves.
            let (mut lo, mut hi) = (y - 0.25, y);
            for _ in 0..10 {
                let mid = (lo + hi) * 0.5;
                if fits(x, mid, z, block) {
                    hi = mid;
                } else {
                    lo = mid;
                }
            }
            return Some(hi);
        }
        y -= 0.25;
    }
    None
}

/// The nearest place a horse that does not fit where it stands would fit,
/// if there is one close by: a hair up first (a body settled a sliver into
/// the turf), then aside, nearest first, at its own height -- and only then
/// a little over it, because a horse lifted onto the post it was standing
/// against is a horse on a post.
///
/// **Out to the side by no more than three quarters of a block.** Far enough
/// to clear a door's boards or a branch it was standing in, and near enough
/// that the rider does not see the horse jump: a horse walled in on every
/// side is still a horse that stands, which is the one case the old rule
/// was right about.
fn freed<F>(body: &Mount, block: &F) -> Option<(f64, f64, f64)>
where
    F: Fn(i32, i32, i32) -> Option<BlockId>,
{
    for sixteenths in 1..=4 {
        let y = body.y + f64::from(sixteenths) / 16.0;
        if fits(body.x, y, body.z, block) {
            return Some((body.x, y, body.z));
        }
    }
    for rise in [0.0, 0.5, 1.0] {
        for reach in [0.125, 0.25, 0.375, 0.5, 0.75] {
            for eighth in 0..8 {
                let (sin, cos) = (eighth as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
                let (x, z) = (body.x + f64::from(cos) * reach, body.z + f64::from(sin) * reach);
                if fits(x, body.y + rise, z, block) {
                    return Some((x, body.y + rise, z));
                }
            }
        }
    }
    None
}

/// Moves a ridden horse on by `dt` seconds. Answers whether it walked into
/// something it could not climb or would not enter -- the refusal the client
/// plays a snort for.
///
/// Axis at a time, like the raft and the player: a horse grazing a wall along
/// its flank keeps going along it. The rise is tried before the stop, so a
/// step is climbed and a wall is not.
pub fn step<F>(body: &mut Mount, reins: Reins, fettle: Fettle, block: &F, dt: f32) -> bool
where
    F: Fn(i32, i32, i32) -> Option<BlockId>,
{
    if !(dt.is_finite() && dt > 0.0) || !body.is_sane() {
        return false;
    }
    let dt = dt.min(0.25);
    let reins = reins.clamped();
    let fettle = fettle.clamped();
    // **A horse that does not fit where it stands is first put where it
    // does** (`freed`), and only one with nowhere near to go stands still.
    // It used to stand still whenever it did not fit, on the reasoning that
    // such a horse had a block built into it -- and that is the rarest way
    // in. The common one is the horse's own walk: the animals' collider is
    // not this one (it meets whole cells, passes an open door and a twig,
    // forgives no overlap where this forgives a hair), so a horse that had
    // grazed with its flank against a door left open or a branch at head
    // height was mounted inside what this collider calls solid, and then did
    // not move a step under its rider, on either end. "Лошадь не двигается
    // вообще, когда сижу."
    if !fits(body.x, body.y, body.z, block) {
        match freed(body, block) {
            Some((x, y, z)) => {
                body.x = x;
                body.y = y;
                body.z = z;
                body.on_ground = false;
            }
            None => {
                body.vx = 0.0;
                body.vz = 0.0;
                body.vy = 0.0;
                body.turning = 0.0;
                return false;
            }
        }
    }

    let depth = water_over(body.x, body.y, body.z, block);
    let swimming = swimming(body.x, body.y, body.z, block);
    // ---- the pace asked for, and what it can give ----
    let mut gait = reins.gait;
    let (fx0, fz0) = body.forward();
    let already_galloping = body.vx * fx0 + body.vz * fz0 > TROT + 0.5;
    let has_wind = body.wind > 0.0 && (already_galloping || body.wind >= GALLOP_RESUME);
    if gait == Gait::Gallop && (!fettle.will_gallop || !has_wind) {
        // Blown, or hungry: the gallop is a trot. Not a stop -- a horse
        // that halted under a rider when its wind ran out would be the gauge
        // punishing the rider rather than the rider spending the horse.
        gait = Gait::Trot;
    }
    let mut pace = gait.speed() * load_factor(fettle.load_kg);
    if depth > 0.2 && !swimming {
        pace *= WADING;
    }
    if swimming {
        pace = pace.min(SWIMMING);
    }
    // **Back is a pull on the reins first and a step back only from a
    // stand** (`BACKS_UNDER`): it used to be a reverse gear, a horse at a
    // trot asked back slowing at its braking and backing off the far side
    // of nought without a pause.
    let along_now = body.vx * fx0 + body.vz * fz0;
    let backing = reins.forward < -0.05;
    let pulled_up = backing && along_now > BACKS_UNDER;
    let wanted = if pulled_up {
        0.0
    } else if backing {
        BACKING * reins.forward
    } else {
        pace * reins.forward.max(0.0)
    };

    // ---- the turn: slow standing, handiest at a walk, wide at speed, and
    // eased on and off rather than switched (`TURN_EASE`) ----
    let asked = reins.turn * turn_rate(body.speed());
    let bending = asked.abs() >= body.turning.abs() && asked * body.turning >= 0.0;
    let most = if bending { TURN_EASE } else { TURN_SETTLE } * dt;
    body.turning += (asked - body.turning).clamp(-most, most);
    body.yaw = (body.yaw + body.turning * dt).rem_euclid(std::f32::consts::TAU);

    // ---- along and across its own length ----
    let (fx, fz) = body.forward();
    let along = body.vx * fx + body.vz * fz;
    let across = -body.vx * fz + body.vz * fx;
    // **The water takes the way off a horse that plunges in**, faster than
    // its own legs would: at a trot's braking a horse that went in at a
    // gallop ploughed two blocks into a river at speeds no swimmer has.
    // **...and wading, the water takes it off quicker than its legs would**:
    // at a trot let go of in a ford, a horse ploughed three blocks in at
    // a pace no wading horse has.
    let water = if swimming {
        4.0
    } else if depth > 0.2 {
        2.0
    } else {
        1.0
    };
    let rate = if pulled_up {
        REIN_IN * water
    } else if backing {
        BACKING_EASE
    } else if along < 0.0 {
        // Let go while backing: it stands, as quickly as it steps off.
        ACCEL_WALK
    } else if wanted > along {
        gait_acceleration(along)
    } else {
        EASE_DOWN * water
    };
    let along = if (wanted - along).abs() <= rate * dt { wanted } else { along + (wanted - along).signum() * rate * dt };
    let across = across * (1.0 - GRIP * dt).max(0.0);
    body.vx = along * fx - across * fz;
    body.vz = along * fz + across * fx;

    // ---- wind ----
    let galloping = gait == Gait::Gallop && along > TROT + 0.5;
    if galloping {
        body.wind = (body.wind - dt).max(0.0);
    } else if along.abs() <= WALK + 0.1 {
        body.wind = (body.wind + STAMINA_BACK_WALKING * dt).min(fettle.most_wind);
    } else if along <= TROT + 0.5 {
        body.wind = (body.wind + STAMINA_BACK_TROTTING * dt).min(fettle.most_wind);
    }
    // **...and none back while it is still coming down from a gallop.** A
    // blown horse given a trot's breath on the way down was a horse with a
    // hair of wind and a gallop's pace, which is "already galloping" -- so it
    // galloped again on the next frame and was blown again on the one after,
    // and with the gallop built and let down slowly (`ACCEL_GALLOP`,
    // `EASE_DOWN`) that lurch took six seconds to come down to a trot.
    body.wind = body.wind.min(fettle.most_wind);

    // ---- up and down ----
    if swimming {
        // Held at the surface with its head out, which is where a swimming
        // horse is: its hooves `DRAFT` under the water's surface.
        let float_at = body.y + f64::from(depth) - f64::from(DRAFT);
        body.vy = ((float_at - body.y) as f32 * 4.0).clamp(-2.0, 2.0);
        body.on_ground = false;
    } else {
        if reins.jump && body.on_ground && body.wind >= JUMP_COST * 0.5 {
            // **Half a step of gravity on top**, because the step below takes
            // gravity off before it moves: without it the feet came up
            // `v * dt / 2` short of `JUMP_HEIGHT` -- a block and a fifth at
            // sixty frames, barely a block at the server's twenty -- and the
            // server's horse and the client's prediction jumped to different
            // heights. With it the top of the jump is `JUMP_HEIGHT` at any
            // frame rate, to a hair (`GRAVITY * dt * dt / 8`).
            body.vy = (2.0 * -GRAVITY * JUMP_HEIGHT).sqrt() - GRAVITY * dt * 0.5;
            body.wind = (body.wind - JUMP_COST).max(0.0);
            body.on_ground = false;
        }
        body.vy = (body.vy + GRAVITY * dt).max(TERMINAL);
    }

    // ---- the move, an axis at a time ----
    let mut balked = false;
    let rider_clear_now = rider_clear(body.x, body.y, body.z, block);
    for axis in [0usize, 2] {
        let delta = f64::from(if axis == 0 { body.vx } else { body.vz } * dt);
        if delta == 0.0 {
            continue;
        }
        let (nx, nz) = if axis == 0 { (body.x + delta, body.z) } else { (body.x, body.z + delta) };
        // **Not with its rider's head into the wall over a door** (`rider_clear`)
        // -- asked only where the head is clear now, so a horse mounted under
        // a roof is not frozen there.
        let headroom = |x: f64, y: f64, z: f64| !rider_clear_now || rider_clear(x, y, z, block);
        if fits(nx, body.y, nz, block) && headroom(nx, body.y, nz) {
            body.x = nx;
            body.z = nz;
            continue;
        }
        // A step: up it if it is a step, at the price of pace -- and out of
        // the water onto the bank, from where it floats (`SWIM_CLIMB`).
        let reach = if swimming { SWIM_CLIMB } else { STEP_UP };
        let climbed = if body.on_ground || swimming {
            step_up_to((body.x, body.y, body.z), (nx, nz), reach, block).filter(|&top| headroom(nx, top, nz))
        } else {
            None
        };
        if let Some(top) = climbed {
            body.x = nx;
            body.z = nz;
            let keeps = CLIMB_KEEPS.powf((top - body.y) as f32);
            body.y = top;
            body.vx *= keeps;
            body.vz *= keeps;
            continue;
        }
        if axis == 0 { body.vx = 0.0 } else { body.vz = 0.0 }
        balked = true;
    }
    let dy = f64::from(body.vy * dt);
    // A jump stops where the rider's head meets the ceiling, as the horse's
    // own back would -- for `rider_clear`'s reason, only where it is clear.
    let rises = |up: f64| fits(body.x, body.y + up, body.z, block) && (up <= 0.0 || !rider_clear_now || rider_clear(body.x, body.y + up, body.z, block));
    if dy != 0.0 {
        if rises(dy) {
            body.y += dy;
            body.on_ground = false;
        } else {
            // Up against something, or down onto it: as far as it goes, by
            // halves, so a landing is on the ground and not a sliver above it.
            let (mut ok, mut bad) = (0.0f64, dy);
            for _ in 0..12 {
                let mid = (ok + bad) * 0.5;
                if rises(mid) {
                    ok = mid;
                } else {
                    bad = mid;
                }
            }
            body.y += ok;
            if dy < 0.0 {
                body.on_ground = true;
            }
            body.vy = 0.0;
        }
    }
    if !swimming && body.vy <= 0.0 && !fits(body.x, body.y - 0.02, body.z, block) {
        body.on_ground = true;
        body.vy = body.vy.max(0.0);
    }
    balked
}

#[cfg(test)]
#[path = "horse_tests.rs"]
mod tests;
