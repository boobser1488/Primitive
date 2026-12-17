//! Bad Engine's voxel arithmetic: what a world of blocks does that is not
//! drawing it.
//!
//! | module     | what it settles                                            |
//! |------------|------------------------------------------------------------|
//! | `lighting` | sky and block light: lit once a chunk, then only where an edit reaches |
//! | `collide`  | what a box moving through the blocks walks into: the walk over the cells, the sweep along an axis, the overlap tests |
//!
//! Every fact about a block arrives through a
//! [`BlockTable`](bad_engine_core::BlockTable) the game fills, and every box
//! of one through a [`collide::BoxSource`] the game implements; nothing here
//! names a block but air.

pub mod collide;
pub mod faces;
pub mod rectangles;
pub mod lighting;

/// **This crate's layout fingerprint**, which a game folds into its own
/// (`bad_engine_core::fingerprint::fold`): the light map is a struct a
/// game hands its mods, and its shape is this crate's now.
pub const FINGERPRINT: u64 = bad_engine_core::fingerprint::hex(env!("BAD_ENGINE_ABI_FINGERPRINT"));
