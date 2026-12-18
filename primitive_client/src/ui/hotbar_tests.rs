use crate::platform::{TouchPhase, TouchId};

fn moment(ms: u64) -> std::time::Instant {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    *START.get_or_init(std::time::Instant::now) + std::time::Duration::from_millis(ms)
}

/// The middle of a slot, in the space the bar is authored in.
fn on_slot(index: usize) -> (f32, f32) {
    (slot_centre(index, MAX_SLOTS), BOTTOM + SLOT / 2.0)
}

const FINGER: TouchId = 1;

/// A tap on a slot chooses it.
#[test]
fn a_tap_on_the_bar_chooses_that_slot() {
    let mut bar = Gestures::default();
    let at = on_slot(3);
    assert_eq!(
        bar.handle(TouchPhase::Started, FINGER, Some(3), at, moment(0)),
        Touched::Nothing,
    );
    assert_eq!(
        bar.handle(TouchPhase::Ended, FINGER, Some(3), at, moment(80)),
        Touched::Pick(3),
    );
}

/// A slide along the bar steps the choice once, and only once.
///
/// "One swipe, one step" is the rule this is built to: a bar that
/// keeps stepping while the finger travels is a bar nobody can land
/// on. The second and third moves of the same finger say nothing.
#[test]
fn a_slide_along_the_bar_steps_once_per_slide() {
    for (direction, expected) in [(1.0f32, 1), (-1.0, -1)] {
        let mut bar = Gestures::default();
        let at = on_slot(4);
        bar.handle(TouchPhase::Started, FINGER, Some(4), at, moment(0));
        let far = (at.0 + direction * SLIDE * 1.5, at.1);
        assert_eq!(
            bar.handle(TouchPhase::Moved, FINGER, Some(4), far, moment(40)),
            Touched::Step(expected),
        );
        let further = (at.0 + direction * SLIDE * 4.0, at.1);
        assert_eq!(
            bar.handle(TouchPhase::Moved, FINGER, Some(4), further, moment(80)),
            Touched::Nothing,
            "the same slide stepped twice",
        );
        // ...and the lift is not also a choice.
        assert_eq!(
            bar.handle(TouchPhase::Ended, FINGER, Some(4), further, moment(120)),
            Touched::Nothing,
            "a slide also chose a slot when it ended",
        );
    }
}

/// A flick up off the bar throws one out of that slot.
#[test]
fn a_flick_up_off_the_bar_throws_from_that_slot() {
    let mut bar = Gestures::default();
    let at = on_slot(2);
    bar.handle(TouchPhase::Started, FINGER, Some(2), at, moment(0));
    // The interface's y runs up the screen.
    let up = (at.0, at.1 + SLIDE * 1.5);
    assert_eq!(
        bar.handle(TouchPhase::Moved, FINGER, Some(2), up, moment(40)),
        Touched::Throw(2),
    );
    assert_eq!(
        bar.handle(TouchPhase::Ended, FINGER, Some(2), up, moment(90)),
        Touched::Nothing,
        "a throw also chose the slot it came from",
    );
}

/// A finger that rests on a slot eats what is in it.
///
/// And having eaten, the lift does not also choose the slot: a
/// player watching their selection jump as they eat is watching a
/// second gesture they did not make.
#[test]
fn a_finger_resting_on_a_slot_eats_and_does_not_also_choose_it() {
    let mut bar = Gestures::default();
    let at = on_slot(1);
    bar.handle(TouchPhase::Started, FINGER, Some(1), at, moment(0));
    assert_eq!(bar.resting(moment(200)), Touched::Nothing, "ate before the hold was up");
    assert_eq!(bar.resting(moment(500)), Touched::Eat(1));
    assert_eq!(bar.resting(moment(700)), Touched::Nothing, "ate twice on one hold");
    assert_eq!(
        bar.handle(TouchPhase::Ended, FINGER, Some(1), at, moment(900)),
        Touched::Nothing,
    );
}

/// A slide beats a rest, however long the finger has been down.
///
/// The failure this stops: a thumb that travels slowly along the bar
/// crosses the eating threshold on the way and eats instead of
/// stepping. Direction is what tells the gestures apart, and it is
/// tested before the clock is.
#[test]
fn a_slow_slide_steps_rather_than_eating() {
    let mut bar = Gestures::default();
    let at = on_slot(5);
    bar.handle(TouchPhase::Started, FINGER, Some(5), at, moment(0));
    let far = (at.0 + SLIDE * 1.5, at.1);
    assert_eq!(
        bar.handle(TouchPhase::Moved, FINGER, Some(5), far, moment(100)),
        Touched::Step(1),
    );
    assert_eq!(
        bar.resting(moment(9_000)),
        Touched::Nothing,
        "a finger that had already stepped went on to eat",
    );
}

/// A touch that starts off the bar is not the bar's business.
#[test]
fn a_finger_that_lands_beside_the_bar_is_ignored() {
    let mut bar = Gestures::default();
    let beside = (0.0, BOTTOM + SLOT * 4.0);
    bar.handle(TouchPhase::Started, FINGER, None, beside, moment(0));
    assert_eq!(bar.resting(moment(900)), Touched::Nothing);
    assert_eq!(
        bar.handle(TouchPhase::Ended, FINGER, None, beside, moment(950)),
        Touched::Nothing,
    );
}

