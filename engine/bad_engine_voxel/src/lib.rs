//! Bad Engine's voxel arithmetic: what a world of blocks does that is not
//! drawing it.
//!
//! | module     | what it settles                                            |
//! |------------|------------------------------------------------------------|
//! | `lighting` | sky and block light: lit once a chunk, then only where an edit reaches |
//!
//! Every fact about a block arrives through a
//! [`BlockTable`](bad_engine_core::BlockTable) the game fills; nothing here
//! names a block but air.

pub mod lighting;

/// **This crate's layout fingerprint**, which a game folds into its own
/// (`bad_engine_core::fingerprint::fold`): the light map is a struct a
/// game hands its mods, and its shape is this crate's now.
pub const FINGERPRINT: u64 = bad_engine_core::fingerprint::hex(env!("BAD_ENGINE_ABI_FINGERPRINT"));
