//! The line between the game and whatever is holding the window -- the
//! engine's side of it, and the game's touch layer on top.
//!
//! Everything that used to be here but `touch` is Bad Engine's
//! `bad_engine_platform` now (`engine/bad_engine_platform`): the `Event`,
//! `Key`, `Size` and `Window` the game speaks, the winit backend, the
//! clipboard, the console, the crash log and the Android glue. It is
//! re-exported whole, so `crate::platform::Event`,
//! `platform::winit_backend::can_produce` and `platform::android::bootstrap`
//! are the paths they always were -- the move changed where the code is
//! and nothing that calls it.
//!
//! **`touch` stayed, because it is the game.** It decides what a finger
//! on the glass *means* -- a stick, a hotbar slot, the button that
//! dismounts a horse -- and reads the game's settings and hotbar to do
//! it. The engine reports the finger; the game decides. It is built on
//! the engine's `Size`, `TouchId` and `TouchPhase`, reached through the
//! re-export below exactly as before.

pub use bad_engine_platform::*;

pub mod touch;
