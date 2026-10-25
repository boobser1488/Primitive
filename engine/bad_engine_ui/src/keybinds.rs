//! What each key does, and how that survives a restart.
//!
//! ## Why the indirection
//!
//! Every action used to name its key inline -- `is_down(KeyCode::KeyW)`
//! scattered through the frame loop, `KeyCode::KeyI` in the event match.
//! That is fine right up until someone wants a different layout, at
//! which point the answer is "edit the source", and it is silently wrong
//! for anyone not on QWERTY: `KeyCode` is a *physical* position, so a
//! player on AZERTY walks forward with the key labelled Z.
//!
//! ## Why names rather than codes on disk
//!
//! `KeyCode` has no stable numeric form and no serde support, and a
//! settings file full of integers is a settings file nobody can edit by
//! hand. The table below maps both ways; anything not in it cannot be
//! bound, which is the point -- an unbindable key is better than a
//! binding that silently does nothing.

use std::collections::BTreeMap;
use std::marker::PhantomData;

use serde::{Deserialize, Serialize};
// The engine's own key type, not the window library's. Aliased to the
// name the table below already used, because every entry means exactly
// what it did before -- a physical position -- and renaming sixty rows
// to say so would be churn. See `bad_engine_platform::Key`.
use bad_engine_platform::Key as KeyCode;

/// Something a player can bind a key to: a game's own list of actions.
///
/// **The list is the game's and the bookkeeping is here.** Which actions
/// there are, what each is called in the settings file and which key it
/// starts on are decisions about one game; that a binding is stored by
/// name, that a key taken by one action is taken off every other, that a
/// file edited by hand cannot leave a binding that does nothing -- those
/// are the same for any game, and were learnt once.
pub trait Bindable: Copy + PartialEq + 'static {
    /// Every action, in the order a controls screen lists them -- and the
    /// order in which two actions on one key are asked, so the first wins.
    const ALL: &'static [Self];

    /// The field name used in the settings file. Stable for ever: a
    /// renamed action is a binding every player loses on the next start.
    fn setting_name(self) -> &'static str;

    /// The key it is on until the player says otherwise.
    fn default_key(self) -> KeyCode;

    /// A game's own repair of a file written by an older build, run at
    /// the end of [`Bindings::sanitize`]: a key that moved from one action
    /// to another, say, where the file still has the old layout. Nothing,
    /// unless a game has such a history.
    fn migrate(_binds: &mut Bindings<Self>) {}
}

/// The bindings, as they are stored and used.
///
/// A plain map keyed by the settings-file name, so an unknown entry in
/// the file is ignored rather than fatal and a missing one falls back to
/// the default. Serialised as that map and nothing else (`bound`), so a
/// file written before the actions became a game's type parameter reads
/// back unchanged.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, bound = "")]
pub struct Bindings<A: Bindable> {
    bound: BTreeMap<String, String>,
    #[serde(skip)]
    actions: PhantomData<fn() -> A>,
}

impl<A: Bindable> Default for Bindings<A> {
    fn default() -> Self {
        let mut bound = BTreeMap::new();
        for &action in A::ALL {
            bound.insert(action.setting_name().to_string(), key_name(action.default_key()).to_string());
        }
        Self { bound, actions: PhantomData }
    }
}

impl<A: Bindable> Bindings<A> {
    /// The key bound to an action, if it has one.
    ///
    /// `None` is a real state, not an error: binding a key that another
    /// action already held leaves that other action with nothing, and
    /// the controls screen says so. Pretending it fell back to its
    /// default would put two actions on one key again, which is the bug
    /// this returns an `Option` to avoid.
    ///
    /// A *missing* entry is different from an unbound one -- it means a
    /// settings file written before this action existed, and it gets the
    /// default.
    pub fn key(&self, action: A) -> Option<KeyCode> {
        match self.bound.get(action.setting_name()) {
            Some(name) if name == NONE => None,
            Some(name) => key_from_name(name),
            None => Some(action.default_key()),
        }
    }

