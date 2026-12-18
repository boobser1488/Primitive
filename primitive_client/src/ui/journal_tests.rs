
/// A journal whose player is carrying a map, which is what every test
/// below that opens the map page needs: without one the page does not
/// exist at all (`Journal::reachable`), which is
/// `a_player_with_no_map_has_no_map_page`'s business and nobody
/// else's.
fn a_journal_with_a_map() -> Journal {
    let mut journal = Journal::new();
    journal.set_carries_map(true);
    journal
}

use super::*;

fn with_bags(bags: &[(i32, i32, i32)]) -> Landmarks {
    Landmarks { spawn: Some((0, 64, 0)), bags: bags.to_vec() }
}

/// Every row of tabs a player can be shown: with a map or without, an
/// operator or not.
const ROWS: [&[Tab]; 4] = [
    &[Tab::Map, Tab::Recipes, Tab::Give],
    &[Tab::Map, Tab::Recipes],
    &[Tab::Recipes, Tab::Give],
    &[Tab::Recipes],
];

#[test]
fn every_header_button_is_pressed_where_it_is_drawn() {
    for aspect in [1.0, 16.0 / 9.0, 2712.0 / 1220.0] {
        for shown in ROWS {
            for header in HEADERS {
                let Header::Tab(tab) = header;
                let Some(rect) = header_rect(header, shown, aspect) else {
                    assert!(!shown.contains(&tab), "{tab:?} is shown and has no place in {shown:?}");
                    continue;
                };
                assert!(shown.contains(&tab), "{tab:?} has a place in a row it is not in: {shown:?}");
                assert_eq!(header_at((rect.centre_x(), rect.centre_y()), shown, aspect), Some(header), "{shown:?}");
                assert!(rect.x1 <= panel_rect(aspect).x1, "{header:?} is off the journal at aspect {aspect}");
                assert!(rect.y0 >= body_rect(aspect).y1, "{header:?} reaches into the page at aspect {aspect}");
            }
        }
    }
}

/// "Ты вырезал карту, но место под её кнопку осталось и занимает место."
/// The map tab is drawn only for a player with a map in the pack, and
/// the row kept its place anyway: the book's tab began a map's width in
/// from the edge. Whatever tabs a player has, the first starts at the
/// edge and each next one a gap after the last -- no hole where a page
/// they do not have would have been, and nothing pressable in it.
#[test]
fn a_page_the_player_does_not_have_leaves_no_gap_in_the_row_of_tabs() {
    let aspect = 16.0 / 9.0;
    for shown in ROWS {
        let rects: Vec<Rect> = shown.iter().map(|&tab| header_rect(Header::Tab(tab), shown, aspect).expect("a shown tab has a place")).collect();
        let edge = panel_rect(aspect).x0 + 0.015;
        assert!((rects[0].x0 - edge).abs() < 1e-6, "{shown:?}: the first tab starts {} in from the edge", rects[0].x0 - edge);
        for pair in rects.windows(2) {
            assert!((pair[1].x0 - pair[0].x1 - 0.015).abs() < 1e-6, "{shown:?}: a gap of {} between two tabs", pair[1].x0 - pair[0].x1);
        }
    }
    // ...and the journal itself, without a map, lays its row that way.
    let journal = Journal::new();
    assert_eq!(journal.shown_tabs(), vec![Tab::Recipes]);
    let book = header_rect(Header::Tab(Tab::Recipes), &journal.shown_tabs(), aspect).expect("the book is always there");
    assert!((book.x0 - (panel_rect(aspect).x0 + 0.015)).abs() < 1e-6, "the book's tab still stands where the map's was");
}

#[test]
fn the_header_is_a_finger_tall_on_a_phone() {
    widgets::as_a_phone(|| {
        for header in HEADERS {
            let rect = header_rect(header, ROWS[0], 2.2).expect("every tab is in the full row");
            assert!(rect.height() >= widgets::FINGER_SIDE - 1e-5, "{header:?}");
        }
    });
}

#[test]
fn tab_reaches_every_page_and_comes_home() {
    // Three pages, one key: a page the keyboard could not turn to
    // would be a page only a mouse could reach.
    let mut journal = a_journal_with_a_map();
    // An operator, because the give page is only theirs to open --
    // see `a_player_who_is_not_an_operator_has_no_give_page`.
    journal.set_operator(true);
    journal.toggle(Tab::Map);
    let mut seen = vec![journal.open];
    for _ in 0..HEADERS.len() {
        journal.switch_tab();
        seen.push(journal.open);
    }
    for header in HEADERS {
        let Header::Tab(tab) = header;
        assert!(seen.contains(&Some(tab)), "{tab:?} cannot be reached with tab");
    }
    assert_eq!(journal.open, Some(Tab::Map), "turning the page all the way round did not come home");
}

