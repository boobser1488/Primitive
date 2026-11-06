//! Milk carried in a jug, set with rennet in a barrel, and the curd salted
//! into a young cheese.
//!
//! ## The decision
//!
//! A cheese used to be two bowls of milk and a handful of salt pressed by
//! hand on the spot ("press cheese"), and it ripened in two days. That made
//! it a recipe: a bowl at the pen, a click, done. It is the long thing now,
//! as real cheese is, and every step of it is a place or a wait:
//!
//! 1. **A jug of milk.** An empty jug held to a tame ewe with her lamb takes
//!    a milking, as a bowl does; it holds [`JUG_MILKINGS`] of them, so a
//!    flock is milked into one jug over the days rather than into a stack
//!    of bowls. The bowl still milks.
//! 2. **A barrel takes the milk**, from the jug or from a bowl, up to
//!    [`BARREL_BOWLS`] bowls' measure, and shows the level as water and
//!    grain do (`mesh::barrel_block`).
//! 3. **Rennet** -- the stomach of a young ruminant still on milk, left in
//!    the heap a lamb, a fawn or a calf killed young leaves (`youth::drops`)
//!    -- goes in, and the milk sets into curd in about half a day
//!    ([`SETS_IN_DAYS`]) while the barrel is above freezing. So a keeper
//!    who wants cheese spends a lamb, and a hunter who took a fawn has
//!    something a keeper wants.
//! 4. **The curd is lifted out with salt in the hand**, [`BOWLS_A_CHEESE`]
//!    bowls' measure to one young cheese (`types::BLOCK_CURD`) and one salt
//!    each -- the price the old recipe had, and the same handful salts a
//!    haunch. When the last cheese is out the barrel is left with whey.
//! 5. **The whey is tipped out** with a bare hand. Fed to pigs one day; for
//!    now, poured away, and the barrel is clean.
//!
//! The young cheese then ripens in a cellar's air for a week
//! (`ferment::steps_per_stage`) and goes off in the warm, as before.
//!
//! ## Where the state lives
//!
//! **In the id and the variant field**, the water barrel's argument
//! (`types::BLOCK_BARREL`): what is in the barrel is the id -- milk, milk
//! with rennet, curd, whey -- and how much is the variant. A jug of milk is
//! its own id with its fill in the variant. Nothing here needs a field the
//! wire, the chests and the saves do not already carry.
//!
//! The setting is the server's growth machine (`types::ripens_into` turns
//! a renneted barrel into a barrel of curd), because a barrel is a cell in
//! the world and that is the machine that finds cells, gives them a
//! deadline and keeps the deadline over a restart.
//!
//! ## Rejected
//!
//! * **A side store of setting barrels on the rot clock.** The rot clock
//!   walks packs, chests and drops; a barrel is none of them, and a second
//!   store of positions with its own save file would be a copy of the
//!   growth machine's for one block.
//! * **Milk that sours in the jug and the barrel.** The variant holds the
//!   fill, and souring would need a second field nobody can see. The jug of
//!   milk is not drunk from -- it is a way to the barrel, not a larder --
//!   and the bowl, which is drunk, still sours (`food::rot_per_step`).
//! * **A press block.** The barrel is the vat; the salt is the press. A
//!   block that exists only to be stood beside is a chore, not a decision.
//! * **Whey for the pigs now.** Asked for later; a barrel of whey that does
//!   nothing yet is honest, and tipping it is one click.

use crate::notice::Notice;
use crate::types::{
    block_kind, BlockId, BLOCK_BARREL, BLOCK_BARREL_CURD, BLOCK_BARREL_GRAIN, BLOCK_BARREL_MILK,
    BLOCK_BARREL_MILLET, BLOCK_BARREL_RENNET, BLOCK_BARREL_SEEDS,
    BLOCK_BARREL_WHEY, BLOCK_BOWL, BLOCK_BOWL_MILK, BLOCK_CURD, BLOCK_JUG, BLOCK_JUG_MILK, BLOCK_RENNET, BLOCK_SALT,
    VARIANT_MASK, VARIANT_SHIFT,
};

