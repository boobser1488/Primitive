//! Made beside a potter's wheel: `Station::Wheel` (`types::BLOCK_POTTERS_WHEEL`).
//!
//! One line a recipe: `r(index, name, inputs, output)`, then `.returns(..)`
//! for what comes back and `.fails(..)` for a chance of nothing. The index
//! is the recipe's identity on the wire -- see `crafting::RECIPES` before
//! adding a row, which takes the next free one, never a used one.

use super::{r, Row};
use crate::types::*;

pub(super) const ROWS: &[Row] = &[
    // **Thrown rather than coiled.** A pot built up in coils by hand is thick
    // where the coils join; a wheel draws the wall thin and even. A clay
    // less for each, and the crucible keeps its sand, because the sand is
    // what keeps it whole in the kiln and not what gives it its shape.
    r(208, "thrown vessel", &[(BLOCK_CLAY, 3), (BLOCK_SAND, 1)], (BLOCK_VESSEL_RAW, 1)),
    r(209, "thrown jug", &[(BLOCK_CLAY, 3)], (BLOCK_JUG_RAW, 1)),
    r(242, "thrown bowl", &[(BLOCK_CLAY, 2)], (BLOCK_BOWL_RAW, 1)),
];