#[test]
fn tapping_a_thing_on_the_give_page_leaves_a_command_for_the_frame_loop() {
    // End to end through the screen the player actually touches: the
    // header button, then a cell, then the line that goes on the
    // wire. The client itself hands nothing over -- see
    // `give_screen`'s module note.
    let aspect = 16.0 / 9.0;
    let player = PlayerMark::default();
    let mut journal = a_journal_with_a_map();
    // An operator, because the give page is only theirs to open --
    // see `a_player_who_is_not_an_operator_has_no_give_page`.
    journal.set_operator(true);
    journal.toggle(Tab::Give);
    let body = body_rect(aspect);
    let cell = give_screen::cell_rect(0, body);
    journal.touch(1, TouchPhase::Started, (cell.centre_x(), cell.centre_y()), aspect, player);
    journal.touch(1, TouchPhase::Ended, (cell.centre_x(), cell.centre_y()), aspect, player);
    let command = journal.take_command().expect("a tap on a thing asks for it");
    assert!(command.starts_with("/give "), "{command:?} is not the command an operator would type");
    assert_eq!(journal.take_command(), None, "the same command would have gone twice");
}

#[test]
fn a_refusal_is_taken_out_of_the_chat_and_a_stranger_s_line_is_not() {
    let aspect = 16.0 / 9.0;
    let mut journal = a_journal_with_a_map();
    // An operator, because the give page is only theirs to open --
    // see `a_player_who_is_not_an_operator_has_no_give_page`.
    journal.set_operator(true);
    assert!(!journal.take_server_note("alice joined"), "the journal ate somebody else's line");
    journal.toggle(Tab::Give);
    let body = body_rect(aspect);
    let cell = give_screen::cell_rect(0, body);
    journal.set_cursor(Some((cell.centre_x(), cell.centre_y())), aspect, PlayerMark::default());
    journal.press(aspect, PlayerMark::default());
    assert!(journal.take_command().is_some());
    assert!(journal.take_server_note("'give' is operator-only"), "the refusal would have gone to the chat log");
}

#[test]
fn a_mouse_drag_selects_only_the_search_text_and_stops_on_release() {
    let mut journal = a_journal_with_a_map();
    let aspect = 16.0 / 9.0;
    let player = PlayerMark::default();
    journal.toggle(Tab::Recipes);
    for c in "медь".chars() { journal.type_char(c); }
    let rect = recipe_book::search_rect(body_rect(aspect));
    let right = Some((rect.x1 - 0.002, rect.centre_y()));
    journal.set_cursor(right, aspect, player);
    journal.press(aspect, player);
    journal.set_cursor(Some((rect.x0 - 0.1, rect.y0 - 0.1)), aspect, player);
    journal.release();
    journal.set_cursor(right, aspect, player);
    assert_eq!(journal.selected_text(), Some("медь"));
}

#[test]
fn both_search_boxes_replace_a_unicode_selection_even_at_the_character_limit() {
    use crate::ui::menu::Key;
    let mut journal = a_journal_with_a_map();
    journal.set_operator(true);
    for tab in [Tab::Recipes, Tab::Give] {
        journal.toggle(tab);
        for _ in 0..24 { journal.type_char('я'); }
        journal.edit_search(Key::Left { word: false, extend: true });
        assert_eq!(journal.selected_text(), Some("я"));
        journal.type_char('ю');
        journal.edit_search(Key::SelectAll);
        assert_eq!(journal.selected_text().unwrap(), format!("{}ю", "я".repeat(23)));
        journal.edit_search(Key::Delete { word: false });
        assert_eq!(journal.selected_text(), None);
    }
}

#[test]
fn the_give_page_takes_typing_and_the_map_does_not() {
    let mut journal = a_journal_with_a_map();
    // An operator, because the give page is only theirs to open --
    // see `a_player_who_is_not_an_operator_has_no_give_page`.
    journal.set_operator(true);
    journal.toggle(Tab::Map);
    assert!(!journal.takes_text(), "letters on the map would throw away what is in the hand");
    journal.toggle(Tab::Give);
    assert!(journal.takes_text());
    for c in "stone".chars() {
        journal.type_char(c);
    }
    assert_eq!(journal.give.query(), "stone");
    journal.edit_search(super::super::menu::Key::Backspace { word: false });
    assert_eq!(journal.give.query(), "ston");
}

#[test]
fn the_key_that_opens_a_tab_also_shuts_it() {
    let mut journal = a_journal_with_a_map();
    assert!(journal.toggle(Tab::Map));
    assert!(journal.toggle(Tab::Recipes), "the other tab shut the journal instead of switching");
    assert!(!journal.toggle(Tab::Recipes));
    assert!(!journal.is_open());
}

#[test]
fn a_shut_journal_draws_nothing() {
    let journal = Journal::new();
    let mut out = Vec::new();
    journal.build_into(
        FontAtlas::for_test(),
        &FaceLayers::empty_for_test(),
        &Inventory::new(),
        PlayerMark::default(),
        16.0 / 9.0,
        Language::English,
        &mut out,
    );
    assert!(out.is_empty());
}


