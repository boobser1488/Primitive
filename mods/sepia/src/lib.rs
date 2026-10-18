//! **Sepia**: a pass of the mod's own over the finished frame.
//!
//! The example of a mod that draws. Client-side only (`side: Client`): what
//! one player sees is nobody else's business, so a server never asks for it
//! at the door, and a player with it joins any server.
//!
//! The code is in `hooks.rs`; see `low_gravity/src/lib.rs` for why.

pub mod hooks;

primitive::rust_mod! {
    side: Client,
    client: hooks::client,
}