/// How many milkings a jug holds.
///
/// **Four**: a jug is two litres (`body::JUG_HYDRATION` is a jug of water)
/// and a ewe gives about half a litre at a milking. It is also as many
/// days as a ewe takes to give four (`husbandry::MILK_EVERY_DAYS`), so one
/// jug is a ewe's week at the pen, carried to the barrel once.
pub const JUG_MILKINGS: u8 = 4;

/// How many bowls' measure a barrel of milk holds: as many as the variant
/// field counts (`types::BARREL_JUGS`), the grain barrel's limit.
///
/// Rejected: *a jug a step*, as water and grain count. A barrel would then
/// hold twenty-eight milkings, a month of one ewe, and a single cheese would
/// be a step nobody could see the level move for.
pub const BARREL_BOWLS: u8 = crate::types::BARREL_JUGS;

/// Bowls of milk to one young cheese: the old recipe's two, so the milk a
/// cheese costs did not change when the way it is made did.
pub const BOWLS_A_CHEESE: u8 = 2;

/// How long milk with rennet in it takes to set, in game days, above
/// freezing. Half a day: renneted milk sets in under an hour, but a cheese
/// made in a farmhouse was set in the evening and cut in the morning, and
/// the wait is what makes the barrel a place to come back to.
pub const SETS_IN_DAYS: f32 = 0.5;

/// At or below this, in `body`'s degrees, the milk does not set: the
/// frost holds it as it holds a ripening cheese (`ferment::STILL_BELOW_C`),
/// one rule and not two.
pub const SETS_ABOVE_C: f32 = crate::ferment::STILL_BELOW_C;

#[inline]
fn level_of(id: BlockId) -> u8 {
    ((id & VARIANT_MASK) >> VARIANT_SHIFT) as u8
}

#[inline]
fn with_level(kind: BlockId, level: u8) -> BlockId {
    kind | ((BlockId::from(level) << VARIANT_SHIFT) & VARIANT_MASK)
}

/// The jug holding `bowls` milkings: the empty jug for none.
pub fn jug_of_milk(bowls: u8) -> BlockId {
    if bowls == 0 {
        BLOCK_JUG
    } else {
        with_level(BLOCK_JUG_MILK, bowls.min(JUG_MILKINGS))
    }
}

/// How many milkings are in a jug of milk; nought for anything else.
pub fn milk_in_jug(id: BlockId) -> u8 {
    if block_kind(id) == BLOCK_JUG_MILK {
        level_of(id).clamp(1, JUG_MILKINGS)
    } else {
        0
    }
}

/// Is this a jug a ewe can be milked into: the empty jug, or one of milk
/// that is not full. Asked of the id, so a jug holding grain -- the same
/// `BLOCK_JUG` with goods in its wear -- is the caller's to refuse.
pub fn milks_into(held: BlockId) -> bool {
    block_kind(held) == BLOCK_JUG || block_kind(held) == BLOCK_JUG_MILK
}

/// The jug after one more milking, or why not.
pub fn jug_after_milking(held: BlockId) -> Result<BlockId, Notice> {
    let now = milk_in_jug(held);
    if !milks_into(held) {
        return Err(Notice::NothingInHand);
    }
    if now >= JUG_MILKINGS {
        return Err(Notice::JugFullOfMilk);
    }
    Ok(jug_of_milk(now + 1))
}

/// Is this one of the dairy's barrels (milk, setting, curd or whey)?
pub fn is_dairy_barrel(id: BlockId) -> bool {
    matches!(block_kind(id), BLOCK_BARREL_MILK | BLOCK_BARREL_RENNET | BLOCK_BARREL_CURD | BLOCK_BARREL_WHEY)
}

/// How many bowls' measure a dairy barrel holds, for the level the mesher
/// draws; `None` for any other block.
pub fn level(id: BlockId) -> Option<u8> {
    is_dairy_barrel(id).then(|| level_of(id).clamp(1, BARREL_BOWLS))
}

/// The barrel of `kind` at `bowls`; the empty barrel at none.
pub fn barrel(kind: BlockId, bowls: u8) -> BlockId {
    if bowls == 0 {
        BLOCK_BARREL
    } else {
        with_level(block_kind(kind), bowls.min(BARREL_BOWLS))
    }
}

