use super::*;
use crate::logic::worlds::Worlds;
use crate::ui::menu::{Action, Backdrop, Field, Menu, MenuContext, Screen, ServerList};
use crate::ui::widgets;

/// A field that is a `String`, so the reconciliation can be tested
/// without a menu behind it.
#[derive(Default)]
struct Fake {
    target: Option<Target>,
    text: String,
    /// What the field refuses, one character at a time -- the
    /// stand-in for the seed's digits-only rule.
    digits_only: bool,
}

impl Fields for Fake {
    type Target = Target;

    fn focused(&self) -> Option<Target> {
        self.target
    }
    fn text(&self) -> String {
        self.text.clone()
    }
    fn set_text(&mut self, text: &str) {
        self.text = if self.digits_only {
            text.chars().filter(char::is_ascii_digit).collect()
        } else {
            text.to_owned()
        };
    }
}

#[test]
fn moving_to_a_second_field_asks_for_the_keyboard_all_over_again() {
    // The player's report, in one line: the world name takes text
    // and the seed does not. The keyboard used to be requested on
    // "is anything taking text", which is true for the whole
    // create-world screen and therefore does not change when the
    // focus moves from the name to the seed -- so tapping the seed
    // box asked the platform for nothing. On a phone the keyboard
    // is dismissed with the back gesture, which the game never
    // hears about, and after that no field on the screen could
    // raise it again.
    let mut mirror = Mirror::default();
    let mut fields = Fake {
        target: Some(Target::Menu(Field::Name)),
        text: "world".into(),
        ..Fake::default()
    };
    assert_eq!(
        mirror.sync(&mut fields, Some(""), false).keyboard,
        Some(true),
        "the first field did not ask for a keyboard either",
    );
    // Steady state: nothing is asked for on a frame where nothing
    // moved, because asking sixty times a second is not asking.
    assert_eq!(mirror.sync(&mut fields, Some("world"), false).keyboard, None);

    fields.target = Some(Target::Menu(Field::Seed));
    fields.text = String::new();
    fields.digits_only = true;
    let request = mirror.sync(&mut fields, Some("world"), false);
    assert_eq!(
        request.keyboard,
        Some(true),
        "tapping the seed box asked for no keyboard",
    );
}

#[test]
fn text_committed_for_one_field_never_lands_in_the_one_just_tapped() {
    // The other half, and the one that looks like the seed field
    // corrupting itself. The input method's copy is *polled*, not
    // delivered as an event, so a character committed between two
    // frames arrives on the same frame as the tap that moved the
    // focus. The mirror had no idea whose text it was holding, so
    // "the editor differs from what we agreed" read as "the player
    // typed this" -- into the field they had just moved to.
    let mut mirror = Mirror::default();
    let mut fields = Fake {
        target: Some(Target::Menu(Field::Name)),
        text: "world202".into(),
        ..Fake::default()
    };
    mirror.sync(&mut fields, Some("world202"), false);

    // The last character of the name is committed and the seed box
    // is tapped, both before this frame's sync.
    fields.target = Some(Target::Menu(Field::Seed));
    fields.text = String::new();
    fields.digits_only = true;
    let request = mirror.sync(&mut fields, Some("world2024"), false);

    assert_eq!(fields.text, "", "the name's text was typed into the seed");
    assert_eq!(
        request.editor.as_deref(),
        Some(""),
        "the editor was left holding the name while the seed had focus",
    );
}

#[test]
fn a_character_the_field_refuses_is_taken_back_out_of_the_editor() {
    // The seed takes digits only, and the editor has to be told, or
    // the next keystroke is read against text the player cannot
    // see. This is the pre-existing behaviour and the test is here
    // so that keying the mirror to a field did not lose it.
    let mut mirror = Mirror::default();
    let mut fields = Fake {
        target: Some(Target::Menu(Field::Seed)),
        digits_only: true,
        ..Fake::default()
    };
    mirror.sync(&mut fields, Some(""), false);
    let request = mirror.sync(&mut fields, Some("12a34"), false);
    assert_eq!(fields.text, "1234");
    assert_eq!(request.editor.as_deref(), Some("1234"));
}

