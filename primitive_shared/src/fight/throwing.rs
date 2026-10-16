//! Throwing what is in the hand: a stone, a stick, a bone, a knife.
//!
//! ## Why a throw at all
//!
//! Until this, the only thing in the game that reached past an arm was the
//! bow, and the bow is a long way up the ladder: sinew, a stave, a bench
//! for the good one, and arrows to knap. The first evening -- a pebble in
//! the hand and a hare across the clearing, a wolf that has not yet closed
//! -- had nothing in it at a distance. A stone thrown is the oldest weapon
//! there is, and it asks the bow's question at a tenth of the bow's reach:
//! *how far is it, and is it worth what I am throwing?* -- because what is
//! thrown is gone from the hand until somebody walks out and picks it up.
//!
//! ## One flight, the arrow's
//!
//! A thrown thing flies exactly the arithmetic an arrow does
//! (`archery::Flight`): the same gravity, the same drag, the same wind, the
//! same fixed steps -- so the client that threw it, the server that decides
//! what it hit, and every other client watching agree on where it is, for
//! the reason the arrow's note gives. What differs is only how fast it
//! leaves the hand ([`Throw::speed`]) and what it does when it arrives:
//! **it falls**, and lies where it fell as the thing it was, to be picked
//! up the way anything dropped is.
//!
//! ## How hard: a hold of the drop key
//!
//! There is one key for a thing leaving the hand, and how long it is held
//! is how hard it goes ([`charge`], [`speed_at`]): a tap is the drop at the
//! feet it always was, a second is the whole throw. There used to be two
//! keys -- Q let a thing fall, F threw it as hard as an arm goes -- and so
//! a stone tossed to the next tree was not a throw the game had. The hold
//! is the one number the client says that the server cannot check, and the
//! server holds it to a whole throw (`fight::throw` there).
//!
//! ## What is not thrown
//!
//! Anything that is a whole block -- a log, a stone, a chest -- and
//! anything heavier than [`MOST_THROWN_KG`]: those are carried, not
//! thrown, and a log lobbed across a clearing would be a siege engine. Nor
//! an arrow (that is the bow's), nor a lit torch (a flame landing in dry
//! grass is the wildfire's question, not this one's), nor anything the
//! world is in the middle of turning into something else
//! (`types::is_passing_state`).

use crate::types::BlockId;

/// The heaviest thing a hand throws, in the pack's kilograms: a smith's
/// hammer and an oar, and not a pack or a jug of water.
pub const MOST_THROWN_KG: f32 = 1.5;

/// How fast an arm throws, in blocks a second, before what it is throwing
/// slows it -- see [`Throw::speed`].
pub const ARM_SPEED: f32 = 24.0;

/// What the arm itself weighs in the throw, in the pack's kilograms: the
/// thing thrown is sped up together with the hand that throws it, so a
/// pebble does not leave at an impossible speed for weighing nothing.
pub const ARM_KG: f32 = 0.3;

/// Seconds between throws.
///
/// **Slower than a punch** (`combat::MELEE_COOLDOWN_SECS`, 0.6): a throw is
/// a wind-back and a follow-through, and a handful of pebbles is not a
/// sling. The client waits it, and the server refuses faster
/// (`fight::Fighter::throws`), less the swing's slack.
pub const THROW_SECONDS: f32 = 0.7;

/// A thrown thing's blow is this times the square root of its momentum, in
/// the pack's kilograms and blocks a second -- before the cap, which is
/// what the same thing does swung (`combat::person_damage`).
pub const THROWN_HIT: f32 = 0.9;

/// How far back along its flight a thrown thing comes to rest from the
/// point where it met a block, in blocks: off the face it hit and into the
/// air beside it, so the drop that is left falls to the ground rather than
/// starting inside the wall.
pub const BOUNCES_BACK: f64 = 0.4;

/// How far a thrown thing turns over for every block it goes, in radians: a
/// little over a turn in ten blocks, so a pebble at twenty blocks a second
/// spins about twice a second and a stick at eleven once and a bit. Only
/// drawn -- by how far along it is, on every client alike (the client's
/// `entities::turned_over`).
pub const TURNS_PER_BLOCK: f32 = 0.6;

/// Seconds the drop key is held for a whole throw (`charge`).
///
/// **A second, the owner's figure**: long enough that the three throws a
/// player reaches for -- a stone at the feet, one to the next tree, one as
/// far as it goes -- are three different holds a hand can tell apart, and
/// short enough that the far one is still a throw and not an aim held
/// while a wolf closes.
pub const FULL_CHARGE_SECONDS: f32 = 1.0;

/// Under this much of a whole throw, a throw is no throw: what is in the
/// hand is let fall at the feet as the drop key always let it
/// (`ClientMessage::DropSlot`) -- no flight, no blow, no breath spent.
///
/// **This is how a tap stays a drop.** The key that throws is the key that
/// drops (Q; there used to be a second one, F, for the throw alone), and a
/// tap is never shorter than a frame: without a floor, every drop would
/// have been a little throw from the eye, with a blow in it and a cost
/// for it. A seventh of a second is longer than any tap and shorter than
/// any hold a player means.
pub const DROPS_BELOW: f32 = 0.15;

/// How fast the weakest throw leaves the hand, in blocks a second: the
/// drop's own push, two and a fifth along the look and a little under one
/// and a half up (`Items::spawn` on the server), so the throw just past
/// [`DROPS_BELOW`] goes about as far as the drop just under it, and the
/// hold reads as one dial from the feet to [`Throw::speed`] with no step in
/// it.
pub const LEAST_SPEED: f32 = 2.6;