// ---- the way in from the pack, and the way back ----

use crate::ui::inventory_screen::InventoryScreen;

fn an_open_pack() -> InventoryScreen {
    let mut pack = InventoryScreen::new();
    pack.open_at(Some((0.0, 0.0)));
    pack.set_tab(crate::ui::inventory_screen::Tab::Health);
    pack
}

/// **RECIPES from the pack opens the book and every way out goes back
/// to the pack**, on the page it was left on: Escape (and a phone's
/// Back, which is Escape), a tap beside the page, and the book's own
/// key pressed again.
#[test]
fn the_book_opened_from_the_pack_goes_back_to_the_pack_by_every_way_out() {
    let aspect = 2400.0 / 1080.0;
    let panel = panel_rect(aspect);
    let beside = ((panel.x1 + aspect) / 2.0, 0.0);
    let player = PlayerMark::default();
    for way in ["escape", "a tap beside the page", "the key again"] {
        let mut journal = Journal::new();
        let mut pack = an_open_pack();
        assert!(open_from_the_pack(&mut journal, &mut pack, Tab::Recipes), "{way}: the book did not open");
        assert!(!pack.open, "{way}: the pack stayed up under the book");
        assert_eq!(journal.page(), Some(Tab::Recipes));
        match way {
            "escape" => journal.close(),
            "a tap beside the page" => {
                journal.touch(1, TouchPhase::Started, beside, aspect, player);
                assert_eq!(journal.touch(1, TouchPhase::Ended, beside, aspect, player), Outcome::Closed);
            }
            _ => assert!(!journal.toggle(Tab::Recipes)),
        }
        assert!(back_from_the_journal(&mut journal, &mut pack), "{way}: the way out did not go back to the pack");
        assert!(pack.open, "{way}: the pack is not up again");
        assert_eq!(pack.tab(), crate::ui::inventory_screen::Tab::Health, "{way}: the pack came back on another page");
        // ...once: a second close from the world is the world's.
        assert!(!back_from_the_journal(&mut journal, &mut pack), "{way}: the way back was kept after it was used");
    }
}

/// **A journal opened in the world closes to the world**, as M always
/// did -- including one opened by key after an earlier visit from the
/// pack, which must not inherit that visit's way back.
#[test]
fn a_journal_opened_in_the_world_closes_to_the_world() {
    let mut journal = a_journal_with_a_map();
    let mut pack = an_open_pack();
    open_from_the_pack(&mut journal, &mut pack, Tab::Recipes);
    journal.close();
    assert!(back_from_the_journal(&mut journal, &mut pack));
    pack.close();
    // A visit from the pack that the server ended (the map lost with
    // the body) leaves its flag behind; the next key in the world
    // starts a visit of its own.
    open_from_the_pack(&mut journal, &mut pack, Tab::Map);
    journal.set_carries_map(false);
    journal.set_carries_map(true);
    assert!(journal.toggle(Tab::Map));
    journal.close();
    assert!(!back_from_the_journal(&mut journal, &mut pack), "a key pressed in the world put the pack up on the way out");
    assert!(!pack.open);
}

/// **Turning the page keeps the way back**: from the pack's RECIPES to
/// the map by Tab or by its key, and out -- to the pack.
#[test]
fn turning_the_page_of_a_book_opened_from_the_pack_keeps_the_way_back() {
    let mut journal = a_journal_with_a_map();
    let mut pack = an_open_pack();
    open_from_the_pack(&mut journal, &mut pack, Tab::Recipes);
    journal.switch_tab();
    assert_eq!(journal.page(), Some(Tab::Map), "Tab did not turn to the map");
    assert!(journal.returns_to_pack(), "Tab forgot where the visit began");
    assert!(journal.toggle(Tab::Recipes), "the book's key did not turn back to the book");
    assert!(journal.returns_to_pack(), "the book's key forgot where the visit began");
    journal.close();
    assert!(back_from_the_journal(&mut journal, &mut pack));
}

/// **MAP without a map is refused and the pack stays up** -- the pack
/// never offers it then, so this is the key's case; a key that shut the
/// pack to open nothing would only close things.
#[test]
fn the_map_from_the_pack_with_no_map_is_refused_and_the_pack_stays() {
    let mut journal = Journal::new();
    let mut pack = an_open_pack();
    assert!(!open_from_the_pack(&mut journal, &mut pack, Tab::Map));
    assert!(pack.open, "a refused MAP shut the pack");
    assert!(!journal.is_open());
    assert!(open_from_the_pack(&mut journal, &mut pack, Tab::Recipes), "the book needs no map");
}

