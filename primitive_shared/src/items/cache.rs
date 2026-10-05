//! A cache in the ground: a hole, a hide bundle or a lidded pot in it, and
//! earth over it. The rules both sides agree on; what is in each cache is
//! the server's (`primitive_server`'s `logic::caches`) and nobody else's.
//!
//! ## The decision
//!
//! Everything a player owns is in one of three places: the pack, which is
//! the weight they walk with, the chest at home, which is a walk away, and
//! the ground where they died. A cache is the fourth, and it is the one
//! that is *on the road*: the copper ingots left under a turf by the ford
//! because the pack was full, the jug of salted meat buried half-way to the
//! hills for the walk back, the spare axe at the edge of the snow. What it
//! asks is what to carry and what to leave -- and where to leave it so that
//! you find it again and nobody else does.
//!
//! ## What goes into the hole: a bundle or a pot
//!
//! **"Увеличь тайник и замени модель и текстуру"** was the owner's word on
//! the first cache, which was a bare stack laid at the bottom of a hole: a
//! little bar of ingots in the dirt read as a thing *lost*, not a thing put
//! away, and one stack was too tight to be worth the digging. So a cache is
//! now a **made thing put in a hole**, drawn big in the open pit and opened
//! like a small chest, in two kinds with two prices:
//!
//! * **A hide bundle** ([`BLOCK_CACHE_BUNDLE`], [`BUNDLE_SLOTS`] = 3): a raw
//!   hide folded round what is in it and tied with a cord -- the first
//!   hunt's leavings and an afternoon's twisting, so it is there in the
//!   first days. It keeps nothing in: the wet comes through a hide in the
//!   ground ([`keeps_dry`]) and so does the smell of meat ([`holds_the_smell`]).
//! * **A lidded pot** ([`BLOCK_CACHE_POT`], [`POT_SLOTS`] = 6): a fired pot
//!   with a fired bowl turned over its mouth for a lid -- the kiln's, so it
//!   comes a season later. It keeps the wet out and the smell in.
//!
//! **Three and six.** A hide wrapped round things is about one load a person
//! takes off their back to leave -- the ingots, a tool, a meal -- and three
//! squares is that; a pot the size of the crucible holds twice what a hide
//! can be tied round. Both stay small against a chest's forty and a horse's
//! twelve on purpose: a cache is what you leave *by the road*, and a larder
//! of forty under every bend would make the chest at home pointless.
//! Rejected: **one size for both**, which would make the pot a bundle with
//! a lid and the choice between them only about the boars; and **a pot as
//! big as a chest**, which is a buried chest, and the chest already exists.
//!
//! Rejected as the honest stone-age answer, and kept as the cheap one: a
//! bare stack in the dirt. Nobody buries a handful of arrows loose; what is
//! buried is wrapped, and the wrapping is what the player now makes.
//!
//! ## Why it cannot be seen
//!
//! **There is nothing to see, because the cell is the earth it looks like.**
//! A cache is not a block: the hole is filled with an ordinary block of
//! dirt, sand, gravel -- whatever was dug out of it -- and the world holds
//! that block and only that block. The bundle or the pot and what is in it
//! leave the world and the containers' store and live in a list on the
//! server, keyed by the cell, which is never sent to anybody. A client
//! drawing the ground, a client stepping on it, a client reading every byte
//! the server sends, all see a block of dirt, because it *is* a block of
//! dirt. The one way to learn what is in a cell is to dig the cell out: with
//! the last slice the bundle or the pot is back in the open hole, a
//! container to be opened.
//!
//! The other reading was **a block of its own, drawn as the ground round
//! it**. It was turned down for the one reason that matters: the server
//! would have had to disguise it on every path that sends a cell -- the
//! chunk, the edit, the mods' view, the falling sand -- and a disguise that
//! slipped on one of them is every cache in the world on a modified
//! client's map. A cell that is honestly dirt has no disguise to slip.
//!
//! **What a sharp eye can see is the digging, not the cache.** A hole
//! filled with dirt in a meadow is a brown square until the turf creeps
//! back over it (`logic::growth`'s greening on the server, the same as
//! every patch anybody ever dug); filled with what was dug out of a sand
//! dune, it is sand among sand from the first moment. Both are true of a
//! hole filled with *nothing* in it as well, and that is what makes them
//! fair: a fresh patch says somebody dug here, and only a spade says why.
//!
//! ## What a hole is
//!
//! [`is_hole`]: a cell with an opaque floor and an opaque wall on every side
//! -- a hole you dug, a pit in a stone floor, the gap under a lifted
//! floorboard -- empty, or with the bundle or pot already in it. The four
//! walls are the rule because they are what make the thing *buried* rather
//! than set on a shelf and roofed; a bundle or a pot goes nowhere else
//! ([`is_holder`], refused by the placement anywhere but a hole). What goes
//! over it is anything that is dug out of the ground ([`fills`]): soil,
//! sand, gravel, clay, cobble, ore -- "засыпает землёй, песком, гравием или
//! тем, чем выкопал".
//!
//! ## The animals: decided, and rare
//!
//! **A bear, a boar or a fox may dig up a bundle that smells of food**
//! ([`smells`], [`digs_for_food`]), and nothing else ever does. The rule is
//! four conditions, each one a thing a player can see and answer:
//!
//! * **It is a bundle**: a lidded pot keeps the smell in, as a sealed jug
//!   does ([`holds_the_smell`]).
//! * **Something in it smells**: meat, fish, berries -- food that goes off
//!   (`food::is_perishable`), loose or in an open jug, and not stopped in a
//!   sealed one (`seal`). A bundle of ingots smells of nothing.
//! * **What is over it is soft**: earth, sand, gravel, clay, peat
//!   ([`soft_fill`]). A paw does not go through stone; a cache under a
//!   slab of rock is safe from everything but a pick.
//! * **One of the three is near**, within [`SMELL_REACH`], and then only on
//!   a roll of [`DIG_CHANCE`] a check (once every [`SNIFF_EVERY_SECONDS`]).
//!   An animal wandering past for a minute is a coin with a long way to
//!   fall; a boar that lives in that wood is a cache that will not last the
//!   week.
//!
//! What a dig leaves is **the hole, opened, the earth thrown out beside it,
//! and the bundle torn open in it with the food gone**: whatever did not
//! smell is still there. A player who comes back to that knows exactly what
//! happened and why, and knows the answers -- a pot, a seal, a stone over
//! it, or a wood with no boars.
//!
//! Rejected: **no animal ever digs.** Simpler, and then a cache of meat is
//! a perfect larder no wolf can reach, which unpicks the reason the fox
//! circles a camp's fire. Rejected: **any animal digs any cache.** A cache
//! of tools dug up by a deer is a dice roll, not a rule, and a player cannot
//! plan against a dice roll. Rejected: **the animal carries the bundle
//! off.** A thing that vanished with no trace reads as a bug; the open hole
//! and the torn hide are the trace.

