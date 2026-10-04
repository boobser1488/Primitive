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
//! (`husbandry`), and deep water is a bank it will not go down ([`REFUSES_DEEPER`]).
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

/// How fast it gets up to the pace asked for, in blocks a second a second.
pub const ACCELERATION: f32 = 5.0;
/// ...and down from it, which is quicker: a horse stops sooner than it starts.
pub const BRAKING: f32 = 9.0;
/// How fast it turns standing, in radians a second: about seventy degrees.
///
/// **A standing horse turns about its forehand, a leg at a time**, and it
/// used to turn at the walking rate from a standstill -- a horse spun on the
/// spot at a hundred and forty degrees a second, which is a turret and not an
/// animal. Under the walk's rate, so the turn a horse makes best is the one it
/// makes moving, which is where a rider steers it.
pub const TURN_STANDING: f32 = 1.2;
/// How fast it turns at a walk, in radians a second.
pub const TURN_WALKING: f32 = 2.4;
/// ...and at a full gallop. **A horse turns wide**, and at eleven blocks a
/// second it has to: a rider who could spin a galloping horse on the spot
/// would be steering a cursor.
pub const TURN_GALLOPING: f32 = 1.1;
/// How fast a turn comes on, in radians a second a second.
///
/// **A turn is a weight shifted, not a wheel turned.** The yaw used to answer
/// the rein on the frame it was asked: the turn key down, and the horse was
/// turning at its whole rate that instant; let go, and it was straight that
/// instant -- which is a car's steering, the owner's word for it. Eight brings
/// a walking horse to its full turn in a third of a second and a galloping one
/// in an eighth, short enough that a rider is never waiting on it and long
/// enough that a tap of the key is a lean rather than a jolt.
pub const TURN_EASE: f32 = 8.0;
/// ...and how fast it goes off: quicker, because a horse straightens sooner
/// than it bends. At a walk the turn carries on a dozen degrees past the
/// rider's letting go, at a gallop a couple; slower than this and a rider
/// lining up on a gate overshoots it every time.
pub const TURN_SETTLE: f32 = 14.0;

/// The most a horse going `speed` blocks a second turns, in radians a
/// second: [`TURN_STANDING`] at a stand, up to [`TURN_WALKING`] at a walk,
/// and down from there to [`TURN_GALLOPING`] at a gallop.
///
/// **Speed decides it, both ways.** A horse that is barely moving has no
/// stride to turn on, and one at full stretch has too much ground going under
/// it to turn tightly; the walk is where it is handiest, which is why a rider
/// comes down to one for a gate.
pub fn turn_rate(speed: f32) -> f32 {
    let speed = if speed.is_finite() { speed.abs() } else { 0.0 };
    if speed <= WALK {
        TURN_STANDING + (TURN_WALKING - TURN_STANDING) * (speed / WALK)
    } else {
        let past = ((speed - WALK) / (GALLOP - WALK)).clamp(0.0, 1.0);
        TURN_WALKING + (TURN_GALLOPING - TURN_WALKING) * past
    }
}
/// How much of any sideways slide is gone each second: the hooves grip.
pub const GRIP: f32 = 10.0;

/// How high a jump lifts its feet, in blocks: a block and a bit, so a
/// one-block wall or bank is cleared and a two-block wall is not.
pub const JUMP_HEIGHT: f32 = 1.25;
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
pub const CLIMB_KEEPS: f32 = 0.65;

