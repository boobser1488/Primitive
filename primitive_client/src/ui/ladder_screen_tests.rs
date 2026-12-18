use super::*;
use primitive_shared::types::{BLOCK_COPPER_INGOT, BLOCK_IRON_INGOT, BLOCK_PEBBLE};

fn holding(kinds: &[BlockId]) -> Discovered {
    Discovered::from_kinds(kinds.iter().copied())
}

/// **The firepit and the three metal rungs say how, and every word of it
/// is on the page** -- in every language, on a desktop and on a phone,
/// under the longest list the rung has. A line cut off at the pane's foot
/// is the one place a stuck player was told the thing, half told.
#[test]
fn the_firepit_and_the_three_metals_how_to_is_read_to_the_end_in_every_language_on_both_layouts() {
    let layers = FaceLayers::empty_for_test();
    for age in [Age::Fire, Age::Copper, Age::Bronze, Age::Iron] {
        let rung = LADDER.iter().find(|rung| rung.age == age).unwrap();
        assert!(how_to(age).is_some(), "the {age:?} rung says nothing about how");
        for touch in [false, true] {
            widgets::with_touch(touch, || {
                for &language in Language::ALL {
                    let mut p = Painter::onto(crate::engine::texture::FontAtlas::for_test(), Vec::new());
                    let pane = written_in(wants_pane());
                    let text = language.text(how_to(age).unwrap());
                    let columns = (pane.width() / widgets::measure("m", size::body())).max(8.0) as usize;
                    assert!(
                        wants_block(&mut p, &layers, &Discovered::new(), rung, language),
                        "the {age:?} how-to is cut off in {language:?} (touch: {touch}): {} lines of {columns} in a pane {:.3} tall, rows {:.3}, lines {:.3}",
                        widgets::wrap(text, columns).len(),
                        pane.height(),
                        widgets::cell_height(size::body()) + 0.024,
                        widgets::cell_height(size::body()) + 0.008,
                    );
                }
            });
        }
    }
}

/// **Each metal's line names what the players who wrote in could not
/// find**: the green float over copper, the tin's river banks and the kiln
/// the alloy wants, the copper pick that breaks iron ore and the bog iron
/// that needs no mine. Read in English, against the words that carry it.
#[test]
fn each_metal_rung_says_what_to_look_for_where_and_with_what() {
    let english = |age| how_to(age).map(|msg| Language::English.text(msg)).unwrap_or_default();
    for (age, words) in [
        (Age::Copper, &["green", "fired pot", "any fire"][..]),
        (Age::Bronze, &["tin", "river banks", "kiln"][..]),
        (Age::Iron, &["copper pick", "rusty stones", "bloomery"][..]),
    ] {
        let line = english(age);
        for word in words {
            assert!(line.contains(word), "the {age:?} line does not say {word:?}: {line:?}");
        }
    }
    assert_eq!(how_to(Age::Clay), None, "the clay rung grew a line the found-line already says");
}

#[test]
fn every_rung_is_pressed_where_it_is_drawn_and_none_of_them_fall_off_the_page() {
    for scale in [1.0, 1.5] {
        widgets::with_touch(scale > 1.0, || {
            let band = body();
            for index in 0..LADDER.len() {
                let rect = rung_rect(index);
                assert_eq!(rung_at((rect.centre_x(), rect.centre_y())), Some(index));
                assert!(rect.x0 >= band.x0 - 1e-4, "rung {index} fell off the left");
                assert!(rect.x1 <= band.x1 + 1e-4, "rung {index} fell off the right");
                assert!(rect.y0 >= band.y0 - 1e-4, "rung {index} fell through the floor");
            }
        });
    }
}

/// The strip and the two panes under it have to share a band that is
/// a third of the height the journal's page had. If the strip eats it
/// all there is nowhere for the rung to be read out, and the page is a
/// row of pictures.
#[test]
fn the_two_panes_under_the_rungs_are_still_worth_writing_in() {
    widgets::as_a_phone(|| {
        for pane in [wants_pane(), now_pane()] {
            assert!(
                pane.height() > widgets::cell_height(size::body()) * 3.0,
                "a pane with no room to say anything: {pane:?}"
            );
            assert!(pane.width() > 0.5, "a pane too narrow to write in: {pane:?}");
        }
    });
}

#[test]
fn a_phone_gets_rungs_a_finger_wide_and_a_finger_tall() {
    widgets::as_a_phone(|| {
        let rect = rung_rect(0);
        assert!(rect.height() >= widgets::FINGER_SIDE - 1e-5, "a rung shorter than a finger");
        assert!(rect.width() >= widgets::FINGER - 1e-5, "a rung narrower than a finger");
    });
}

/// The page's whole job: open it and it is already reading out the
/// thing to do next.
#[test]
fn the_page_opens_on_the_rung_the_player_is_working_towards() {
    let page = LadderScreen::default();
    let copper = holding(&[BLOCK_PEBBLE, BLOCK_COPPER_INGOT]);
    assert_eq!(LADDER[page.chosen(&copper)].age, Age::Bronze);
    // Nothing held at all: the bottom of the ladder, which is where
    // that player is.
    assert_eq!(LADDER[page.chosen(&Discovered::new())].age, Age::BareHands);
    // ...and a player who has held one of every mark is left on the
    // top rung rather than on a page reading out nothing.
    let everything = holding(&LADDER.iter().flat_map(|r| r.marks.iter().copied()).collect::<Vec<_>>());
    assert_eq!(LADDER[page.chosen(&everything)].age, Age::Iron);
}

#[test]
fn pressing_a_rung_reads_that_rung_out_and_it_stays_read_out() {
    let mut page = LadderScreen::default();
    let held = holding(&[BLOCK_IRON_INGOT]);
    let rect = rung_rect(0);
    assert!(page.click((rect.centre_x(), rect.centre_y())));
    assert_eq!(LADDER[page.chosen(&held)].age, Age::BareHands);
    assert!(!page.click((rect.centre_x(), rect.centre_y())), "the same rung pressed twice was news");
}

/// Drawn for a beginner and for a smith, on a desktop and on a phone,
/// with nothing panicking and something on the screen.
#[test]
fn the_page_draws_for_a_beginner_and_for_a_smith_on_a_desktop_and_a_phone() {
    for phone in [false, true] {
        widgets::with_touch(phone, || {
            for held in [Discovered::new(), holding(&[BLOCK_IRON_INGOT])] {
                let keys = Keybinds::default();
                let mut p = Painter::new(crate::engine::texture::FontAtlas::for_test());
                LadderScreen::default().paint(
                    &mut p,
                    &FaceLayers::empty_for_test(),
                    Learning { discovered: &held, keys: &keys },
                    None,
                    Language::Russian,
                );
                assert!(!p.into_vertices().is_empty(), "the path page drew nothing");
            }
        });
    }
}
