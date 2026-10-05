//! Made beside a currier's bench: `Station::Leather`
//! (`types::BLOCK_LEATHER_BENCH`).
//!
//! One line a recipe: `r(index, name, inputs, output)`, then `.returns(..)`
//! for what comes back and `.fails(..)` for a chance of nothing. The index
//! is the recipe's identity on the wire -- see `crafting::RECIPES` before
//! adding a row, which takes the next free one, never a used one.

use super::{r, Row};
use crate::types::*;

pub(super) const ROWS: &[Row] = &[
    // **Cut to a pattern.** A garment cut on the ground from a hide laid out
    // flat wastes the corners; laid over a bench and cut to a pattern it
    // does not. A skin less for each of the four -- which on the tunic is a
    // fifth of a coat, and on the bed-and-armour side of the ladder is what
    // a tannery runs short of.
    r(210, "cut cap", &[(BLOCK_LEATHER, 1), (BLOCK_FIBER, 1)], (BLOCK_LEATHER_CAP, 1)),
    r(211, "cut tunic", &[(BLOCK_LEATHER, 4), (BLOCK_FIBER, 2)], (BLOCK_LEATHER_TUNIC, 1)),
    r(212, "cut leggings", &[(BLOCK_LEATHER, 3), (BLOCK_FIBER, 2)], (BLOCK_LEATHER_LEGGINGS, 1)),
    r(213, "cut boots", &[(BLOCK_LEATHER, 2), (BLOCK_FIBER, 1)], (BLOCK_LEATHER_BOOTS, 1)),
    r(240, "sewn rucksack",
        &[(BLOCK_LEATHER, 6), (BLOCK_CORD, 4), (BLOCK_WORKED_STICK, 2)],
        (BLOCK_RUCKSACK, 1)),

    // ---- the horse's tack ----
    //
    // **A saddle is a tanner's piece**: a wooden tree, a seat and a girth cut
    // to a pattern and laced with cord. It is made at the leather bench, and
    // the bench row is the one a player is meant to find. The hand rows under
    // it are the rule every workshop keeps
    // (`a_workshop_row_is_a_cheaper_way_or_a_piece_of_the_house`): a
    // workshop is a cheaper way, never a gate. A saddle cut on the ground
    // wastes the corners of two more skins -- which is a real price for a
    // player with a horse and no bench, and not a wall.
    //
    // Appended, at the end, because a row's place is its number on the wire.
    r(276, "saddle", &[(BLOCK_LEATHER, 3), (BLOCK_CORD, 2), (BLOCK_PLANKS, 2)], (BLOCK_SADDLE, 1)),
    r(277, "saddlebags", &[(BLOCK_LEATHER, 3), (BLOCK_CORD, 2)], (BLOCK_SADDLEBAGS, 1)),
    r(295, "cut map", &[(BLOCK_LEATHER, 2), (BLOCK_COAL, 1)], (BLOCK_MAP, 1)),
];
