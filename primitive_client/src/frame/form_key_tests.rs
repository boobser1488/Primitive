use super::{keys_may_type_into_the_field, menu, menu_key, KeyCode};

/// On a phone the game never types into a field itself.
///
/// **Both doors, asserted together, because the bug is that they
/// disagree.** A character reaches a form field two ways: the text
/// loop, guarded by [`keys_may_type_into_the_field`], and the
/// shortcut lookup, guarded inside [`menu_key`]. While an Android
/// input method owns the field it has *already* put the character
/// there and the mirror will bring it across; either door left open
/// writes it a second time.
///
/// The asymmetry that made this look like a numeric-field problem
/// is in the last line: `menu_key` builds a character out of
/// `is_ascii_graphic`, so Cyrillic never came through that door at
/// all and only Latin and digits ever doubled. That is a fact about
/// which characters have key codes, not about which fields are
/// numeric.
#[test]
fn on_a_phone_the_game_never_types_into_a_field_itself() {
    // The phone: an input method owns the field.
    assert!(
        !keys_may_type_into_the_field(true, true),
        "the text loop would type a character the mirror is already bringing",
    );
    for typed in ['q', '5', 'ф'] {
        assert_eq!(
            menu_key(KeyCode::KeyQ, Some(typed), true, false, false),
            None,
            "{typed:?} came through the shortcut door as well",
        );
    }

    // The desktop: there is no other copy of the field, so the game
    // is the only thing that can fill it.
    assert!(
        keys_may_type_into_the_field(true, false),
        "a desktop keystroke was refused and the field would stay empty",
    );
    assert_eq!(menu_key(KeyCode::KeyQ, Some('q'), false, false, false), Some(menu::Key::Char('q')));

    // ...and neither door opens for a screen with no field on it.
    assert!(!keys_may_type_into_the_field(false, false));
    assert!(!keys_may_type_into_the_field(false, true));
}

/// A digit typed into a form on a phone lands in it once.
///
/// The bug this is here for read as "digits duplicate and letters
/// do not", which sounds like a numeric field and is not. Both
/// halves come out of the same fact: an Android input method
/// commits its letters as *text* and sends no key code for them --
/// there is no key code for `щ` -- while digits have key codes and
/// arrive as keys as well as in the commit. So the letter reached
/// the field once and the digit reached it twice, once through the
/// input method's mirror and once through `Menu::key`, which types
/// a `Key::Char` into the focused field.
///
/// Both directions are asserted. A digit that stopped being a
/// shortcut on a *desktop* would break every letter shortcut on
/// every menu, which is a worse bug than the one being fixed.
#[test]
fn a_digit_typed_into_a_form_on_a_phone_is_not_also_typed_as_a_shortcut() {
    // The phone: the input method owns the field, so no character
    // may travel as a key.
    assert_eq!(menu_key(KeyCode::Digit5, Some('5'), true, false, false), None);
    assert_eq!(menu_key(KeyCode::KeyQ, Some('q'), true, false, false), None);

    // The desktop: it may, and must, or the shortcuts are gone.
    assert_eq!(
        menu_key(KeyCode::Digit5, Some('5'), false, false, false),
        Some(menu::Key::Char('5')),
    );
    assert_eq!(
        menu_key(KeyCode::KeyQ, Some('q'), false, false, false),
        Some(menu::Key::Char('q')),
    );
}

/// Getting out of a form still works while the keyboard owns it.
///
/// The veto above is on *writing*, not on the keys a form is left,
/// submitted and moved around by. Held back with the characters,
/// a player on a phone could open the create-world form and never
/// close it.
#[test]
fn navigation_keys_still_work_while_the_input_method_owns_the_field() {
    for (code, expected) in [
        (KeyCode::Escape, menu::Key::Escape),
        (KeyCode::Enter, menu::Key::Enter),
        (KeyCode::Tab, menu::Key::Tab),
        (KeyCode::ArrowUp, menu::Key::Up),
        (KeyCode::ArrowDown, menu::Key::Down),
    ] {
        assert_eq!(
            menu_key(code, None, true, false, false),
            Some(expected),
            "{code:?} was swallowed along with the characters",
        );
    }
}
