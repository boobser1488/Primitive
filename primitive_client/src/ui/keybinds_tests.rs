use super::*;

#[test]
fn every_bindable_key_is_one_a_backend_can_actually_produce() {
    // The failure this guards against: a row on the controls screen
    // offering a key that no platform backend ever emits, so the
    // binding takes and then never fires. The table below is the
    // game's promise; the backend has to be able to keep it.
    for (key, label) in KEYS {
        assert!(
            crate::platform::winit_backend::can_produce(*key),
            "{label} ({key:?}) is offered as a binding but winit never reports it",
        );
    }
}

#[test]
fn the_defaults_are_the_layout_the_game_shipped_with() {
    let binds = Keybinds::default();
    assert_eq!(binds.key(Action::Forward), Some(KeyCode::KeyW));
    assert_eq!(binds.key(Action::Jump), Some(KeyCode::Space));
    assert_eq!(binds.key(Action::Sprint), Some(KeyCode::ShiftLeft));
    assert_eq!(binds.key(Action::Inventory), Some(KeyCode::KeyI));
}

#[test]
fn every_action_has_a_key_and_every_key_has_a_name() {
    let binds = Keybinds::default();
    for action in Action::ALL {
        let key = binds.key(action).expect("every action starts bound");
        assert!(is_bindable(key), "{:?} has an unnameable key", action);
        assert_ne!(binds.label(action), UNKNOWN);
        for language in Language::ALL {
            assert!(!action.label(*language).is_empty());
        }
    }
}

#[test]
fn no_two_actions_start_out_sharing_a_key() {
    let binds = Keybinds::default();
    for (index, a) in Action::ALL.iter().enumerate() {
        for b in Action::ALL.iter().skip(index + 1) {
            assert_ne!(
                binds.key(*a),
                binds.key(*b),
                "{:?} and {:?} share a default key",
                a,
                b
            );
        }
    }
}

#[test]
fn names_survive_a_round_trip() {
    for (code, name) in KEYS {
        assert_eq!(key_from_name(name), Some(*code), "{name} did not come back");
        assert_eq!(key_name(*code), *name);
    }
}

#[test]
fn binding_a_key_takes_it_off_whatever_had_it() {
    // Refusing instead would leave the player hunting for what is
    // holding the key they want.
    let mut binds = Keybinds::default();
    binds.bind(Action::Forward, KeyCode::KeyI);
    assert_eq!(binds.key(Action::Forward), Some(KeyCode::KeyI));
    assert_eq!(
        binds.key(Action::Inventory),
        None,
        "two actions ended up on one key"
    );
    assert_eq!(binds.label(Action::Inventory), NONE, "and the screen must say so");
}

#[test]
fn an_unbindable_key_is_refused_rather_than_stored() {
    let mut binds = Keybinds::default();
    let before = binds.key(Action::Forward);
    binds.bind(Action::Forward, KeyCode::F24);
    assert_eq!(binds.key(Action::Forward), before, "an unnameable key was stored");
}

#[test]
fn rebinding_something_to_its_own_key_is_harmless() {
    let mut binds = Keybinds::default();
    binds.bind(Action::Jump, KeyCode::Space);
    assert_eq!(binds.key(Action::Jump), Some(KeyCode::Space));
}

#[test]
fn a_hand_edited_file_cannot_leave_a_dead_binding() {
    let mut binds = Keybinds::default();
    binds.written_mut().insert("forward".to_string(), "NOT A KEY".to_string());
    binds.written_mut().insert("fly".to_string(), "F".to_string());
    binds.sanitize();
    assert_eq!(
        binds.key(Action::Forward),
        Some(KeyCode::KeyW),
        "a nonsense key should fall back to the default"
    );
    assert!(!binds.written_mut().contains_key("fly"), "an unknown action survived");
}

#[test]
fn every_action_is_bound_to_something_of_its_own() {
    // Two actions sharing a default key is a binding one of them
    // silently never gets, and the controls screen shows both of
    // them holding it.
    let mut seen = std::collections::HashSet::new();
    for action in Action::ALL {
        assert!(
            seen.insert(action.default_key()),
            "{} shares its default key",
            action.label(Language::English)
        );
        assert!(
            !action.key().is_empty(),
            "{} has no settings name",
            action.label(Language::English)
        );
    }
}

