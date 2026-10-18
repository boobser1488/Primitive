//! **Low gravity**: a quarter of the pull, on both ends.
//!
//! The example of a mod that changes a *rule of the body*, and so the one
//! that shows why such a mod has two halves. The client steps the body
//! (`primitive::rustmod::player_step`); the server judges where it went
//! (`primitive_server::rustmod::judge_move`) and charges the landing
//! (`fall_damage`). A mod that changed only the first would be corrected by
//! the anticheat on every jump -- "climbed 4.0 blocks without ground
//! contact" -- and one that changed the first two would break a leg on
//! every landing.
//!
//! The code is in `hooks.rs`, written against the game's own paths. This
//! file only stamps the library; a scenario compiles `hooks.rs` straight
//! into the client's tests (`primitive_client/src/scenario/mods_tests.rs`),
//! so the code a test plays is the code this library ships.

pub mod hooks;

primitive::rust_mod! {
    side: Both,
    server: hooks::server,
    client: hooks::client,
}