/// What milk with rennet in it becomes when it has set: curd at the same
/// level -- or, from a single bowl, whey and nothing to press, because a
/// cheese is [`BOWLS_A_CHEESE`] bowls and one is a drink's worth that
/// clotted. Read by `types::ripens_into`.
pub fn set(id: BlockId) -> BlockId {
    let bowls = level_of(id).clamp(1, BARREL_BOWLS);
    if bowls >= BOWLS_A_CHEESE {
        barrel(BLOCK_BARREL_CURD, bowls)
    } else {
        barrel(BLOCK_BARREL_WHEY, bowls)
    }
}

/// What happens to the thing in the hand when a gesture at a barrel holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hand {
    /// The one held becomes this (a bowl of milk its bowl, a jug of milk a
    /// lighter one or the empty jug).
    Becomes(BlockId),
    /// One of what is held is used up (the rennet).
    Spent,
    /// One of what is held is used up and this is given (salt for a young
    /// cheese).
    SpentFor(BlockId),
    /// Nothing in the hand changes (whey tipped out with a bare hand).
    Kept,
}

/// A gesture at a barrel that held: the barrel after it and the hand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Done {
    pub barrel: BlockId,
    pub hand: Hand,
}

/// Water of any kind: asked of `barrel_contents` and not of the ids,
/// because fresh water is the empty barrel's own id with a level
/// (`types::barrel_of`) -- reading it by id took a barrel of river water for
/// an empty one and poured milk into the water.
fn holds_water(barrel: BlockId) -> bool {
    crate::types::barrel_contents(barrel).is_some_and(|(_, jugs)| jugs > 0)
}

fn holds_grain(barrel: BlockId) -> bool {
    matches!(block_kind(barrel), BLOCK_BARREL_GRAIN | BLOCK_BARREL_SEEDS | BLOCK_BARREL_MILLET)
}

/// Is this something the dairy has a word for at a barrel?
fn is_dairy_hand(held: BlockId) -> bool {
    matches!(block_kind(held), BLOCK_BOWL_MILK | BLOCK_JUG_MILK | BLOCK_RENNET)
}

/// Is this, in the hand at a barrel, a gesture at the barrel rather than a
/// thing set down on top of it? The client asks (`frame::gestures`) before
/// it sends a use rather than a place: milk in a bowl or a jug, the empty
/// bowl that dips it, rennet and the salt the curd is lifted with.
pub fn works_at_barrel(held: BlockId) -> bool {
    is_dairy_hand(held) || matches!(block_kind(held), BLOCK_BOWL | BLOCK_SALT)
}

