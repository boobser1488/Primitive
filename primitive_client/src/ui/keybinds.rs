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

use serde::{Deserialize, Serialize};
// The game's own key type, not the window library's. Aliased to the
// name the table below already used, because every entry means exactly
// what it did before -- a physical position -- and renaming sixty rows
// to say so would be churn. See `crate::platform::Key`.
use crate::platform::Key as KeyCode;

use crate::ui::lang::{Language, Msg};

/// Something the player can bind a key to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Forward,
    Back,
    Left,
    Right,
    Jump,
    Sprint,
    /// **On a horse: walk, and get down.** Held with forward, the horse
    /// walks rather than trots (`horse::Gait`); pressed with the horse
    /// standing, the rider gets off. A key of its own because the two it
    /// might have borrowed are the horse's: the jump key jumps it and the
    /// sprint key gallops it. On foot it does nothing -- see `Keybinds`'s
    /// note on keys that mean something only somewhere.
    Rein,
    /// Held to lay a *single layer* of loose material instead of a
    /// whole block. See `types::layer_placement`.
    Inventory,
    Drop,
    /// Eat whatever is in the selected hotbar slot.
    ///
    /// A key rather than a gesture on the food itself, and that is the
    /// decision worth writing down. The alternatives were right-click
    /// while holding it -- which collides with placing a block, and
    /// every food here is unplaceable but *some future one might not
    /// be* -- and a button on the inventory screen, which means opening
    /// a screen to do the most ordinary thing in the game. A key you
    /// press while walking is what eating actually is.
    Eat,
    /// **Bend down for the thing in the crosshair**: a drop on the ground
    /// or an arrow stuck in a tree (`frame::interact::pick_up_aimed`). It
    /// is the only way anything on the ground reaches the pack now -- things
    /// used to be walked up -- so it has the key under the left hand's
    /// middle finger, E, which every game that has a "take" puts it on.
    /// Eating moved one key over to F for it.
    PickUp,
    Respawn,
    // `ToggleFog` was here, on F, and went with the fog's setting: the fog
    // is always on (`ClientSettings`, under "fog"). A settings file that
    // still binds `toggle_fog` loads; the unknown name is passed over.
    ToggleStats,
    /// Borderless fullscreen, on and off.
    ToggleFullscreen,
    /// The journal, open at the map.
    Map,
    /// The journal, open at the recipe book.
    ///
    /// Two keys for one screen, because the two pages are asked for by
    /// two different questions -- "where am I" and "how do I make this"
    /// -- and a player should not have to open the map to reach the book.
    /// Tab turns between them once either is open.
    Recipes,
    /// The journal, open at the give menu.
    ///
    /// Its own key for the same reason the book has one: a screen only
    /// reachable by opening another and turning the page is a screen
    /// nobody opens. See `ui::give_screen` for why the menu is a page of
    /// the journal at all.
    Give,
    /// The whole heads-up display off and on: hotbar, gauges, notices.
    ///
    /// Tab, and outside the journal only -- inside it Tab turns the page, as
    /// it always has. A player taking a picture, or just looking at the
    /// world, wants the world with nothing over it; a key that does the same
    /// thing the pause menu would need three clicks for is what the request
    /// ("скрытие и открытие hud на tab") was for.
    ToggleHud,
    /// **The shield in the belt, held up** for as long as the key is down.
    ///
    /// A key of its own and not the use button, because the use button is
    /// the other hand's: a spear or a knife stays in the right hand while
    /// the left raises the shield (`fight::shield_in_belt`). With the
    /// shield itself selected the use button raises it too. V, because it
    /// is under the left hand beside the movement keys and nothing had it.
    Guard,
    // `Throw` was here, on F: one of what is in the hand along the look.
    // It is the drop key held now (`logic::arms::Arms::step`) -- a tap lets
    // a thing fall, a hold throws it, further the longer -- because a throw
    // and a drop were two keys for one gesture aimed at two distances, and
    // a hold is a dial where two keys were a switch. A settings file that
    // still binds `throw` loads; the unknown name is passed over.
    /// **Held, the mouse turns the head alone** (`logic::free_look`): the
    /// body and the way the keys walk stay put, and the look goes as far
    /// round as a neck and shoulders carry it. Left Alt, the key a free look
    /// is under in the games that have one.
    FreeLook,
    /// **The chat box, opened empty.** T, where every game with a chat
    /// keeps it. Enter opens it too and always will -- see `ui::chat` for
    /// why Enter is not rebindable -- but Enter is under the right hand
    /// and a player walking with WASD reaches the box with the left.
    Chat,
    /// The chat box, opened with a `/` already in it: the command line.
    ///
    /// Its own key rather than T and then a slash, because the commands
    /// are the half of the chat a player uses alone -- and a slash typed
    /// first is the hint (`Chat::command_hint`) on screen at once.
    Command,
}

