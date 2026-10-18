//! **What the game says unasked, and the rule for when it may.**
//!
//! A line over the belt that nobody asked for is a cost: the player's
//! verdict on the first three of them was "что за тупые подсказки", and he
//! was right -- they were orders, and they kept coming. What is left obeys
//! two rules, and everything here is written to them:
//!
//! * **A fact, not an order.** "камни лежат прямо на земле", not "подберите
//!   камень": the fact leaves the decision with the player.
//! * **Gone the moment it has been used.** The stone line goes when a stone
//!   is picked up; the book's line goes when the book has been opened. A
//!   line that outlives its use is the nag the rule exists against.
//!
//! What comes back to this module is the players' own reports. The book's
//! line is here because a 1.5.1 player on itch found the recipe book only
//! through the map.

use primitive_shared::inventory::Inventory;

use crate::ui::journal::Journal;
use crate::ui::keybinds::{Action, Keybinds};
use crate::ui::lang::{Language, Msg};

/// The one line over the belt in the first minutes, if there is one.
///
/// **The stone first, then the book.** A player with nothing in the world
/// has no use for a recipe book -- every row in it wants something they
/// have not held -- and the first thing they pick up is the first thing
/// the book can say anything about. So the plate says where the stones are
/// until one is held (`Journal::first_minute`), then where the book is until
/// it has been opened (`Journal::book_unfound`), and then nothing.
///
/// `touch` is whether the thumb controls are on the glass -- the same
/// answer the HUD is drawn to -- and it picks between the key and the
/// button: "B" on a phone is a key nobody has.
pub fn first_minutes(journal: &Journal, inventory: &Inventory, language: Language, keys: &Keybinds, touch: bool) -> Option<String> {
    if journal.first_minute(inventory) {
        return Some(language.text(Msg::StepStone).to_string());
    }
    if !journal.book_unfound() {
        return None;
    }
    if touch {
        return Some(language.text(Msg::StepRecipesTouch).to_string());
    }
    // A player who unbound the book has said they know where it is.
    keys.key(Action::Recipes)?;
    Some(language.text(Msg::StepRecipes).replace("{key}", keys.label(Action::Recipes)))
}

#[cfg(test)]
#[path = "hints_tests.rs"]
mod tests;