#[test]
fn leaving_every_field_puts_the_keyboard_away() {
    let mut mirror = Mirror::default();
    let mut fields = Fake {
        target: Some(Target::Menu(Field::Name)),
        ..Fake::default()
    };
    mirror.sync(&mut fields, Some(""), false);
    fields.target = None;
    let request = mirror.sync(&mut fields, Some("world"), false);
    assert_eq!(request.keyboard, Some(false));
    assert_eq!(request.editor, None, "a dismissed keyboard was still seeded");
    // ...and a screen with no field never reads the editor again,
    // whatever is left in it.
    assert_eq!(fields.text, "");
}

#[test]
fn regaining_window_focus_asks_for_the_keyboard_again() {
    // Android refuses to raise a keyboard for a window that has no
    // focus, and says nothing when it refuses. The game comes up on
    // whichever screen it was last on, so the one request can go out
    // before the activity is focused and be dropped in silence.
    let mut mirror = Mirror::default();
    let mut fields = Fake {
        target: Some(Target::Menu(Field::Name)),
        ..Fake::default()
    };
    mirror.sync(&mut fields, Some(""), false);
    assert_eq!(mirror.sync(&mut fields, Some(""), false).keyboard, None);
    mirror.forget();
    assert_eq!(mirror.sync(&mut fields, Some(""), false).keyboard, Some(true));
}

#[test]
fn the_trace_says_both_halves_of_what_happened() {
    // The trace is the only diagnostic there is on the far side of
    // an input method -- there is no debugger over there -- so what
    // it says is worth a test of its own. See `PRIMITIVE_IME_TRACE`.
    let mut mirror = Mirror::default();
    let mut fields = Fake {
        target: Some(Target::Menu(Field::Seed)),
        digits_only: true,
        ..Fake::default()
    };
    assert!(mirror.sync(&mut fields, Some(""), true).notes[0].contains("field"));
    let notes = mirror.sync(&mut fields, Some("1a"), true).notes;
    assert!(notes[0].starts_with("[ime] editor"), "{notes:?}");
    assert!(notes[1].starts_with("[ime] wrote"), "{notes:?}");
    assert!(mirror.sync(&mut fields, Some("1"), true).notes.is_empty());
}

#[test]
fn the_probe_names_the_box_it_is_typing_into() {
    // The bare form is what it always was, so that a run written
    // down in `CLAUDE.md` still means the same thing. Cyrillic,
    // because that is what the hook was built to prove.
    let plain = Probe::parse("\u{43c}\u{438}\u{440}");
    assert_eq!(plain.name, "\u{43c}\u{438}\u{440}");
    assert_eq!(plain.seed, None);

    let seeded = Probe::parse("seed:1234");
    assert_eq!(seeded.seed.as_deref(), Some("1234"));
    assert!(
        seeded.name.ends_with(|c: char| c.is_ascii_digit()),
        "the seed run needs a name whose last character could be mistaken for a seed",
    );
}

