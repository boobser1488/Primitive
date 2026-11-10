//! This game's actions, and the keys they start on.
//!
//! How a binding is stored, stolen, sanitised and read back is Bad
//! Engine's (`bad_engine_ui::keybinds`, re-exported here): it is the same
//! for any game, and the reasons for each of its rules -- names rather
//! than codes on disk, stealing rather than refusing, a dead binding never
//! surviving a hand-edited file -- are written there. What is here is the
//! list: what a player of this game can do with a key, what each is
//! called in the settings file and on the controls screen, where it
//! starts, and the one repair this game's history needs ([`Action`]'s
//! `migrate`: eating moved off E).

pub use bad_engine_ui::keybinds::*;
// The engine's own key type, not the window library's. Aliased to the
// name the table below already used, because every entry means exactly
// what it did before -- a physical position -- and renaming sixty rows
// to say so would be churn. See `crate::platform::Key`.
use crate::platform::Key as KeyCode;

use crate::ui::lang::{Language, Msg};

/// The bindings, as they are stored and used: the engine's table over
/// this game's actions. Serialised as it always was, a map of names.
pub type Keybinds = Bindings<Action>;

/// Something the player can bind a key to.
///
/// `Hash` and the serde pair because a button on the glass can carry one
/// (`settings::Emits::Bound`), and that is written into the settings file
/// by the same name the binding is (`setting_name`) -- one spelling for
/// one action, so a hand-edited file says `eat` in both places.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Action {
    Forward,
    Back,
    Left,
    Right,
    Jump,
    Sprint,
    /// **On a horse: walk, and get down. On foot: crouch.** Held with
    /// forward, the horse walks rather than trots (`horse::Gait`); pressed
    /// with the horse standing, the rider gets off. A key of its own because
    /// the two it might have borrowed are the horse's: the jump key jumps it
    /// and the sprint key gallops it. On foot it is the crouch, toggled
    /// (`physics::Player::crouch_key`) -- C is where a crouch lives in every
    /// game that has one, and a rider's feet are in the stirrups, so the two
    /// never mean something at once. **One action and not two on one key**:
    /// the bindings give a key to one action (a second on the same key is
    /// dead), and a crouch rebound away from the reins would have been a
    /// rebinding nobody asked for. The setting's name stays `rein`, so every
    /// settings file keeps its key.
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
    /// **Two notes through the lips**, for a friend to find you by
    /// (`ui::whistle`). H, which nothing else had, under the right edge of
    /// the left hand: reached without letting go of the walk.
    Whistle,
    /// The chat box, opened with a `/` already in it: the command line.
    ///
    /// Its own key rather than T and then a slash, because the commands
    /// are the half of the chat a player uses alone -- and a slash typed
    /// first is the hint (`Chat::command_hint`) on screen at once.
    Command,
}

impl Action {
    /// Every action, in the order the controls screen lists them.
    pub const ALL: [Action; 23] = [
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
        Action::Whistle,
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
            Action::Whistle => Msg::Whistle,
            Action::Command => Msg::OpenCommand,
        }
    }

    /// What a button on the glass that presses this action's key says
    /// (`settings::Emits::Bound`), in the player's language.
    ///
    /// **Short, and its own rows where the list's name is long.** The
    /// controls screen's name is a line of a list, written for a row as
    /// wide as the panel -- `CROUCH / HORSE: WALK, OFF` -- and a label on
    /// the glass is fitted to its button (`widgets::scale_to_fit`), so a
    /// long one comes out in letters too small to read under a thumb.
    /// Where the glass already has a word for the thing (JUMP, PACK,
    /// CROUCH, SHIELD, CHAT) it is that word, so the player's own button
    /// for the crouch reads like the shipped one.
    pub fn short_label(self, language: Language) -> &'static str {
        language.text(self.short_msg())
    }

    /// The row [`Action::short_label`] reads.
    fn short_msg(self) -> Msg {
        match self {
            Action::Forward => Msg::KeyForward,
            Action::Back => Msg::KeyBack,
            Action::Left => Msg::KeyLeft,
            Action::Right => Msg::KeyRight,
            Action::Jump => Msg::ThumbJump,
            Action::Sprint => Msg::Sprint,
            Action::Rein => Msg::ThumbCrouch,
            Action::Inventory => Msg::ThumbPack,
            Action::Drop => Msg::KeyDrop,
            Action::Eat => Msg::Eat,
            Action::PickUp => Msg::ThumbPickUp,
            Action::Respawn => Msg::KeyRespawn,
            Action::ToggleStats => Msg::KeyStats,
            Action::ToggleFullscreen => Msg::KeyFullscreen,
            Action::Map => Msg::MapTab,
            Action::Recipes => Msg::ThumbRecipes,
            Action::Give => Msg::GiveTab,
            Action::ToggleHud => Msg::KeyHud,
            Action::Guard => Msg::ThumbGuard,
            Action::FreeLook => Msg::KeyLook,
            Action::Chat => Msg::ThumbChat,
            Action::Whistle => Msg::ThumbWhistle,
            Action::Command => Msg::KeyCommand,
        }
    }

    /// The action a settings-file name stands for, if any.
    pub fn named(name: &str) -> Option<Action> {
        Action::ALL.into_iter().find(|action| action.key() == name)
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
            Action::Whistle => "whistle",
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
            Action::Whistle => KeyCode::KeyH,
            // Where the slash is printed on the board the labels come
            // from. On a Russian layout that key types a full stop; the
            // box gets a `/` whatever the layout, because it is put there
            // rather than typed (see `frame::events`).
            Action::Command => KeyCode::Slash,
        }
    }
}

impl Bindable for Action {
    const ALL: &'static [Action] = &Action::ALL;

    fn setting_name(self) -> &'static str {
        self.key()
    }

    fn default_key(self) -> KeyCode {
        Action::default_key(self)
    }

    /// **E went from eating to picking up.** Every file written before
    /// the pick-up key existed names every action, eating on E among
    /// them, and names no pick-up -- which then falls back to its
    /// default, E, and two actions share a key: the first in `ALL` wins
    /// and the other is dead. So a file like that is moved to the layout
    /// that ships, eating to F -- unless the player has put something of
    /// their own on F, in which case eating is left unbound, where the
    /// controls screen shows it, rather than taking their key.
    fn migrate(binds: &mut Keybinds) {
        if !binds.is_written(Action::PickUp) && binds.key(Action::Eat) == Some(Action::PickUp.default_key()) {
            let moved = Action::Eat.default_key();
            let taken = Action::ALL.iter().any(|&other| other != Action::Eat && binds.key(other) == Some(moved));
            binds.write(Action::Eat, if taken { None } else { Some(moved) });
        }
    }
}

impl serde::Serialize for Action {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.key())
    }
}

impl<'de> serde::Deserialize<'de> for Action {
    /// **An unknown name is an error here, and only here.** The one
    /// reader of it -- the player's own buttons, `settings::
    /// custom_of_any_length` -- tries each button on its own and passes
    /// over one it cannot read, so a retired binding costs its button and
    /// nothing else.
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let name = String::deserialize(deserializer)?;
        Action::named(&name).ok_or_else(|| serde::de::Error::custom(format!("no binding is called {name:?}")))
    }
}

#[cfg(test)]
#[path = "keybinds_tests.rs"]
mod tests;
