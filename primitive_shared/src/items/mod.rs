//! What a player carries, wears and leaves behind.
//!
//! | module      | what it settles |
//! |-------------|-----------------|
//! | `inventory` | slots, stacks and what fits where |
//! | `equipment` | what a person is wearing and what it is worth |
//! | `cache`     | a hole in the ground with a bundle or a lidded pot in it |
//! | `trail`     | the walk a player made while carrying a map, and the marks they left |
//! | `landing`   | how a dropped or thrown thing comes down: rebound, grip and tumble by shape and ground |

pub mod inventory;
pub mod equipment;
pub mod cache;
pub mod trail;
pub mod landing;
