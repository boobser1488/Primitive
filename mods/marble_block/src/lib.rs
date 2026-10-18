//! **A marble column**: a new block with a model and a picture of its own,
//! placed, broken and kept in the save like any of the game's.
//!
//! The example of a mod that adds *content*. A block is the one thing a mod
//! adds to the whole process rather than to one server or one client: the
//! game asks what a block is through a free function with no context
//! (`blocks::definition`), so a mod's block lives in the process's table
//! (`primitive_shared::rustmod::Content`), numbered once, read by the
//! server's anticheat and the client's mesher alike.
//!
//! The code is in `hooks.rs`; see `low_gravity/src/lib.rs` for why.

pub mod hooks;

primitive::rust_mod! {
    side: Both,
    content: hooks::content,
}
