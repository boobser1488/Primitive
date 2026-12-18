use super::*;
use primitive_shared::discovery::Discovered;
use primitive_shared::types::{BLOCK_COPPER_INGOT, BLOCK_PEBBLE};

use crate::ui::journal::Tab;

fn knows(kinds: &[primitive_shared::types::BlockId]) -> Journal {
    let mut journal = Journal::new();
    journal.set_discovered(Discovered::from_kinds(kinds.iter().copied()));
    journal
}

/// The plate over the belt, played through a first minute: the stones
/// while the hands are empty, the book once a stone is held, and nothing
/// once the book has been opened -- by any door.
#[test]
fn a_newcomer_is_told_where_the_stones_are_then_where_the_book_is_and_then_nothing() {
    let keys = Keybinds::default();
    let english = Language::English;
    let empty = Inventory::new();
    let journal = knows(&[]);
    assert_eq!(first_minutes(&journal, &empty, english, &keys, false).as_deref(), Some(english.text(Msg::StepStone)));

    let mut pack = Inventory::new();
    pack.add(BLOCK_PEBBLE, 1);
    let mut journal = knows(&[BLOCK_PEBBLE]);
    let said = first_minutes(&journal, &pack, english, &keys, false).expect("a player holding a stone is not told where the book is");
    assert!(said.contains(keys.label(Action::Recipes)), "the book's line does not name its key: {said:?}");

    // Opened by the key, it is gone; and it stays gone after the book shuts.
    assert!(journal.toggle(Tab::Recipes));
    journal.close();
    assert_eq!(first_minutes(&journal, &pack, english, &keys, false), None, "the line outlived the book being opened");

    // ...and by the pack's RECIPES just the same.
    let mut journal = knows(&[BLOCK_PEBBLE]);
    let mut screen = crate::ui::inventory_screen::InventoryScreen::new();
    screen.open_at(None);
    assert!(crate::ui::journal::open_from_the_pack(&mut journal, &mut screen, Tab::Recipes));
    assert_eq!(first_minutes(&journal, &pack, english, &keys, false), None, "opened from the pack, the line still told the player where the book is");
}

/// **The key that is bound, and on glass the button.** A phone has no B;
/// a desktop player who moved the book to K is told K.
#[test]
fn the_books_line_names_the_button_on_glass_and_the_bound_key_on_a_keyboard_in_every_language() {
    let mut pack = Inventory::new();
    pack.add(BLOCK_PEBBLE, 1);
    let journal = knows(&[BLOCK_PEBBLE]);
    let mut keys = Keybinds::default();
    keys.bind(Action::Recipes, crate::platform::Key::KeyK);
    for &language in Language::ALL {
        let typed = first_minutes(&journal, &pack, language, &keys, false).expect("no line on a keyboard");
        assert!(typed.contains('K') && !typed.contains("{key}"), "{language:?}: {typed:?} does not name the bound key");
        let tapped = first_minutes(&journal, &pack, language, &keys, true).expect("no line on glass");
        let button = crate::settings::Emits::Key(crate::platform::Key::KeyB).label_in(language);
        assert!(tapped.contains(button), "{language:?}: {tapped:?} does not name the {button} button on the glass");
    }
}

/// A player who has climbed past the first two ages found their own way
/// and is not told where the book is, opened or not.
#[test]
fn nobody_past_the_flint_age_is_told_where_the_book_is() {
    let mut pack = Inventory::new();
    pack.add(BLOCK_COPPER_INGOT, 1);
    let journal = knows(&[BLOCK_COPPER_INGOT]);
    assert_eq!(first_minutes(&journal, &pack, Language::Russian, &Keybinds::default(), true), None);
    // ...nor anybody whose knowledge has not arrived yet: a veteran mid-join.
    assert_eq!(first_minutes(&Journal::new(), &pack, Language::English, &Keybinds::default(), false), None);
}

/// **A hoe in the hand is explained once a session**, a copper one the
/// same as a stone one, and nothing else in the hand is: the button on a
/// keyboard and the short tap on glass, which are different sentences
/// because on glass the difference between a tap and a hold is the whole
/// of the difference between a furrow and a hole.
#[test]
fn a_hoe_in_the_hand_is_explained_once_a_session_by_the_click_on_a_keyboard_and_the_tap_on_glass() {
    use primitive_shared::types::{BLOCK_COPPER_HOE, BLOCK_HOE, BLOCK_STICK};
    let mut told = Told::default();
    assert_eq!(told.take(None), None);
    assert_eq!(told.take(Some(BLOCK_STICK)), None, "a stick in the hand was explained");
    assert_eq!(told.take(Some(BLOCK_HOE)), Some(HandHint::Till), "a hoe in the hand for the first time said nothing");
    assert_eq!(told.take(Some(BLOCK_HOE)), None, "the hoe was explained twice in one session");
    assert_eq!(told.take(Some(BLOCK_COPPER_HOE)), None, "a second hoe was explained again");
    assert_eq!(Told::default().take(Some(BLOCK_COPPER_HOE)), Some(HandHint::Till), "a copper hoe is not a hoe to the hint");
    for &language in Language::ALL {
        let click = HandHint::Till.text(language, false);
        let tap = HandHint::Till.text(language, true);
        assert_ne!(click, tap, "{language:?}: the glass is told about the mouse");
    }
    assert!(HandHint::Till.text(Language::English, false).contains("right click"));
    assert!(HandHint::Till.text(Language::English, true).contains("tap"));
}
