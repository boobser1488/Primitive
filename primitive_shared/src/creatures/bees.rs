//! Wild bees: a hive on the side of a trunk, the honey in it, and what it
//! costs to take.
//!
//! ## The decision
//!
//! Honey is the best thing in a wood to eat without a fire, and it keeps
//! (`food::rot_per_step` has no row for it). A hive is found, not made, and
//! taking from it stirs the bees: every raid stings the raider
//! ([`stings`]), a little health at once and a little venom after
//! ([`STING_HEALTH`], [`VENOM_SECONDS`]). **Smoke calms them** -- a lit torch
//! in the hand that takes the comb, a fire under the tree, a smoky room --
//! and cuts the stings to a third. So a player who finds a hive decides
//! whether to come back with fire or to put a hand in now and pay for it,
//! and in winter the bees are clustered and do not fly at all
//! ([`BEES_FLY_C`]) -- the safe raid, on a hive that will not fill again
//! until spring.
//!
//! What the stings are *not* is a death. Six at worst, half a point each and
//! a few seconds of venom behind each: a quarter of a healthy player, and
//! never the last of anybody's health (the server's `sting_from_bees`).
//! "пчёл сделай ядовитыми но чтоб сносили не особо много" -- a price, not a
//! trap.
//!
//! ## What the hive remembers, and where
//!
//! **How much honey is in it, in the variant field** ([`honey_in`]), from
//! nought to [`HIVE_FULL`]. The generator grows full hives; a raid takes all
//! of it and leaves the empty comb standing (`types::block_residue`); the
//! growth clock fills it a comb at a time in warm air
//! (`types::ripens_into`). A hive raided early gives what it had, so coming
//! back later is worth more honey and coming back now is worth some.
//!
//! **The anger is the emptiness**, and no second number. A hive with less
//! in it was robbed more recently, so it stings harder ([`stings`]) until it
//! has filled again. Rejected: *a separate "stirred" bit with its own
//! clock*. The field has room for it, and it would be a second deadline on
//! the growth mechanic for a cell that already has one, meaning the same
//! thing -- "somebody was at this hive lately" -- read off a different
//! counter that could disagree with the comb.
//!
//! **The bees themselves are the client's** (`engine::critters`): a drawing
//! round a hive, like the butterflies over a flower, costing no entity and
//! no packet. The stings are the server's, because a sting changes what is
//! true about a player.
//!
//! ## Thrown at
//!
//! A hive can be hit from a distance (`thrown_at`): what the thing weighs
//! knocks combs down, what it hurts angers the swarm, and the swarm stings
//! whoever stands near the tree ([`SWARM_REACH`]) and nobody who does not.
//!
//! ## Rejected
//!
//! * **Bees as server animals that chase.** A swarm is dozens of bodies, and
//!   a player cannot fight or outrun a cloud -- there is no decision in a
//!   chase you cannot win, only a health bar going down while you walk.
//!   What the player can decide about is the moment they reach into the
//!   hive, so that is where the whole price is paid.
//! * **A placeable hive, a skep.** Beekeeping is a farm, and a farm is a
//!   second answer to the same hunger the field already answers. A wild hive
//!   is a place in a wood to remember, the nest's argument (`types::BLOCK_NEST`).
//! * **Wax with no use.** Taking the empty comb apart gives beeswax, and it is
//!   in the game because it does something a player already wants: it wads a
//!   torch as tallow does (the "wax torch" rows in `crafting`). What it costs
//!   is the hive -- it is gone, and so is the honey it would have made.

use crate::types::{block_kind, BlockId, BLOCK_WILD_HIVE, VARIANT_MASK, VARIANT_SHIFT};

/// The most honey a hive holds, in combs: what the generator grows and what a
/// raid on a full hive gives.
///
/// **Three**, so a full raid is three pieces of the best raw food in a wood --
/// a meal and a half, worth a walk and a sting -- and a hive stripped every
/// visit is emptier than one left to fill.
pub const HIVE_FULL: u8 = 3;

/// The air, in degrees, below which the bees stay in the hive: they neither
/// sting nor forage, so a hive raided in the cold stings nobody and does not
/// fill again until it is warm.
///
/// **Ten**, the line an apple sets fruit at (`growth::FRUIT_SET_C` on the
/// server), and the one honeybees really stop flying under. The same number
/// is what the client's bees come out at, so a hive with nothing flying round
/// it is a hive that will not sting -- which a player can see.
pub const BEES_FLY_C: f32 = 10.0;

