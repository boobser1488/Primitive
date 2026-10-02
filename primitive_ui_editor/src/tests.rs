//! The editor, played by a hand that is a test.
//!
//! The sheet in force is a process global in the game (`style::publish`),
//! so these hold one lock: two of them editing at once would each be
//! looking at the other's buttons.

use primitive::editor_api::preview::Shot;
use primitive::editor_api::style::DEFAULT_SHEET;

use crate::app::App;
use crate::draw::Frame;
use crate::sheet::Sheet;

static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn an_editor(shot: Shot) -> App {
    let mut app = App::new(Sheet::from_text(DEFAULT_SHEET).unwrap());
    app.shot = Shot::ALL.iter().position(|s| *s == shot).unwrap();
    app.refresh();
    // Laid out once, as the window does, so window pixels mean something.
    let mut frame = Frame::new(1600, 900);
    app.draw(&mut frame);
    app
}

/// The middle of an element, in window pixels.
fn middle_of(app: &App, id: &str) -> (f32, f32) {
    let at = app.placed(id).and_then(|p| p.at).unwrap_or_else(|| panic!("{id} is not on the screen"));
    app.canvas_to_window(app.to_canvas_px((at.centre_x(), at.centre_y())))
}

#[test]
fn clicking_a_button_selects_the_rectangle_the_game_presses_it_by() {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let mut app = an_editor(Shot::Main);
    assert!(!app.built.places.is_empty(), "the main menu placed no elements");
    for placed in app.built.places.clone() {
        let Some(at) = placed.at else { continue };
        let window = middle_of(&app, &placed.id);
        app.press_on_screen(window);
        app.release();
        assert_eq!(app.selected.as_deref(), Some(placed.id.as_str()), "a click in the middle of {} selected something else", placed.id);
        // ...and the rectangle it selected is the one `style::place`
        // answered the screen, which is the one the screen hit-tests.
        assert_eq!(app.placed(&placed.id).and_then(|p| p.at), Some(at));
    }
}

/// Drags `id` by `(dx, dy)` of the screen's own pixels, and answers how far
/// the game then draws it, in the same pixels.
fn drag_and_measure(app: &mut App, id: &str, (dx, dy): (f32, f32)) -> (f32, f32) {
    let before = app.placed(id).and_then(|p| p.at).unwrap();
    let start = middle_of(app, id);
    let s = app.view.2;
    app.press_on_screen(start);
    assert_eq!(app.selected.as_deref(), Some(id));
    app.drag_to((start.0 + dx * s, start.1 + dy * s));
    app.release();
    app.refresh();
    let after = app.placed(id).and_then(|p| p.at).unwrap();
    let a = app.to_canvas_px((before.x0, before.y1));
    let b = app.to_canvas_px((after.x0, after.y1));
    (b.0 - a.0, b.1 - a.1)
}

#[test]
fn a_drag_of_n_pixels_moves_the_element_n_pixels_in_the_games_own_drawing() {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let mut app = an_editor(Shot::Main);
    let id = app.built.places.iter().find(|p| p.at.is_some() && p.id != "main.title").unwrap().id.clone();
    let (mx, my) = drag_and_measure(&mut app, &id, (37.0, -12.0));
    assert!((mx - 37.0).abs() < 0.5 && (my + 12.0).abs() < 0.5, "{id} moved ({mx}, {my}) for a drag of (37, -12)");
}

#[test]
fn a_drag_on_a_screen_the_game_grows_still_moves_it_as_far_as_the_hand() {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let mut app = an_editor(Shot::Inventory);
    assert!(app.built.grow > 1.0, "the pack is not grown at 1920x1080, so this proves nothing");
    let (mx, my) = drag_and_measure(&mut app, "inventory.title", (25.0, 10.0));
    assert!((mx - 25.0).abs() < 0.5 && (my - 10.0).abs() < 0.5, "the title moved ({mx}, {my}) for a drag of (25, 10)");
}

#[test]
fn an_arrow_key_moves_the_selection_one_pixel_and_undo_puts_the_file_back() {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let mut app = an_editor(Shot::Main);
    let original = app.sheet.text();
    let id = "main.title".to_string();
    let before = app.placed(&id).and_then(|p| p.at).unwrap();
    app.selected = Some(id.clone());
    app.nudge(1.0, 0.0);
    app.refresh();
    let after = app.placed(&id).and_then(|p| p.at).unwrap();
    let moved = app.to_canvas_px((after.x0, 0.0)).0 - app.to_canvas_px((before.x0, 0.0)).0;
    assert!((moved - 1.0).abs() < 0.05, "an arrow moved the title {moved} pixels");
    app.act(crate::app::Act::Undo, (0.0, 0.0));
    assert_eq!(app.sheet.text(), original);
}

#[test]
fn a_finger_sized_floor_is_drawn_on_the_phone_and_not_on_the_desktop() {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let mut app = an_editor(Shot::Main);
    let id = app.built.places.iter().find(|p| p.at.is_some() && p.id != "main.title").unwrap().id.clone();
    // Squeezed to almost nothing, then drawn on a phone and on a desktop.
    let base = app.placed(&id).unwrap().base;
    app.sheet.edit(|s| s.set_pair(&id, "size", Some([0.0, -(base.height() as f64) + 0.02])));
    let red = |app: &mut App| {
        app.stale = true;
        let mut frame = Frame::new(1600, 900);
        app.draw(&mut frame);
        frame.px.chunks_exact(4).filter(|p| p[0] == 235 && p[1] == 50 && p[2] == 40).count()
    };
    app.touch = true;
    assert!(red(&mut app) > 0, "a squeezed button on a phone is not outlined");
    app.touch = false;
    assert_eq!(red(&mut app), 0, "the desktop has no finger floor");
}
