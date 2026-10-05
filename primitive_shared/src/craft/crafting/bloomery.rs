//! Made beside a bloomery: `Station::Bloomery` (`types::BLOCK_BLOOMERY`).
//! Iron, reduced below its melting point into a bloom.
//!
//! One line a recipe: `r(index, name, inputs, output)`, then `.returns(..)`
//! for what comes back and `.fails(..)` for a chance of nothing. The index
//! is the recipe's identity on the wire -- see `crafting::RECIPES` before
//! adding a row, which takes the next free one, never a used one.

use super::{r, Row};
use crate::types::*;

pub(super) const ROWS: &[Row] = &[
    // **Iron does not go through the pot, and this is the row that
    // says so.** Copper melts at a temperature a crucible in a good
    // fire reaches; iron melts at half again as much, which nothing
    // in the ancient world reached. What a bloomery does is reduce
    // the ore *below* its melting point in a shaft of burning
    // charcoal, and what comes out is a bloom -- iron and slag
    // together, in a lump.
    //
    // **Three ore and four charcoal, eight hours of the world.** A
    // bloomery burnt its own weight of charcoal in ore and more, for six
    // to ten hours, and gave back a bloom of a fifth of what went in --
    // the rest is the slag that runs out beside it. It was two and three
    // in twenty seconds, which is a bloom a player watches rather than a
    // shaft they load at noon and come back to.
    r(51, "iron bloom", &[(BLOCK_IRON_ORE, 3), (BLOCK_COAL, 4)], (BLOCK_IRON_BLOOM, 1)),
    r(53, "bog iron bloom", &[(BLOCK_IRON_DUST, 3), (BLOCK_COAL, 4)], (BLOCK_IRON_BLOOM, 1)),

    // ...and the bloom worked down to metal. In life this is an hour
    // at an anvil, beating the slag out while the lump is yellow;
    // here it is a second pass at the shaft, which is the shortest
    // honest way to say "the bloom is not the iron yet".
    r(54, "wrought iron", &[(BLOCK_IRON_BLOOM, 1), (BLOCK_COAL, 1)], (BLOCK_IRON_INGOT, 1)),
];
