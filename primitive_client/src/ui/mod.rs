//! The interface: everything the player reads, clicks or presses.
//!
//! Two halves that face each other:
//!
//! * **Output** -- `widgets` (panels, buttons, text), and the screens
//!   built out of them: `menu`, `hud`, `hotbar`, `chat`, `death`,
//!   `debug`, `inventory_screen` and `chest_screen`. All of them emit
//!   `HotbarVertex` (Bad Engine's `UiVertex`) into one list, so the whole interface is a single
//!   draw call through a single pipeline. There is no second shader and
//!   no second buffer to keep in step.
//! * **Input** -- `input` (what is held down and where the mouse went)
//!   and `keybinds` (which key means which action). Reading the keyboard
//!   is an interface concern, not a physics one: what the movement code
//!   is handed is a direction, never a key code.
//!
//! Nothing in here decides anything. A menu returns what the player
//! chose, a screen returns geometry, and the frame loop in `main` is
//! what acts on either -- so a screen cannot quietly change the world,
//! and the rules stay in [`crate::logic`] where the server can be the
//! judge of them.

pub mod chat;
pub mod chest_screen;
pub mod craft_menu;
pub mod death;
pub mod downed;
pub mod debug;
// One editable line of text -- Bad Engine's now, under the path every
// screen already used.
pub use bad_engine_ui::field;
pub mod give_screen;
pub mod hotbar;
pub mod hints;
pub mod hud;
pub mod ime;
pub mod input;
pub mod inventory_screen;
pub mod journal;
pub mod ladder_screen;
pub mod lang;
pub mod mannequin;
pub mod keybinds;
pub mod map_screen;
pub mod map_sketch;
pub mod menu;
pub mod names;
pub mod orbit;
#[cfg(test)]
mod overflow_tests;
#[cfg(test)]
mod phone_size_tests;
// Test-only since the interface editor left the game: `ui::snapshot` is
// the one thing still painting screens without a graphics card.
#[cfg(test)]
pub mod preview;
pub mod tips;
pub mod whistle;
pub mod recipe_book;
pub mod server_form;
pub mod sleep;
pub mod split_bar;
pub mod style;
pub mod station_screen;
pub mod scrape_screen;
pub mod snapshot;
pub mod widgets;
pub mod words;
