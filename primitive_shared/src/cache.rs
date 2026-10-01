//! A cache in the ground: a hole, one stack in it, and earth over it. The
//! rules both sides agree on; what is in each cache is the server's
//! (`primitive_server`'s `logic::caches`) and nobody else's.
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
//! ## Why it cannot be seen
//!
//! **There is nothing to see, because the cell is the earth it looks like.**
//! A cache is not a block: the hole is filled with an ordinary block of
//! dirt, sand, gravel -- whatever was dug out of it -- and the world holds
//! that block and only that block. What is under it lives in a list on the
//! server, keyed by the cell, which is never sent to anybody. A client
//! drawing the ground, a client stepping on it, a client reading every byte
//! the server sends, all see a block of dirt, because it *is* a block of
//! dirt. The one way to learn what is in a cell is to dig the cell out; the
//! stack comes up with the last slice, for whoever swung it.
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
//! [`is_hole`]: an empty cell with an opaque floor and an opaque wall on
//! every side -- a hole you dug, or a pit in a stone floor, or the gap under
//! a lifted floorboard. The four walls are the rule because they are what
//! make the stack *buried* rather than laid on a shelf and roofed: a cell
//! open on one side would be a niche, and the gesture that lays one thing
//! on a table (`types::BLOCK_SET_DOWN`) already covers a niche.
//!
//! What goes in is **one whole stack** ([`can_be_hidden`]), laid with the
//! set-down gesture (the modifier and the use gesture; the act button's
//! HIDE on glass) -- where the table takes one thing, a hole takes the
//! stack in the hand. What goes over it is anything that is dug out of the
//! ground ([`fills`]): soil, sand, gravel, clay, rock, ore -- "засыпает
//! землёй, песком, гравием или тем, чем выкопал".
//!
//! ## The animals: decided, and rare
//!
//! **A bear, a boar or a fox may dig up a cache that smells of food**
//! ([`smells`], [`digs_for_food`]), and nothing else ever does. The rule is
//! three conditions, each one a thing a player can see and answer:
//!
//! * **What is in it smells**: meat, fish, berries -- food that goes off
//!   (`food::is_perishable`) and is not stopped in a sealed jug
//!   (`seal`). A cache of ingots, a stack of arrows or a sealed jug of the
//!   same meat smells of nothing.
//! * **What is over it is soft**: earth, sand, gravel, clay, peat
//!   ([`soft_fill`]). A paw does not go through stone; a cache under a
//!   slab of rock is safe from everything but a pick.
//! * **One of the three is near**, within [`SMELL_REACH`], and then only on
//!   a roll of [`DIG_CHANCE`] a check (once every [`SNIFF_EVERY_SECONDS`]).
//!   An animal wandering past for a minute is a coin with a long way to
//!   fall; a boar that lives in that wood is a cache that will not last the
//!   week.
//!
//! What a dig leaves is **the hole, opened, and the earth thrown out beside
//! it**, and the food gone: a player who comes back to an open pit with a
//! heap of their own dirt next to it knows exactly what happened and why,
//! and knows the answer for next time -- seal it, wrap it in stone, or bury
//! it where the boars are not.
//!
//! Rejected: **no animal ever digs.** Simpler, and then a cache of meat is
//! a perfect larder no wolf can reach, which unpicks the reason the fox
//! circles a camp's fire. Rejected: **any animal digs any cache.** A cache
//! of tools dug up by a deer is a dice roll, not a rule, and a player cannot
//! plan against a dice roll. Rejected: **the animal steals the stack and
//! carries it off.** A thing that vanished with no trace reads as a bug;
//! the open hole is the trace.

use crate::types::{block_kind, BlockId};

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

/// Is the cell at `at` a hole a stack can be buried in?
///
/// `look` answers what is in a cell, or `None` for a cell nobody has
/// loaded -- which is no hole, because a hole whose walls are unknown is a
/// guess. The cell itself has to be empty, or hold the stack already laid
/// in it (`types::BLOCK_SET_DOWN`): the client asks before laying, the
/// server again before filling.
pub fn is_hole(look: impl Fn(i32, i32, i32) -> Option<BlockId>, at: (i32, i32, i32)) -> bool {
    let (x, y, z) = at;
    let Some(here) = look(x, y, z) else {
        return false;
    };
    if !(crate::types::is_air(here) || crate::types::is_set_down(here)) {
        return false;
    }
    let walled = |dx: i32, dy: i32, dz: i32| look(x + dx, y + dy, z + dz).is_some_and(crate::types::is_opaque);
    walled(0, -1, 0) && walled(1, 0, 0) && walled(-1, 0, 0) && walled(0, 0, 1) && walled(0, 0, -1)
}

