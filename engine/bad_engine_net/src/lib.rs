//! Bad Engine's door: how a client and a server of a voxel game come to
//! share a sealed connection, and how a client remembers who it shared
//! one with.
//!
//! | module   | what it settles                                              |
//! |----------|--------------------------------------------------------------|
//! | `secure` | the Noise handshake over a game's own messages, and the sealed records after it |
//! | `trust`  | the keyring: each server's key, its password if kept, each name's device key |
//!
//! The frames themselves are the core's (`bad_engine_core::net`). What the
//! four messages of a handshake *are*, what a refusal says and what a game
//! does with a key it has never seen are the game's: the handshake runs
//! over a [`secure::Handshake`] the game implements, and the keyring only
//! answers what it remembers.

pub mod secure;
pub mod trust;

/// **This crate's layout fingerprint**, which a game folds into its own
/// (`bad_engine_core::fingerprint::fold`). Nothing here is a field a mod
/// reads by layout yet; the number is there so that when something is,
/// the fold is already in place rather than remembered.
pub const FINGERPRINT: u64 = bad_engine_core::fingerprint::hex(env!("BAD_ENGINE_ABI_FINGERPRINT"));