#[test]
fn every_field_of_every_form_raises_the_keyboard_when_it_is_tapped() {
    // **The property the seed field broke, checked where a finger
    // actually lands.** Not "the sync handles a focus change" --
    // that is the test above -- but "each box a form draws, hit at
    // the point it is drawn at, ends with the platform being asked
    // for a keyboard and its editor holding that box's text".
    //
    // Driven through `field_boxes`, so a field added to a form is
    // covered the day it is drawn, and a field that stops being
    // reachable fails the count at the end rather than passing
    // quietly.
    let settings = crate::settings::ClientSettings::default();
    // A path that cannot exist, so nothing is read from disk and
    // nothing can be written to it.
    let worlds = Worlds::load(
        std::env::temp_dir().join("primitive-ime-tests-no-such-folder"),
    );
    let layout = widgets::Layout::for_screen(2712.0 / 1220.0, 1.5);
    let mut tapped = 0;
    for screen in [
        Screen::CreatingWorld,
        Screen::Editing(None),
        Screen::Settings,
        Screen::ServerPassword { index: 0, wrong: false },
        Screen::ServerForm,
    ] {
        let mut menu = Menu::new(ServerList::default());
        let mut chat = Chat::new();
        menu.screen = screen.clone();
        if matches!(screen, Screen::Settings) {
            menu.begin_username_edit("player".into());
        }
        // A server's window with two boxes on it: a name and a
        // password, the shape of every login there is.
        if matches!(screen, Screen::ServerForm) {
            use primitive_shared::form::{FormElement, InputKind};
            menu.receive_form(&primitive_shared::protocol::ServerMessage::OpenForm {
                id: "login".into(),
                title: "Sign in".into(),
                elements: vec![
                    FormElement::Input { label: "Name".into(), kind: InputKind::Plain, value: String::new(), max_chars: 20 },
                    FormElement::Input { label: "Password".into(), kind: InputKind::Secret, value: String::new(), max_chars: 20 },
                    FormElement::Button { label: "Enter".into() },
                ],
            });
        }
        let ctx = MenuContext {
            version: "test",
            font: crate::engine::texture::FontAtlas::for_test(),
            settings: &settings,
            worlds: &worlds,
            background: Backdrop::Bare,
            layout,
        };
        let mut out = Vec::new();
        menu.build_into(&ctx, &mut out);
        let boxes = menu.field_boxes().to_vec();
        assert!(!boxes.is_empty(), "{screen:?} draws no field to tap");
        let mut mirror = Mirror::default();
        // The keyboard the screen came up with, so that what is
        // measured below is the *tap* and not the screen opening.
        mirror.sync(&mut Typing { menu: &mut menu, chat: &mut chat }, Some(""), false);
        for (rect, field) in boxes {
            // Something in the box, so that a keyboard raised with
            // an empty editor is distinguishable from one raised
            // with the field's own text.
            let filled = if field == Field::Seed { "4242" } else { "abc" };
            match field {
                Field::Name => menu.name_input.set_text(filled),
                Field::Address => menu.address_input.set_text(filled),
                Field::Seed => menu.seed_input.set_text(filled),
                Field::Password => menu.password_input.set_text(filled),
                Field::Form(index) => menu
                    .server_form
                    .as_mut()
                    .and_then(|form| form.text_mut(index))
                    .expect("a box the window drew")
                    .set_text(filled),
            }
            menu.set_cursor(Some((rect.centre_x(), rect.centre_y())));
            let mut out = Vec::new();
            menu.build_into(&ctx, &mut out);
            assert_eq!(menu.click(), Some(Action::Focus(field)), "{screen:?}");
            // What the frame loop does with that action, and the
            // reason it does anything at all: a tap on the box that
            // *already* has the focus is still a player asking for
            // a keyboard, because the way one is dismissed on a
            // phone is a back gesture the game never hears about.
            // See the `Action::Focus` arm of `handle_action!`.
            mirror.forget();

            let request = mirror.sync(
                &mut Typing { menu: &mut menu, chat: &mut chat },
                Some("left over from the field before"),
                false,
            );
            assert_eq!(
                request.keyboard,
                Some(true),
                "{screen:?}: tapping {field:?} asked for no keyboard",
            );
            assert_eq!(
                request.editor.as_deref(),
                Some(filled),
                "{screen:?}: the editor was not given {field:?}'s own text",
            );
            tapped += 1;
        }
    }
    // Two on the world form, three on the server form (its password
    // since the door), one on the settings row, one on the screen that
    // asks for the server's password and two on a server's own window.
    // A field that stops being reachable by finger is a field a phone
    // cannot fill in.
    assert_eq!(tapped, 9, "the forms offer a different set of fields now");
}