use crate::inventory::{Inventory, Stack};
use crate::types::{block_kind, BlockId};

// **Ids 903 and 904, out of the room (900..=919) held for this work**:
// 900..=902 are the sealed jugs (`seal`).

/// **A hide bundle**: a raw hide folded round what is in it and tied with a
/// cord. The early cache, [`BUNDLE_SLOTS`] squares, and it keeps nothing
/// out but the eye. See the module note.
pub const BLOCK_CACHE_BUNDLE: BlockId = 903;
/// **A lidded pot**: a fired pot with a bowl turned over its mouth. The
/// kiln's cache, [`POT_SLOTS`] squares, dry inside and smelling of nothing
/// outside.
pub const BLOCK_CACHE_POT: BlockId = 904;

/// What a hide can be tied round: one load off a person's back. See the
/// module note for three and six.
pub const BUNDLE_SLOTS: usize = 3;
/// Twice the bundle: a pot the size of the crucible.
pub const POT_SLOTS: usize = 6;

/// How far a digging animal smells a cache, in blocks.
///
/// Six: across a clearing, not across a valley. Further, and every boar in
/// a forest would find every cache in it; nearer, and an animal would have
/// to stand on it, which is a coincidence rather than a sense.
pub const SMELL_REACH: f32 = 6.0;

/// Seconds between one sniff over the caches and the next.
pub const SNIFF_EVERY_SECONDS: f32 = 30.0;

/// The chance one digging animal in reach digs a smelling cache, on one
/// sniff. One in six: a minute or two of an animal mooching about the
/// spot, which is what a smell draws.
pub const DIG_CHANCE: f32 = 1.0 / 6.0;

/// Is this a bundle or a pot -- a thing made to be buried?
#[inline]
pub fn is_holder(block: BlockId) -> bool {
    matches!(block_kind(block), BLOCK_CACHE_BUNDLE | BLOCK_CACHE_POT)
}

/// How many squares this holder has, or `None` for anything else.
#[inline]
pub fn holder_slots(block: BlockId) -> Option<usize> {
    match block_kind(block) {
        BLOCK_CACHE_BUNDLE => Some(BUNDLE_SLOTS),
        BLOCK_CACHE_POT => Some(POT_SLOTS),
        _ => None,
    }
}

