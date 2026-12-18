//! Bad Engine's core: the few facts every other part of a voxel game has to
//! agree on, and nothing that decides anything.
//!
//! | module        | what it settles                                         |
//! |---------------|---------------------------------------------------------|
//! | `chunk`       | the block id, a chunk's size and place, its blocks, how it travels |
//! | `block_table` | what the engine knows about each id, as a row the game fills |
//! | `packed`      | how a chunk and its light are kept in memory, a section at a time |
//! | `wrap`        | a world closed east to west: one number and the range x is kept in |
//! | `rng`         | a small seedable stream of random numbers, for whatever wanders and rolls |
//! | `net`         | length-prefixed framing over a stream                   |
//! | `hook`        | `hook!`: a function a mod may wrap, ending in the game's own |
//! | `adopt`       | a process-wide static a loaded mod shares with its host |
//! | `fingerprint` | the number a mod's layout is checked by, and how a game folds this crate's into its own |
//!
//! ## What a game must not change by moving here
//!
//! These types *are* save files and wire bytes. `Chunk` is `pos` then
//! `blocks`, the blocks as runs; `ChunkPos` is `x` then `z`; a block id is
//! sixteen bits; the index is y-major. None of that is a choice this crate
//! can revisit -- a game's old worlds are written in it.
//!
//! ## What is not here, though it could look like it
//!
//! Any block by name. The engine knows exactly one id, [`AIR`], the empty
//! cell a chunk is born full of; what any other id *is* -- solid, lit,
//! wet -- is the game's, and reaches the engine as a table the game fills
//! ([`BlockTable`]), never as a constant the engine names.

pub mod adopt;
pub mod block_table;
pub mod chunk;
pub mod fingerprint;
pub mod hook;
pub mod net;
pub mod packed;
pub mod rng;
pub mod wrap;

pub use chunk::{BlockId, Chunk, ChunkPos, AIR, CHUNK_SIZE_X, CHUNK_SIZE_Y, CHUNK_SIZE_Z, CHUNK_VOLUME};
pub use block_table::{BlockFacts, BlockTable, MAX_LIGHT};
pub use fingerprint::FINGERPRINT;