/// **The phone's hint says where the tap goes**: back, for a visit from
/// the pack; close, for one from the world.
#[test]
fn the_phones_way_out_hint_says_back_from_the_pack_and_close_from_the_world() {
    let font = FontAtlas::for_size(32, 1_000);
    let layers = crate::engine::texture::FaceLayers::empty_for_test();
    let aspect = 2400.0 / 1080.0;
    widgets::as_a_phone(|| {
        for (from_pack, want) in [(true, Msg::JournalBackTouch), (false, Msg::JournalCloseTouch)] {
            let mut journal = Journal::new();
            let mut pack = an_open_pack();
            if from_pack {
                open_from_the_pack(&mut journal, &mut pack, Tab::Recipes);
            } else {
                journal.toggle(Tab::Recipes);
            }
            let ((), written) = widgets::while_recording_text(|| {
                let mut out = Vec::new();
                journal.build_into(font, &layers, &Inventory::new(), PlayerMark::default(), aspect, Language::English, &mut out);
            });
            assert!(
                written.iter().any(|w| w.text == Language::English.text(want)),
                "from the pack: {from_pack}, and the hint is not {want:?}",
            );
        }
    });
}

#[test]
fn a_tap_beside_the_page_shuts_the_journal_and_a_drag_that_ends_there_does_not() {
    let aspect = 16.0 / 9.0;
    let panel = panel_rect(aspect);
    let beside = ((panel.x1 + aspect) / 2.0, 0.0);
    let inside = (panel.x1 - 0.3, 0.0);
    let player = PlayerMark::default();

    let mut journal = a_journal_with_a_map();
    journal.toggle(Tab::Map);
    journal.touch(1, TouchPhase::Started, inside, aspect, player);
    journal.touch(1, TouchPhase::Moved, beside, aspect, player);
    assert_ne!(journal.touch(1, TouchPhase::Ended, beside, aspect, player), Outcome::Closed);
    assert!(journal.is_open(), "a drag across the map that ended off the page shut the journal");

    journal.touch(2, TouchPhase::Started, beside, aspect, player);
    assert_eq!(journal.touch(2, TouchPhase::Ended, beside, aspect, player), Outcome::Closed);
    assert!(!journal.is_open());
}

/// Two fingers on the map scale it, and neither of them is a press.
///
/// The gesture every phone map has, in the one place on this screen
/// that had no use for a second finger: `touch` took the first and
/// dropped the rest on the floor.
#[test]
fn two_fingers_spreading_on_the_map_zoom_it_and_press_nothing() {
    let aspect = 2712.0 / 1220.0;
    let player = PlayerMark::default();
    let body = body_rect(aspect);
    let middle = (body.centre_x(), body.centre_y());
    let mut journal = a_journal_with_a_map();
    journal.toggle(Tab::Map);
    let was = journal.map.scale();

    journal.touch(1, TouchPhase::Started, (middle.0 - 0.1, middle.1), aspect, player);
    journal.touch(2, TouchPhase::Started, (middle.0 + 0.1, middle.1), aspect, player);
    journal.touch(1, TouchPhase::Moved, (middle.0 - 0.3, middle.1), aspect, player);
    journal.touch(2, TouchPhase::Moved, (middle.0 + 0.3, middle.1), aspect, player);
    assert!(
        journal.map.scale() > was * 2.0,
        "spreading from 0.2 apart to 0.6 left the scale at {}",
        journal.map.scale(),
    );

    assert_eq!(journal.touch(2, TouchPhase::Ended, (middle.0 + 0.3, middle.1), aspect, player), Outcome::Nothing);
    assert_eq!(journal.touch(1, TouchPhase::Ended, (middle.0 - 0.3, middle.1), aspect, player), Outcome::Changed);
    assert!(journal.is_open(), "a pinch on the map shut the journal");
}

/// A pinch that begins on a button does not also press it.
///
/// The `+` button is a finger wide and sits in the corner of the map:
/// a thumb going down for a pinch lands on it as often as not. If the
/// lift still counted as a tap, every pinch that started there would
/// zoom one extra step the player never asked for -- the same
/// surprise a drag that also pressed what it started on would be.
#[test]
fn a_pinch_that_starts_on_the_zoom_button_does_not_also_press_it() {
    let aspect = 2712.0 / 1220.0;
    let player = PlayerMark::default();
    let body = body_rect(aspect);
    let plus = map_screen::control_rect(map_screen::Control::ZoomIn, body);
    let on_the_button = (plus.centre_x(), plus.centre_y());
    let mut journal = a_journal_with_a_map();
    journal.toggle(Tab::Map);

    journal.touch(1, TouchPhase::Started, on_the_button, aspect, player);
    journal.touch(2, TouchPhase::Started, (body.centre_x(), body.centre_y()), aspect, player);
    journal.touch(2, TouchPhase::Moved, (body.centre_x() + 0.2, body.centre_y()), aspect, player);
    let before_the_lift = journal.map.scale();
    journal.touch(1, TouchPhase::Ended, on_the_button, aspect, player);
    journal.touch(2, TouchPhase::Ended, (body.centre_x() + 0.2, body.centre_y()), aspect, player);
    assert!(
        (journal.map.scale() - before_the_lift).abs() < 1e-6,
        "the lift pressed the + button: the scale went from {before_the_lift} to {}",
        journal.map.scale(),
    );
}