/// Does this holder keep the wet of the ground out? The pot does; a hide in
/// the earth is soaked by the first rain that reaches down to it.
#[inline]
pub fn keeps_dry(holder: BlockId) -> bool {
    block_kind(holder) == BLOCK_CACHE_POT
}

/// Does this holder keep a smell in? The pot's lid does, as a seal does; a
/// hide breathes.
#[inline]
pub fn holds_the_smell(holder: BlockId) -> bool {
    block_kind(holder) == BLOCK_CACHE_POT
}

/// Is the cell at `at` a hole a holder can stand in and be buried?
///
/// `look` answers what is in a cell, or `None` for a cell nobody has
/// loaded -- which is no hole, because a hole whose walls are unknown is a
/// guess. The cell itself has to be empty, or hold the bundle or the pot
/// already put in it: the placement asks before it, the burial again before
/// the earth goes over.
pub fn is_hole(look: impl Fn(i32, i32, i32) -> Option<BlockId>, at: (i32, i32, i32)) -> bool {
    let (x, y, z) = at;
    let Some(here) = look(x, y, z) else {
        return false;
    };
    if !(crate::types::is_air(here) || is_holder(here)) {
        return false;
    }
    let walled = |dx: i32, dy: i32, dz: i32| look(x + dx, y + dy, z + dz).is_some_and(crate::types::is_opaque);
    walled(0, -1, 0) && walled(1, 0, 0) && walled(-1, 0, 0) && walled(0, 0, 1) && walled(0, 0, -1)
}

/// Does putting this into a hole over a holder bury it?
///
/// **What is dug out of the ground goes back into it**: everything that is
/// taken apart a slice at a time (`dig::digs_in_slices` -- the soils, sand,
/// gravel, clay, peat, cobble, ore), as a whole block and as a thing a hand
/// can put down. A plank over a hole is a floorboard and a lid, not burial,
/// and a chest over it is a chest.
pub fn fills(block: BlockId) -> bool {
    crate::blocks::is_defined(block)
        && crate::blocks::definition(block).placeable
        && crate::dig::digs_in_slices(block)
        && !crate::dig::is_dug(block)
}

/// Is what is over a cache something a paw goes through? Earth, sand,
/// gravel, clay and peat: everything that falls when it is undercut, which
/// is the ground's own word for "loose". Not rock, not cobble, not ore.
pub fn soft_fill(block: BlockId) -> bool {
    let kind = block_kind(block);
    if crate::ground::is_soil(kind) {
        return true;
    }
    use crate::types::{BLOCK_CLAY, BLOCK_DIRT, BLOCK_DRY_TURF, BLOCK_GRASS, BLOCK_MUD, BLOCK_PEAT, BLOCK_SANDY_SOIL};
    if matches!(kind, BLOCK_CLAY | BLOCK_DIRT | BLOCK_SANDY_SOIL | BLOCK_MUD | BLOCK_PEAT | BLOCK_DRY_TURF | BLOCK_GRASS) {
        return true;
    }
    matches!(
        crate::ground::rock_of(kind),
        Some((_, Some(crate::ground::Form::Sand | crate::ground::Form::Gravel)))
    )
}

/// Does a stack smell of food to something that digs for it?
///
/// Food that goes off, loose -- or in an open jug, whose mouth is a hole --
/// and nothing in a sealed one (`seal`): a jug stopped with wax is the
/// answer to the boar, and the reason to spend the wax.
pub fn smells(stack: &Stack) -> bool {
    if crate::food::is_perishable(stack.block) {
        return true;
    }
    crate::inventory::jug_contents(stack).is_some_and(|(goods, _)| crate::food::is_perishable(goods))
}

/// Does this cache smell, holder and all? Only a bundle, and only of what in
/// it [`smells`].
pub fn cache_smells(holder: BlockId, contents: &Inventory) -> bool {
    !holds_the_smell(holder) && contents.slots().iter().flatten().any(smells)
}

