//! **Ping and pong**: a mod's own message, client to server and back.
//!
//! The example of a mod with its own wire. The game carries a mod's bytes
//! on a channel it names (`ClientMessage::Mod`, `ServerMessage::Mod`) and
//! never reads them; the door has already made sure both ends run the same
//! mods (`primitive_server::rustmod::compare`), so the two halves of this
//! one are always talking to each other.
//!
//! The code is in `hooks.rs`; see `low_gravity/src/lib.rs` for why.

pub mod hooks;

primitive::rust_mod! {
    side: Both,
    server: hooks::server,
    client: hooks::client,
}
