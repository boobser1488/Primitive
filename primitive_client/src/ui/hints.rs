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

/// A thing in the hand whose use nothing on the screen names.
///
/// **One today, and that is the bar to clear.** A hoe is the one tool in
/// the game that is used with the *other* button: every pick, axe and knife
/// is held down on what it works, and a hoe held down on turf digs the turf
/// up -- which is what a 1.5.1 player on itch did, by mouse and by finger,
/// and wrote in to say the hoe "only breaks the dirt". A tool whose use is
/// the one a player tries first does not need a line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HandHint {
    /// A hoe: the right click, or a short tap, turns turf into a furrow.
    Till,
}

impl HandHint {
    /// What the line says, for this hand on this hardware: the button on a
    /// keyboard and mouse, the gesture on glass -- where the difference
    /// between a tap and a held finger *is* the difference between a furrow
    /// and a hole (`touch::Touch::is_mining`).
    pub fn text(self, language: Language, touch: bool) -> &'static str {
        match self {
            HandHint::Till => language.text(if touch { Msg::HoeHowTouch } else { Msg::HoeHow }),
        }
    }
}

/// What the hand holds that wants a line, if anything.
pub fn hand_hint(held: Option<primitive_shared::types::BlockId>) -> Option<HandHint> {
    held.filter(|&block| primitive_shared::types::is_hoe(block)).map(|_| HandHint::Till)
}

/// The hand hints already said this session.
///
/// **Once a session, not once a life.** The horse's way down is said once a
/// ride (`Horseback::told_how_down`) for the same reason: a line said once
/// ever is a line missed for good by a player who was looking at a wolf
/// when it came up, and a session is short enough that a second hoe a
/// week later is a reminder rather than a nag.
#[derive(Debug, Default)]
pub struct Told {
    said: std::collections::HashSet<HandHint>,
}

impl Told {
    /// The line to put up now, if the hand wants one not yet said: marks it
    /// said. The caller asks only while the banner is free, so the line is
    /// never drawn over a refusal the server has just sent.
    pub fn take(&mut self, held: Option<primitive_shared::types::BlockId>) -> Option<HandHint> {
        let hint = hand_hint(held)?;
        self.said.insert(hint).then_some(hint)
    }
}

/// Puts the hand's line on the banner, if it has one not yet said and the
/// banner is free: what `run` does every frame, and what a scenario's frame
/// does, from this one function so the two cannot say it differently.
///
/// **Only while the banner is free**: a refusal the server has just sent is
/// the more urgent sentence, and a line drawn over it would bury the reason
/// a click did nothing under the explanation of what clicks do. The line
/// waits; `Told` is not marked until it is actually shown.
pub fn tell_the_hand(
    told: &mut Told,
    held: Option<primitive_shared::types::BlockId>,
    notice: &mut Option<(String, std::time::Instant)>,
    now: std::time::Instant,
    language: Language,
    touch: bool,
) {
    let quiet = notice
        .as_ref()
        .is_none_or(|(_, at)| now.saturating_duration_since(*at).as_secs_f32() >= crate::ui::hud::NOTICE_SECONDS);
    if !quiet {
        return;
    }
    if let Some(hint) = told.take(held) {
        *notice = Some((hint.text(language, touch).to_string(), now));
    }
}

#[cfg(test)]
#[path = "hints_tests.rs"]
mod tests;
