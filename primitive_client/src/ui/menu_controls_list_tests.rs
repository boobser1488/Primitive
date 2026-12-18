use super::*;
use crate::ui::keybinds::Action as Bind;

/// Every shape this screen is drawn on that has ever been argued
/// about, and both ends of the interface size a player is likely to
/// pick.
///
/// The square and the tall window are in here because a desktop
/// window can be dragged to any shape at all, and this list used to
/// answer a short panel by making its rows shorter -- so the shapes
/// with the least vertical room are exactly the ones it got wrong.
fn every_shape() -> Vec<(f32, f32, widgets::Layout)> {
    let mut out = Vec::new();
    for aspect in [16.0f32 / 9.0, 4.0 / 3.0, 2712.0 / 1220.0, 1.0, 0.75] {
        for scale in [1.0f32, 1.5] {
            out.push((aspect, scale, widgets::Layout::for_screen(aspect, scale)));
        }
    }
    out
}

fn controls_on(layout: widgets::Layout, scroll: usize) -> Menu {
    let settings = ClientSettings::default();
    let worlds = Worlds::load(
        std::env::temp_dir().join("primitive-controls-tests-no-such-folder"),
    );
    let mut menu = Menu::new(ServerList::default());
    menu.screen = Screen::Controls;
    menu.controls_scroll = scroll;
    let ctx = MenuContext {
        version: "test",
        font: crate::engine::texture::FontAtlas::for_test(),
        settings: &settings,
        worlds: &worlds,
        background: Backdrop::Bare,
        layout,
    };
    let _ = menu.build(&ctx);
    menu
}

/// Which binding the hit-test table answers for a point -- the
/// table a real click goes through, read the way `hovered` reads it.
fn pressed_at(menu: &Menu, at: (f32, f32)) -> Option<Action> {
    menu.hot
        .iter()
        .find(|(rect, _)| rect.contains(at.0, at.1))
        .map(|(_, action)| action.clone())
}

#[test]
fn every_binding_row_is_pressed_where_it_is_drawn_at_every_scroll_position() {
    // **The failure this catches is silent.** A list that scrolls
    // its drawing and not its hit-test table looks perfectly
    // ordinary and rebinds the wrong action -- and the player finds
    // out later, in the middle of something, with their jump key
    // gone. So: at every shape, at every scroll position the list
    // can reach, the button for a binding answers for that binding
    // at its own middle and at all four of its corners.
    for (aspect, scale, layout) in every_shape() {
        let mut scroll = 0;
        loop {
            let menu = controls_on(layout, scroll);
            let visible = menu.controls_visible;
            let on_screen: Vec<Bind> =
                Bind::ALL.iter().copied().skip(scroll).take(visible).collect();
            assert!(!on_screen.is_empty(), "{aspect}:1 at {scale} shows no bindings");

            // Exactly the window, and nothing else. A hot rect left
            // behind for a row that has been scrolled away is a
            // click that lands on a binding nobody can see.
            let offered: Vec<Bind> = menu
                .hot
                .iter()
                .filter_map(|(_, action)| match action {
                    Action::RebindKey(bind) => Some(*bind),
                    _ => None,
                })
                .collect();
            assert_eq!(
                offered, on_screen,
                "{aspect}:1 at {scale}, scrolled to {scroll}: the rows offered to be \
                 pressed are not the rows on screen",
            );

            for bind in &on_screen {
                let wanted = Action::RebindKey(*bind);
                let (rect, _) = menu
                    .hot
                    .iter()
                    .find(|(_, action)| *action == wanted)
                    .unwrap_or_else(|| panic!("{bind:?} has no button"));
                // A hair inside each corner: a rectangle's own edge
                // is a boundary case, not the thing being checked.
                let in_by = (rect.width().min(rect.height()) * 0.1).min(0.002);
                for at in [
                    (rect.centre_x(), rect.centre_y()),
                    (rect.x0 + in_by, rect.y0 + in_by),
                    (rect.x1 - in_by, rect.y0 + in_by),
                    (rect.x0 + in_by, rect.y1 - in_by),
                    (rect.x1 - in_by, rect.y1 - in_by),
                ] {
                    assert_eq!(
                        pressed_at(&menu, at),
                        Some(wanted.clone()),
                        "{aspect}:1 at {scale}, scrolled to {scroll}: {bind:?} is drawn \
                         at {rect:?} and {at:?} presses something else",
                    );
                }
            }

            let mut moved = controls_on(layout, scroll);
            moved.scroll_controls(1);
            if moved.controls_scroll == scroll {
                break;
            }
            scroll = moved.controls_scroll;
        }
        // ...and the walk above really did reach the end of the
        // list, rather than stopping at the first screenful.
        assert_eq!(
            scroll,
            Bind::ALL.len() - controls_on(layout, 0).controls_visible,
            "{aspect}:1 at {scale}: the list stopped short of its last row",
        );
    }
}

