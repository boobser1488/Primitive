use super::*;
use primitive_shared::types::{BLOCK_BEAR_HIDE, BLOCK_HIDE, BLOCK_PELT};

fn centre(rect: Rect) -> (f32, f32) {
    (rect.centre_x(), rect.centre_y())
}

#[test]
fn a_hide_cell_is_scraped_where_it_is_drawn() {
    for (columns, rows) in [(8, 6), (6, 4)] {
        let panel = Panel::for_piece(columns, rows);
        for y in 0..rows {
            for x in 0..columns {
                let drawn = panel.cell(x, y);
                // Every corner of the drawn cell, nudged inward, answers the
                // cell -- not just the middle.
                for at in [
                    centre(drawn),
                    (drawn.x0 + 0.002, drawn.y0 + 0.002),
                    (drawn.x1 - 0.002, drawn.y1 - 0.002),
                    (drawn.x0 + 0.002, drawn.y1 - 0.002),
                    (drawn.x1 - 0.002, drawn.y0 + 0.002),
                ] {
                    assert_eq!(panel.cell_at(at), Some((x, y)), "({x},{y}) of {columns}x{rows} answered elsewhere at {at:?}");
                }
            }
        }
        // ...and the gap between two cells is one of them, never neither.
        let between = (panel.cell(0, 0).x1 + GAP / 2.0, panel.cell(0, 0).centre_y());
        assert!(panel.cell_at(between).is_some(), "a finger on the line between two cells touched nothing");
        // Off the grid is no cell.
        assert_eq!(panel.cell_at((panel.grid.x0 - 0.01, panel.grid.centre_y())), None);
        assert_eq!(panel.cell_at((panel.grid.centre_x(), panel.grid.y0 - 0.01)), None);
    }
}

#[test]
fn every_cell_and_both_buttons_are_a_finger_on_a_phone() {
    widgets::as_a_phone(|| {
        let panel = Panel::for_piece(8, 6);
        let cell = panel.cell(0, 0);
        assert!(cell.width() >= widgets::FINGER_SIDE * 0.95 && cell.height() >= widgets::FINGER_SIDE * 0.95, "a cell is under a finger: {cell:?}");
        for button in [panel.cancel, panel.done] {
            assert!(button.height() >= widgets::FINGER_SIDE - 1e-4, "a button is under a finger: {button:?}");
        }
    });
}

#[test]
fn nothing_on_the_screen_leaves_its_panel_or_overlaps() {
    for (columns, rows) in [(8, 6), (6, 4)] {
        for phone in [false, true] {
            widgets::with_touch(phone, || {
                let panel = Panel::for_piece(columns, rows);
                for part in [panel.grid, panel.cancel, panel.done, panel.bar] {
                    assert!(widgets::holds(panel.frame, part, 1e-4), "{part:?} leaves the panel {:?}", panel.frame);
                }
                assert!(!widgets::crossing(panel.cancel, panel.done, 0.0), "CANCEL and DONE overlap");
                assert!(panel.bar.y0 > panel.cancel.y1, "the bar runs into the buttons");
                assert!(panel.grid.y0 > panel.bar.y1, "the hide runs into the bar");
            });
        }
    }
}

#[test]
fn a_stroke_across_the_hide_is_every_cell_it_crossed() {
    assert_eq!(cells_between((0, 2), (4, 2)), vec![(1, 2), (2, 2), (3, 2), (4, 2)]);
    assert_eq!(cells_between((1, 1), (3, 3)), vec![(2, 2), (3, 3)], "a slanted stroke grew an elbow");
    assert_eq!(cells_between((5, 0), (5, 0)), Vec::<(u8, u8)>::new());
    // Every step of a long slanted one is a step the worker accepts.
    let mut last = (0u8, 0u8);
    for step in cells_between((0, 0), (7, 3)) {
        assert!(last.0.abs_diff(step.0) <= 1 && last.1.abs_diff(step.1) <= 1, "{last:?} to {step:?} is a jump");
        last = step;
    }
}

/// A screen with the knife drawn across the back row, through the pointer
/// the frame drives it with.
fn dragged(screen: &mut ScrapeScreen, cells: &[(u8, u8)]) {
    let panel = screen.panel();
    screen.set_cursor(Some(centre(panel.cell(cells[0].0, cells[0].1))));
    assert_eq!(screen.press(), None, "laying the knife on the hide handed the work in");
    for &(x, y) in &cells[1..] {
        std::thread::sleep(std::time::Duration::from_millis(120));
        screen.set_cursor(Some(centre(panel.cell(x, y))));
    }
    screen.release();
}

#[test]
fn a_drag_with_the_mouse_scrapes_the_cells_it_crossed_and_hands_them_in() {
    let mut screen = ScrapeScreen::opened_ago(11, BLOCK_HIDE, 0.0, 1_000);
    let before: Vec<u8> = (2..6).map(|x| screen.piece().cell(screen.piece().index(x, 2).unwrap()).unwrap().left).collect();
    dragged(&mut screen, &[(2, 2), (3, 2), (5, 2)]);
    let after: Vec<u8> = (2..6).map(|x| screen.piece().cell(screen.piece().index(x, 2).unwrap()).unwrap().left).collect();
    // (4, 2) was crossed on the way from (3, 2) to (5, 2) and scraped too.
    for (b, a) in before.iter().zip(&after) {
        assert_eq!(*a + 1, *b, "a crossed cell lost {} layers", b - a);
    }
    assert_eq!(screen.strokes().len(), 1);
    assert_eq!(screen.strokes()[0].touches.len(), 4);
    // DONE hands in the stroke the server will replay.
    let done = screen.panel().done;
    screen.set_cursor(Some(centre(done)));
    match screen.press() {
        Some(Intent::Done(strokes)) => assert_eq!(strokes.len(), 1),
        other => panic!("DONE answered {other:?}"),
    }
}