impl Action {
    /// Every action, in the order the controls screen lists them.
    pub const ALL: [Action; 22] = [
        Action::Forward,
        Action::Back,
        Action::Left,
        Action::Right,
        Action::Jump,
        Action::Sprint,
        Action::Rein,
        Action::Inventory,
        Action::Drop,
        Action::Eat,
        Action::PickUp,
        Action::Respawn,
        Action::ToggleStats,
        Action::ToggleFullscreen,
        Action::Map,
        Action::Recipes,
        Action::Give,
        Action::ToggleHud,
        Action::Guard,
        Action::FreeLook,
        Action::Chat,
        Action::Command,
    ];

    /// What the controls screen calls this action, in the language the
    /// player has chosen. The key *names* (SPACE, L SHIFT) stay as they
    /// are printed on the keyboard.
    pub fn label(self, language: Language) -> &'static str {
        language.text(self.msg())
    }

    /// The action's row in the language table.
    fn msg(self) -> Msg {
        match self {
            Action::Forward => Msg::WalkForward,
            Action::Back => Msg::WalkBack,
            Action::Left => Msg::StrafeLeft,
            Action::Right => Msg::StrafeRight,
            Action::Jump => Msg::Jump,
            Action::Sprint => Msg::Sprint,
            Action::Rein => Msg::Rein,
            Action::Inventory => Msg::Inventory,
            Action::Drop => Msg::DropItem,
            Action::Eat => Msg::Eat,
            Action::PickUp => Msg::PickUp,
            Action::Respawn => Msg::Respawn,
            Action::ToggleStats => Msg::ToggleStats,
            Action::ToggleFullscreen => Msg::Fullscreen,
            Action::Map => Msg::MapTab,
            Action::Recipes => Msg::RecipesTab,
            Action::Give => Msg::GiveTab,
            Action::ToggleHud => Msg::ToggleHud,
            Action::Guard => Msg::Guard,
            Action::FreeLook => Msg::FreeLook,
            Action::Chat => Msg::OpenChat,
            Action::Command => Msg::OpenCommand,
        }
    }

    /// The field name used in the settings file.
    fn key(self) -> &'static str {
        match self {
            Action::Forward => "forward",
            Action::Back => "back",
            Action::Left => "left",
            Action::Right => "right",
            Action::Jump => "jump",
            Action::Sprint => "sprint",
            Action::Rein => "rein",
            Action::Inventory => "inventory",
            Action::Drop => "drop",
            Action::Eat => "eat",
            Action::PickUp => "pick_up",
            Action::Respawn => "respawn",
            Action::ToggleStats => "toggle_stats",
            Action::ToggleFullscreen => "toggle_fullscreen",
            Action::Map => "map",
            Action::Recipes => "recipes",
            Action::Give => "give",
            Action::ToggleHud => "toggle_hud",
            Action::Guard => "guard",
            Action::FreeLook => "free_look",
            Action::Chat => "chat",
            Action::Command => "command",
        }
    }

    fn default_key(self) -> KeyCode {
        match self {
            Action::Forward => KeyCode::KeyW,
            Action::Back => KeyCode::KeyS,
            Action::Left => KeyCode::KeyA,
            Action::Right => KeyCode::KeyD,
            Action::Jump => KeyCode::Space,
            Action::Sprint => KeyCode::ShiftLeft,
            // C, where a crouch lives in every game that has one: the
            // gesture a hand makes toward the reins.
            Action::Rein => KeyCode::KeyC,
            Action::Inventory => KeyCode::KeyI,
            Action::Drop => KeyCode::KeyQ,
            // **The hand's three, side by side**: Q lets a thing go, E
            // takes one up, F puts one in the mouth. Eating was on E,
            // beside the drop key as "get rid of this, or use it up",
            // until picking up became a key of its own and took the key
            // every game gives "take" (`PickUp`). A settings file that
            // still has eating on E gives it up on load (`sanitize`).
            Action::Eat => KeyCode::KeyF,
            Action::PickUp => KeyCode::KeyE,
            Action::Respawn => KeyCode::KeyR,
            Action::ToggleStats => KeyCode::F3,
            Action::ToggleFullscreen => KeyCode::F11,
            // M for the map because every game with one uses it, and B
            // for the book beside it on the bottom row.
            Action::Map => KeyCode::KeyM,
            Action::Recipes => KeyCode::KeyB,
            // G for give, which is the word the command has always used
            // and the letter nothing else on the board wanted.
            Action::Give => KeyCode::KeyG,
            Action::ToggleHud => KeyCode::Tab,
            Action::Guard => KeyCode::KeyV,
            Action::FreeLook => KeyCode::AltLeft,
            Action::Chat => KeyCode::KeyT,
            // Where the slash is printed on the board the labels come
            // from. On a Russian layout that key types a full stop; the
            // box gets a `/` whatever the layout, because it is put there
            // rather than typed (see `frame::events`).
            Action::Command => KeyCode::Slash,
        }
    }
}

