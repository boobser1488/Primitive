//! Which keys are held, and which went down this frame.
//!
//! The half of reading a keyboard that is the same in every game: a key
//! event says "down" or "up", and what a frame wants to ask is "is it
//! held" (walking) and "did it go down since the last frame" (a jump, a
//! menu key). What the keys *mean* -- which slot of a bar a number picks,
//! whether a held button is a swing or a draw of a bow -- is the game's,
//! built on this.

use std::collections::HashSet;

use bad_engine_platform::Key;

use crate::keybinds::{Bindable, Bindings};

/// The keys held now, and the ones that went down this frame.
#[derive(Debug, Default)]
pub struct Keys {
    pressed: HashSet<Key>,
    /// Keys that went down this frame. Kept as a set rather than one
    /// jump flag because "was this action just pressed" is a question
    /// every rebindable action can ask, and hard-coding Space meant
    /// rebinding jump left the old key still jumping.
    pressed_this_frame: HashSet<Key>,
}

impl Keys {
    /// A key went down or up. A key already held that is reported down
    /// again -- a keyboard's auto-repeat -- is not a new press.
    pub fn set(&mut self, key: Key, is_pressed: bool) {
        if is_pressed {
            if !self.pressed.contains(&key) {
                self.pressed_this_frame.insert(key);
            }
            self.pressed.insert(key);
        } else {
            self.pressed.remove(&key);
        }
    }

    pub fn is_down(&self, key: Key) -> bool {
        self.pressed.contains(&key)
    }

    /// Whether `key` went down this frame: the press edge, not the held
    /// state. A jump has to fire once per press, or holding the key
    /// auto-hops.
    pub fn went_down(&self, key: Key) -> bool {
        self.pressed_this_frame.contains(&key)
    }

    /// Whether the key bound to an action is held.
    ///
    /// Everything that used to name a key inline goes through here, so a
    /// rebound key takes effect everywhere at once -- and so a player on a
    /// non-QWERTY layout is not walking forward with the key labelled Z.
    pub fn action_down<A: Bindable>(&self, binds: &Bindings<A>, action: A) -> bool {
        binds.key(action).is_some_and(|key| self.is_down(key))
    }

    /// Whether the key bound to an action went down this frame.
    pub fn action_pressed<A: Bindable>(&self, binds: &Bindings<A>, action: A) -> bool {
        binds.key(action).is_some_and(|key| self.went_down(key))
    }

    /// Lets one key up, whatever the keyboard says: for a key put down by
    /// a gesture that has no release coming.
    pub fn release(&mut self, key: Key) {
        self.pressed.remove(&key);
    }

    /// Forgets every held key.
    ///
    /// For when the window loses the keyboard -- a pause menu, an
    /// alt-tab. Key-up events don't arrive while the window isn't
    /// focused, so without this the player comes back still walking
    /// forward into whatever they were walking into.
    pub fn release_all(&mut self) {
        self.pressed.clear();
        self.pressed_this_frame.clear();
    }

    /// The frame is over: nothing has gone down in the next one yet.
    pub fn end_frame(&mut self) {
        self.pressed_this_frame.clear();
    }
}

/// Which of the number row's ten keys this is, counting from the `1`:
/// `1` is 0 and `0` is 9, the way the row sits on the keyboard -- what a
/// bar of ten squares, or a list of ten choices, is picked by.
pub fn number_row(key: Key) -> Option<usize> {
    match key {
        Key::Digit1 => Some(0),
        Key::Digit2 => Some(1),
        Key::Digit3 => Some(2),
        Key::Digit4 => Some(3),
        Key::Digit5 => Some(4),
        Key::Digit6 => Some(5),
        Key::Digit7 => Some(6),
        Key::Digit8 => Some(7),
        Key::Digit9 => Some(8),
        // The numeric row wraps to 0 for the tenth, the way the key
        // itself sits on the keyboard.
        Key::Digit0 => Some(9),
        _ => None,
    }
}
