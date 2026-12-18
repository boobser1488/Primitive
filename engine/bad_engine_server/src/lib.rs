//! Bad Engine's authority: the parts of a voxel game's server that keep
//! time and make terrain, and decide nothing about the game.
//!
//! | module     | what it settles                                            |
//! |------------|------------------------------------------------------------|
//! | `clock`    | the world's hour and calendar, counted in ticks and set by hand |
//! | `schedule` | when the next tick is due: a grid, caught up when late, forgiven past a pause |
//! | `pacer`    | a tick loop that runs when a harness asks and not a tick more |
//! | `chunkgen` | the queue and pool of threads terrain is made on, nearest first and once |
//! | `credentials` | players' passwords (argon2id), their devices' keys, and the waits after wrong guesses |
//! | `store`    | the authority's chunks: a sharded cache, the edits kept apart from the terrain, the one door every write comes through |
//! | `interest` | who is near whom this tick: a grid at the interest radius, closed round a planet's date line |
//! | `admission` | who may knock: connections counted per address and at the door, and who has which chunk |
//!
//! What a tick *does*, what a chunk is generated *from* and what the clock
//! is *told* to a client are the game's: the pool makes chunks through a
//! [`chunkgen::WorldCache`] the game implements, and the clock hands out
//! numbers, not a message. The password table files names under the
//! game's ids and writes through the game's disk ([`credentials::Keeping`]).

pub mod chunkgen;
pub mod clock;
pub mod admission;
pub mod credentials;
pub mod interest;
pub mod listener;
pub mod session;
pub mod store;
pub mod pacer;
pub mod schedule;

/// **This crate's layout fingerprint**, which a game folds into its own
/// (`bad_engine_core::fingerprint::fold`): the clock, the pool and the
/// pacer are fields of a game's server context, which a native mod reads
/// by layout.
pub const FINGERPRINT: u64 = bad_engine_core::fingerprint::hex(env!("BAD_ENGINE_ABI_FINGERPRINT"));