/// The bindings, as they are stored and used.
///
/// A plain map keyed by the settings-file name, so an unknown entry in
/// the file is ignored rather than fatal and a missing one falls back to
/// the default.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Keybinds {
    bound: std::collections::BTreeMap<String, String>,
}

impl Default for Keybinds {
    fn default() -> Self {
        let mut bound = std::collections::BTreeMap::new();
        for action in Action::ALL {
            bound.insert(
                action.key().to_string(),
                key_name(action.default_key()).to_string(),
            );
        }
        Self { bound }
    }
}

impl Keybinds {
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
    pub fn key(&self, action: Action) -> Option<KeyCode> {
        match self.bound.get(action.key()) {
            Some(name) if name == NONE => None,
            Some(name) => key_from_name(name),
            None => Some(action.default_key()),
        }
    }

    /// What to show on the controls screen.
    pub fn label(&self, action: Action) -> &'static str {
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
    pub fn bind(&mut self, action: Action, key: KeyCode) {
        let name = key_name(key);
        if name == UNKNOWN {
            return;
        }
        for other in Action::ALL {
            if other != action && self.key(other) == Some(key) {
                // Explicitly unbound, not merely forgotten: a forgotten
                // entry falls back to its default, which is usually the
                // very key that was just taken.
                self.bound.insert(other.key().to_string(), NONE.to_string());
            }
        }
        self.bound.insert(action.key().to_string(), name.to_string());
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Drops entries that no longer name a real action or a real key, so
    /// a file edited by hand cannot leave a binding that does nothing.
    pub fn sanitize(&mut self) {
        self.bound.retain(|action, key| {
            Action::ALL.iter().any(|a| a.key() == action)
                && (key == NONE || key_from_name(key).is_some())
        });
        // **E went from eating to picking up.** Every file written before
        // the pick-up key existed names every action, eating on E among
        // them, and names no pick-up -- which then falls back to its
        // default, E, and two actions share a key: the first in `ALL` wins
        // and the other is dead. So a file like that is moved to the layout
        // that ships, eating to F -- unless the player has put something of
        // their own on F, in which case eating is left unbound, where the
        // controls screen shows it, rather than taking their key.
        if !self.bound.contains_key(Action::PickUp.key()) && self.key(Action::Eat) == Some(Action::PickUp.default_key()) {
            let moved = Action::Eat.default_key();
            let taken = Action::ALL.iter().any(|&other| other != Action::Eat && self.key(other) == Some(moved));
            let to = if taken { NONE } else { key_name(moved) };
            self.bound.insert(Action::Eat.key().to_string(), to.to_string());
        }
    }
}

const UNKNOWN: &str = "?";
/// What an action with no key at all is written as.
const NONE: &str = "--";

/// Keys a player may bind, and what to call them.
///
/// Deliberately not exhaustive. Modifiers that the window manager eats,
/// and keys with no printed label, are worse than useless as bindings --
/// they look bound and do nothing.
const KEYS: &[(KeyCode, &str)] = &[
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

#[cfg(test)]
#[path = "keybinds_tests.rs"]
mod tests;
