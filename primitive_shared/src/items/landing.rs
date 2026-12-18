//! **How a thing comes down**: what it keeps off a blow against the ground or
//! a wall, how hard the ground grips it after, and how much of its run goes
//! into the tumble -- by what shape the thing is and what it lands on.
//!
//! The owner, after the landing had been made to hop and skid at all: "вещи
//! отлетают надеюсь с учетом размера и массы?" One number for every thing had
//! a hide skipping off the grass like a stone and an apple stopping dead.
//!
//! **Not by mass.** A sliding thing's friction is its weight times the grip,
//! and so is what stops it -- the mass cancels, and a sliding anvil and a
//! sliding pebble stop in the same distance. What a heavy thing changes is
//! how fast it left the hand (`throwing::throwable`), which is already its
//! own. What does decide a landing is the *shape* -- a ball rolls, a stick
//! kicks over, a stone digs in, a hide flops -- and *what it lands on*: a
//! stone rings off a stone floor and dies in sand. So this is a table of
//! shapes against grounds, not a formula in kilograms.
//!
//! Rejected: **a coefficient per item in the block table.** Four hundred rows
//! of three numbers nobody would keep true, for a property that falls into a
//! handful of families every player already knows; the new block nobody gave
//! a row would land as whatever the default was. The families are read off
//! what the table already says about a thing (its density, whether it is a
//! tool, food or a weapon), so a new block lands like its kind.

use crate::types::{self as t, BlockId};

/// The shape of a thing, as far as landing goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    /// A coconut, an apple, an egg: it rolls on.
    Round,
    /// A stick, a haft, a spear, a bone, a torch: it lands on an end, kicks
    /// over and hops.
    Long,
    /// A stone, a lump, an ingot, a pot: it lands on an edge and digs in.
    Lump,
    /// A hide, a bundle of fibre, a cut of meat, a garment: it flops and
    /// stays where it fell.
    Soft,
}

/// What a thing lands on, as far as landing goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ground {
    /// Rock, cobble, brick, timber: it gives nothing back to a blow, so a
    /// thing comes off it harder.
    Hard,
    /// Ice: hard, and it hardly grips at all.
    Ice,
    /// Turf, earth, clay, mud: the ordinary ground.
    Turf,
    /// Sand, gravel, snow, leaves: it gives under a blow and swallows it.
    Loose,
}

/// What a landing does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Landing {
    /// How much of the speed square into the face it keeps, turned round.
    pub rebound: f32,
    /// How hard the face grips it, as a friction coefficient: a skid loses
    /// this times gravity a second, and a blow this times its own size.
    pub grip: f32,
    /// How much of its run along the face it keeps after the grip: the rest
    /// goes into the tumble.
    pub tumble: f32,
}

/// The shape `block` lands as.
pub fn shape(block: BlockId) -> Shape {
    let kind = t::block_kind(block);
    if matches!(kind, t::BLOCK_COCONUT | t::BLOCK_APPLE | t::BLOCK_EGG) {
        return Shape::Round;
    }
    if t::is_torch(block)
        || t::is_weapon(block)
        || crate::arms::is_arrow(block)
        || matches!(kind, t::BLOCK_STICK | t::BLOCK_WORKED_STICK | t::BLOCK_TWIG | t::BLOCK_BOUGH | t::BLOCK_BONE | t::BLOCK_OAR | t::BLOCK_FISHING_ROD)
        // A tool is a haft with a head on it.
        || crate::blocks::definition(block).durability.is_some()
    {
        return Shape::Long;
    }
    // Food that is not a ball is a cut, a fish, a loaf: it flops.
    if crate::food::is_food(block) {
        return Shape::Soft;
    }
    // Air in a shape -- fibre, straw, wool, feathers, cloth, leaves -- and
    // hide, leather and fat (`types::density`, under the stone that is
    // everything's default): nothing in them to bounce with. Wood is
    // lighter than water too, and is not soft: it is asked for first.
    let density = t::density(block);
    if density <= 1050.0 && t::piece_log(block).is_none() && !is_timber(block) {
        return Shape::Soft;
    }
    Shape::Lump
}

/// Whether `block` is wood: the timber band of `types::density` (willow's
/// 450 to oak's 700), and saxaul, the one wood that sinks.
fn is_timber(block: BlockId) -> bool {
    (450.0..=700.0).contains(&t::density(block))
        || matches!(t::block_kind(block), t::BLOCK_SAXAUL_LOG | t::BLOCK_SAXAUL_PLANKS | t::BLOCK_PEGGED_SAXAUL_PLANKS)
}

/// What kind of ground `block` is to a thing landing on it.
pub fn ground(block: BlockId) -> Ground {
    let kind = t::block_kind(block);
    if kind == t::BLOCK_ICE {
        return Ground::Ice;
    }
    // The crowns, not `is_foliage`: that is every leaf there is, and grass
    // is one -- a meadow landed on as if it were a snowdrift.
    if t::is_snow(block) || t::is_canopy(block) {
        return Ground::Loose;
    }
    if let Some((_, form)) = crate::ground::rock_of(block) {
        return match form {
            Some(crate::ground::Form::Sand | crate::ground::Form::Gravel) => Ground::Loose,
            _ => Ground::Hard,
        };
    }
    // **Hard by name, turf by default**: stone is `density`'s default, so
    // asking it would make every earth nobody listed a floor of rock.
    if is_timber(block) || t::density(block) >= 7000.0 || matches!(kind, t::BLOCK_BRICKS | t::BLOCK_SANDSTONE_BRICKS) {
        return Ground::Hard;
    }
    Ground::Turf
}

/// How `thing` lands on `on`.
///
/// The shapes on turf, which is most landings: a ball keeps a third of the
/// blow and rolls on against a tenth of a grip (rolling resistance, not
/// friction); a stick a quarter, the grip of wood on grass, half its run
/// into the kick-over; a stone a seventh, the same grip and a little more
/// into digging in; a soft thing nothing, and it stops where it fell.
///
/// The ground scales them: hard ground gives back half as much again of the
/// blow and grips a little less; ice grips a tenth; loose ground takes most
/// of the blow and half again of the grip. **A metal thing on hard ground
/// rings off it**: half as much again as stone would.
pub fn landing(thing: BlockId, on: BlockId) -> Landing {
    let (rebound, grip, tumble): (f32, f32, f32) = match shape(thing) {
        Shape::Round => (0.35, 0.1, 1.0),
        Shape::Long => (0.25, 0.8, 0.5),
        Shape::Lump => (0.15, 0.8, 0.4),
        Shape::Soft => (0.0, 1.5, 0.1),
    };
    let ground = ground(on);
    let metal = t::density(thing) >= 7000.0;
    let (rebound_by, grip_by) = match ground {
        Ground::Hard => (if metal { 2.2 } else { 1.5 }, 0.8),
        Ground::Ice => (1.5, 0.1),
        Ground::Turf => (1.0, 1.0),
        Ground::Loose => (0.3, 1.5),
    };
    Landing { rebound: (rebound * rebound_by).min(0.6), grip: grip * grip_by, tumble }
}

#[cfg(test)]
#[path = "landing_tests.rs"]
mod tests;