/// One thumb up after a pinch, and the map is still under the other.
///
/// **The lift that ends a pinch is not the end of the gesture.** A
/// hand that has finished scaling keeps dragging with whichever
/// finger is still down; letting the drag die with the finger that
/// happened to be first left the player holding a map that had
/// stopped answering until they lifted and touched it again.
#[test]
fn lifting_one_finger_of_a_pinch_leaves_the_other_dragging_the_map() {
    let aspect = 2712.0 / 1220.0;
    let player = PlayerMark::default();
    let body = body_rect(aspect);
    let middle = (body.centre_x(), body.centre_y());
    let mut journal = a_journal_with_a_map();
    journal.toggle(Tab::Map);

    journal.touch(1, TouchPhase::Started, (middle.0 - 0.1, middle.1), aspect, player);
    journal.touch(2, TouchPhase::Started, (middle.0 + 0.1, middle.1), aspect, player);
    // The first finger goes; the second is still on the glass.
    journal.touch(1, TouchPhase::Ended, (middle.0 - 0.1, middle.1), aspect, player);
    let before = journal.map.centre(player);
    journal.touch(2, TouchPhase::Moved, (middle.0 + 0.4, middle.1), aspect, player);
    let after = journal.map.centre(player);
    assert!(
        (after.0 - before.0).abs() > 1.0,
        "the remaining finger dragged the map from {before:?} to {after:?}",
    );
}

/// The recipe page has nothing to scale, so a second finger there is
/// still ignored -- and in particular does not scroll the list twice.
#[test]
fn a_book_swipe_turns_one_page_only_from_the_list() {
    widgets::as_a_phone(|| {
        let aspect = 2.2;
        let player = PlayerMark::default();
        let mut journal = Journal::new();
        journal.toggle(Tab::Recipes);
        journal.set_discovered(primitive_shared::discovery::Discovered::from_kinds(
            primitive_shared::crafting::RECIPES.iter().flat_map(|r| r.inputs.iter().map(|&(b, _)| b)),
        ));
        let body = body_rect(aspect);
        let list = recipe_book::list_rect(body);
        let detail = recipe_book::detail_rect(body);
        let mut expected = journal.book.clone();
        expected.scroll_by(1, journal.discovered(), body);
        assert_ne!(journal.book, expected);
        for (x, phase) in [(detail.centre_x(), TouchPhase::Ended), (list.centre_x(), TouchPhase::Cancelled),
                           (list.centre_x(), TouchPhase::Ended)] {
            assert_eq!(journal.book, recipe_book::RecipeBook::default());
            journal.touch(1, TouchPhase::Started, (x, -0.4), aspect, player);
            journal.touch(1, TouchPhase::Moved, (x, 0.1), aspect, player);
            journal.touch(1, phase, (x, 0.4), aspect, player);
        }
        assert_eq!(journal.book, expected);
        journal.touch(1, TouchPhase::Started, (list.centre_x(), 0.4), aspect, player);
        journal.touch(1, TouchPhase::Ended, (list.centre_x(), -0.4), aspect, player);
        assert_eq!(journal.book, recipe_book::RecipeBook::default());
    });
}

#[test]
fn a_second_finger_on_the_recipe_page_is_still_nothing_at_all() {
    let aspect = 2712.0 / 1220.0;
    let player = PlayerMark::default();
    let body = body_rect(aspect);
    let middle = (body.centre_x(), body.centre_y());
    let mut journal = a_journal_with_a_map();
    journal.toggle(Tab::Recipes);
    journal.touch(1, TouchPhase::Started, middle, aspect, player);
    journal.touch(2, TouchPhase::Started, (middle.0 + 0.2, middle.1), aspect, player);
    assert!(journal.second.is_none(), "the book took a second finger");
    assert_eq!(
        journal.touch(2, TouchPhase::Moved, (middle.0 + 0.6, middle.1), aspect, player),
        Outcome::Nothing,
        "a second finger moved the book",
    );
}

#[test]
fn a_mouse_click_beside_the_page_leaves_the_journal_open_and_the_mouse_free() {
    let aspect = 16.0 / 9.0;
    let panel = panel_rect(aspect);
    let player = PlayerMark::default();
    let mut journal = a_journal_with_a_map();
    journal.toggle(Tab::Map);
    journal.set_cursor(Some(((panel.x1 + aspect) / 2.0, 0.5)), aspect, player);
    assert_eq!(journal.press(aspect, player), Outcome::Nothing);
    assert!(journal.is_open(), "a click beside the map shut the journal and took the mouse");
}