#[test]
fn another_binding_costs_a_scroll_and_never_a_shorter_row() {
    // **This test used to say the opposite.** It checked that every
    // binding still fitted one fixed panel, because the screen drew
    // all of them at once and divided the panel between them -- so
    // the assertion that "passed" was the rows being squeezed, and
    // the day it failed the answer would have been to squeeze them
    // further. The list scrolls now (`menu::ListRows`), so what has
    // to hold is the reverse: the row height owes nothing to how
    // many bindings there are, and a nineteenth binding is one more
    // row below the fold rather than a thinner row for everybody.
    const PANEL_HEIGHT: f32 = 0.76 - -0.62;
    let row = crate::ui::menu::controls_row_height();
    assert!(row >= 0.055, "the rows are too short to read");
    // A window worth scrolling: several full-size rows at once, not
    // a slot showing one.
    let visible = ((PANEL_HEIGHT - 0.06) / (row + 0.014)) as usize;
    assert!(
        visible >= 8,
        "only {visible} of the {} bindings are on screen at a time",
        Action::ALL.len()
    );
}

#[test]
fn resetting_restores_every_default() {
    let mut binds = Keybinds::default();
    binds.bind(Action::Forward, KeyCode::KeyT);
    binds.bind(Action::Jump, KeyCode::KeyG);
    binds.reset();
    for action in Action::ALL {
        assert_eq!(binds.key(action), Some(action.default_key()));
    }
}

#[test]
fn settings_survive_being_written_and_read_back() {
    let mut binds = Keybinds::default();
    binds.bind(Action::Drop, KeyCode::KeyG);
    let text = toml::to_string(&binds).expect("serialise");
    let back: Keybinds = toml::from_str(&text).expect("parse");
    assert_eq!(back.key(Action::Drop), Some(KeyCode::KeyG));
    assert_eq!(back.key(Action::Forward), Some(KeyCode::KeyW));
}

/// A settings file as every one written before the pick-up key: every
/// action named, eating on E, no pick-up.
fn a_file_from_before_the_pick_up_key(extra: &str) -> Keybinds {
    let mut text = String::new();
    for action in Action::ALL {
        if action == Action::PickUp {
            continue;
        }
        let key = if action == Action::Eat { KeyCode::KeyE } else { action.default_key() };
        text.push_str(&format!("{} = \"{}\"\n", action.key(), key_name(key)));
    }
    text.push_str(extra);
    let mut binds: Keybinds = toml::from_str(&format!("[bound]\n{text}")).expect("parse");
    binds.sanitize();
    binds
}

#[test]
fn a_file_with_eating_on_e_comes_back_with_e_picking_up_and_eating_on_f() {
    let binds = a_file_from_before_the_pick_up_key("");
    assert_eq!(binds.key(Action::PickUp), Some(KeyCode::KeyE), "E does not pick up");
    assert_eq!(binds.key(Action::Eat), Some(KeyCode::KeyF), "eating did not move to F");
}

#[test]
fn a_player_who_had_something_of_their_own_on_f_keeps_it_and_eating_waits_for_a_key() {
    // Somebody who bound the map to F: the move must not take it.
    let mut text = String::new();
    for action in Action::ALL {
        if action == Action::PickUp {
            continue;
        }
        let key = match action {
            Action::Eat => KeyCode::KeyE,
            Action::Map => KeyCode::KeyF,
            other => other.default_key(),
        };
        text.push_str(&format!("{} = \"{}\"\n", action.key(), key_name(key)));
    }
    let mut binds: Keybinds = toml::from_str(&format!("[bound]\n{text}")).expect("parse");
    binds.sanitize();
    assert_eq!(binds.key(Action::Map), Some(KeyCode::KeyF), "the player's own F was taken");
    assert_eq!(binds.key(Action::PickUp), Some(KeyCode::KeyE));
    assert_eq!(binds.key(Action::Eat), None, "eating was left on a key somebody else has");
}

#[test]
fn eating_rebound_by_the_player_is_left_where_they_put_it() {
    let mut binds = Keybinds::default();
    binds.bind(Action::Eat, KeyCode::KeyH);
    binds.sanitize();
    assert_eq!(binds.key(Action::Eat), Some(KeyCode::KeyH));
    assert_eq!(binds.key(Action::PickUp), Some(KeyCode::KeyE));
}
