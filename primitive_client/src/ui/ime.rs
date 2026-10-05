//! Keeping a phone's input method and the game's text field in step.
//!
//! On a desktop there is one copy of a text field and the game owns it.
//! On Android there are two: GameTextInput's `Editable`, which the
//! keyboard writes into, and the game's own `TextField`, which is what
//! gets drawn and saved. Neither can be deleted -- see
//! `platform::Window::ime_owns_text` -- so they are reconciled once a
//! frame, and this is where that is decided.
//!
//! ## Why any of this is a module rather than nine lines in the frame
//! loop
//!
//! Because it was nine lines in the frame loop, and they were wrong in
//! a way nothing could see. A phone cannot be driven (see `CLAUDE.md`),
//! so the only check this code ever had was a person typing into the
//! *first* field of a form. Everything about the second one --
//! whether tapping it asks for a keyboard, whose text the editor is
//! holding at that instant -- was reachable only by hand, which means
//! it was never checked twice by the same method. The player's report
//! was "the seed field does not work".
//!
//! What was actually wrong, both halves of it:
//!
//! * **The keyboard was requested on "is *something* taking text",
//!   which does not change when the player moves from one field to the
//!   next.** So a tap on the seed box asked for nothing at all, and on a
//!   phone the keyboard is dismissed by a back gesture the game never
//!   hears about -- which is also the gesture a player has to make to
//!   reach the CREATE button under it. Once it was down, no field on
//!   that screen could raise it again.
//! * **The mirror was one string with no idea whose text it was.** The
//!   editor still held the *previous* field's line at the moment the
//!   focus moved, and a commit that landed on the same frame as the tap
//!   read as "the player typed this" -- into the field they had just
//!   moved to. A name of `world2024` put `2024` in the seed box and
//!   took the four characters off the name.
//!
//! Both disappear once the mirror knows *which* field it is a mirror
//! of, which is what [`Mirror`] is. And once that is a value rather
//! than three locals in a match arm, the property is testable without a
//! phone: see the tests at the bottom, which walk the real hit-testing
//! of every form in the game.

use crate::ui::{chat::Chat, menu::Menu};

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

/// The game's side of the conversation, as [`Mirror`] needs to see it.
///
/// A trait rather than the `(&mut Menu, &mut Chat)` pair the frame loop
/// actually has, so that the reconciliation can be exercised against a
/// field that is three lines long instead of against the whole menu.
/// The pair implements it just below.
pub trait Fields {
    /// Which field has the keyboard, or `None` when nothing does.
    fn focused(&self) -> Option<Target>;

    /// What that field holds. Empty when nothing has focus, rather than
    /// an `Option`: the question is "what should the editor be
    /// holding", and for a screen with no field the answer is
    /// "nothing", not "I do not know".
    fn text(&self) -> String;

    /// Replaces it with what the outside editor says it holds.
    ///
    /// May reject part of what it is given -- the glyph filter, the
    /// digits-only rule of a seed, a length cap -- which is exactly why
    /// [`Mirror::sync`] reads the field back afterwards instead of
    /// assuming it took.
    fn set_text(&mut self, text: &str);
}

/// What a frame's reconciliation asks of the platform.
///
/// Returned rather than performed, so that the decision can be tested
/// without a window: everything in here is applied by the frame loop
/// through `platform::Window`.
#[derive(Default, PartialEq, Eq, Debug)]
pub struct Request {
    /// Raise or dismiss the on-screen keyboard. `None` means "leave it
    /// where it is", which is the answer on almost every frame.
    pub keyboard: Option<bool>,
    /// Put this in the platform's own editor.
    pub editor: Option<String>,
    /// What a trace should say happened, and empty unless one was
    /// asked for.
    ///
    /// Carried out rather than printed here because this module has no
    /// business writing to stdout, and because a test can then assert
    /// on the one diagnostic that exists on the far side of an input
    /// method. See `PRIMITIVE_IME_TRACE` in `lib.rs`.
    pub notes: Vec<String>,
}

/// What the game and the platform's editor last agreed a field said.
#[derive(Default)]
pub struct Mirror {
    /// Whose text `agreed` is. `None` when no field has the keyboard.
    target: Option<Target>,
    /// The third string, and the reason "who changed it" is answerable
    /// at all: the editor differing from this means the player typed,
    /// and the game differing from it means the game edited the field
    /// itself -- a rejected character, a length cap, a form that reset.
    /// With only two strings the pair would ever only be "different",
    /// and there would be no way to say which way the text should
    /// travel.
    agreed: String,
}

impl Mirror {
    /// Forgets what the platform is holding, so the next frame
    /// renegotiates from scratch.
    ///
    /// **For regaining window focus, and it is not a tidy-up.** Android
    /// refuses to raise a keyboard for a window that does not have
    /// focus, and this game opens straight onto whichever screen it was
    /// last on, text field and all -- so the request went out on the
    /// first frame, was dropped without a word, and nothing asked again
    /// because as far as the edge was concerned the keyboard was
    /// already up.
    pub fn forget(&mut self) {
        self.target = None;
        self.agreed.clear();
    }

    /// One frame's reconciliation.
    ///
    /// `editor` is the platform's own copy of the field, or `None`
    /// where the platform keeps none -- every desktop, where the game
    /// is the only copy there is and there is nothing to reconcile.
    pub fn sync(&mut self, fields: &mut dyn Fields, editor: Option<&str>, trace: bool) -> Request {
        let now = fields.focused();
        if now != self.target {
            // **A different field, so the editor's contents are somebody
            // else's.** Read in first and ask questions later -- which
            // is what the reconciliation below does -- and the line the
            // player typed into the name would land in the seed box
            // they have just tapped. So the editor is overwritten,
            // unread, with what the new field holds.
            self.target = now;
            self.agreed = fields.text();
            let mut notes = Vec::new();
            if trace {
                notes.push(format!(
                    "[ime] field {:?} now, editor seeded with {:?}",
                    now, self.agreed
                ));
            }
            return Request {
                // Asked for on every move between fields, not only when
                // the answer changes from "no field" to "a field". A
                // keyboard the player dismissed -- with the back
                // gesture, which is how it is dismissed on a phone and
                // which the game never hears -- is a keyboard nothing
                // would ever raise again.
                keyboard: Some(now.is_some()),
                editor: now.is_some().then(|| self.agreed.clone()),
                notes,
            };
        }
        // Nothing has the keyboard, or the platform keeps no copy of
        // the field. Either way there is nothing to reconcile.
        let (Some(_), Some(editor)) = (now, editor) else {
            return Request::default();
        };
        let mut request = Request::default();
        if editor != self.agreed {
            if trace {
                request
                    .notes
                    .push(format!("[ime] editor {editor:?} (was {:?})", self.agreed));
            }
            fields.set_text(editor);
            self.agreed = editor.to_owned();
        }
        // ...and back, when the game would not have it. The game is the
        // authority on what a field may contain -- see
        // `Menu::set_focused_text` -- so a character it refused has to
        // come out of the editor too, or the next thing typed is read
        // against text the player cannot see.
        let ours = fields.text();
        if ours != self.agreed {
            if trace {
                request
                    .notes
                    .push(format!("[ime] wrote {ours:?} (editor had {:?})", self.agreed));
            }
            self.agreed.clone_from(&ours);
            request.editor = Some(ours);
        }
        request
    }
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
