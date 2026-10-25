//! Which of this game's text fields a phone's keyboard is for.
//!
//! Keeping a phone's input method and the game's own copy of a field in
//! step -- and the two bugs that taught why the mirror has to know *which*
//! field it mirrors -- is Bad Engine's (`bad_engine_ui::ime`, re-exported
//! here). What is the game's: its fields ([`Target`]), the join of its two
//! things a player types into ([`Typing`]: a menu form and the chat box),
//! and the hook that types into them on a phone nobody can drive
//! ([`Probe`]). The tests walk the real hit-testing of every form the game
//! has, which is why they stayed here too.

pub use bad_engine_ui::ime::{Fields, Request};

use crate::ui::{chat::Chat, menu::Menu};

/// What the game and the platform's editor last agreed a field said, for
/// this game's fields.
pub type Mirror = bad_engine_ui::ime::Mirror<Target>;

/// Which text field the on-screen keyboard is for.
///
/// **The identity is the field, not the screen it is on.** Two screens
/// that both focus `Field::Name` are, to a keyboard, the same field: it
/// is up, it is pointed at a name, and nothing has to be renegotiated.
/// What can still differ is the *content* -- a form that reset the name
/// under it -- and that is caught a frame later by the push-back in
/// [`Mirror::sync`], which is what the push-back is for. Putting the
/// screen in here as well would buy one frame and cost an enum that has
/// to be kept in step with `Menu::accepts_text` by hand, which is the
/// same class of bug as the one this module is fixing.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Target {
    /// A field of one of the menu's forms: a world's name or seed, a
    /// server's name or address, the player's own name.
    Menu(crate::ui::menu::Field),
    /// The chat box.
    Chat,
}

/// What `PRIMITIVE_IME_TYPE` asked to be typed, and into which box.
///
/// **The hook exists because a phone cannot be driven.** MIUI refuses
/// the shell `INJECT_EVENTS`, so there is no tap and no keystroke a
/// script can deliver, and everything that has to be checked on a
/// device has to be reachable from the environment or it cannot be
/// checked twice by the same method. See `CLAUDE.md`.
///
/// Two spellings:
///
/// * `PRIMITIVE_IME_TYPE=<text>` -- the original: `<text>` is committed
///   into the new world's name, exactly as an input method commits, and
///   the world is created. What that proves is that Cyrillic survives
///   the round trip.
/// * `PRIMITIVE_IME_TYPE=seed:<digits>` -- the same for the *second*
///   box on the form, which is the one the player reported. It types a
///   name first, then commits its last character on the same frame as
///   the tap that moves to the seed box, because that is the frame the
///   bug lived on: the editor's copy is polled rather than delivered,
///   so a character committed between two frames lands together with
///   the tap.
///
/// The name it uses for that run ends in digits **on purpose**. With
/// the bug, `world2024` in the name box put `2024` in the seed box and
/// left `world202` behind; both halves are then readable off the
/// created world's `world.toml` with `adb ... run-as`, which is the
/// only way to read anything off this phone.
pub struct Probe {
    pub name: String,
    /// What to type into the seed box, or `None` for a name-only run.
    pub seed: Option<String>,
}

/// The name the seed run types, chosen so that the failure is visible
/// in the artefact rather than only in a log.
const PROBE_NAME: &str = "world2024";

impl Probe {
    pub fn parse(value: &str) -> Self {
        match value.strip_prefix("seed:") {
            Some(seed) => Self {
                name: PROBE_NAME.to_owned(),
                seed: Some(seed.to_owned()),
            },
            None => Self {
                name: value.to_owned(),
                seed: None,
            },
        }
    }
}

/// The menu and the chat box, seen as "the one thing being typed into".
///
/// The game has two things a player types into and they are unrelated
/// -- a menu form and the chat box -- but a phone has one input method,
/// holding one field. This is the join.
///
/// The chat box wins where both are somehow open, which cannot happen
/// today (the box belongs to a running world and the forms to the menu)
/// and is written down anyway, because a rule that is not written is a
/// rule the next screen gets wrong.
pub struct Typing<'a> {
    pub menu: &'a mut Menu,
    pub chat: &'a mut Chat,
}

impl Fields for Typing<'_> {
    type Target = Target;

    fn focused(&self) -> Option<Target> {
        if self.chat.is_typing() {
            Some(Target::Chat)
        } else if self.menu.accepts_text() {
            Some(Target::Menu(self.menu.focus))
        } else {
            None
        }
    }

    fn text(&self) -> String {
        if self.chat.is_typing() {
            self.chat.typed_text().to_owned()
        } else {
            self.menu.focused_text().to_owned()
        }
    }

    fn set_text(&mut self, text: &str) {
        if self.chat.is_typing() {
            self.chat.set_typed_text(text);
        } else {
            self.menu.set_focused_text(text);
        }
    }
}

#[cfg(test)]
#[path = "ime_tests.rs"]
mod tests;
