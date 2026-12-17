use super::*;
use primitive_shared::types::{BLOCK_COBBLESTONE, BLOCK_STONE_AXE};

fn body(aspect: f32) -> Rect {
    crate::ui::journal::body_rect(aspect)
}

/// The shapes a window can be, including the phone this is cut for.
const ASPECTS: [f32; 4] = [1.0, 4.0 / 3.0, 16.0 / 9.0, 2712.0 / 1220.0];

#[test]
fn every_block_in_the_game_is_in_exactly_one_section() {
    // The property that makes the chips a division of the list
    // rather than five searches over it. A block in two sections
    // would be counted twice by ALL and appear under both; a block
    // in none would be a thing `/give` accepts that this menu can
    // never offer.
    for &(block, name) in ALL_BLOCK_IDS {
        let mine: Vec<Section> = SECTIONS
            .into_iter()
            .filter(|s| *s != Section::All && s.admits(block))
            .collect();
        assert_eq!(mine.len(), 1, "{name} is in {mine:?}");
    }
    let counted: usize = SECTIONS
        .into_iter()
        .filter(|s| *s != Section::All)
        .map(|s| entries(s, "").len())
        .sum();
    assert_eq!(counted, entries(Section::All, "").len());
    // Every row `/give` accepts, less the passing states it would only
    // turn into something else (`types::is_passing_state`).
    let things = ALL_BLOCK_IDS
        .iter()
        .filter(|&&(block, _)| !primitive_shared::types::is_passing_state(block))
        .count();
    assert_eq!(counted, things);
}

#[test]
fn the_give_list_offers_no_lit_campfire() {
    let rows = entries(Section::All, "campfire");
    assert!(rows.iter().any(|&(_, name)| name == "campfire"));
    assert!(rows.iter().all(|&(_, name)| name != "campfire_lit"), "{rows:?}");
}

#[test]
fn no_section_is_empty() {
    // A chip that lists nothing is a chip that looks broken. If a
    // predicate in `primitive_shared` moves under this file, this
    // is what says so.
    for section in SECTIONS {
        assert!(!entries(section, "").is_empty(), "{section:?} lists nothing");
    }
}

#[test]
fn the_search_finds_a_thing_by_the_name_the_game_prints() {
    let found = |query: &str| {
        entries(Section::All, query)
            .iter()
            .any(|&(block, _)| block == BLOCK_COBBLESTONE)
    };
    assert!(found("cobble"), "cobblestone could not be found by name");
    assert!(found("  COBBLE "), "the search should not care about case or spaces");
    assert!(!found("obsidian"), "a search for a thing not in the game found one");
    assert!(entries(Section::All, "zzzz").is_empty());
}

#[test]
fn the_search_and_the_section_narrow_together() {
    // Either alone leaves too much; a player who has typed "axe"
    // and is on TOOLS must not be shown a block called "axe head"
    // from another section.
    let axes = entries(Section::Tools, "axe");
    assert!(!axes.is_empty());
    assert!(axes.iter().all(|&(block, _)| section_of(block) == Section::Tools));
    assert!(axes.iter().any(|&(block, _)| block == BLOCK_STONE_AXE));
}

#[test]
fn every_chip_and_every_cell_is_pressed_where_it_is_drawn() {
    // The rule from CLAUDE.md, for this screen: get it wrong and the
    // menu looks right and gives you the thing beside the one you
    // tapped.
    for aspect in ASPECTS {
        let body = body(aspect);
        for section in SECTIONS {
            let rect = section_rect(section, body);
            assert_eq!(section_at((rect.centre_x(), rect.centre_y()), body), Some(section), "aspect {aspect}");
            assert!(rect.x1 <= body.x1 + 1e-4, "{section:?} ran off a window of aspect {aspect}");
            assert!(rect.x0 >= body.x0 - 1e-4, "{section:?} started off a window of aspect {aspect}");
        }
        for amount in AMOUNTS {
            let rect = amount_rect(amount, body);
            assert_eq!(amount_at((rect.centre_x(), rect.centre_y()), body), Some(amount), "aspect {aspect}");
            assert!(rect.y0 >= list_rect(body).y1 - 1e-4, "x{amount} reaches into the grid at aspect {aspect}");
        }
        for place in 0..visible_cells(body) {
            let rect = cell_rect(place, body);
            assert_eq!(cell_at((rect.centre_x(), rect.centre_y()), body), Some(place), "aspect {aspect}");
            assert!(rect.y0 >= list_rect(body).y0 - 1e-4, "cell {place} fell out of the grid at aspect {aspect}");
            assert!(rect.x1 <= list_rect(body).x1 + 1e-4, "cell {place} ran off the grid at aspect {aspect}");
            assert!(rect.y1 <= list_rect(body).y1 + 1e-4, "cell {place} is over the chips at aspect {aspect}");
        }
        assert!(status_rect(body).y1 <= list_rect(body).y0 + 1e-4, "the status bar is under the grid");
    }
}