/// How much of a whole throw a hold of the drop key is: in proportion to
/// the seconds held, and a whole throw at [`FULL_CHARGE_SECONDS`]. Not a
/// number is nothing.
pub fn charge(held_seconds: f32) -> f32 {
    if !held_seconds.is_finite() {
        return 0.0;
    }
    (held_seconds / FULL_CHARGE_SECONDS).clamp(0.0, 1.0)
}

/// How fast a throw at `power` of a whole one (0..1) leaves the hand, for
/// a thing whose whole throw is `full`: from [`LEAST_SPEED`] at nothing to
/// `full` at a whole throw, in a straight line.
///
/// **In speed and not in reach**, because speed is the one number the
/// arrow's flight takes, and the hand the one thing that decides it. The
/// reach follows the speed by the flight's own arithmetic -- about as its
/// square for a lob, and in proportion for a throw from the eye straight
/// out -- which is the hold getting dearer at its far end, as an arm does.
///
/// A power past 1 is a whole throw and never more (the server's half of
/// the rule: a client cannot send a stronger arm than it has), and one
/// that is not a number is the weakest.
pub fn speed_at(full: f32, power: f32) -> f32 {
    let power = if power.is_finite() { power.clamp(0.0, 1.0) } else { 0.0 };
    let full = full.max(LEAST_SPEED);
    LEAST_SPEED + (full - LEAST_SPEED) * power
}

/// What a throw of one thing is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Throw {
    /// What it weighs, in the pack's kilograms.
    pub weight: f32,
    /// Blocks a second it leaves the hand at.
    pub speed: f32,
    /// Radians a second it turns over in the air as it leaves the hand
    /// ([`TURNS_PER_BLOCK`] at its speed) -- only drawn.
    pub spin: f32,
}

/// Whether this can be thrown, and how.
///
/// **Speed falls with weight, and not in proportion**: the arm is part of
/// what is thrown ([`ARM_KG`]), so a pebble leaves at about twenty blocks a
/// second and carries twenty-five, a bone at seventeen, a stick at eleven
/// and a half -- nine blocks of reach -- and a hammer at ten. The momentum
/// still grows with the weight, which is what makes the heavy throw the
/// hard one.
pub fn throwable(id: BlockId) -> Option<Throw> {
    use crate::blocks::{definition, Matter, Shape};
    use crate::types as t;
    let def = definition(id);
    if def.shape == Shape::Cube || def.shape == Shape::Cross || def.matter != Matter::Solid || def.container {
        return None;
    }
    if crate::arms::is_arrow(id) || t::block_kind(id) == t::BLOCK_TORCH_LIT || t::is_passing_state(id) {
        return None;
    }
    let weight = t::block_weight(id);
    if !weight.is_finite() || weight <= 0.0 || weight > MOST_THROWN_KG {
        return None;
    }
    let speed = ARM_SPEED / (1.0 + weight / ARM_KG).sqrt();
    Some(Throw { weight, speed, spin: speed * TURNS_PER_BLOCK })
}

/// What a thrown `id` arriving at `speed` takes off a body -- a person and
/// an animal alike, as a punch is.
///
/// **Never more than the same thing swung** (`combat::person_damage`): a
/// throw gives up the grip for the reach, and a thing that hit harder
/// thrown than held would make every knife a throwing knife and the arm a
/// worse weapon than the air. So a pebble at full speed is about a punch,
/// a bone or a knife a little under two, and a stick or a hammer the blow
/// it would have been in the hand.
///
/// **A soft thing hurts nobody**: a handful of berries, a cap, a hide --
/// what `combat::heft` calls a fist round something soft, and is not a tool
/// or a weapon either. By the momentum alone a berry at twenty-two blocks a
/// second was a point of health, which is a joke and not a throw.
pub fn thrown_damage(id: BlockId, speed: f32) -> f32 {
    if !speed.is_finite() || speed <= 0.0 || is_soft(id) {
        return 0.0;
    }
    let weight = crate::types::block_weight(id).max(0.0);
    let hit = THROWN_HIT * (weight * speed).sqrt();
    hit.min(crate::combat::person_damage(Some(id)))
}

/// Whether this is soft to a blow: nothing about it is a lump, a length, a
/// tool or a weapon. See [`thrown_damage`].
fn is_soft(id: BlockId) -> bool {
    crate::combat::heft(Some(id)) == crate::combat::Heft::Bare
        && crate::blocks::definition(id).tool.is_none()
        && !crate::types::is_weapon(id)
        && !crate::arms::is_club(id)
}

/// Where a thrown thing that met a block at `at`, going `velocity`, comes
/// to rest: [`BOUNCES_BACK`] back along the way it came.
pub fn comes_to_rest(at: (f64, f64, f64), velocity: (f32, f32, f32)) -> (f64, f64, f64) {
    let (x, y, z) = velocity;
    let speed = (x * x + y * y + z * z).sqrt();
    if !speed.is_finite() || speed < 1e-4 {
        return at;
    }
    let back = BOUNCES_BACK / f64::from(speed);
    (at.0 - f64::from(x) * back, at.1 - f64::from(y) * back, at.2 - f64::from(z) * back)
}

#[cfg(test)]
#[path = "throwing_tests.rs"]
mod tests;
