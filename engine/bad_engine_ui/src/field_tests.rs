use super::*;

/// A field with `text` typed into it one character at a time,
/// which is the only way anything gets into one -- see the module
/// note on why the caller owns the filter.
fn typed(text: &str) -> TextField {
    let mut field = TextField::new();
    for c in text.chars() {
        field.insert(c);
    }
    field
}

/// Text goes in where the caret is, not on the end.
///
/// **The whole of the report this file answers.** A typo in the
/// middle of `10.0.0.4:7878` used to mean deleting back to it,
/// because the only edit a field had was "add a character to the
/// end".
#[test]
fn a_character_is_typed_where_the_caret_is_and_not_at_the_end() {
    let mut field = typed("helo world");
    for _ in 0..7 {
        field.move_caret(Motion::Left, false);
    }
    field.insert('l');
    assert_eq!(field.text(), "hello world");
    // ...and the caret came with it, so the next character lands
    // after this one rather than back where it started.
    field.insert('!');
    assert_eq!(field.text(), "hell!o world");
}

/// Backspace and Delete take the character on either side of the
/// caret.
///
/// Delete did not exist at all: the key was read by the menu and
/// used to remove the selected *world*, which is a fine binding on a
/// list and a lost key in a form.
#[test]
fn backspace_and_delete_take_the_characters_on_either_side() {
    let mut field = typed("abcd");
    field.move_caret(Motion::Left, false);
    field.move_caret(Motion::Left, false);
    field.backspace();
    assert_eq!(field.text(), "acd");
    field.delete();
    assert_eq!(field.text(), "ad");
    // Both are no-ops at the ends rather than panics.
    field.move_caret(Motion::Home, false);
    field.backspace();
    field.move_caret(Motion::End, false);
    field.delete();
    assert_eq!(field.text(), "ad");
}

/// Home and End go to the ends, and the caret stays on a character
/// boundary throughout.
#[test]
fn home_and_end_reach_both_ends_of_a_line_in_any_alphabet() {
    let mut field = typed("привет мир");
    field.move_caret(Motion::Home, false);
    assert_eq!(field.caret(), 0);
    field.insert('!');
    assert_eq!(field.text(), "!привет мир");
    field.move_caret(Motion::End, false);
    field.insert('?');
    assert_eq!(field.text(), "!привет мир?");
}

/// Every motion lands on a character boundary, whatever the
/// alphabet.
///
/// **This is the test that would have caught the panic**, and it is
/// the reason the offsets in this file are bytes rather than
/// characters: a Cyrillic letter is two bytes and a slice through
/// the middle of one is not a `&str`, it is a process that has
/// stopped.
#[test]
fn a_caret_never_lands_in_the_middle_of_a_letter() {
    for text in ["привет мир", "zażółć gęślą jaźń", "ascii only", ""] {
        let mut field = typed(text);
        for motion in [
            Motion::Home,
            Motion::Right,
            Motion::WordRight,
            Motion::End,
            Motion::Left,
            Motion::WordLeft,
        ] {
            for _ in 0..40 {
                field.move_caret(motion, false);
                assert!(
                    field.text().is_char_boundary(field.caret()),
                    "{motion:?} put the caret at {} of {text:?}",
                    field.caret(),
                );
            }
        }
        // ...and the same while deleting from both sides, which is
        // where a bad boundary would actually panic.
        let mut chewing = typed(text);
        chewing.move_caret(Motion::Home, false);
        for _ in 0..40 {
            chewing.delete();
            chewing.backspace();
            chewing.move_caret(Motion::Right, false);
        }
    }
}

/// The word motions step over a word at a time, and left and right
/// are inverses of each other.
#[test]
fn a_word_at_a_time_gets_back_to_where_it_started() {
    let mut field = typed("one two  three");
    field.move_caret(Motion::End, false);
    field.move_caret(Motion::WordLeft, false);
    assert_eq!(&field.text()[field.caret()..], "three");
    field.move_caret(Motion::WordLeft, false);
    assert_eq!(&field.text()[field.caret()..], "two  three");
    field.move_caret(Motion::WordRight, false);
    assert_eq!(&field.text()[field.caret()..], "three");
    field.move_caret(Motion::WordLeft, false);
    assert_eq!(&field.text()[field.caret()..], "two  three");
}

/// Control-backspace takes the word behind the caret.
#[test]
fn a_whole_word_can_be_taken_back_in_one_stroke() {
    let mut field = typed("10.0.0.4 7878");
    field.backspace_word();
    assert_eq!(field.text(), "10.0.0.4 ");
    field.backspace_word();
    assert_eq!(field.text(), "");
    // ...and on an empty field it is nothing, not a panic.
    field.backspace_word();
    assert_eq!(field.text(), "");
}

/// Shift with an arrow selects; typing over a selection replaces it.
///
/// Select-all-then-type is how a field is thrown away and rewritten,
/// and it is the one gesture that turns "I have to delete this
/// thirty-character address" into one keystroke.
#[test]
fn typing_over_a_selection_replaces_it() {
    let mut field = typed("old name");
    field.select_all();
    assert_eq!(field.selection(), Some((0, 8)));
    field.insert('n');
    assert_eq!(field.text(), "n");
    assert_eq!(field.selection(), None, "the selection outlived what it selected");

    let mut partial = typed("keep this");
    partial.move_caret(Motion::End, false);
    for _ in 0..4 {
        partial.move_caret(Motion::Left, true);
    }
    assert_eq!(partial.selection(), Some((5, 9)));
    partial.backspace();
    assert_eq!(partial.text(), "keep ");
}

/// An unshifted arrow with a selection up collapses to the end it is
/// moving toward.
///
/// The alternative -- stepping one character from wherever the caret
/// happens to be -- puts it somewhere the player never pointed at,
/// and it is the difference between "put me before that word" and
/// "put me one letter into the middle of it".
#[test]
fn an_arrow_collapses_a_selection_to_the_side_it_moves_toward() {
    let mut field = typed("abcdef");
    field.move_caret(Motion::Home, false);
    for _ in 0..3 {
        field.move_caret(Motion::Right, true);
    }
    assert_eq!(field.selection(), Some((0, 3)));
    field.move_caret(Motion::Left, false);
    assert_eq!(field.caret(), 0);
    assert_eq!(field.selection(), None);

    field.select_all();
    field.move_caret(Motion::Right, false);
    assert_eq!(field.caret(), 6);
}

/// A click lands the caret on a character boundary, whatever the
/// arithmetic that produced the offset said.
#[test]
fn a_placed_caret_never_lands_in_the_middle_of_a_letter() {
    let mut field = typed("привет");
    for at in 0..=field.text().len() + 4 {
        field.place_caret(at);
        assert!(
            field.text().is_char_boundary(field.caret()),
            "placing at {at} gave a caret at {}",
            field.caret(),
        );
        assert_eq!(field.selection(), None, "placing a caret kept a selection");
    }
    // ...and it really moves, rather than clamping to one end.
    field.place_caret(4);
    assert_eq!(&field.text()[field.caret()..], "ивет");
}

/// A line handed over by an input method puts the caret at the end.
///
/// On a phone the keyboard owns both, and a caret this side that
/// stayed where it was would disagree with the one the player can
/// see in their own keyboard's strip. See the module note.
#[test]
fn text_from_an_input_method_leaves_the_caret_where_that_method_has_it() {
    let mut field = typed("half");
    field.move_caret(Motion::Home, false);
    field.set_text("halfway through a word");
    assert_eq!(field.caret(), field.text().len());
    assert_eq!(field.selection(), None);
}