#[test]
fn two_cells_never_overlap() {
    // The other half of the rule above: a hit-test that walks the
    // drawn rectangles finds the *first* match, so two cells sharing
    // a pixel would be one cell nobody can press.
    for aspect in ASPECTS {
        let body = body(aspect);
        for a in 0..visible_cells(body) {
            for b in (a + 1)..visible_cells(body) {
                let (x, y) = (cell_rect(a, body), cell_rect(b, body));
                assert!(
                    x.x1 <= y.x0 || y.x1 <= x.x0 || x.y1 <= y.y0 || y.y1 <= x.y0,
                    "cells {a} and {b} overlap at aspect {aspect}"
                );
            }
        }
    }
}

#[test]
fn a_phone_gets_chips_and_cells_a_finger_tall() {
    widgets::as_a_phone(|| {
        let body = body(2712.0 / 1220.0);
        assert!(cell_height() >= widgets::FINGER_SIDE - 1e-5);
        assert!(section_rect(Section::All, body).height() >= widgets::FINGER_SIDE - 1e-5);
        assert!(amount_rect(AMOUNTS[0], body).height() >= widgets::FINGER_SIDE - 1e-5);
        // ...and the grid still holds something after the chips have
        // taken their finger's worth twice over.
        assert!(visible_cells(body) >= 12, "only {} things fit on a phone", visible_cells(body));
        // ...and the amount row is the width of the page rather than
        // three small chips and a strip of nothing, because the
        // field that would have shared it is not drawn here.
        let last = amount_rect(AMOUNTS[AMOUNTS.len() - 1], body);
        assert!(last.x1 >= body.x1 - GAP, "the amount chips leave dead glass on a phone");
        assert!(last.x1 <= body.x1 + 1e-4, "the amount chips run off a phone");
    });
}

#[test]
fn the_phone_shows_several_things_across_and_a_square_window_still_works() {
    widgets::as_a_phone(|| {
        assert!(columns(body(2712.0 / 1220.0)) >= 4);
    });
    assert!(columns(body(1.0)) >= 1);
}

#[test]
fn scrolling_stops_at_both_ends_of_the_list() {
    let body = body(16.0 / 9.0);
    let mut screen = GiveScreen::default();
    screen.scroll_by(-5, body);
    assert_eq!(screen.scroll, 0, "the list scrolled off the top");
    screen.scroll_by(10_000, body);
    let last = entries(Section::All, "").len().div_ceil(columns(body)) - visible_rows(body);
    assert_eq!(screen.scroll, last);
    // ...and the last row is still a row with things on it.
    let rows = entries(Section::All, "");
    assert!(rows.get(screen.scroll * columns(body)).is_some(), "the last page is empty");
}

#[test]
fn a_short_list_does_not_scroll_at_all() {
    // Held by `div_ceil` rather than by luck: a section that fits on
    // one page used to be scrollable into blank space.
    let body = body(16.0 / 9.0);
    let mut screen = GiveScreen { section: Section::Clothes, ..GiveScreen::default() };
    if entries(Section::Clothes, "").len() <= visible_cells(body) {
        screen.scroll_by(10_000, body);
        assert_eq!(screen.scroll, 0);
    }
}

