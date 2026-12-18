use super::*;

use crate::ui::keybinds::{Action, Keybinds};

#[test]
fn jump_only_fires_on_the_press_edge() {
    let binds = Keybinds::default();
    let mut input = InputState::default();
    input.set_key(binds.key(Action::Jump).unwrap(), true);
    assert!(input.action_pressed(&binds, Action::Jump));
    input.end_frame();
    // Holding the key down must not re-trigger without a release.
    input.set_key(binds.key(Action::Jump).unwrap(), true);
    assert!(!input.action_pressed(&binds, Action::Jump));
}

#[test]
fn rebinding_moves_the_action_and_frees_the_old_key() {
    // The failure this guards against: a hard-coded key that keeps
    // working after the player has bound the action elsewhere.
    let mut binds = Keybinds::default();
    binds.bind(Action::Jump, KeyCode::KeyG);

    let mut input = InputState::default();
    input.set_key(KeyCode::Space, true);
    assert!(!input.action_pressed(&binds, Action::Jump), "the old key still jumps");
    assert!(!input.action_down(&binds, Action::Jump));

    input.set_key(KeyCode::KeyG, true);
    assert!(input.action_pressed(&binds, Action::Jump));
    assert!(input.action_down(&binds, Action::Jump));
}

#[test]
fn zero_selects_the_tenth_slot() {
    // The tenth slot was reachable only with the wheel until 0 was
    // bound, which is not where a player looks for it.
    let mut input = InputState::default();
    input.set_key(KeyCode::Digit0, true);
    assert_eq!(input.hotbar_slot, 9);
}

#[test]
fn number_keys_pick_a_slot() {
    let mut input = InputState::default();
    assert_eq!(input.hotbar_slot, 0);
    input.set_key(KeyCode::Digit3, true);
    assert_eq!(input.hotbar_slot, 2);
}

#[test]
fn cycling_wraps_in_both_directions() {
    let mut input = InputState::default();
    input.cycle_hotbar(false);
    assert_eq!(input.hotbar_slot, HOTBAR_SLOTS - 1);
    input.cycle_hotbar(true);
    assert_eq!(input.hotbar_slot, 0);
}

#[test]
fn cycling_visits_empty_slots_too() {
    // The wheel and the number keys have to agree on where slot 5
    // is, and the number keys cannot skip.
    let mut input = InputState::default();
    for expected in 1..HOTBAR_SLOTS {
        input.cycle_hotbar(true);
        assert_eq!(input.hotbar_slot, expected);
    }
}

#[test]
fn the_wheel_never_leaves_the_bar() {
    // The bug: the wheel wrapped over all forty inventory slots, so
    // scrolling past the tenth selected storage. The highlight left
    // the bar entirely, and the server -- which clamps the selection
    // to the bar -- spent a different block from the one the client
    // had checked it was carrying.
    let mut input = InputState::default();
    for _ in 0..(crate::logic::inventory::SLOTS * 3) {
        input.cycle_hotbar(true);
        assert!(
            input.hotbar_slot < HOTBAR_SLOTS,
            "the wheel selected slot {}, which the bar does not draw",
            input.hotbar_slot
        );
    }
    for _ in 0..(crate::logic::inventory::SLOTS * 3) {
        input.cycle_hotbar(false);
        assert!(input.hotbar_slot < HOTBAR_SLOTS);
    }
}

#[test]
fn the_bound_sprint_key_sprints() {
    let binds = Keybinds::default();
    let mut input = InputState::default();
    assert!(!input.action_down(&binds, Action::Sprint));
    input.set_key(binds.key(Action::Sprint).unwrap(), true);
    assert!(input.action_down(&binds, Action::Sprint));
    input.set_key(binds.key(Action::Sprint).unwrap(), false);
    assert!(!input.action_down(&binds, Action::Sprint));
}

#[test]
fn losing_focus_stops_the_sprint_and_the_swing() {
    // Key-up never arrives while the window is unfocused, so a
    // player who alt-tabs mid-stride would come back still running.
    let binds = Keybinds::default();
    let mut input = InputState::default();
    input.set_key(binds.key(Action::Sprint).unwrap(), true);
    input.breaking = true;
    input.release_all();
    assert!(!input.action_down(&binds, Action::Sprint));
    assert!(!input.breaking);
}