#[test]
fn a_phone_has_a_finger_of_glass_beside_the_journal_to_shut_it_with() {
    // With the cross gone this is the only way out a thumb has, so it
    // has to be a thumb wide on every shape a phone is held at.
    widgets::as_a_phone(|| {
        for aspect in [16.0f32 / 9.0, 2712.0 / 1220.0, 20.0 / 9.0] {
            let panel = panel_rect(aspect);
            let room = aspect - panel.x1;
            assert!(
                room >= widgets::FINGER_SIDE - 1e-5,
                "at {aspect:.2} the glass beside the journal is {room:.3}, under a finger of {:.3}",
                widgets::FINGER_SIDE,
            );
            let beside = (aspect - room / 2.0, -0.4);
            let player = PlayerMark::default();
            let mut journal = a_journal_with_a_map();
            journal.toggle(Tab::Map);
            journal.touch(4, TouchPhase::Started, beside, aspect, player);
            assert_eq!(
                journal.touch(4, TouchPhase::Ended, beside, aspect, player),
                Outcome::Closed,
                "at {aspect:.2} a tap in the middle of that glass did not shut it",
            );
        }
    });
}

#[test]
fn a_finger_dragged_across_the_map_moves_the_map() {
    let aspect = 16.0 / 9.0;
    let body = body_rect(aspect);
    let player = PlayerMark::default();
    let mut journal = a_journal_with_a_map();
    journal.toggle(Tab::Map);
    let start = (body.centre_x() - 0.5, body.centre_y());
    journal.touch(7, TouchPhase::Started, start, aspect, player);
    journal.touch(7, TouchPhase::Moved, (start.0 + 0.4, start.1), aspect, player);
    journal.touch(7, TouchPhase::Ended, (start.0 + 0.4, start.1), aspect, player);
    assert!(!journal.map.is_following(), "the map stayed on the player through a drag");
    let (cx, _) = journal.map.centre(player);
    assert!(cx < 0.0, "dragging right moved the land left: centre {cx}");
}

#[test]
fn letters_are_a_search_only_in_the_book() {
    let mut journal = a_journal_with_a_map();
    journal.toggle(Tab::Map);
    journal.type_char('m');
    journal.toggle(Tab::Recipes);
    assert_eq!(journal.book.query(), "", "a letter typed on the map searched the book");
    journal.type_char('a');
    journal.type_char('x');
    journal.edit_search(super::super::menu::Key::Backspace { word: false });
    assert_eq!(journal.book.query(), "a");
}

/// **A veteran is not told to pick up a stone while their list is in
/// the post.** An empty `Discovered` is both "this player has held
/// nothing" and "the server has not said yet", and only the flag tells
/// the two apart -- without it, every returning player would get the
/// first evening's prompt for as long as the join took.
#[test]
fn the_first_minute_line_waits_until_the_server_has_said_what_was_held() {
    use primitive_shared::discovery::Discovered;
    use primitive_shared::types::{BLOCK_FIBER, BLOCK_FLINT_FLAKE, BLOCK_PEBBLE};

    let empty = Inventory::new();
    let mut journal = a_journal_with_a_map();
    assert!(!journal.first_minute(&empty), "prompted before the server had said anything");
    journal.set_discovered(Discovered::new());
    assert!(journal.first_minute(&empty), "a new player was told nothing");
    journal.set_discovered(Discovered::from_kinds([BLOCK_FIBER, BLOCK_FLINT_FLAKE, BLOCK_PEBBLE]));
    assert!(!journal.first_minute(&empty), "a knapper was still being prompted");
    // ...and leaving the world puts it back to knowing nothing, so the
    // next world's list is waited for too rather than inherited.
    journal.end_session();
    assert!(!journal.first_minute(&empty));
}

/// **The second condition, which the old rule did not have.** A
/// player can have an empty list and a full pack -- handed a stack on
/// a fresh server, a snapshot ahead of the knowledge message -- and
/// telling somebody holding forty cobblestone that there are stones
/// on the ground is the prompt at its most ridiculous.
#[test]
fn a_player_with_something_in_the_pack_is_never_told_about_stones() {
    use primitive_shared::discovery::Discovered;
    let mut journal = a_journal_with_a_map();
    journal.set_discovered(Discovered::new());
    let mut carrying = Inventory::new();
    carrying.put_in_slot(0, primitive_shared::inventory::Stack::new(primitive_shared::types::BLOCK_COBBLESTONE, 40));
    assert!(!journal.first_minute(&carrying));
    assert!(journal.first_minute(&Inventory::new()), "an empty pack stopped counting");
}

#[test]
fn leaving_a_world_forgets_its_map_and_its_book() {
    let mut journal = a_journal_with_a_map();
    journal.discovered.note(primitive_shared::types::BLOCK_LOG);
    journal.landmarks = with_bags(&[(1, 2, 3)]);
    journal.explored.insert(
        primitive_shared::types::ChunkPos::new(0, 0),
        crate::logic::map::Tile::uniform(crate::logic::map::Ground::Grass, 64),
    );
    journal.toggle(Tab::Map);
    journal.end_session();
    assert!(journal.discovered.is_empty() && journal.landmarks.bags.is_empty());
    assert_eq!(journal.explored.surveyed(), 0);
    assert!(!journal.is_open());
}