#[test]
fn tapping_a_thing_writes_the_command_an_operator_would_have_typed() {
    let body = body(16.0 / 9.0);
    let mut screen = GiveScreen::default();
    let cell = cell_rect(0, body);
    assert!(screen.click((cell.centre_x(), cell.centre_y()), body));
    let first = entries(Section::All, "")[0].1;
    assert_eq!(screen.take_command().as_deref(), Some(format!("/give {first} 1").as_str()));
    assert_eq!(screen.take_command(), None, "the same command went twice");
    assert_eq!(*screen.status(), Status::Asking);
}

#[test]
fn the_amount_chip_is_what_the_command_asks_for() {
    let body = body(16.0 / 9.0);
    let mut screen = GiveScreen::default();
    let hundred = amount_rect(100, body);
    screen.click((hundred.centre_x(), hundred.centre_y()), body);
    let cell = cell_rect(0, body);
    screen.click((cell.centre_x(), cell.centre_y()), body);
    assert!(screen.take_command().is_some_and(|line| line.ends_with(" 100")));
}

#[test]
fn a_tap_on_the_page_with_nothing_under_it_asks_for_nothing() {
    let body = body(16.0 / 9.0);
    let mut screen = GiveScreen::default();
    // Between the chips and the grid, where the page is bare.
    let gap = (body.x0 + 0.01, list_rect(body).y1 + GAP / 2.0);
    assert!(!screen.click(gap, body));
    assert_eq!(screen.take_command(), None);
    assert_eq!(*screen.status(), Status::Idle);
}

#[test]
fn a_search_that_hides_a_thing_hides_it_from_the_tap_as_well() {
    // The failure this prevents: the grid draws the filtered list
    // and the tap indexes the whole one, so tapping "stone" hands
    // you whatever was at that place before you typed.
    let body = body(16.0 / 9.0);
    let mut screen = GiveScreen::default();
    for c in "cobble".chars() {
        screen.type_char(c);
    }
    let cell = cell_rect(0, body);
    screen.click((cell.centre_x(), cell.centre_y()), body);
    let wanted = entries(Section::All, "cobble")[0].1;
    assert_eq!(screen.take_command().as_deref(), Some(format!("/give {wanted} 1").as_str()));
}

#[test]
fn a_scrolled_page_gives_the_thing_that_is_drawn_in_the_cell() {
    let body = body(16.0 / 9.0);
    let mut screen = GiveScreen::default();
    screen.scroll_by(2, body);
    let cell = cell_rect(0, body);
    screen.click((cell.centre_x(), cell.centre_y()), body);
    let wanted = entries(Section::All, "")[2 * columns(body)].1;
    assert_eq!(screen.take_command().as_deref(), Some(format!("/give {wanted} 1").as_str()));
}

#[test]
fn the_search_is_a_search_and_not_a_way_to_type_anything() {
    let mut screen = GiveScreen::default();
    for _ in 0..100 {
        screen.type_char('a');
    }
    assert_eq!(screen.query().chars().count(), QUERY_LIMIT);
    screen.type_char('\n');
    assert_eq!(screen.query().chars().count(), QUERY_LIMIT, "a control character got in");
    screen.edit_query(crate::ui::menu::Edit::Backspace { word: false });
    assert_eq!(screen.query().chars().count(), QUERY_LIMIT - 1);
}

#[test]
fn a_refusal_lands_in_the_menu_and_is_taken_out_of_the_chat() {
    // Both halves matter. The player has to be told why the menu
    // does nothing; and the line must not also go to the chat log,
    // which is what "Отказы больше не пишутся в чат" took out.
    let body = body(16.0 / 9.0);
    let mut screen = GiveScreen::default();
    let cell = cell_rect(0, body);
    screen.click((cell.centre_x(), cell.centre_y()), body);
    assert!(screen.take_reply("'give' is operator-only"));
    assert_eq!(*screen.status(), Status::Denied);
    for language in Language::ALL {
        let (line, ink) = screen.status_line(*language);
        assert!(!line.is_empty(), "the refusal says nothing in {language:?}");
        assert_eq!(ink, widgets::ink::danger(), "a refusal must not read as good news");
    }
}

