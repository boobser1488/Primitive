use super::*;

/// **The editor selects what the game presses.** Every rectangle the
/// editor is handed for the main menu is the one the menu answers a
/// click in, by the action the element is named after.
#[test]
fn every_element_the_editor_is_shown_is_pressed_where_it_is_outlined() {
    use crate::ui::menu::{Backdrop, Menu, MenuContext, Screen, ServerList};
    let (w, h) = (1920, 1080);
    let built = build(Shot::Main, Language::English, w, h, 1.0, false);
    let settings = crate::settings::ClientSettings::default();
    let worlds = crate::logic::worlds::Worlds::load(std::env::temp_dir().join("primitive-preview-tests-no-such-folder"));
    let context = MenuContext {
        version: "test",
        font: font(),
        settings: &settings,
        worlds: &worlds,
        background: Backdrop::Bare,
        layout: Layout::for_screen(w as f32 / h as f32, 1.0).with_touch(false),
    };
    // Not the title and not the band the column stands on: neither is
    // pressed, and the band is under every button by design (it is drawn
    // here because the backdrop is on and its scene not yet built).
    let buttons: Vec<_> = built.places.iter().filter(|p| p.id != "main.title" && p.id != "main.band").collect();
    assert!(buttons.len() >= 3, "the main menu showed the editor {} buttons", buttons.len());
    let mut pressed = 0;
    for placed in buttons {
        let at = placed.at.expect("nothing is hidden by the shipped sheet");
        // A fresh menu for each, because a click is acted on: the
        // first one pressed would otherwise leave the main menu.
        let mut menu = Menu::new(ServerList::default());
        menu.set_screen_size(w, h);
        menu.screen = Screen::Main;
        let _ = menu.build(&context);
        menu.set_cursor(Some((at.centre_x(), at.centre_y())));
        // A greyed button is placed and drawn but answers nothing (a
        // fresh game has no server to open); it may not answer
        // *something else* either.
        let Some(action) = menu.click() else { continue };
        pressed += 1;
        let local = placed.id.trim_start_matches("main.");
        assert_eq!(crate::ui::style::slug(&format!("{action:?}")), local, "the outline of {} presses something else", placed.id);
    }
    assert!(pressed >= 3, "only {pressed} of the main menu's buttons could be pressed");
}

/// The editor's list is a promise: a screen on it that panics when
/// built is an editor that closes when the owner presses `>`.
#[test]
fn every_screen_the_editor_offers_builds_on_a_desktop_and_on_a_phone() {
    for &shot in Shot::ALL {
        for (w, h, touch) in [(320, 180, false), (400, 180, true)] {
            let built = build(shot, Language::Russian, w, h, 1.0, touch);
            assert!(!built.vertices.is_empty(), "{shot:?} drew nothing at {w}x{h}");
            assert!(built.grow.is_finite() && built.grow > 0.0);
        }
    }
}

/// Two elements under one id move together, and the owner drags one
/// button and watches its neighbour go with it.
#[test]
fn no_two_elements_on_a_screen_share_an_id() {
    for &shot in Shot::ALL {
        let built = build(shot, Language::English, 1280, 720, 1.0, false);
        let mut seen = std::collections::HashSet::new();
        for placed in &built.places {
            assert!(seen.insert(placed.id.clone()), "{shot:?} places {} twice", placed.id);
        }
    }
}

/// A screen's key names its pictures on disk; two screens under one key
/// would draw over each other's files.
#[test]
fn every_screen_has_a_file_name_of_its_own() {
    let mut seen = std::collections::HashSet::new();
    for &shot in Shot::ALL {
        let key = shot.key();
        assert!(key.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_'), "{key}");
        assert!(seen.insert(key), "{shot:?} has the key {key} of another screen");
    }
}

#[test]
fn a_painted_screen_is_the_size_asked_for_and_not_blank() {
    let built = build(Shot::Settings, Language::Russian, 640, 360, 1.0, true);
    let canvas = paint(&built, 640, 360);
    assert_eq!(canvas.pixels.len(), 640 * 360);
    let first = canvas.pixels[0];
    assert!(canvas.pixels.iter().any(|p| p != &first), "the settings screen painted nothing");
}