/// The system taking the finger away decides nothing.
#[test]
fn a_cancelled_touch_on_the_bar_chooses_nothing() {
    let mut bar = Gestures::default();
    let at = on_slot(7);
    bar.handle(TouchPhase::Started, FINGER, Some(7), at, moment(0));
    assert_eq!(
        bar.handle(TouchPhase::Cancelled, FINGER, Some(7), at, moment(50)),
        Touched::Nothing,
    );
    assert_eq!(bar.resting(moment(900)), Touched::Nothing);
}

/// Every slot is selected by tapping the middle of where it is
/// drawn.
///
/// The one property that matters: `slot_at` has to be the exact
/// inverse of `slot_centre`. They are two expressions of one
/// layout, and when they disagree the bar selects the slot beside
/// the one under the finger -- which reads as the game ignoring
/// half the taps rather than as an arithmetic slip.
#[test]
fn a_slot_is_selected_where_it_is_drawn() {
    for count in 1..=MAX_SLOTS {
        for index in 0..count {
            let x = slot_centre(index, count);
            let y = BOTTOM + SLOT / 2.0;
            assert_eq!(
                slot_at(x, y, count),
                Some(index),
                "slot {index} of {count} was not found at its own middle"
            );
        }
    }
}

/// A tap that is not on the bar selects nothing.
///
/// Not a formality: the bar sits over the world, and a tap above it
/// is a tap meant for the world. A `slot_at` that answered for the
/// whole screen would swallow every dig.
#[test]
fn a_tap_away_from_the_bar_selects_nothing() {
    assert_eq!(slot_at(0.0, 0.5, MAX_SLOTS), None, "the middle of the screen");
    assert_eq!(slot_at(0.0, -0.999, MAX_SLOTS), None, "below the bar");
    assert_eq!(
        slot_at(LEFT - 0.1, BOTTOM + SLOT / 2.0, MAX_SLOTS),
        None,
        "left of the bar"
    );
    // ...and the gap between two slots belongs to neither.
    let gap = (slot_centre(0, MAX_SLOTS) + slot_centre(1, MAX_SLOTS)) / 2.0;
    assert_eq!(slot_at(gap, BOTTOM + SLOT / 2.0, MAX_SLOTS), None);
}

use super::*;

#[test]
fn the_bar_is_centred_horizontally() {
    let count = MAX_SLOTS;
    let first = slot_centre(0, count);
    let last = slot_centre(count - 1, count);
    assert!(
        (first + last).abs() < 1e-5,
        "slots should be symmetric about x=0, got {first} and {last}"
    );
}

#[test]
fn slots_do_not_overlap() {
    let count = MAX_SLOTS;
    for i in 1..count {
        let gap = slot_centre(i, count) - slot_centre(i - 1, count) - SLOT;
        assert!(gap > 0.0, "slots {} and {i} overlap", i - 1);
    }
}

#[test]
fn the_bar_fits_on_screen() {
    // NDC runs -1..1; with the aspect divide, x shrinks on a wide
    // window, so checking the square case is the worst case.
    let count = MAX_SLOTS;
    let half = slot_centre(count - 1, count) + SLOT / 2.0;
    assert!(half < 1.0, "hotbar is wider than the viewport: {half}");
}

#[test]
fn icon_quads_are_not_upside_down() {
    // The top edge of the quad (larger y in NDC) must carry v = 0,
    // the top of the image.
    let mut quad = Vec::new();
    push_quad(&mut quad, -0.1, -0.1, 0.1, 0.1, 3, ICON_TINT);
    for vertex in &quad {
        let expected_v = if vertex.position[1] > 0.0 { 0.0 } else { 1.0 };
        assert_eq!(
            vertex.uv[1], expected_v,
            "vertex at y={} should have v={expected_v}",
            vertex.position[1]
        );
    }
}

#[test]
fn a_full_bar_fits_in_the_vertex_budget() {
    // 1 backdrop + per slot: the recess, 4 frame quads, 1 icon, and
    // every mark at once -- quality 2, edge 4, wear 2.
    let quads = 1 + MAX_SLOTS * (6 + 8);
    assert!(
        quads * 6 <= MAX_HOTBAR_VERTICES,
        "{MAX_SLOTS} full slots need {} vertices but the budget is {MAX_HOTBAR_VERTICES}",
        quads * 6
    );
}

#[test]
fn the_hotbar_matches_the_inventory_it_draws() {
    // The bar draws the inventory's *hotbar* slots -- the first ten
    // of them. If the two disagreed, the number keys would point
    // somewhere the player cannot see.
    assert_eq!(MAX_SLOTS, crate::logic::inventory::HOTBAR_SLOTS);
}

#[test]
fn a_full_bar_still_fits_on_a_square_window() {
    let count = MAX_SLOTS;
    let half = slot_centre(count - 1, count) + SLOT / 2.0;
    assert!(half < 1.0, "a full hotbar is wider than the viewport: {half}");
}
