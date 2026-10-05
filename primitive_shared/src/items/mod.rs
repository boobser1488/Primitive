//! What a player carries, wears and leaves behind.
//!
//! | module      | what it settles |
//! |-------------|-----------------|
//! | `inventory` | slots, stacks and what fits where |
//! | `equipment` | what a person is wearing and what it is worth |
//! | `cache`     | a hole in the ground with a bundle or a lidded pot in it |
//! | `stall`     | a barter stall: goods left out with a price on them |
//! | `trail`     | the walk a player made while carrying a map, and the marks they left |

pub mod inventory;
pub mod equipment;
pub mod cache;
pub mod stall;
pub mod trail;