#[test]
fn a_shut_journal_with_bags_out_there_puts_nothing_on_the_view() {
    // **The compass is gone.** It was the one thing this module drew
    // with the journal shut, and only while a bag was out there -- so
    // that is the case asked about: bags remembered, the journal shut,
    // and not one vertex on the screen. The bags are still the map's.
    let mut journal = a_journal_with_a_map();
    journal.landmarks = with_bags(&[(50, 60, 50), (-400, 64, 12)]);
    let mut out = Vec::new();
    journal.build_into(
        FontAtlas::for_test(),
        &FaceLayers::empty_for_test(),
        &Inventory::new(),
        PlayerMark { x: 0.0, z: 0.0, yaw: 0.3, known: true },
        16.0 / 9.0,
        Language::Russian,
        &mut out,
    );
    assert!(out.is_empty(), "a shut journal drew {} vertices over the world", out.len());
    assert_eq!(journal.landmarks.bags.len(), 2, "the map lost the bags it marks");
}

/// **"Сделай возможность открывать это меню только если у игрока есть
/// операторские права".** The give page is `/give` with a screen in
/// front of it, and `/give` is the operator's. It used to open for
/// anybody and then say it was refusing them, which is a menu a player
/// reads as broken rather than as forbidden.
#[test]
fn a_player_who_is_not_an_operator_has_no_give_page() {
    const ASPECT: f32 = 16.0 / 9.0;
    let mut journal = a_journal_with_a_map();
    // The key.
    journal.toggle(Tab::Give);
    assert_ne!(journal.open, Some(Tab::Give), "the give key opened a page this player may not use");
    // The tab, pressed exactly where it would have been drawn.
    journal.toggle(Tab::Map);
    // Where it stands for an operator, which is the only place it is
    // ever drawn.
    let tab = header_rect(Header::Tab(Tab::Give), ROWS[0], ASPECT).expect("the full row has the give tab");
    journal.click_at((tab.centre_x(), tab.centre_y()), ASPECT, PlayerMark::default());
    assert_eq!(journal.open, Some(Tab::Map), "the give tab is not drawn, and it was pressed anyway");
    // ...and the key that turns the page does not stop on it.
    journal.open = Some(Tab::Recipes);
    journal.switch_tab();
    assert_eq!(journal.open, Some(Tab::Map), "Tab landed on a page that is not there");
}

/// A world set to keep no recipe book has none -- no key, no tab, no
/// stop for the page key -- and one set to keep no give page has none even
/// for its operator; a page taken away while it is open is shut.
#[test]
fn a_world_without_the_book_or_the_give_page_has_neither_even_for_its_operator() {
    let mut journal = a_journal_with_a_map();
    journal.set_operator(true);
    journal.toggle(Tab::Recipes);
    assert_eq!(journal.open, Some(Tab::Recipes));
    journal.set_pages(Pages { recipes: false, give: true });
    assert_eq!(journal.open, None, "the book stayed open after the world took it away");
    journal.toggle(Tab::Recipes);
    assert_eq!(journal.open, None, "the recipe key opened a book this world does not keep");
    assert!(!journal.shown_tabs().contains(&Tab::Recipes), "the book's tab is still in the row");
    journal.toggle(Tab::Map);
    for _ in 0..HEADERS.len() {
        journal.switch_tab();
        assert_ne!(journal.open, Some(Tab::Recipes), "the page key stopped on the book");
    }

    journal.set_pages(Pages { recipes: true, give: false });
    assert!(!journal.shown_tabs().contains(&Tab::Give), "an operator in a world with no give page has one");
    journal.toggle(Tab::Give);
    assert_ne!(journal.open, Some(Tab::Give), "the give key opened a page this world does not keep");
    journal.set_pages(Pages::default());
    assert!(journal.shown_tabs().contains(&Tab::Give) && journal.shown_tabs().contains(&Tab::Recipes));
}

#[test]
fn a_player_with_no_map_has_no_map_page_and_one_who_loses_it_is_not_left_looking_at_it() {
    // "Мини-карты на экране нет и не будет -- карта открывается как
    // вещь." The page is the hide, and a player without one has
    // neither: the key does nothing, exactly as the give key does
    // nothing for somebody who is not an operator.
    const ASPECT: f32 = 16.0 / 9.0;
    let mut journal = Journal::new();
    journal.toggle(Tab::Map);
    assert_eq!(journal.open, None, "the map key opened a map this player is not carrying");
    // ...and the key that turns the page does not stop on it either.
    journal.toggle(Tab::Recipes);
    journal.switch_tab();
    assert_eq!(journal.open, Some(Tab::Recipes), "Tab landed on a page that is not there");

    // The hide arrives, and so does the page.
    journal.set_carries_map(true);
    journal.toggle(Tab::Map);
    assert_eq!(journal.open, Some(Tab::Map));
    // ...and it goes with the body: the server says the pack is empty
    // and the screen follows, rather than leaving a map open on a map
    // that is lying in a rucksack forty blocks back.
    journal.set_carries_map(false);
    assert_eq!(journal.open, None, "a player who lost their map went on reading it");
    let _ = ASPECT;
}

