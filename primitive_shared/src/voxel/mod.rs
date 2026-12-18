//! What a block is, how a chunk keeps its blocks and its light, and what is
//! done to a block where it stands.
//!
//! | module       | what it settles |
//! |--------------|-----------------|
//! | `types`      | what a block is, and everything that follows from it |
//! | `blocks`     | every block, in one table |
//! | `packed`     | how a chunk and its light are kept in memory, a section at a time |
//! | `block_table`| the engine's row of facts for every id, copied from the predicates |
//! | `lighting`   | the engine's light, lit by this game's blocks |
//! | `geometry`   | intersection tests both sides need to agree about |
//! | `collider`   | this game's blocks as the boxes the engine's sweep walks into |
//! | `heels`      | the figure behind the eye, kept out of walls as part of the player |
//! | `dig`        | a rock taken apart a slice at a time: the bite, and where it is kept |
//! | `drift`      | the snow a cell holds without its id saying so: round a thing, in a hollow |
//! | `weathering` | boards left out in the rain: wet while it falls, dry again after |

pub mod types;
pub mod blocks;
pub mod packed;
pub mod block_table;
pub mod lighting;
pub mod geometry;
pub mod collider;
pub mod heels;
pub mod dig;
pub mod drift;
pub mod weathering;
