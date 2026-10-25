//! The world closed east to west, as the server and the client see it.
//!
//! **The engine's** (`bad_engine_core::wrap`, Bad Engine step 4): one
//! number and the range positions are kept in, which knows nothing of how
//! a planet's generator closes its fields round the lap. Re-exported so
//! `wrap::Wrap` is the path it always was; who keeps which x, and why, is
//! written there.

pub use bad_engine_core::wrap::*;
