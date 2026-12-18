//! The game's style sheet: `assets/ui/style.toml`.
//!
//! The sheet's machinery -- roles as data, the cascade of inks onto the
//! surface being written on, per-element overrides applied to the very
//! rectangle a screen both draws and hit-tests, the file re-read while
//! the game runs -- is Bad Engine's (`bad_engine_ui::style`, re-exported
//! here under the names every screen already used), and so is the long
//! argument for why it is a sheet and not CSS, and why charcoal.
//!
//! What is the game's is **the sheet itself**: its type scale, its inks,
//! its materials. The copy compiled into the binary is handed to the
//! engine at startup ([`install`]); a file at `assets/ui/style.toml`
//! beside the executable wins over it, the way a block texture or the
//! font does, and on a desktop it is re-read when it changes ([`poll`]).
//!
//! **The engine carries a sheet of its own, and it is this one.** The
//! game's tests draw every screen without starting the game, so nothing
//! has handed the game's sheet over when they run, and they draw with the
//! engine's. `the_engine_draws_the_tests_in_the_sheet_the_game_ships`
//! holds the two to each other, so a change to the look made here and not
//! there is a red test rather than a suite that checks a different game
//! from the one that ships.

use std::path::Path;

pub use bad_engine_ui::style::*;

/// The sheet the binary carries.
pub const DEFAULT_SHEET: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets/ui/style.toml"));

/// Where the sheet lives under the assets directory. ASCII, because an
/// APK asset is opened by a C string (see `CLAUDE.md`).
pub const SHEET_PATH: &str = "ui/style.toml";

/// Hands the game's sheet to the interface, before anything is drawn.
///
/// The one place it is said, at the top of `start`. A sheet that does not
/// parse fails the build's own test long before it gets here; what this
/// can still meet is a screen drawn before it was called, which is said
/// on the console rather than ignored.
pub fn install() {
    if let Err(e) = set_builtin(DEFAULT_SHEET) {
        eprintln!("warning: the game's style sheet was not installed ({e})");
    }
}

/// Reads `assets/ui/style.toml` under `assets_dir` if there is one, and
/// remembers it for [`poll`].
pub fn use_assets_dir(assets_dir: &Path) {
    watch_file(&assets_dir.join(SHEET_PATH));
}

#[cfg(test)]
#[path = "style_tests.rs"]
mod tests;