#[test]
fn a_server_line_that_answers_nothing_this_screen_asked_stays_in_the_chat() {
    // The other side of swallowing: `/time` typed into the chat box
    // answers into the chat box, and a join notice is nobody's give.
    let mut screen = GiveScreen::default();
    assert!(!screen.take_reply("it is morning"));
    assert_eq!(*screen.status(), Status::Idle);

    let body = body(16.0 / 9.0);
    let cell = cell_rect(0, body);
    screen.click((cell.centre_x(), cell.centre_y()), body);
    assert!(screen.take_reply("gave 1 grass"));
    // One answer per ask: the next line belongs to whoever else is
    // talking.
    assert!(!screen.take_reply("alice joined"));
}

#[test]
fn what_the_server_says_it_did_is_what_the_menu_reads_back() {
    assert_eq!(read_reply("gave 10 cobblestone"), Status::Given { name: "cobblestone", count: 10 });
    // The count is the server's, not the one that was asked for:
    // `/give x 1000` is clamped to a stack and the menu must not
    // claim a thousand.
    assert_eq!(read_reply("gave 128 stone"), Status::Given { name: "stone", count: 128 });
    assert_eq!(read_reply("gave 90 stone, 38 would not fit"), Status::PackFull);
    assert_eq!(read_reply("'give' is operator-only"), Status::Denied);
    assert_eq!(
        read_reply("no block called 'unobtainium'"),
        Status::Refused("no block called 'unobtainium'".to_string())
    );
}

#[test]
fn what_the_real_server_answers_a_give_is_what_this_screen_reads() {
    // **The test that makes reading English off the wire honest.**
    // This screen has no protocol message of its own; it recognises
    // the server's own sentence. So it is checked against the server
    // that builds it -- the real parser, the real permission check
    // -- rather than against a copy of the string kept here. Reword
    // the refusal in `commands.rs` and this goes red in the same
    // commit.
    use primitive_server::logic::commands::{authorize, parse, Permission, Response};
    let command = parse("/give cobblestone 10").expect("the menu's own line parses");
    let refused = authorize(command.clone(), Permission::Player, Some(1));
    let Response::Denied(line) = refused else {
        panic!("a plain player was allowed to give themselves things: {refused:?}");
    };
    assert_eq!(read_reply(&line), Status::Denied, "the server's refusal was not read as one: {line:?}");
    // ...and the same line the operator's path takes, which is the
    // one this menu hopes for.
    assert_eq!(
        authorize(command, Permission::Operator, Some(1)),
        Response::Give { block: "cobblestone".to_string(), count: 10 },
        "the command this menu sends is not the one the server acts on"
    );
}

#[test]
fn every_thing_the_menu_offers_is_a_name_the_server_would_accept() {
    // The menu's list and `/give`'s lookup are the same table, and
    // this is what says so through the real parser: a row whose name
    // needed quoting or had a space in it would be a row that looks
    // givable and answers "no block called".
    use primitive_server::logic::commands::{parse, Command};
    for &(_, name) in ALL_BLOCK_IDS {
        let line = format!("/give {name} 1");
        match parse(&line) {
            Ok(Command::Give { block, count }) => {
                assert_eq!(block, name, "{line} parsed as a different block");
                assert_eq!(count, 1);
            }
            other => panic!("{line} is not a give the server understands: {other:?}"),
        }
    }
}

#[test]
fn the_status_bar_says_something_in_every_language_for_every_state() {
    let screen = GiveScreen::default();
    for status in [
        Status::Idle,
        Status::Asking,
        Status::Given { name: "stone", count: 10 },
        Status::PackFull,
        Status::Denied,
        Status::Refused("no block called 'x'".to_string()),
    ] {
        let mut screen = screen.clone();
        screen.status = status.clone();
        for language in Language::ALL {
            let (line, _) = screen.status_line(*language);
            assert!(!line.trim().is_empty(), "{status:?} says nothing in {language:?}");
        }
    }
}