/// A right click at `barrel` with `held` (nothing for a bare hand), as far
/// as the dairy is concerned: `None` when it is not the dairy's gesture at
/// all and the water's and the grain's rules decide, otherwise what it did
/// or why it did nothing.
///
/// `held_jug_is_empty` says whether a `BLOCK_JUG` in the hand is truly
/// empty -- a jug of grain is the same id with goods in its wear, and only
/// the pack knows (`inventory::jug_contents`).
///
/// **The dairy's barrels answer every gesture**, refusing what they do not
/// take, so a jug of water poured at a barrel of milk is told the barrel
/// holds milk rather than falling through to rules that would read the
/// milk barrel as an empty one and pour the river over it.
pub fn at_barrel(barrel_now: BlockId, held: Option<BlockId>, held_jug_is_empty: bool) -> Option<Result<Done, Notice>> {
    let kind = block_kind(barrel_now);
    let dairy = is_dairy_barrel(barrel_now);
    if !dairy {
        // An empty barrel with an empty jug, salt or a bare hand, a water
        // barrel with water: not the dairy's.
        if !held.is_some_and(is_dairy_hand) {
            return None;
        }
        if holds_water(barrel_now) {
            return Some(Err(Notice::BarrelHoldsWater));
        }
        if holds_grain(barrel_now) {
            return Some(Err(Notice::BarrelHoldsGrain));
        }
        // An empty water barrel is `BLOCK_BARREL` too (a barrel dipped dry
        // is clean to fill again), so this is the empty barrel.
        if !crate::types::is_barrel(barrel_now) {
            return None;
        }
    }
    // The milk is setting: hands off until it has.
    if kind == BLOCK_BARREL_RENNET {
        return Some(Err(Notice::MilkSetting));
    }
    let bowls = if dairy { level_of(barrel_now).clamp(1, BARREL_BOWLS) } else { 0 };
    let held_kind = held.map(block_kind);
    // Past the checks above, a barrel that is not the dairy's is empty.
    let kind = if dairy { kind } else { BLOCK_BARREL };
    Some(match (kind, held_kind) {
        // ---- milk in ----
        (BLOCK_BARREL | BLOCK_BARREL_MILK, Some(BLOCK_BOWL_MILK)) => {
            if bowls >= BARREL_BOWLS {
                Err(Notice::BarrelFull)
            } else {
                Ok(Done { barrel: barrel(BLOCK_BARREL_MILK, bowls + 1), hand: Hand::Becomes(BLOCK_BOWL) })
            }
        }
        (BLOCK_BARREL | BLOCK_BARREL_MILK, Some(BLOCK_JUG_MILK)) => {
            // As much as the barrel has room for; the rest stays in the jug.
            let room = BARREL_BOWLS - bowls;
            if room == 0 {
                Err(Notice::BarrelFull)
            } else {
                let have = milk_in_jug(held.unwrap_or(BLOCK_JUG));
                let poured = have.min(room);
                Ok(Done {
                    barrel: barrel(BLOCK_BARREL_MILK, bowls + poured),
                    hand: Hand::Becomes(jug_of_milk(have - poured)),
                })
            }
        }
        // ---- the rennet ----
        (BLOCK_BARREL_MILK, Some(BLOCK_RENNET)) => {
            Ok(Done { barrel: barrel(BLOCK_BARREL_RENNET, bowls), hand: Hand::Spent })
        }
        (BLOCK_BARREL, Some(BLOCK_RENNET)) => Err(Notice::RennetWantsMilk),
        (BLOCK_BARREL_CURD | BLOCK_BARREL_WHEY, Some(BLOCK_RENNET)) => Err(Notice::RennetWantsMilk),
        // ---- milk back out: an empty jug or bowl dips it ----
        (BLOCK_BARREL_MILK, Some(BLOCK_JUG)) if held_jug_is_empty => {
            let dipped = bowls.min(JUG_MILKINGS);
            Ok(Done { barrel: barrel(BLOCK_BARREL_MILK, bowls - dipped), hand: Hand::Becomes(jug_of_milk(dipped)) })
        }
        (BLOCK_BARREL_MILK, Some(BLOCK_BOWL)) => {
            Ok(Done { barrel: barrel(BLOCK_BARREL_MILK, bowls - 1), hand: Hand::Becomes(BLOCK_BOWL_MILK) })
        }
        // ---- the curd out, with salt ----
        (BLOCK_BARREL_CURD, Some(BLOCK_SALT)) => Ok(Done { barrel: take_curd(barrel_now), hand: Hand::SpentFor(BLOCK_CURD) }),
        (BLOCK_BARREL_CURD, _) => Err(Notice::CurdWantsSalt),
        // ---- the whey ----
        (BLOCK_BARREL_WHEY, None) => Ok(Done { barrel: BLOCK_BARREL, hand: Hand::Kept }),
        (BLOCK_BARREL_WHEY, _) => Err(Notice::BarrelHoldsWhey),
        // Anything else at a barrel of milk -- water, grain, a bare hand.
        _ => Err(Notice::BarrelHoldsMilk),
    })
}

/// A barrel of curd once one young cheese is lifted out of it: two bowls'
/// measure lower, and whey when there is not another cheese's worth left.
pub fn take_curd(barrel_now: BlockId) -> BlockId {
    let left = level_of(barrel_now).clamp(1, BARREL_BOWLS).saturating_sub(BOWLS_A_CHEESE);
    if left >= BOWLS_A_CHEESE {
        barrel(BLOCK_BARREL_CURD, left)
    } else {
        // The dregs: what drained off the last curd, a bowl's depth at the
        // least so a player sees there is something to tip out.
        barrel(BLOCK_BARREL_WHEY, left.max(1))
    }
}

#[cfg(test)]
#[path = "dairy_tests.rs"]
mod tests;