/// Water past this, in blocks above its hooves, and it will not go in.
///
/// **A horse refuses deep water**: a ford to its belly is a ford, and a river
/// to its back is a river it stops at the edge of, whatever the rider asks.
/// So a river is a detour to a ford, or the raft -- which is the decision the
/// water is for. A horse already out of its depth (fallen in, stood in a
/// rising flood) is not stuck: it swims, slowly, and may go wherever takes it
/// shallower.
pub const REFUSES_DEEPER: f32 = 1.1;
/// Its pace wading, as a fraction.
pub const WADING: f32 = 0.45;
/// Its pace swimming, in blocks a second.
pub const SWIMMING: f32 = 1.2;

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
    let lo = [x - f64::from(HALF_WIDTH), y, z - f64::from(HALF_WIDTH)];
    let hi = [x + f64::from(HALF_WIDTH), y + f64::from(HEIGHT), z + f64::from(HALF_WIDTH)];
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
    let swimming = depth > REFUSES_DEEPER;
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
    let wanted = if reins.forward >= 0.0 { pace * reins.forward } else { WALK * 0.5 * reins.forward };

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
    let rate = if wanted.abs() < along.abs() || wanted.signum() != along.signum() { BRAKING } else { ACCELERATION };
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
    } else {
        body.wind = (body.wind + STAMINA_BACK_TROTTING * dt).min(fettle.most_wind);
    }
    body.wind = body.wind.min(fettle.most_wind);

    // ---- up and down ----
    if swimming {
        // Held at the surface with its head out, which is where a swimming
        // horse is: the water's surface less most of its height.
        let float_at = body.y + f64::from(depth) - f64::from(REFUSES_DEEPER);
        body.vy = ((float_at - body.y) as f32 * 4.0).clamp(-2.0, 2.0);
        body.on_ground = false;
    } else {
        if reins.jump && body.on_ground && body.wind >= JUMP_COST * 0.5 {
            body.vy = (2.0 * -GRAVITY * JUMP_HEIGHT).sqrt();
            body.wind = (body.wind - JUMP_COST).max(0.0);
            body.on_ground = false;
        }
        body.vy = (body.vy + GRAVITY * dt).max(TERMINAL);
    }

    // ---- the move, an axis at a time ----
    let mut balked = false;
    for axis in [0usize, 2] {
        let delta = f64::from(if axis == 0 { body.vx } else { body.vz } * dt);
        if delta == 0.0 {
            continue;
        }
        let (nx, nz) = if axis == 0 { (body.x + delta, body.z) } else { (body.x, body.z + delta) };
        // **The bank of a deep river is a wall.** Only where it is deeper
        // ahead than here: a horse already out of its depth may go anywhere
        // that is shallower, which is how it gets out.
        let ahead = water_depth(nx, body.y, nz, block);
        if ahead > REFUSES_DEEPER && ahead > water_depth(body.x, body.y, body.z, block) + 0.05 {
            if axis == 0 { body.vx = 0.0 } else { body.vz = 0.0 }
            balked = true;
            continue;
        }
        if fits(nx, body.y, nz, block) {
            body.x = nx;
            body.z = nz;
            continue;
        }
        // A step: up it if it is a step, at the price of pace.
        let climbed = if body.on_ground {
            ground_at(nx, body.y + f64::from(STEP_UP), nz, block)
                .filter(|&top| top > body.y && top - body.y <= f64::from(STEP_UP))
                .filter(|&top| fits(nx, top, nz, block) && fits(body.x, top, body.z, block))
        } else {
            None
        };
        if let Some(top) = climbed {
            body.x = nx;
            body.z = nz;
            body.y = top;
            body.vx *= CLIMB_KEEPS;
            body.vz *= CLIMB_KEEPS;
            continue;
        }
        if axis == 0 { body.vx = 0.0 } else { body.vz = 0.0 }
        balked = true;
    }
    let dy = f64::from(body.vy * dt);
    if dy != 0.0 {
        if fits(body.x, body.y + dy, body.z, block) {
            body.y += dy;
            body.on_ground = false;
        } else {
            // Up against something, or down onto it: as far as it goes, by
            // halves, so a landing is on the ground and not a sliver above it.
            let (mut ok, mut bad) = (0.0f64, dy);
            for _ in 0..12 {
                let mid = (ok + bad) * 0.5;
                if fits(body.x, body.y + mid, body.z, block) {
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
mod tests {
    use super::*;
    use crate::types::{BLOCK_GRASS, BLOCK_STONE, BLOCK_WATER};
    use std::collections::HashMap;

    /// A world of a grass floor at y = 19 with what a test puts on it, and
    /// nothing loaded past sixty blocks out.
    struct Ground(HashMap<(i32, i32, i32), BlockId>);

    impl Ground {
        fn flat() -> Ground {
            Ground(HashMap::new())
        }
        fn at(&self, x: i32, y: i32, z: i32) -> Option<BlockId> {
            if x.abs() > 60 || z.abs() > 60 {
                return None;
            }
            if let Some(&b) = self.0.get(&(x, y, z)) {
                return Some(b);
            }
            Some(if y <= 19 { BLOCK_GRASS } else { BLOCK_AIR })
        }
    }

    fn ride(ground: &Ground, body: &mut Mount, reins: Reins, seconds: f32) {
        let block = |x, y, z| ground.at(x, y, z);
        for _ in 0..(seconds / 0.05) as usize {
            step(body, reins, Fettle::FRESH, &block, 0.05);
        }
    }

    fn on(gait: Gait) -> Reins {
        Reins { forward: 1.0, turn: 0.0, gait, jump: false }
    }

    #[test]
    fn a_galloping_horse_outruns_a_sprinting_player_and_a_bear_and_a_walk_does_not() {
        let ground = Ground::flat();
        let mut body = Mount::standing(0.5, 20.0, 0.5, 0.0, GALLOP_SECONDS);
        ride(&ground, &mut body, on(Gait::Gallop), 3.0);
        assert!(body.speed() > crate::animals::NOMINAL_SPRINT_SPEED * 1.5, "a gallop is {}", body.speed());
        assert!(body.speed() > crate::animals::Species::Bear.run_speed());
        let mut walking = Mount::standing(0.5, 20.0, 0.5, 0.0, GALLOP_SECONDS);
        ride(&ground, &mut walking, on(Gait::Walk), 3.0);
        // A walking player is 4.3 (`NOMINAL_SPRINT_SPEED` over the sprint's
        // one and a half): a horse at a walk is one somebody can lead.
        assert!(walking.speed() < crate::animals::NOMINAL_SPRINT_SPEED / 1.5, "a walk is {}", walking.speed());
    }

    #[test]
    fn a_gallop_spends_its_wind_and_then_is_a_trot_and_standing_gives_it_back() {
        let ground = Ground::flat();
        let mut body = Mount::standing(0.5, 20.0, 0.5, 0.0, GALLOP_SECONDS);
        // Round and round, so the ground never runs out.
        let circling = Reins { turn: 0.6, ..on(Gait::Gallop) };
        ride(&ground, &mut body, circling, GALLOP_SECONDS + 5.0);
        assert!(body.wind < GALLOP_RESUME, "half a minute of gallop left {} wind", body.wind);
        assert!(body.speed() <= TROT + 0.3, "a blown horse still galloped at {}", body.speed());
        ride(&ground, &mut body, Reins::SLACK, 10.0);
        assert!(body.wind >= 4.9, "ten seconds' rest gave back {}", body.wind);
    }

    #[test]
    fn a_hungry_horse_will_not_gallop() {
        let ground = Ground::flat();
        let block = |x, y, z| ground.at(x, y, z);
        let mut body = Mount::standing(0.5, 20.0, 0.5, 0.0, GALLOP_SECONDS);
        let hungry = Fettle { will_gallop: false, ..Fettle::FRESH };
        for _ in 0..60 {
            step(&mut body, on(Gait::Gallop), hungry, &block, 0.05);
        }
        assert!(body.speed() <= TROT + 0.01);
    }

    #[test]
    fn a_heavy_load_slows_it_to_a_walk_and_a_light_one_not_at_all() {
        assert_eq!(load_factor(0.0), 1.0);
        assert_eq!(load_factor(EASY_LOAD_KG), 1.0);
        assert!((load_factor(HEAVY_LOAD_KG) * GALLOP - WALK).abs() < 1e-4);
        assert!(load_factor(100.0) < 1.0 && load_factor(100.0) > load_factor(150.0));
        assert_eq!(load_factor(f32::NAN), 1.0);
    }

    #[test]
    fn it_walks_up_a_step_and_the_step_costs_it_pace() {
        let mut ground = Ground::flat();
        for z in -3..=3 {
            for x in 5..20 {
                ground.0.insert((x, 20, z), BLOCK_STONE);
            }
        }
        let mut body = Mount::standing(0.5, 20.0, 0.5, 0.0, GALLOP_SECONDS);
        let block = |x, y, z| ground.at(x, y, z);
        let mut before = 0.0;
        for _ in 0..200 {
            let y = body.y;
            let speed = body.speed();
            step(&mut body, on(Gait::Gallop), Fettle::FRESH, &block, 0.05);
            if body.y > y + 0.5 {
                before = speed;
                break;
            }
        }
        assert!(body.y >= 21.0 - 1e-3, "it never got up the step: {}", body.y);
        assert!(body.speed() < before * 0.8, "the step cost nothing: {} then {}", before, body.speed());
    }

    #[test]
    fn it_does_not_walk_up_two_blocks_and_jumps_one_without_losing_its_pace() {
        let mut ground = Ground::flat();
        for z in -3..=3 {
            ground.0.insert((6, 20, z), BLOCK_STONE);
            ground.0.insert((6, 21, z), BLOCK_STONE);
        }
        let mut body = Mount::standing(0.5, 20.0, 0.5, 0.0, GALLOP_SECONDS);
        ride(&ground, &mut body, on(Gait::Trot), 4.0);
        assert!(body.x < 6.0 - HALF_WIDTH as f64 + 0.01, "it went through a two-block wall to {}", body.x);

        // A single block in the way, jumped at a gallop.
        let mut ground = Ground::flat();
        for z in -3..=3 {
            ground.0.insert((12, 20, z), BLOCK_STONE);
        }
        let block = |x, y, z| ground.at(x, y, z);
        let mut body = Mount::standing(0.5, 20.0, 0.5, 0.0, GALLOP_SECONDS);
        let mut jumped = false;
        let mut slowest_after = f32::MAX;
        for _ in 0..120 {
            // Taken off a stride and a half out, which is where a rider at a
            // gallop has to ask: any later and the forelegs meet the wall.
            let near = body.x > 12.0 - 3.0 - HALF_WIDTH as f64 && body.x < 12.0;
            let reins = Reins { jump: near && !jumped, ..on(Gait::Gallop) };
            jumped |= reins.jump && body.on_ground;
            step(&mut body, reins, Fettle::FRESH, &block, 0.05);
            if body.x > 13.5 {
                slowest_after = slowest_after.min(body.speed());
            }
        }
        assert!(body.x > 14.0, "the jump did not clear the block: {}", body.x);
        assert!(slowest_after > TROT, "clearing it at a jump cost the gallop: {slowest_after}");
    }

    #[test]
    fn a_horse_will_not_go_into_deep_water_and_wades_a_ford() {
        let mut ground = Ground::flat();
        // A river two deep across x = 8..12, a ford a block deep at x = 20..32.
        for z in -10..=10 {
            for x in 8..12 {
                ground.0.insert((x, 19, z), BLOCK_WATER);
                ground.0.insert((x, 18, z), BLOCK_WATER);
            }
            for x in 20..32 {
                ground.0.insert((x, 19, z), BLOCK_WATER);
            }
        }
        let mut body = Mount::standing(0.5, 20.0, 0.5, 0.0, GALLOP_SECONDS);
        ride(&ground, &mut body, on(Gait::Trot), 5.0);
        assert!(body.x < 8.0, "it went into the river to {}", body.x);
        let mut ford = Mount::standing(15.5, 20.0, 0.5, 0.0, GALLOP_SECONDS);
        ride(&ground, &mut ford, on(Gait::Trot), 1.2);
        let dry = ford.speed();
        let block = |x, y, z| ground.at(x, y, z);
        for _ in 0..100 {
            if ford.x > 25.0 {
                break;
            }
            step(&mut ford, on(Gait::Trot), Fettle::FRESH, &block, 0.05);
        }
        ride(&ground, &mut ford, on(Gait::Trot), 0.3);
        assert!(ford.x > 25.0 && ford.x < 32.0, "it did not get into the ford: {}", ford.x);
        assert!(ford.speed() < dry * 0.7, "wading cost nothing: {} then {}", dry, ford.speed());
    }

    #[test]
    fn a_horse_turns_wider_at_a_gallop_than_at_a_walk() {
        let ground = Ground::flat();
        let turning = |gait| {
            let mut body = Mount::standing(0.5, 20.0, 0.5, 0.0, GALLOP_SECONDS);
            ride(&ground, &mut body, on(gait), 3.0);
            let before = body.yaw;
            ride(&ground, &mut body, Reins { turn: 1.0, ..on(gait) }, 0.5);
            (body.yaw - before).abs()
        };
        assert!(turning(Gait::Gallop) < turning(Gait::Walk) * 0.7);
    }

    #[test]
    fn a_standing_horse_turns_slower_than_a_walking_one_and_a_galloping_one_slower_still() {
        assert!(turn_rate(0.0) < turn_rate(WALK) * 0.6, "a horse pivots on the spot at {}", turn_rate(0.0));
        assert!(turn_rate(GALLOP) < turn_rate(WALK) * 0.6);
        assert!(turn_rate(TROT) < turn_rate(WALK) && turn_rate(TROT) > turn_rate(GALLOP));
        assert_eq!(turn_rate(f32::NAN), TURN_STANDING);
        // ...and a standing horse asked to turn half way round takes the
        // best part of three seconds about it, not one.
        let ground = Ground::flat();
        let mut body = Mount::standing(0.5, 20.0, 0.5, 0.0, GALLOP_SECONDS);
        ride(&ground, &mut body, Reins { turn: 1.0, ..Reins::SLACK }, 1.0);
        assert!(body.yaw < 1.3 && body.yaw > 0.8, "a standing horse turned {} in a second", body.yaw);
    }

    #[test]
    fn a_turn_comes_on_and_goes_off_over_a_moment_rather_than_at_once() {
        // The bug: the rein set the turn, so the horse was turning at its
        // whole rate the frame the key went down and dead straight the frame
        // it came up -- a car's steering wheel on a horse.
        let ground = Ground::flat();
        let block = |x, y, z| ground.at(x, y, z);
        let mut body = Mount::standing(0.5, 20.0, 0.5, 0.0, GALLOP_SECONDS);
        ride(&ground, &mut body, on(Gait::Walk), 3.0);
        let before = body.yaw;
        step(&mut body, Reins { turn: 1.0, ..on(Gait::Walk) }, Fettle::FRESH, &block, 0.05);
        let first = (body.yaw - before).abs();
        assert!(first < TURN_WALKING * 0.05 * 0.5, "the first frame of a turn was {first} of a whole {}", TURN_WALKING * 0.05);
        ride(&ground, &mut body, Reins { turn: 1.0, ..on(Gait::Walk) }, 1.0);
        assert!((body.turning - TURN_WALKING).abs() < 0.05, "held, the turn never came on: {}", body.turning);
        // Let go: it straightens over a few frames, a little past where the
        // rein was dropped, and then goes straight.
        let dropped = body.yaw;
        step(&mut body, on(Gait::Walk), Fettle::FRESH, &block, 0.05);
        assert!(body.turning > 0.0 && body.yaw != dropped, "the turn stopped the frame the rein was let go");
        ride(&ground, &mut body, on(Gait::Walk), 0.5);
        assert_eq!(body.turning, 0.0, "it never straightened");
        let past = (body.yaw - dropped).rem_euclid(std::f32::consts::TAU);
        assert!(past > 0.05 && past < 0.4, "it turned {past} past the letting go");
    }

    #[test]
    fn a_horse_mounted_where_its_box_does_not_fit_is_put_where_it_does_and_goes() {
        // The owner: "лошадь сама не двигается вообще, когда сижу". The
        // animals' own collider is not this one, so a horse could be got on
        // a sliver into the turf, or against a post this box calls solid --
        // and a body that did not fit where it stood never moved at all.
        let mut ground = Ground::flat();
        let mut sunk = Mount::standing(0.5, 19.97, 0.5, 0.0, GALLOP_SECONDS);
        ride(&ground, &mut sunk, on(Gait::Trot), 2.0);
        assert!(sunk.x > 3.0 && sunk.y >= 20.0 - 1e-3, "a horse a hair in the turf went nowhere: {:?}", (sunk.x, sunk.y));

        // A post through its flank.
        ground.0.insert((1, 20, 1), BLOCK_STONE);
        let mut pinned = Mount::standing(1.2, 20.0, 1.7, 0.0, GALLOP_SECONDS);
        assert!(!fits(pinned.x, pinned.y, pinned.z, &|x, y, z| ground.at(x, y, z)), "the test's post missed the horse");
        ride(&ground, &mut pinned, on(Gait::Trot), 2.0);
        assert!(pinned.x > 3.0, "a horse with a post in its flank went nowhere: {:?}", (pinned.x, pinned.z));
        assert!(fits(pinned.x, pinned.y, pinned.z, &|x, y, z| ground.at(x, y, z)));

        // ...and one walled in on every side still stands.
        let mut walled = Ground::flat();
        for x in -2..=2 {
            for z in -2..=2 {
                for y in 20..=22 {
                    if (x, z) != (0, 0) {
                        walled.0.insert((x, y, z), BLOCK_STONE);
                    }
                }
            }
        }
        walled.0.insert((0, 21, 0), BLOCK_STONE);
        let mut buried = Mount::standing(0.5, 20.0, 0.5, 0.0, GALLOP_SECONDS);
        ride(&walled, &mut buried, on(Gait::Trot), 1.0);
        assert_eq!((buried.x, buried.z), (0.5, 0.5), "a buried horse was dragged out through the stone");
    }

    #[test]
    fn it_stops_at_the_edge_of_the_world_that_is_loaded() {
        let ground = Ground::flat();
        let mut body = Mount::standing(50.5, 20.0, 0.5, 0.0, GALLOP_SECONDS);
        ride(&ground, &mut body, on(Gait::Gallop), 4.0);
        assert!(body.x < 61.0, "it galloped off the loaded world to {}", body.x);
    }

    #[test]
    fn a_dead_horse_leaves_its_saddle_its_bags_and_every_stack_in_them() {
        use crate::types::{BLOCK_COPPER_ORE, BLOCK_SADDLE, BLOCK_SADDLEBAGS};
        let mut bags = crate::inventory::Inventory::new();
        assert_eq!(bags.add(BLOCK_COPPER_ORE, 20), 0);
        let gear = Gear { saddle: true, bags: Some(bags), rides: 0 };
        let left = gear.left_behind();
        assert!(left.contains(&(BLOCK_SADDLE, 1, 0)) && left.contains(&(BLOCK_SADDLEBAGS, 1, 0)));
        assert_eq!(left.iter().filter(|(b, _, _)| *b == BLOCK_COPPER_ORE).map(|(_, n, _)| n).sum::<u32>(), 20);
        assert!(gear.load_kg() > 0.0);
        assert_eq!(gear.tack(), TACK_SADDLE | TACK_BAGS);
        assert!(Gear::default().left_behind().is_empty());
    }

    #[test]
    fn a_worn_axe_in_a_dead_horses_bags_comes_out_as_worn_as_it_went_in() {
        use crate::types::BLOCK_COPPER_AXE;
        let mut bags = crate::inventory::Inventory::new();
        assert_eq!(bags.add_worn(BLOCK_COPPER_AXE, 1, 37), 0);
        let gear = Gear { saddle: false, bags: Some(bags), rides: 0 };
        assert!(gear.left_behind().contains(&(BLOCK_COPPER_AXE, 1, 37)), "{:?}", gear.left_behind());
    }

    #[test]
    fn nonsense_reins_are_a_standing_horse_and_nonsense_bodies_do_not_move() {
        let ground = Ground::flat();
        let block = |x, y, z| ground.at(x, y, z);
        let mut body = Mount::standing(0.5, 20.0, 0.5, 0.0, GALLOP_SECONDS);
        let mad = Reins { forward: f32::NAN, turn: f32::INFINITY, gait: Gait::Gallop, jump: false };
        step(&mut body, mad, Fettle::FRESH, &block, 0.05);
        assert!(body.is_sane() && body.speed() == 0.0);
        let mut broken = Mount { x: f64::NAN, ..body };
        step(&mut broken, on(Gait::Gallop), Fettle::FRESH, &block, 0.05);
        assert!(broken.x.is_nan());
        assert_eq!(Gait::from_wire(Gait::Gallop.to_wire()), Gait::Gallop);
        assert_eq!(Gait::from_wire(200), Gait::Walk);
    }
}