#[test]
fn the_map_shows_the_yellow_arrow_where_the_player_stands_pointing_where_they_face_with_no_mark_anywhere() {
    // "Не отображается жёлтая стрелка, показывающая позицию и направление
    // игрока на карте мира" -- the owner, 2026-10-23. It was not drawn
    // anywhere but within sight of a cairn of the player's own, and the map
    // opened on the spawn instead (`ARROW_NEEDS_A_MARK`, now off). No marks,
    // the spawn far off: the map is on the player, and the arrow is in the
    // middle of it, yellow, its point towards where they look.
    let mut journal = a_journal_with_a_map();
    journal.landmarks = Landmarks { spawn: Some((8, 70, 8)), bags: Vec::new() };
    let aspect = 16.0 / 9.0;
    for yaw in [0.0f32, 0.9, 2.4, -1.7] {
        let standing = PlayerMark { x: 400.0, z: -250.0, yaw, known: true };
        let placed = journal.placed(standing);
        assert!(placed.known, "the map did not say where the player was");
        assert_eq!((placed.x, placed.z), (standing.x, standing.z), "the map opened somewhere the player is not");

        journal.open = None;
        journal.toggle(Tab::Map);
        let mut out = Vec::new();
        journal.build_into(FontAtlas::for_test(), &FaceLayers::empty_for_test(), &Inventory::new(), standing, aspect, Language::English, &mut out);
        // The arrow's own colour, and not the legend's copy along the
        // bottom: inside the map's frame.
        let body = body_rect(aspect);
        let yellow: Vec<(f32, f32)> = out
            .iter()
            .filter(|v| v.tex_layer == crate::ui::hotbar::UNTEXTURED && v.tint[0] > 0.8 && (v.tint[1] - 0.552).abs() < 0.01 && v.tint[2] < 0.1)
            .map(|v| (v.position[0], v.position[1]))
            .filter(|&(x, y)| body.contains(x, y))
            .collect();
        assert!(!yellow.is_empty(), "facing {yaw}: no yellow arrow on the map");
        let n = yellow.len() as f32;
        let middle = (yellow.iter().map(|p| p.0).sum::<f32>() / n, yellow.iter().map(|p| p.1).sum::<f32>() / n);
        let at = journal.map_view().to_screen(body, placed, (standing.x, standing.z));
        assert!((middle.0 - at.0).hypot(middle.1 - at.1) < 0.03, "facing {yaw}: the arrow is at {middle:?} and the player at {at:?}");
        // The point is the corner furthest from the middle, and it lies
        // along the heading.
        let tip = yellow
            .iter()
            .copied()
            .max_by(|a, b| (a.0 - middle.0).hypot(a.1 - middle.1).total_cmp(&(b.0 - middle.0).hypot(b.1 - middle.1)))
            .expect("an arrow has corners");
        let (hx, hy) = map_screen::heading(yaw);
        let (dx, dy) = (tip.0 - middle.0, tip.1 - middle.1);
        let along = (dx * hx + dy * hy) / dx.hypot(dy);
        assert!(along > 0.95, "facing {yaw}: the arrow points {:?}, not {:?}", (dx, dy), (hx, hy));
    }
}

#[test]
fn the_give_page_is_there_for_an_operator_and_goes_when_the_server_takes_it_back() {
    const ASPECT: f32 = 16.0 / 9.0;
    let mut journal = a_journal_with_a_map();
    journal.set_operator(true);
    journal.toggle(Tab::Give);
    assert_eq!(journal.open, Some(Tab::Give), "an operator was refused their own menu");
    journal.open = Some(Tab::Recipes);
    journal.switch_tab();
    assert_eq!(journal.open, Some(Tab::Give), "Tab skipped the page an operator has");
    journal.open = Some(Tab::Give);
    // Demoted with the page open: the server is the authority in both
    // directions, and a player left looking at a menu that will now
    // refuse them is the state this whole change is about.
    journal.set_operator(false);
    assert_eq!(journal.open, Some(Tab::Map), "a demoted player was left on the give page");
    // Where it stands for an operator, which is the only place it is
    // ever drawn.
    let tab = header_rect(Header::Tab(Tab::Give), ROWS[0], ASPECT).expect("the full row has the give tab");
    journal.click_at((tab.centre_x(), tab.centre_y()), ASPECT, PlayerMark::default());
    assert_eq!(journal.open, Some(Tab::Map));
}