#[test]
fn no_binding_row_is_drawn_outside_the_panel_at_any_interface_size() {
    // The squeeze this replaced had the opposite failure mode: the
    // rows always fitted, by being however thin they had to be. Now
    // that they are a fixed height the thing that has to hold is
    // that the window onto them is honest -- nothing drawn under
    // the footer buttons, nothing off the side of the glass, and no
    // two rows on top of each other.
    for (aspect, scale, layout) in every_shape() {
        let menu = controls_on(layout, 0);
        let footer = menu
            .hot
            .iter()
            .find(|(_, action)| matches!(action, Action::Back))
            .map(|(rect, _)| *rect)
            .expect("a DONE button");
        let reset = menu
            .hot
            .iter()
            .find(|(_, action)| matches!(action, Action::ResetKeys))
            .map(|(rect, _)| *rect)
            .expect("a RESET TO DEFAULTS button");
        assert!(
            (footer.y1 - reset.y1).abs() < 1e-5,
            "{aspect}:1 at {scale}: the two footer buttons are at different heights",
        );

        let mut rows: Vec<Rect> = menu
            .hot
            .iter()
            .filter(|(_, action)| matches!(action, Action::RebindKey(_)))
            .map(|(rect, _)| *rect)
            .collect();
        assert_eq!(
            rows.len(),
            menu.controls_visible,
            "{aspect}:1 at {scale}: more rows are offered than fit",
        );
        for rect in &rows {
            assert!(
                rect.y0 > footer.y1,
                "{aspect}:1 at {scale}: a binding at {rect:?} reaches the footer at \
                 {}",
                footer.y1,
            );
            assert!(rect.y1 < 1.0, "{aspect}:1 at {scale}: {rect:?} is off the top");
            assert!(
                rect.x0 > -layout.edge() && rect.x1 < layout.edge(),
                "{aspect}:1 at {scale}: {rect:?} runs off the side",
            );
            // Tall enough to read, and -- where there is a finger
            // rather than a pointer -- tall enough to hit.
            assert!(
                rect.height() >= layout.finger() - 1e-5,
                "{aspect}:1 at {scale}: a row {} tall is under the finger",
                rect.height(),
            );
        }
        rows.sort_by(|a, b| b.y0.partial_cmp(&a.y0).expect("no NaN rows"));
        for pair in rows.windows(2) {
            assert!(
                pair[0].y0 >= pair[1].y1,
                "{aspect}:1 at {scale}: {:?} and {:?} overlap",
                pair[0],
                pair[1],
            );
        }
    }
}

#[test]
fn the_bindings_list_scrolls_with_the_wheel_and_stops_at_both_ends() {
    let mut menu = controls_on(widgets::Layout::desktop(), 0);
    assert!(
        menu.controls_visible < Bind::ALL.len(),
        "every binding fits; this screen has nothing to scroll",
    );
    // Through `Menu::scroll`, which is where the wheel arrives --
    // and where a thumb drag arrives too, the backend having turned
    // it into a wheel. The screen used to be missing from that
    // match, so the list could not be moved at all.
    menu.scroll(2);
    assert_eq!(menu.controls_scroll, 2, "the wheel did not move the list");
    menu.scroll(-10);
    assert_eq!(menu.controls_scroll, 0, "it scrolled off the top");
    menu.scroll(1000);
    assert_eq!(
        menu.controls_scroll,
        Bind::ALL.len() - menu.controls_visible,
        "it scrolled past the last binding",
    );
}

#[test]
fn an_arrow_key_moves_the_list_and_never_steals_a_binding() {
    // Up and down scroll here, as they do on the settings screen.
    // What must not happen is this arm taking a key the screen was
    // listening for: `lib.rs` asks `awaiting_key` first, so while a
    // rebind is in flight `key` is never called at all -- and the
    // day that changes, this is the test that says what broke.
    let mut menu = controls_on(widgets::Layout::desktop(), 0);
    assert_eq!(menu.key(Key::Down), None);
    assert_eq!(menu.controls_scroll, 1, "Down did not move the list");
    assert_eq!(menu.key(Key::Up), None);
    assert_eq!(menu.controls_scroll, 0, "Up did not move it back");

    menu.apply(Action::RebindKey(Bind::Jump));
    assert_eq!(
        menu.awaiting_key(),
        Some(Bind::Jump),
        "the screen stopped listening for the new key",
    );
}

#[test]
fn opening_the_bindings_starts_at_the_top_of_the_list() {
    let mut menu = controls_on(widgets::Layout::desktop(), 0);
    menu.scroll_controls(1000);
    assert_ne!(menu.controls_scroll, 0);
    menu.apply(Action::Back);
    menu.apply(Action::OpenControls);
    assert_eq!(menu.controls_scroll, 0);
}

#[test]
fn every_binding_can_be_reached_by_scrolling() {
    // The whole point of the window: a binding below the fold is
    // still a binding a player can get to. Under the old squeeze
    // the eighteenth row was on screen and too thin to aim at;
    // under a window that never scrolled it would be unreachable.
    let layout = widgets::Layout::desktop();
    let mut reachable: Vec<Bind> = Vec::new();
    let mut scroll = 0;
    loop {
        let menu = controls_on(layout, scroll);
        for (_, action) in &menu.hot {
            if let Action::RebindKey(bind) = action {
                if !reachable.contains(bind) {
                    reachable.push(*bind);
                }
            }
        }
        let mut moved = controls_on(layout, scroll);
        moved.scroll_controls(1);
        if moved.controls_scroll == scroll {
            break;
        }
        scroll = moved.controls_scroll;
    }
    for bind in Bind::ALL {
        assert!(
            reachable.contains(&bind),
            "{bind:?} cannot be rebound at any scroll position",
        );
    }
}