/// May this be laid in a hole -- a whole stack, under the earth?
///
/// **Anything the set-down gesture takes, and any block as well**: a hole
/// is a slot in the ground, and a stack of copper ore is as much worth
/// leaving by the road as a stack of ingots. Two things are not: the raft
/// and the lit torch, for the set-down's reasons (`types::can_be_set_down`)
/// -- the raft is not small, and a torch buried alight would be a torch
/// that stopped burning for a week.
pub fn can_be_hidden(held: BlockId) -> bool {
    use crate::types::{BLOCK_RAFT, BLOCK_TORCH_LIT};
    crate::blocks::is_defined(held) && held != crate::types::BLOCK_AIR && !matches!(block_kind(held), BLOCK_RAFT | BLOCK_TORCH_LIT)
}

/// Does putting this into a hole over a laid stack bury it?
///
/// **What is dug out of the ground goes back into it**: everything that is
/// taken apart a slice at a time (`dig::digs_in_slices` -- the soils, sand,
/// gravel, clay, peat, rock, cobble, ore), as a whole block and as a thing
/// a hand can put down. A plank over a hole is a floorboard and a lid, not
/// burial, and a chest over it is a chest.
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
pub fn smells(block: BlockId, damage: u32) -> bool {
    if crate::food::is_perishable(block) {
        return true;
    }
    let stack = crate::inventory::Stack::worn(block, 1, damage);
    crate::inventory::jug_contents(&stack).is_some_and(|(goods, _)| crate::food::is_perishable(goods))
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
        // A stack already laid in it is still the hole.
        let laid = move |x, y, z| if (x, y, z) == at { Some(BLOCK_SET_DOWN) } else { ground(at)(x, y, z) };
        assert!(is_hole(laid, at));
    }

    #[test]
    fn earth_sand_gravel_and_rock_fill_a_hole_and_a_plank_does_not() {
        // Rock as a hand puts it down is its cobble: the stone itself is
        // not a thing anybody carries.
        for block in [BLOCK_DIRT, BLOCK_SAND, BLOCK_GRAVEL, BLOCK_CLAY, BLOCK_COBBLESTONE] {
            assert!(fills(block), "{} does not fill a hole", block_name(block));
        }
        for block in [BLOCK_PLANKS, BLOCK_CHEST, BLOCK_AIR, BLOCK_TORCH] {
            assert!(!fills(block), "{} buries a cache", block_name(block));
        }
    }

    #[test]
    fn only_food_that_goes_off_and_is_not_sealed_smells() {
        assert!(smells(BLOCK_RAW_MEAT, 0));
        assert!(!smells(BLOCK_COPPER_INGOT, 0), "an ingot smells of food");
        let berries = crate::inventory::filled_jug(BLOCK_BERRIES, 8);
        assert!(smells(berries.block, berries.damage), "an open jug of berries smells of nothing");
        let sealed = crate::seal::sealed_with(&berries, crate::seal::Seal::Wax).unwrap();
        assert!(!smells(sealed.block, sealed.damage), "a sealed jug smells of what is in it");
    }

    #[test]
    fn a_paw_goes_through_earth_and_sand_and_not_through_stone() {
        assert!(soft_fill(BLOCK_DIRT) && soft_fill(BLOCK_SAND) && soft_fill(BLOCK_GRAVEL) && soft_fill(BLOCK_GRASS));
        assert!(!soft_fill(BLOCK_STONE) && !soft_fill(BLOCK_COBBLESTONE) && !soft_fill(BLOCK_COPPER_ORE));
    }

    #[test]
    fn a_whole_stack_of_anything_but_the_raft_and_a_lit_torch_is_hidden() {
        assert!(can_be_hidden(BLOCK_COPPER_INGOT) && can_be_hidden(BLOCK_DIRT) && can_be_hidden(BLOCK_RAW_MEAT));
        assert!(!can_be_hidden(BLOCK_RAFT) && !can_be_hidden(BLOCK_TORCH_LIT) && !can_be_hidden(BLOCK_AIR));
    }
}
