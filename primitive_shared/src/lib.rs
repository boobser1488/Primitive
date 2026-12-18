//! The rules both sides have to agree on.
//!
//! The workspace is four layers plus this one. The client is split into
//! `engine` (the GPU), `net` (the socket), `ui` (what the player reads
//! and presses) and `logic` (the world as the client understands it);
//! the server is split into `net` and `logic`. Each of those directories
//! has a `mod.rs` saying what belongs in it.
//!
//! This crate is what sits underneath all of them, and it exists to
//! answer one class of question exactly once. How long does stone take
//! to break? What does a tuft of grass drop? How much does a stack
//! weigh, what may grow on what, and what does the terrain look like at
//! this seed? Both sides need every one of those answers, and any of
//! them implemented twice will eventually be implemented differently --
//! at which point a player mining normally trips the server's
//! anti-cheat, or the client draws a world the server does not have.
//!
//! The modules are kept in folders by what they are about, and each
//! folder's `mod.rs` says what every module in it settles. Every module is
//! also re-exported here under the name it had before there were folders,
//! so `primitive_shared::types::BlockId` still names what it always named:
//! the server, the client and every mod address a module by that name, and
//! a reshuffle of where the files are kept should not be an edit to each of
//! them. Rejected: **the folder in every path** (`voxel::types::BlockId`).
//! It is longer at every one of thousands of call sites, and it would make a
//! module's place in the tree part of the mod API -- moving a file would
//! break a mod.
//!
//! | folder      | what is in it |
//! |-------------|---------------|
//! | `world/`    | `worldgen`, `ground`, `lode`, `fluid`, `dripstone`, `shore`, `placenames`, `wrap`, `season`, `ice`, `weather`, `moon`, `lightning`, `drought`, `upheaval`, `meadow`, `showcase`, `tracks` |
//! | `voxel/`    | `types`, `blocks`, `packed`, `lighting`, `geometry`, `dig`, `weathering` |
//! | `plants/`   | `plant_spot`, `plant_form`, `garden`, `wood`, `branch`, `palm`, `opuntia` |
//! | `fire/`     | `hearth`, `pit`, `snag`, `wildfire` |
//! | `craft/`    | `crafting`, `discovery`, `ladder`, `quality`, `minigame`, `tools`, `clay`, `ferment`, `dairy`, `seal`, `butchery`, `mortar`, `dye`, `churn`, `handwork`, `scraping` |
//! | `creatures/` | `animals`, `youth`, `husbandry`, `horse`, `bees`, `vermin`, `snare`, `pitfall`, `fishing` |
//! | `survival/` | `body`, `food`, `comfort`, `shelter`, `wet`, `injury`, `downed`, `load`, `haunt` |
//! | `items/`    | `inventory`, `equipment`, `cache`, `trail` |
//! | `fight/`    | `combat`, `hit`, `archery`, `arms`, `throwing` |
//! | `building/` | `build`, `lean_to`, `rack`, `smoking`, `raft`, `spikes`, `saltpan` |
//! | `wire/`     | `protocol`, `net`, `secure`, `notice`, `form`, `whistle` |
//!
//! ## Where a module's tests are
//!
//! In a file beside it: the tests of `foo.rs` are `foo_tests.rs`, and a
//! second test module `bar_tests` in it is `foo_bar_tests.rs`, declared as
//! `#[cfg(test)] #[path = "foo_tests.rs"] mod tests;`. The same in all three
//! crates. A module whose tests ran to thousands of lines read as a test file
//! with some game at the top; the rules are short when they stand alone.
//!
//! Rejected: **`foo/tests.rs`**, Rust's default for `mod tests;`. It needs no
//! attribute, but it is a directory per module holding one file, and it moves
//! the tests one level down -- so every `include_str!("shader.wgsl")` a test
//! makes would need a `../` it does not need now. Beside the module, a test
//! file sorts next to the thing it tests and sees the files that module sees.
//! A test module of a few dozen lines stays inline: a file for twenty lines
//! is a second place to look for no gain.

pub mod world;
pub mod voxel;
pub mod plants;
pub mod fire;
pub mod craft;
pub mod creatures;
pub mod survival;
pub mod items;
pub mod fight;
pub mod building;
pub mod wire;
// Native Rust mods: the stamp, the chains, the blocks they add. Top level
// rather than in a folder, because it is about the crate as a whole -- a
// mod is checked against all of it. See `rustmod`'s note.
pub mod rustmod;

pub use world::{worldgen, ground, lode, fluid, dripstone, shore, placenames, wrap, season, ice, weather, moon, lightning, drought, upheaval, meadow, showcase, tracks, held};
pub use voxel::{types, blocks, packed, block_table, lighting, geometry, collider, heels, dig, drift, weathering};
pub use plants::{plant_spot, plant_form, garden, wood, branch, palm, opuntia, fall, hollow};
pub use fire::{campfire, hearth, pit, snag, spit, wildfire};
pub use craft::{crafting, discovery, ladder, quality, minigame, tools, clay, ferment, dairy, seal, butchery, mortar, dye, churn, handwork, scraping};
pub use creatures::{animals, youth, husbandry, horse, bees, vermin, snare, pitfall, fishing, carcass, flesh};
pub use survival::{body, breath, food, comfort, shelter, wet, injury, downed, load, haunt, corpse};
pub use items::{inventory, equipment, cache, trail, landing};
pub use fight::{combat, hit, archery, arms, throwing};
pub use building::{build, lean_to, rack, smoking, raft, spikes, saltpan};
pub use wire::{protocol, net, secure, notice, form, whistle};
// `hook!` is the engine's now (`bad_engine_core::hook`) and is re-exported
// where `#[macro_export]` used to put it, so `primitive_shared::hook!` -- the
// name every chain in the game and every Rust mod is declared with -- did
// not move. `__hook_ret` goes with it only because the macro names it.
pub use bad_engine_core::{__hook_ret, hook};