/// Does this animal dig for food it smells in the ground? The bear, the
/// boar and the fox -- see the module note -- and nothing else.
pub fn digs_for_food(species: crate::animals::Species) -> bool {
    use crate::animals::Species;
    matches!(species, Species::Bear | Species::Boar | Species::Fox)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::*;

    fn ground(at: (i32, i32, i32)) -> impl Fn(i32, i32, i32) -> Option<BlockId> {
        move |x, y, z| Some(if (x, y, z) == at { BLOCK_AIR } else if y <= at.1 { BLOCK_DIRT } else { BLOCK_AIR })
    }

    #[test]
    fn a_hole_is_walled_on_four_sides_and_floored() {
        let at = (3, 10, -2);
        assert!(is_hole(ground(at), at), "a dug hole in flat ground is not a hole");
        // Open on one side: a niche in a bank, not a hole.
        let niche = move |x, y, z| if (x, y, z) == (at.0 + 1, at.1, at.2) { Some(BLOCK_AIR) } else { ground(at)(x, y, z) };
        assert!(!is_hole(niche, at), "a niche open to one side was taken for a hole");
        // Air under it: a shaft, not a hole.
        let shaft = move |x, y, z| if (x, y, z) == (at.0, at.1 - 1, at.2) { Some(BLOCK_AIR) } else { ground(at)(x, y, z) };
        assert!(!is_hole(shaft, at));
        // Unloaded walls: no guess.
        let unknown = move |x, y, z| if x == at.0 + 1 { None } else { ground(at)(x, y, z) };
        assert!(!is_hole(unknown, at));
        // A bundle or a pot already put in it is still the hole.
        for holder in [BLOCK_CACHE_BUNDLE, BLOCK_CACHE_POT] {
            let laid = move |x, y, z| if (x, y, z) == at { Some(holder) } else { ground(at)(x, y, z) };
            assert!(is_hole(laid, at));
        }
    }

    #[test]
    fn earth_sand_gravel_and_cobble_fill_a_hole_and_a_plank_does_not() {
        // Rock as a hand puts it down is its cobble: the stone itself is
        // not a thing anybody carries.
        for block in [BLOCK_DIRT, BLOCK_SAND, BLOCK_GRAVEL, BLOCK_CLAY, BLOCK_COBBLESTONE] {
            assert!(fills(block), "{} does not fill a hole", block_name(block));
        }
        for block in [BLOCK_PLANKS, BLOCK_CHEST, BLOCK_AIR, BLOCK_TORCH, BLOCK_CACHE_POT] {
            assert!(!fills(block), "{} buries a cache", block_name(block));
        }
    }

    #[test]
    fn a_bundle_holds_three_a_pot_six_and_only_the_pot_keeps_the_wet_out_and_the_smell_in() {
        assert_eq!(holder_slots(BLOCK_CACHE_BUNDLE), Some(3));
        assert_eq!(holder_slots(BLOCK_CACHE_POT), Some(6));
        assert_eq!(holder_slots(BLOCK_CHEST), None, "a chest is not a cache");
        assert!(!keeps_dry(BLOCK_CACHE_BUNDLE) && keeps_dry(BLOCK_CACHE_POT));
        assert!(!holds_the_smell(BLOCK_CACHE_BUNDLE) && holds_the_smell(BLOCK_CACHE_POT));
        for holder in [BLOCK_CACHE_BUNDLE, BLOCK_CACHE_POT] {
            assert!((900..=919).contains(&holder), "{holder} is outside this work's room");
            assert!(crate::blocks::definition(holder).container, "{} is not a container", block_name(holder));
            assert!(crate::blocks::definition(holder).placeable, "{} cannot be put down", block_name(holder));
            assert!(!is_opaque(holder), "{} hides the walls of its hole", block_name(holder));
        }
    }

    #[test]
    fn only_a_bundle_with_food_that_goes_off_and_is_not_sealed_smells() {
        let mut meat = Inventory::new();
        meat.add(BLOCK_RAW_MEAT, 3);
        let mut ingots = Inventory::new();
        ingots.add(BLOCK_COPPER_INGOT, 3);
        assert!(cache_smells(BLOCK_CACHE_BUNDLE, &meat), "a bundle of meat smells of nothing");
        assert!(!cache_smells(BLOCK_CACHE_POT, &meat), "a lidded pot let the smell out");
        assert!(!cache_smells(BLOCK_CACHE_BUNDLE, &ingots), "ingots smell of food");
        let berries = crate::inventory::filled_jug(BLOCK_BERRIES, 8);
        assert!(smells(&berries), "an open jug of berries smells of nothing");
        let sealed = crate::seal::sealed_with(&berries, crate::seal::Seal::Wax).unwrap();
        assert!(!smells(&sealed), "a sealed jug smells of what is in it");
    }

    #[test]
    fn a_paw_goes_through_earth_and_sand_and_not_through_stone() {
        assert!(soft_fill(BLOCK_DIRT) && soft_fill(BLOCK_SAND) && soft_fill(BLOCK_GRAVEL) && soft_fill(BLOCK_GRASS));
        assert!(!soft_fill(BLOCK_STONE) && !soft_fill(BLOCK_COBBLESTONE) && !soft_fill(BLOCK_COPPER_ORE));
    }
}