/// Health a sting takes at once, out of the server's `MAX_HEALTH` of twenty.
///
/// **Half a nettle.** A nettle is one point for one handful; a sting is
/// smaller and there are several, and it is the several that is felt.
pub const STING_HEALTH: f32 = 0.5;

/// Seconds of venom a sting leaves, on the illness clock
/// (`body::SICKNESS_PER_SECOND`, a twentieth of a point a second).
///
/// **Six**: three tenths of a point each, slower than the sting itself, and
/// it stops the healing while it lasts -- so a raid is felt for a minute
/// afterwards, not only in the moment. Not the stomach's two-minute wait
/// (`body::DIGESTION_SECONDS`): venom is in the blood already.
pub const VENOM_SECONDS: f32 = 6.0;

/// How many stings a raid on a full hive costs with no smoke.
///
/// **Three**, and a robbed hive adds one for every comb it is missing, so the
/// worst raid -- taking apart a hive just emptied -- is six.
pub const STINGS_CALM: u8 = 3;

/// How many cells round a hive a fire has to be to smoke it. Three: a fire
/// at the foot of the tree the hive is on, or a torch stood beside it.
pub const SMOKE_REACH: i32 = 3;

/// How much honey is in this hive, or nought for anything that is not one.
#[inline]
pub fn honey_in(id: BlockId) -> u8 {
    if block_kind(id) != BLOCK_WILD_HIVE {
        return 0;
    }
    (((id & VARIANT_MASK) >> VARIANT_SHIFT) as u8).min(HIVE_FULL)
}

/// A hive holding `honey` combs, clamped to what one holds: a fourth comb is
/// a variant `types::is_known_block` has no reason to believe.
#[inline]
pub fn hive_holding(honey: u8) -> BlockId {
    BLOCK_WILD_HIVE | (BlockId::from(honey.min(HIVE_FULL)) << VARIANT_SHIFT)
}

/// **This hive with `honey` combs left, and everything else it was kept**:
/// above all the bark it hangs on (`types::hive_side`), which lives outside the
/// honey's bits.
///
/// A raided hive used to be written back as [`hive_holding`], a hive built
/// from nothing, and that one hangs on the north: a knife or a stone that
/// knocked a comb out of a hive on any other side of its tree moved the whole
/// comb to the far side of its cell, out in the air ("при броске ножа в улей
/// тот отодвигается в воздух", 2026-10-30). The bear's forage did the same.
#[inline]
pub fn with_honey(hive: BlockId, honey: u8) -> BlockId {
    (hive & !VARIANT_MASK) | (hive_holding(honey) & VARIANT_MASK)
}

/// Is this a wild hive, of any fullness?
#[inline]
pub fn is_hive(id: BlockId) -> bool {
    block_kind(id) == BLOCK_WILD_HIVE
}

/// Does this block, burning near a hive, smoke the bees?
///
/// Anything alight: a hearth with fuel in it, a lit hand torch set down or
/// held, a standing torch, a pit kiln or a log pile burning. Not the ash and
/// not a torch gone out -- smoke is what calms them, and nothing that has
/// stopped burning makes any.
#[inline]
pub fn smokes_bees(block: BlockId) -> bool {
    crate::types::is_burning(block)
        || crate::types::is_lit_torch(block)
        || block_kind(block) == crate::types::BLOCK_STANDING_TORCH_LIT
        || crate::pit::smokes(block)
}

/// How many stings a raid on `hive` costs, in air of `air_c`, with smoke or
/// without.
///
/// **Nought in the cold** ([`BEES_FLY_C`]). Otherwise [`STINGS_CALM`] and one
/// more for every comb the hive is missing, and smoke takes it to a third --
/// never below one, because a hand in a hive is a hand in a hive: smoke
/// calms bees, it does not remove them.
pub fn stings(hive: BlockId, smoked: bool, air_c: f32) -> u8 {
    if !is_hive(hive) || air_c < BEES_FLY_C {
        return 0;
    }
    let angry = STINGS_CALM + (HIVE_FULL - honey_in(hive));
    if smoked {
        (angry / 3).max(1)
    } else {
        angry
    }
}

// ---------------------------------------------------------------- thrown

/// The least a thrown thing hurts, in the pack's points (`throwing::thrown_damage`),
/// to be felt by a hive at all.
///
/// **A berry, a feather, a hide hurt nobody** (`thrown_damage` says nought for
/// them), and nothing that does not hurt is more than a leaf to a hive: it is
/// not a hit. A pebble thrown hard is about a point, which is.
pub const MIN_STIRRING_DAMAGE: f32 = 0.3;

