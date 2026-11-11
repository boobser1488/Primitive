//! The lighting quality setting -- Bad Engine's since step 8b-2d-i
//! (`bad_engine_render::lighting`, re-exported here whole, the module note
//! with it). What is here is the tests that hold this game's terrain shader
//! and the sky it draws to the switch lines the setting rewrites.

pub use bad_engine_render::lighting::*;
// The tests' own: what they read through `super::*` that the engine's
// module imports privately.
#[cfg(test)]
use std::borrow::Cow;

#[cfg(test)]
#[path = "lighting_tests.rs"]
mod tests;