    /// What to show on the controls screen.
    pub fn label(&self, action: A) -> &'static str {
        match self.key(action) {
            Some(key) => key_name(key),
            None => NONE,
        }
    }

    /// Binds a key, taking it off whatever else had it.
    ///
    /// Stealing rather than refusing: a player rebinding forward to `E`
    /// when `E` is already something else means they want it on forward,
    /// and a refusal leaves them hunting for what is holding it. The
    /// action that lost its key falls back to its default, which is
    /// visible on the same screen.
    pub fn bind(&mut self, action: A, key: KeyCode) {
        let name = key_name(key);
        if name == UNKNOWN {
            return;
        }
        for &other in A::ALL {
            if other != action && self.key(other) == Some(key) {
                // Explicitly unbound, not merely forgotten: a forgotten
                // entry falls back to its default, which is usually the
                // very key that was just taken.
                self.bound.insert(other.setting_name().to_string(), NONE.to_string());
            }
        }
        self.bound.insert(action.setting_name().to_string(), name.to_string());
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Drops entries that no longer name a real action or a real key, so
    /// a file edited by hand cannot leave a binding that does nothing --
    /// and then lets the game repair what its own history needs
    /// ([`Bindable::migrate`]).
    pub fn sanitize(&mut self) {
        self.bound.retain(|action, key| {
            A::ALL.iter().any(|a| a.setting_name() == action) && (key == NONE || key_from_name(key).is_some())
        });
        A::migrate(self);
    }

    /// Whether the file names this action at all -- as opposed to it
    /// falling back to its default because the file predates it. What a
    /// [`Bindable::migrate`] asks to tell an old file from a new one.
    pub fn is_written(&self, action: A) -> bool {
        self.bound.contains_key(action.setting_name())
    }

    /// Puts `key` on `action` -- or nothing, for `None` -- **without**
    /// taking it off anything else: for a [`Bindable::migrate`] that has
    /// already looked, where [`bind`](Self::bind) is what a player's
    /// choice goes through.
    pub fn write(&mut self, action: A, key: Option<KeyCode>) {
        let name = key.map_or(NONE, key_name);
        self.bound.insert(action.setting_name().to_string(), name.to_string());
    }

    /// The table as the settings file has it, name to name: for a test
    /// that writes the file a person might have written by hand.
    #[cfg(any(test, feature = "test-support"))]
    pub fn written_mut(&mut self) -> &mut BTreeMap<String, String> {
        &mut self.bound
    }
}

/// What a key outside the table is called: not a binding.
pub const UNKNOWN: &str = "?";
/// What an action with no key at all is written as.
pub const NONE: &str = "--";

/// Keys a player may bind, and what to call them.
///
/// Deliberately not exhaustive. Modifiers that the window manager eats,
/// and keys with no printed label, are worse than useless as bindings --
/// they look bound and do nothing.
pub const KEYS: &[(KeyCode, &str)] = &[
    (KeyCode::KeyA, "A"), (KeyCode::KeyB, "B"), (KeyCode::KeyC, "C"),
    (KeyCode::KeyD, "D"), (KeyCode::KeyE, "E"), (KeyCode::KeyF, "F"),
    (KeyCode::KeyG, "G"), (KeyCode::KeyH, "H"), (KeyCode::KeyI, "I"),
    (KeyCode::KeyJ, "J"), (KeyCode::KeyK, "K"), (KeyCode::KeyL, "L"),
    (KeyCode::KeyM, "M"), (KeyCode::KeyN, "N"), (KeyCode::KeyO, "O"),
    (KeyCode::KeyP, "P"), (KeyCode::KeyQ, "Q"), (KeyCode::KeyR, "R"),
    (KeyCode::KeyS, "S"), (KeyCode::KeyT, "T"), (KeyCode::KeyU, "U"),
    (KeyCode::KeyV, "V"), (KeyCode::KeyW, "W"), (KeyCode::KeyX, "X"),
    (KeyCode::KeyY, "Y"), (KeyCode::KeyZ, "Z"),
    (KeyCode::Space, "SPACE"),
    (KeyCode::ShiftLeft, "L SHIFT"),
    (KeyCode::ShiftRight, "R SHIFT"),
    (KeyCode::ControlLeft, "L CTRL"),
    (KeyCode::ControlRight, "R CTRL"),
    (KeyCode::AltLeft, "L ALT"),
    (KeyCode::Tab, "TAB"),
    (KeyCode::Slash, "/"),
    (KeyCode::CapsLock, "CAPS"),
    (KeyCode::ArrowUp, "UP"),
    (KeyCode::ArrowDown, "DOWN"),
    (KeyCode::ArrowLeft, "LEFT"),
    (KeyCode::ArrowRight, "RIGHT"),
    (KeyCode::F1, "F1"), (KeyCode::F2, "F2"), (KeyCode::F3, "F3"),
    (KeyCode::F4, "F4"), (KeyCode::F5, "F5"), (KeyCode::F6, "F6"),
    (KeyCode::F7, "F7"), (KeyCode::F8, "F8"),
    (KeyCode::F9, "F9"), (KeyCode::F10, "F10"), (KeyCode::F11, "F11"),
    (KeyCode::F12, "F12"),
];

pub fn key_name(key: KeyCode) -> &'static str {
    KEYS.iter()
        .find(|(code, _)| *code == key)
        .map(|(_, name)| *name)
        .unwrap_or(UNKNOWN)
}

pub fn key_from_name(name: &str) -> Option<KeyCode> {
    KEYS.iter()
        .find(|(_, label)| label.eq_ignore_ascii_case(name))
        .map(|(code, _)| *code)
}

/// Whether a key may be bound at all.
pub fn is_bindable(key: KeyCode) -> bool {
    key_name(key) != UNKNOWN
}