#[test]
fn what_the_screen_hands_in_replays_to_the_hide_it_drew() {
    let seed = 0xC0FFEE;
    let mut screen = ScrapeScreen::opened_ago(seed, BLOCK_HIDE, 0.1, 1_000);
    dragged(&mut screen, &[(1, 1), (2, 1), (3, 1), (4, 1)]);
    dragged(&mut screen, &[(4, 2), (3, 2), (2, 3)]);
    let drawn = screen.piece().clone();
    let strokes = screen.strokes().to_vec();
    let judged = primitive_shared::handwork::replay(
        primitive_shared::scraping::lay_out(seed, BLOCK_HIDE),
        primitive_shared::scraping::hand(0.1),
        seed,
        &strokes,
        primitive_shared::scraping::WORK_MS,
    )
    .expect("the screen sent a run the server refuses");
    assert_eq!(judged.piece, drawn, "the server would judge a different hide from the one on the screen");
}

#[test]
fn only_a_real_finger_lift_finishes_the_path_to_its_last_position() {
    use crate::platform::TouchPhase;
    for (phase, expected) in [(TouchPhase::Ended, 3), (TouchPhase::Cancelled, 1)] {
        let mut screen = ScrapeScreen::opened_ago(3, BLOCK_HIDE, 0.0, 1000);
        let panel = screen.panel();
        screen.touch(7, TouchPhase::Started, centre(panel.cell(2, 2)));
        screen.opened -= std::time::Duration::from_millis(200);
        screen.touch(7, phase, centre(panel.cell(4, 2)));
        assert_eq!(screen.strokes()[0].touches.len(), expected);
    }
}

#[test]
fn a_burst_handed_in_immediately_can_be_judged_on_the_clock_that_drew_it() {
    let mut screen = ScrapeScreen::opened_ago(3, BLOCK_HIDE, 0.0, 1000);
    let now = screen.at_ms();
    for _ in 0..100 {
        screen.touch_cell(screen.piece().index(2, 2).unwrap(), now);
        screen.lift();
    }
    assert_eq!(screen.worker.last_at(), Some(now));
    let judged = primitive_shared::handwork::replay(scraping::lay_out(3, BLOCK_HIDE), scraping::hand(0.0), 3, screen.strokes(), now).unwrap();
    assert_eq!(judged.piece, *screen.piece());
}

#[test]
fn a_finger_on_the_glass_is_the_knife() {
    use crate::platform::TouchPhase;
    let mut screen = ScrapeScreen::opened_ago(3, BLOCK_PELT, 0.0, 1_000);
    let panel = screen.panel();
    let start = screen.piece().tally().left;
    assert_eq!(screen.touch(7, TouchPhase::Started, centre(panel.cell(1, 1))), None);
    std::thread::sleep(std::time::Duration::from_millis(60));
    screen.touch(7, TouchPhase::Moved, centre(panel.cell(2, 1)));
    // A second finger is a palm, and draws nothing.
    screen.touch(8, TouchPhase::Started, centre(panel.cell(4, 2)));
    screen.touch(7, TouchPhase::Ended, centre(panel.cell(2, 1)));
    assert_eq!(start - screen.piece().tally().left, 2, "two cells under one finger took {} layers", start - screen.piece().tally().left);
    assert_eq!(screen.strokes().len(), 1);
}

#[test]
fn the_three_skins_open_at_their_own_sizes_and_fit_the_glass() {
    for skin in [BLOCK_HIDE, BLOCK_BEAR_HIDE, BLOCK_PELT] {
        let screen = ScrapeScreen::open(1, skin, 0.0);
        let (half_w, half_h) = screen.extent();
        assert!(half_h <= 1.0, "{skin}: the hide's screen is taller than the window");
        assert!(half_w <= 1.33, "{skin}: the hide's screen is wider than a 4:3 window");
    }
}

#[test]
fn the_line_under_the_hide_says_how_it_is_going_in_words() {
    let mut screen = ScrapeScreen::opened_ago(5, BLOCK_HIDE, 0.0, 1_000);
    let (fresh, _) = screen.status(Language::English);
    assert!(fresh.contains("drag"), "an untouched hide said {fresh:?}");
    dragged(&mut screen, &[(2, 2), (3, 2)]);
    let (going, _) = screen.status(Language::English);
    assert!(!going.chars().any(|c| c.is_ascii_digit()), "the line put a number on the work: {going:?}");
    screen.judged(Ending::Scraped { quality: primitive_shared::quality::Quality::from_fraction(0.9), leather: 2 });
    let (done, _) = screen.status(Language::Russian);
    assert!(done.contains('2'), "the judged line did not say how much leather: {done:?}");
}