/// What a thrown thing has to weigh, in the pack's kilograms, to knock one
/// comb out of a hive: a little under half a kilo, so a pebble (0.15) knocks
/// none, a knife (0.5) one, an axe (0.9 stone, 1.3 iron) two, and a hammer
/// (1.4) the whole hive. The pack's weights are heavy for what they are -- a
/// stick is a kilo -- and this is read in them, not in what a stick really
/// weighs.
///
/// **Weight is what moves a comb, and damage is what angers the bees** -- the
/// owner's words, "the effect depends on the weight and the damage of what is
/// thrown": a heavy thing shakes the honey down, a hard one is what the swarm
/// answers, and a thrown tool is both.
pub const KG_PER_COMB: f32 = 0.45;

/// A hit this hard, in the same points, stirs the swarm twice over: a thrown
/// hammer and an axe at their fastest, not a pebble.
pub const HARD_HIT: f32 = 1.5;

/// How far from the hive the swarm reaches the people it is angry at, in
/// blocks, when something has struck it.
///
/// **Six**: a thrower beside the tree is stung and one at the far end of a
/// throw is not. The bees are a drawing and a handful of stings, not a chase
/// (the note above); what is decided is where a player stands when they throw,
/// and a hit from a distance is the cheaper raid for its cost -- a tool left
/// lying at the foot of the tree, and what it knocks down is only what the
/// hive had. Rejected: *an anger that lingers* for a minute, to sting whoever
/// then walks up to the fallen comb. It is the second deadline the comb's
/// own emptiness already stands in for, and a state kept for a thing nobody
/// can see.
pub const SWARM_REACH: f32 = 6.0;

/// What a thing thrown at a hive does to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HiveHit {
    /// Combs knocked out of it, to fall at its foot.
    pub combs: u8,
    /// Stings on each person within [`SWARM_REACH`].
    pub stings: u8,
}

impl HiveHit {
    /// Nothing happened: not a hive, or not a hit.
    pub const NONE: HiveHit = HiveHit { combs: 0, stings: 0 };
}

/// What a thrown thing of `weight` kilograms that hurts `damage` points does
/// to `hive`, in air of `air_c`, with the hive smoked or not.
///
/// * **Too soft to be a hit** ([`MIN_STIRRING_DAMAGE`]): nothing.
/// * **A comb for every [`KG_PER_COMB`]**, never more than the hive holds. A
///   heavy thing that finds an empty hive knocks nothing out, and is still a
///   hit.
/// * **The stings**: with combs down, a raid's own (`stings`, on the hive as
///   it is left -- the emptier, the angrier); without, one, or two for a
///   [`HARD_HIT`] -- and smoke takes a stirring to none and a raid to a third,
///   as it takes a hand's. In the cold, nothing, as everywhere
///   ([`BEES_FLY_C`]), and the honey still falls: it is the safe raid.
pub fn thrown_at(hive: BlockId, weight: f32, damage: f32, smoked: bool, air_c: f32) -> HiveHit {
    if !is_hive(hive) || !damage.is_finite() || damage < MIN_STIRRING_DAMAGE || !weight.is_finite() {
        return HiveHit::NONE;
    }
    let honey = honey_in(hive);
    let combs = ((weight.max(0.0) / KG_PER_COMB) as u8).min(honey);
    let stings = if air_c < BEES_FLY_C {
        0
    } else if combs > 0 {
        stings(hive_holding(honey - combs), smoked, air_c)
    } else if smoked {
        0
    } else if damage >= HARD_HIT {
        2
    } else {
        1
    };
    HiveHit { combs, stings }
}

/// What a raid of `count` stings costs a player at full health, in health:
/// the stings and the venom after them together. For the tests and the guide;
/// the server applies the two halves separately (the venom through the
/// illness clock).
pub fn raid_cost(count: u8) -> f32 {
    f32::from(count) * (STING_HEALTH + VENOM_SECONDS * crate::body::SICKNESS_PER_SECOND)
}

/// How a wild hive is built, which is a fact about where it is.
///
/// **Four shapes, because one comb on every tree was a stamp.** A forest
/// of identical slabs on identical trunks reads as a texture tiling, not
/// as bees that chose a place. Wild colonies take what a tree offers: the
/// hollow of a rotted knot, a bough to hang a comb from, the bark itself.
///
/// **Chosen from the cell, not stored in the block.** The variant field
/// already carries the honey (`honey_in`) and the spare bits carry the
/// wall (`types::hive_side`); a third fact there would cost a protocol
/// bump and a save migration for something nobody acts on. A hash of the
/// position is free, every client draws the same hive, and a raided hive
/// keeps its shape because it keeps its cell. Only the drawing reads
/// this: the collider is the half cell for every shape
/// (`geometry::block_box`), and every shape is drawn inside it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HiveShape {
    /// The open comb against the bark, wide in the middle, narrowing to
    /// its lip: the classic one.
    Comb,
    /// A comb hung off a stub of bough, clear of the trunk below it.
    Hanging,
    /// A hollow in the trunk with the comb in its mouth: a lip of bark
    /// round a hole.
    Hollow,
    /// A young colony: a small comb low against the bark.
    Young,
}

