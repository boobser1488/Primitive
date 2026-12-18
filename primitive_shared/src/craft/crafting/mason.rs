//! Made beside a mason's block: `Station::Mason` (`types::BLOCK_MASON_BLOCK`).
//!
//! One line a recipe: `r(index, name, inputs, output)`, then `.returns(..)`
//! for what comes back and `.fails(..)` for a chance of nothing. The index
//! is the recipe's identity on the wire -- see `crafting::RECIPES` before
//! adding a row, which takes the next free one, never a used one.

use super::{r, Row};
use crate::types::*;

pub(super) const ROWS: &[Row] = &[
    // **A quern rather than a pebble.** Grain rubbed with a stone in the hand
    // leaves a third of it in the husk; a saddle quern -- a hollowed slab
    // and a rubber, which is what the mason's block has on it -- grinds it
    // all, and nothing is carried to do it.
    r(205, "quern flour", &[(BLOCK_GRAIN, 3)], (BLOCK_FLOUR, 3)),

    // Dressed rather than knocked square: three blocks of sandstone make two
    // of ashlar where the hand gets one from two, and a hone split along the
    // bedding plane comes off in threes.
    r(206, "ashlar", &[(BLOCK_SANDSTONE, 3)], (BLOCK_SANDSTONE_BRICKS, 2)),
    r(207, "split hones", &[(BLOCK_SANDSTONE, 1)], (BLOCK_WHETSTONE, 3)),

    // ---- the hammer, the chisel and the anvil ----
    //
    // At the end of the table, with the nails, because a row's index is its
    // identity on the wire.
    //
    // **The hammer is pecked, not knapped.** A hammer stone is the one stone
    // tool that is not an edge: you want a lump that will not shatter, and
    // what you do to it is peck a waist round it for the lashing. That is
    // mason's work, so it is a mason's row -- the first thing many players
    // will make at the block they built for ashlar.
    r(226, "stone hammer",
        &[(BLOCK_COBBLESTONE, 2), (BLOCK_WORKED_STICK, 1), (BLOCK_CORD, 1)],
        (BLOCK_STONE_HAMMER, 1)),

    // ---- ...and what a hammer is for, away from the anvil ----
    //
    // A hammer and a stone are the mason's pair as a hammer and a chisel are
    // the joiner's: what the hammer buys at the block is that the blow lands
    // where it was aimed, so a course of ashlar comes out of three stones
    // instead of two and a sandstone splits into four hones instead of three.
    r(236, "dressed ashlar",
        &[(BLOCK_SANDSTONE, 3), (BLOCK_STONE_HAMMER, 1)],
        (BLOCK_SANDSTONE_BRICKS, 3))
        .returns(&[(BLOCK_STONE_HAMMER, 1)]),
    r(237, "struck hones", &[(BLOCK_SANDSTONE, 1), (BLOCK_STONE_HAMMER, 1)], (BLOCK_WHETSTONE, 4))
        .returns(&[(BLOCK_STONE_HAMMER, 1)]),
];
