//! What a block is, how a chunk keeps its blocks and its light, and what is
//! done to a block where it stands.
//!
//! | module       | what it settles |
//! |--------------|-----------------|
//! | `types`      | what a block is, and everything that follows from it |
//! | `blocks`     | every block, in one table |
//! | `packed`     | how a chunk and its light are kept in memory, a section at a time |
//! | `lighting`   | how light travels, and the map it fills in |
//! | `geometry`   | intersection tests both sides need to agree about |
//! | `dig`        | a rock taken apart a slice at a time: the bite, and where it is kept |
//! | `drift`      | the snow a cell holds without its id saying so: round a thing, in a hollow |
//! | `weathering` | boards left out in the rain: wet while it falls, dry again after |

pub mod types;
pub mod blocks;
pub mod packed;
pub mod lighting;
pub mod geometry;
pub mod dig;
pub mod drift;
pub mod weathering;