/// Which shape the hive in this cell is. See `HiveShape`.
pub fn hive_shape(x: i32, y: i32, z: i32) -> HiveShape {
    // A plain integer mix rather than `x + z` mod four: neighbouring
    // trees sit a few cells apart along both axes, and a sum would put
    // the same shape along every diagonal of the wood.
    let mut h = (x as u32).wrapping_mul(0x9E37_79B1)
        ^ (y as u32).wrapping_mul(0x85EB_CA77)
        ^ (z as u32).wrapping_mul(0xC2B2_AE3D);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    match h % 4 {
        0 => HiveShape::Comb,
        1 => HiveShape::Hanging,
        2 => HiveShape::Hollow,
        _ => HiveShape::Young,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SUMMER: f32 = 22.0;

    /// A hive that loses a comb stays on the bark it hung on, on every side of
    /// its tree -- the knife that knocked a comb out moved it into the air.
    #[test]
    fn a_hive_robbed_of_a_comb_keeps_the_side_of_the_tree_it_hangs_on() {
        use crate::types::{hive_against, hive_side, Facing};
        for facing in [Facing::North, Facing::East, Facing::South, Facing::West] {
            let hive = hive_against(hive_holding(HIVE_FULL), facing);
            let robbed = with_honey(hive, HIVE_FULL - 1);
            assert_eq!(hive_side(robbed), facing, "a hive on the {facing:?} moved");
            assert_eq!(honey_in(robbed), HIVE_FULL - 1);
            assert!(is_hive(robbed));
        }
    }

    #[test]
    fn a_wood_grows_every_shape_of_hive_and_the_same_cell_always_the_same_one() {
        let mut seen = std::collections::HashSet::new();
        for x in -20..20 {
            for z in -20..20 {
                let shape = hive_shape(x * 7, 64, z * 5);
                assert_eq!(shape, hive_shape(x * 7, 64, z * 5));
                seen.insert(format!("{shape:?}"));
            }
        }
        assert_eq!(seen.len(), 4, "only {seen:?} grew");
    }

    #[test]
    fn a_player_with_smoke_is_stung_less_than_one_without() {
        for honey in 0..=HIVE_FULL {
            let hive = hive_holding(honey);
            let bare = stings(hive, false, SUMMER);
            let smoked = stings(hive, true, SUMMER);
            assert!(smoked < bare, "smoke did not calm a hive of {honey}: {smoked} against {bare}");
            assert!(smoked >= 1, "smoke took every bee out of a hive of {honey}");
        }
    }

    #[test]
    fn a_robbed_hive_stings_harder_until_it_has_filled_again() {
        let mut last = u8::MAX;
        for honey in 0..=HIVE_FULL {
            let now = stings(hive_holding(honey), false, SUMMER);
            assert!(now <= last, "a hive of {honey} stings more than an emptier one");
            last = now;
        }
        assert!(stings(hive_holding(0), false, SUMMER) > stings(hive_holding(HIVE_FULL), false, SUMMER));
    }

    #[test]
    fn in_the_cold_the_bees_do_not_fly_and_nobody_is_stung() {
        for honey in 0..=HIVE_FULL {
            assert_eq!(stings(hive_holding(honey), false, BEES_FLY_C - 0.5), 0);
        }
        assert_eq!(stings(crate::types::BLOCK_NEST_EGGS, false, SUMMER), 0, "a nest stung");
    }

    #[test]
    fn the_worst_raid_costs_a_healthy_player_under_a_third_of_their_health() {
        // Twenty is the server's `MAX_HEALTH`; the shared crate cannot name it.
        const HEALTHY: f32 = 20.0;
        let worst = (0..=HIVE_FULL).map(|h| stings(hive_holding(h), false, 40.0)).max().unwrap();
        let cost = raid_cost(worst);
        assert!(cost < HEALTHY / 3.0, "the worst raid takes {cost} of {HEALTHY}");
        // ...and it is felt: a raid that cost nothing would not be a decision.
        assert!(cost >= 2.0, "the worst raid takes only {cost}");
    }

    #[test]
    fn honey_in_a_hive_is_what_it_was_given_and_never_more_than_it_holds() {
        for honey in 0..=HIVE_FULL + 3 {
            let hive = hive_holding(honey);
            assert_eq!(honey_in(hive), honey.min(HIVE_FULL));
            assert!(crate::types::is_known_block(hive));
        }
        assert!(!crate::types::is_known_block(BLOCK_WILD_HIVE | (5 << VARIANT_SHIFT)));
        assert_eq!(honey_in(crate::types::BLOCK_LOG | (2 << VARIANT_SHIFT)), 0, "a log was read as a hive");
    }

    #[test]
    fn only_something_burning_smokes_the_bees() {
        use crate::types::{BLOCK_CAMPFIRE, BLOCK_CAMPFIRE_LIT, BLOCK_TORCH, BLOCK_TORCH_LIT, BLOCK_TORCH_SPENT};
        assert!(smokes_bees(BLOCK_CAMPFIRE_LIT));
        assert!(smokes_bees(BLOCK_TORCH_LIT));
        assert!(!smokes_bees(BLOCK_CAMPFIRE));
        assert!(!smokes_bees(BLOCK_TORCH));
        assert!(!smokes_bees(BLOCK_TORCH_SPENT));
    }

    #[test]
    fn a_berry_or_a_hide_thrown_at_a_hive_is_no_hit_at_all() {
        for honey in 0..=HIVE_FULL {
            assert_eq!(thrown_at(hive_holding(honey), 0.05, 0.0, false, SUMMER), HiveHit::NONE);
            assert_eq!(thrown_at(hive_holding(honey), 3.0, MIN_STIRRING_DAMAGE - 0.01, false, SUMMER), HiveHit::NONE);
        }
        assert_eq!(thrown_at(crate::types::BLOCK_LOG, 1.2, 2.0, false, SUMMER), HiveHit::NONE, "a log was a hive");
    }

    #[test]
    fn a_pebble_stirs_the_swarm_and_knocks_nothing_down() {
        let hit = thrown_at(hive_holding(HIVE_FULL), 0.12, 1.0, false, SUMMER);
        assert_eq!(hit, HiveHit { combs: 0, stings: 1 });
        // ...and smoke calms a stirring altogether.
        assert_eq!(thrown_at(hive_holding(HIVE_FULL), 0.12, 1.0, true, SUMMER).stings, 0);
    }

    #[test]
    fn what_weighs_more_knocks_more_combs_down_and_never_more_than_the_hive_holds() {
        let mut last = 0;
        for tenths in 0u8..=20 {
            let weight = f32::from(tenths) * 0.1;
            let combs = thrown_at(hive_holding(HIVE_FULL), weight, 1.5, false, SUMMER).combs;
            assert!(combs >= last, "{weight} kg knocked fewer than a lighter thing");
            assert!(combs <= HIVE_FULL);
            last = combs;
        }
        assert_eq!(last, HIVE_FULL, "even a kilo and a half never emptied a full hive");
        assert_eq!(thrown_at(hive_holding(1), 1.2, 1.5, false, SUMMER).combs, 1, "knocked down what was not there");
        assert_eq!(thrown_at(hive_holding(0), 1.2, 1.5, false, SUMMER).combs, 0);
    }

    #[test]
    fn a_harder_hit_angers_the_swarm_more_and_a_hit_that_took_honey_stings_as_a_raid_does() {
        let soft = thrown_at(hive_holding(0), 0.2, 0.6, false, SUMMER).stings;
        let hard = thrown_at(hive_holding(0), 0.2, HARD_HIT, false, SUMMER).stings;
        assert!(hard > soft, "a harder hit stung no more: {hard} against {soft}");
        // A raid by a thrown axe: two combs of three down, the hive left with one.
        let raid = thrown_at(hive_holding(HIVE_FULL), 1.0, 2.0, false, SUMMER);
        assert_eq!(raid.combs, 2);
        assert_eq!(raid.stings, stings(hive_holding(1), false, SUMMER));
        assert!(thrown_at(hive_holding(HIVE_FULL), 1.0, 2.0, true, SUMMER).stings < raid.stings, "smoke did not calm it");
    }

    #[test]
    fn in_the_cold_a_thrown_hammer_brings_the_honey_down_and_nobody_is_stung() {
        let hit = thrown_at(hive_holding(HIVE_FULL), 1.4, 2.0, false, BEES_FLY_C - 1.0);
        assert_eq!(hit, HiveHit { combs: 3, stings: 0 });
    }
}
