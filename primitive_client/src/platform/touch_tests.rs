/// The report says what a control is in dp, and names one that is
/// too small.
///
/// The whole value of the line is the two numbers it carries off a
/// device: how many pixels there are to a dp, and which of the
/// things a thumb aims at are under the floor every platform
/// agrees on. A report that quietly passed a 20 dp button would be
/// worse than none, because it would look like an answer.
#[test]
fn the_dp_report_names_a_control_that_is_under_the_floor() {
    let size = Size::new(2712, 1220);
    let mut arrangement = crate::settings::TouchLayout::default();
    // A button a fiftieth of the shorter side: 24 px, 8 dp at the
    // density of the phone this game is tested on.
    arrangement.buttons[0].width = 0.02;
    arrangement.buttons[0].height = 0.02;
    let layout = Layout::for_size(size, arrangement, 1.0, false);
    let lines = dp_report(&layout, 3.0);
    assert!(
        lines[0].contains("3.00 px/dp") && lines[0].contains("904x407 dp"),
        "the first line has to carry the density and the screen: {:?}",
        lines[0],
    );
    assert!(
        lines.iter().any(|line| line.contains("UNDER THE FLOOR")),
        "a button of 8 dp went unnamed: {lines:#?}",
    );
    // ...and the shipped controls do not trip it, or the line is
    // noise nobody reads. The menu row did, for as long as it was a
    // share of the screen; on a glass that has said what a dp is it is
    // floored at one (`Layout::finger`), and nothing is named.
    let named: Vec<String> = crate::ui::widgets::as_a_display(3.0, 1220, || {
        let shipped = Layout::for_size(size, crate::settings::TouchLayout::default(), 1.0, false);
        dp_report(&shipped, 3.0)
    })
    .into_iter()
    .filter(|line| line.contains("UNDER THE FLOOR"))
    .collect();
    assert!(named.is_empty(), "the shipped controls and the menu row on a phone that knows its dp: {named:#?}");
}

/// The phone this was cut for, held sideways.
fn phone() -> Size {
    Size { width: 2712, height: 1220 }
}

/// Walks a finger through a gesture and answers what came out.
fn gesture(points: &[(f32, f32)]) -> Vec<Gesture> {
    let mut pointer = Pointer::default();
    let mut out = Vec::new();
    for (index, &(x, y)) in points.iter().enumerate() {
        let phase = match index {
            0 => TouchPhase::Started,
            n if n == points.len() - 1 => TouchPhase::Ended,
            _ => TouchPhase::Moved,
        };
        out.push(pointer.handle(phone(), 1, phase, x, y, moment(index as u64 * 20)));
    }
    out
}

/// No thumb button is drawn over the hotbar, at any interface size.
///
/// **The first version of this test measured the wrong bar and
/// passed while the bug was on screen.** It compared the buttons
/// against `hotbar::RIGHT` as authored -- and the bar a player sees
/// is that one multiplied by INTERFACE SIZE, because the whole HUD
/// is grown about the bottom edge and the thumb controls
/// deliberately are not. At the phone's own default of 1.5 the bar
/// reached 120 pixels further than the test believed, and the tenth
/// slot was drawn under the sneak button.
///
/// So the sweep is over the range of the setting, not one value of
/// it: `ClientSettings::sanitize` clamps INTERFACE SIZE to 0.5..4,
/// and a layout that is only right in the middle of that is a
/// layout that is wrong for somebody.
#[test]
fn no_thumb_button_is_drawn_over_the_hotbar_at_any_interface_size() {
    use crate::ui::hotbar;

    let size = phone();
    let (w, h) = (size.width as f32, size.height as f32);
    let per_unit = h / 2.0;

    for (scale, wheel_open) in [0.5f32, 1.0, 1.5, 2.0, 3.0, 4.0]
        .into_iter()
        .flat_map(|scale| [(scale, false), (scale, true)])
    {
        let layout =
            Layout::for_size(size, crate::settings::TouchLayout::default(), scale, wheel_open);
        // The bar as drawn: grown about the bottom edge.
        let grown = |y: f32| -1.0 + (y + 1.0) * scale;
        let half_width = hotbar::RIGHT * scale * per_unit;
        let bar_left = w / 2.0 - half_width;
        let bar_right = w / 2.0 + half_width;
        let bar_top = (1.0 - grown(hotbar::TOP)) * per_unit;

        for slot in 0..crate::settings::TouchLayout::BUTTONS {
            let button = &layout.buttons[slot];
            if !button.shown {
                continue;
            }
            let (left, right) = (button.centre.0 - button.half.0, button.centre.0 + button.half.0);
            let bottom = button.centre.1 + button.half.1;
            assert!(
                right <= bar_left || left >= bar_right || bottom <= bar_top,
                "at interface size {scale} (wheel open: {wheel_open}) button {slot} ({:?}) covers                      the hotbar: it spans {left}..{right} and down to {bottom}, against a bar of                      {bar_left}..{bar_right} with its top at {bar_top}",
                button.emits,
            );
        }
    }
}

/// No two controls are ever drawn through one another.
///
/// **This is the check that was missing, and a player found what
/// it was missing.** On a phone at INTERFACE SIZE 1.45 the three
/// buttons along the top edge were drawn overlapping -- CHAT's
/// frame across MENU's, F3's across CHAT's, and the word CHAT cut
/// off by the frame that was standing on it. Every layout test in
/// this file was written against one interface size, or against
/// one arrangement, and none of them ever asked the plainest
/// question there is about a set of boxes.
///
/// So it asks it across the whole range the setting allows
/// (`ClientSettings::sanitize` clamps INTERFACE SIZE to 0.5..4),
/// over several screen shapes, and with the wheel both shut and
/// open -- because the wheel is the arrangement's tightest moment
/// and the one the player is looking at while they choose.
///
/// Boxes rather than hit areas: the reach deliberately overlaps
/// (see `button_at`), and what must not overlap is what is drawn.
#[test]
fn no_two_controls_are_drawn_on_top_of_one_another_at_any_interface_size() {
    for (w, h) in [(2712, 1220), (2400, 1080), (1280, 720), (2960, 1440), (1080, 2400)] {
        for scale in [0.5f32, 1.0, 1.25, 1.45, 1.5, 1.65, 2.0, 3.0, 4.0] {
            for wheel_open in [false, true] {
                let layout = Layout::for_size(
                    Size::new(w, h),
                    crate::settings::TouchLayout::default(),
                    scale,
                    wheel_open,
                );
                // The stick is a control too: a button drawn over
                // the ring is a button a left thumb sets off.
                let mut drawn: Vec<(String, Placed)> = vec![("stick".to_string(), layout.stick)];
                for slot in 0..crate::settings::TouchLayout::BUTTONS {
                    drawn.push((format!("{:?}", layout.buttons[slot].emits), layout.buttons[slot]));
                }
                drawn.retain(|(_, placed)| placed.shown);

                // **Measured to the drawn edge, not to the box,
                // and with air demanded rather than mere absence of
                // overlap.** The box is what is hit-tested; the
                // frame is drawn a stroke and a half outside it, on
                // every side -- see `hud::frame_overhang`, and see
                // the picture the player sent, in which two buttons
                // 33 px apart were six pixels of air from touching
                // and read as one bar.
                let short = w.min(h) as f32;
                for (index, (name, one)) in drawn.iter().enumerate() {
                    for (other, two) in &drawn[index + 1..] {
                        assert!(
                            !crowds(one, two, short),
                            "at {w}x{h}, interface size {scale}, wheel open {wheel_open}: \
                             {name} at {:?} and {other} at {:?} are drawn into one another",
                            one.centre,
                            two.centre,
                        );
                    }
                }
            }
        }
    }
}

/// ...and the stick is left where the hand rests.
///
/// The rule that lifts a control off the bar has to be a rule about
/// *overlapping* it, not about being near the bottom. The movement
/// stick sits in the bottom-left corner, well outside a centred
/// bar, and a rule that pushed everything up would take the corner
/// a left thumb lives in and give back nothing.
#[test]
fn the_stick_is_not_moved_by_a_bar_it_does_not_touch() {
    let size = phone();
    let plain = Layout::for_size(size, crate::settings::TouchLayout::default(), 1.0, false);
    let grown = Layout::for_size(size, crate::settings::TouchLayout::default(), 3.0, false);
    assert_eq!(
        plain.stick.centre, grown.stick.centre,
        "the stick moved when the hotbar grew, and it never overlapped it",
    );
}

/// A control dragged to a point is written down as that point.
///
/// **The one thing the arrangement editor cannot get wrong.** It
/// moves a control with a finger and writes an arrangement; the game
/// then draws the control from that arrangement. If the two
/// conversions disagree by so much as a pixel, the control jumps out
/// from under the finger the moment it is let go -- and a player
/// aiming a button at their thumb would be chasing it.
///
/// Swept over the whole glass, corners included, because the corner
/// a placement is measured from changes across the middle and the
/// seam is exactly where an inverse stops being one.
#[test]
fn a_control_dragged_to_a_point_is_written_down_as_that_point() {
    let size = phone();
    let (w, h) = (size.width as f32, size.height as f32);
    let was = crate::settings::TouchLayout::default().buttons[0];

    for across in 0..=12 {
        for down in 0..=12 {
            let wanted = (
                w * across as f32 / 12.0,
                h * down as f32 / 12.0,
            );
            let written = placement_for(wanted, size, was);
            let landed = place_one(&written, size).centre;
            // Where it *can* go: a control cannot hang off the
            // edge, so the honest target is the clamped point.
            let (half_w, half_h) = written.half();
            let short = w.min(h);
            let expected = (
                keep_inside(wanted.0, w, half_w * short),
                keep_inside(wanted.1, h, half_h * short),
            );
            assert!(
                (landed.0 - expected.0).abs() < 0.01
                    && (landed.1 - expected.1).abs() < 0.01,
                "dragged to {wanted:?}, written as {written:?}, landed at {landed:?}                      instead of {expected:?}",
            );
        }
    }
}

/// A control carried across the middle changes which corner it is
/// measured from.
///
/// That is the whole reason a corner is part of a placement: a
/// button on the right is two thumbs in *from the right*, so it is
/// still under the right thumb on a screen of another shape. A
/// button moved to the other thumb has to be re-cornered or it
/// drifts across the glass the first time the phone is turned.
#[test]
fn a_button_carried_to_the_other_thumb_is_measured_from_that_corner() {
    use crate::settings::Corner;
    let size = phone();
    let (w, h) = (size.width as f32, size.height as f32);
    let was = crate::settings::TouchLayout::default().buttons[0];

    let bottom_left = placement_for((w * 0.1, h * 0.9), size, was);
    assert_eq!(bottom_left.corner, Corner::BottomLeft);
    let bottom_right = placement_for((w * 0.9, h * 0.9), size, was);
    assert_eq!(bottom_right.corner, Corner::BottomRight);
    let top_left = placement_for((w * 0.1, h * 0.1), size, was);
    assert_eq!(top_left.corner, Corner::TopLeft);

    // ...and the two bottom ones are the same distance in from
    // their own edges, which is what "the same place, mirrored"
    // means and what makes the arrangement survive a rotation.
    assert!(
        (bottom_left.inset.0 - bottom_right.inset.0).abs() < 0.01,
        "{:?} vs {:?}",
        bottom_left.inset,
        bottom_right.inset,
    );
}

/// Every thumb button is somewhere a thumb can get to.
///
/// A phone held sideways is held by its two bottom corners, and the
/// thumbs swing from there. A control in the top half is on screen
/// and unreachable, which is the same as missing -- and it was:
/// with the buttons stacked four high the top of the block stood at
/// 86% of the way up the glass, and the pack was one of the two up
/// there.
///
/// **Only the ones pressed while moving.** The rule used to be
/// "every button", and that was right when every button was one a
/// player needs mid-stride. It is wrong now, and wrong in a way
/// worth stating: a button that *stops the game* -- the pause menu,
/// the chat box -- must not be where the playing thumb rests, or it
/// gets opened by a mis-aimed swing. Those are deliberately out of
/// reach; reaching for them means letting go, which is the right
/// cost for an action that interrupts the game anyway.
///
/// So the test splits by what the button does. Jump and the pack
/// have to be under the thumb. Escape, chat and the debug readout
/// have to be clear of both bottom corners, where the two thumbs
/// live.
#[test]
fn the_buttons_pressed_while_moving_are_the_ones_under_the_thumb() {
    use crate::platform::Key;
    use crate::settings::Emits;

    let size = phone();
    let (w, h) = (size.width as f32, size.height as f32);

    // **Both states, and both are needed.** The wheel members are
    // three of the buttons that must not be under a playing thumb,
    // and they are somewhere else entirely while it is open; the
    // buttons that must be *under* the thumb are on the glass while
    // it is shut, and an open wheel can take one of them off (see
    // `yield_to_the_wheel`), where an unshown button is skipped.
    // Either half alone leaves one of the two rules unchecked.
    for wheel_open in [false, true] {
    let layout =
        Layout::for_size(size, crate::settings::TouchLayout::default(), 1.5, wheel_open);
    for slot in 0..crate::settings::TouchLayout::BUTTONS {
        let button = &layout.buttons[slot];
        if !button.shown {
            continue;
        }
        // Pixel coordinates run down the screen, so a small y is
        // high up and far from the hand.
        let top = button.centre.1 - button.half.1;
        let bottom = button.centre.1 + button.half.1;
        match button.emits {
            // Wanted mid-stride: within a thumb's swing of the
            // bottom. The line is generous on purpose -- it is here
            // to fail when a column grows tall again, not to pin the
            // arrangement in place.
            // The modifier is in this half of the split and not
            // the other, and that is the whole argument for where
            // it sits: shift is held *while* placing, dropping or
            // running, so a shift out of reach of the thumb that
            // holds it is a shift nobody can use. It is the one
            // mid-stride control on the left, above the stick --
            // see the spot in `settings::TouchLayout::default`.
            // ...and the act button -- the careful dig, held by the thumb
            // that aims, or the bow -- and the shield, which are the
            // fight: held while backing off a wolf and while standing to
            // draw.
            // ...and the crouch beside it, for the same reason: it changes
            // how the body walks, and is toggled by the thumb that walks.
            Emits::Key(Key::Space)
            | Emits::Key(Key::KeyI)
            | Emits::Key(Key::ShiftLeft)
            | Emits::Crouch
            | Emits::Guard
            | Emits::Act => assert!(
                top >= h * 0.45,
                "{:?} reaches {top} up a {h}-tall screen and is meant to be under a thumb",
                button.emits,
            ),
            // Everything else takes the player out of the world, so
            // it must be clear of both bottom corners.
            _ => {
                let in_a_bottom_corner = bottom > h * 0.55
                    && (button.centre.0 < w * 0.25 || button.centre.0 > w * 0.75);
                assert!(
                    !in_a_bottom_corner,
                    "{:?} sits at {:?} -- in a bottom corner, where a thumb is playing",
                    button.emits,
                    button.centre,
                );
            }
        }
    }
    }
}

/// A thumb between two buttons gets the one it is nearer to.
///
/// The reach that makes a button easier to hit also makes buttons
/// that are close together overlap each other's claims. This used
/// to be resolved by slot number, and mine was the slot below
/// place -- so the whole band between them, including the half
/// sitting against place's own edge, dug a block out instead of
/// placing one. The block a player destroyed that way was the one
/// they were standing on.
///
/// **The arrangement is built here rather than taken from the
/// defaults**, and that is a fix of its own. It used to walk the
/// shipped layout looking for a pair whose reaches meet, which
/// worked only for as long as the shipped layout had one: the
/// buttons were spaced further apart to stop their frames reading
/// as one bar (see `CLEARANCE`), the reaches stopped meeting, and a
/// test about what happens when they do had nothing left to look
/// at. A player can still put two buttons that close, and the rule
/// still has to hold when they do.
#[test]
fn a_thumb_landing_between_two_buttons_presses_the_nearer_one() {
    use crate::settings::{Corner, Emits, Placement};

    let size = phone();
    let short = size.shorter() as f32;
    // Two buttons in a column with a bare gap narrower than twice
    // the reach, so both of them claim the middle of it.
    const SIDE: f32 = 0.18;
    let gap = REACH * 1.2;
    let mut arrangement = crate::settings::TouchLayout::default();
    for button in arrangement.buttons.iter_mut() {
        button.shown = false;
    }
    arrangement.buttons[0] = Placement {
        corner: Corner::TopLeft,
        inset: (0.5, 0.5),
        width: SIDE,
        height: SIDE,
        shown: true,
        emits: Emits::Mine,
        in_wheel: false,
    };
    arrangement.buttons[1] = Placement {
        corner: Corner::TopLeft,
        inset: (0.5, 0.5 + SIDE + gap),
        width: SIDE,
        height: SIDE,
        shown: true,
        emits: Emits::Place,
        in_wheel: false,
    };
    let layout = Layout::for_size(size, arrangement, 1.5, false);

    let (upper, lower) = (0, 1);
    let (above, below) = (&layout.buttons[upper], &layout.buttons[lower]);
    // `above` is the one further up the glass, so its edge is the
    // smaller y.
    let (top, bottom) = (above.centre.1 + above.half.1, below.centre.1 - below.half.1);
    assert!(bottom > top, "the fixture put the two buttons on top of each other");
    assert!(
        bottom - top < 2.0 * REACH * short,
        "the fixture left a gap neither button can reach into, which is not what \
         this is about",
    );
    let x = below.centre.0;

    // A hair on each side of the middle of the gap: the two points
    // are all but the same place, and they must answer with
    // different buttons.
    let middle = (top + bottom) / 2.0;
    assert_eq!(
        layout.button_at(x, middle - 1.0),
        Some(upper),
        "just above the middle of the gap belongs to button {upper}",
    );
    assert_eq!(
        layout.button_at(x, middle + 1.0),
        Some(lower),
        "just below the middle of the gap belongs to button {lower}",
    );

    // And being *on* a button is never overruled by a neighbour
    // reaching across it.
    assert_eq!(layout.button_at(x, above.centre.1), Some(upper));
    assert_eq!(layout.button_at(x, below.centre.1), Some(lower));
}

/// Reaching past an edge never reaches past the halfway line.
///
/// The generous hit area exists so a button is easy to hit, not so
/// that it steals from the button beside it. Whatever the spacing,
/// every point in the gap belongs to whichever button it is nearer
/// -- which is the property that makes the reach safe to widen.
#[test]
fn no_button_answers_for_a_touch_that_is_nearer_to_another_one() {
    // Open, because that is when there are most of them: the wheel
    // puts three more buttons on an arc round a fourth, which is
    // the tightest the glass ever gets.
    let layout = Layout::for_size(phone(), crate::settings::TouchLayout::default(), 1.5, true);
    for slot in 0..crate::settings::TouchLayout::BUTTONS {
        if !layout.buttons[slot].shown {
            continue;
        }
        let button = &layout.buttons[slot];
        // A grid over the button and well past its edges, so the
        // sweep covers the whole band it can reach into.
        let span = button.half.1 * 3.0;
        for step in 0..=60 {
            let y = button.centre.1 - span + span * 2.0 * step as f32 / 60.0;
            let x = button.centre.0;
            let Some(answer) = layout.button_at(x, y) else {
                continue;
            };
            let mine = layout.buttons[answer].distance_outside(x, y);
            for other in 0..crate::settings::TouchLayout::BUTTONS {
                if other == answer || !layout.buttons[other].shown {
                    continue;
                }
                let theirs = layout.buttons[other].distance_outside(x, y);
                assert!(
                    mine <= theirs,
                    "at ({x}, {y}) button {answer} answered at {mine} away                          while button {other} was nearer at {theirs}",
                );
            }
        }
    }
}

/// A finger the game stopped listening to still has to be let go
/// of.
///
/// The sequence that used to leave a key held down for ever: a
/// thumb presses the button that opens the inventory, the screen
/// opens, and *the screen* now owns touches -- so the lift is
/// delivered to the menu pointer and never reaches here. The slot
/// stays in `held`, the key it emulates is never released, and the
/// player comes back from the inventory still mining.
///
/// `release_all` is the way out, and this is what says it works. It
/// is called wherever the world stops owning the glass.
#[test]
fn a_button_is_let_go_of_when_the_game_stops_watching_the_finger() {
    let mut touch = Touch::default();
    touch.resize(Size::new(2400, 1080), crate::settings::TouchLayout::default(), 1.5);
    let (bx, by) = touch.layout.buttons[0].centre;

    touch.handle(1, TouchPhase::Started, bx, by, moment(0));
    assert!(touch.is_held(0));

    // The lift never arrives -- a screen took the finger.
    touch.release_all();
    assert!(!touch.is_held(0));
    assert_eq!(touch.held_slots().count(), 0);
    assert_eq!(touch.stick(), (0.0, 0.0), "the stick was still pushed");
}

/// A thumb that lands on a button and lifts reports both edges.
///
/// The reason `Hit` carries a release at all. A button emulates a
/// key, and the game turns `Pressed` into a key going down; without
/// the matching `Released` the key stays down for ever and the
/// player keeps mining, or keeps running, long after their thumb
/// has left the glass. `up` has to look the slot up *before* it
/// forgets the finger, which is the part easiest to lose in a
/// tidy-up.
#[test]
fn a_button_reports_the_lift_as_well_as_the_press() {
    let mut touch = Touch::default();
    touch.resize(Size::new(2400, 1080), crate::settings::TouchLayout::default(), 1.5);
    let (bx, by) = touch.layout.buttons[0].centre;

    assert_eq!(touch.handle(1, TouchPhase::Started, bx, by, moment(0)), Hit::Pressed(0));
    assert!(touch.is_held(0));
    assert_eq!(touch.handle(1, TouchPhase::Ended, bx, by, moment(0)), Hit::Released(0));
    assert!(!touch.is_held(0));

    // A finger that never touched a button has nothing to release.
    assert_eq!(touch.handle(2, TouchPhase::Ended, 5.0, 5.0, moment(0)), Hit::Nothing);
}

#[test]
fn a_tap_is_a_click_and_says_where_it_landed() {
    // **The third time a touch change made the interface do
    // nothing, and the mechanism each time was different**: the
    // stick swallowing every touch, then the panels unable to grow,
    // then this -- the pointer cleared on the very event that sent
    // the click, so every screen worked out what was pressed from a
    // pointer that had just been set to nothing.
    //
    // What has to hold is both halves at once. A tap is a press
    // *and* it is somewhere.
    let mut pointer = Pointer::default();
    pointer.handle(phone(), 1, TouchPhase::Started, 900.0, 500.0, moment(0));
    // A little travel, well inside the slop: a real thumb rolls.
    let moved = pointer.handle(phone(), 1, TouchPhase::Moved, 906.0, 496.0, moment(0));
    assert!(moved.carries_a_point(), "the finger is on the glass");
    assert!(!moved.was_a_press(), "nothing has been decided yet");

    let lifted = pointer.handle(phone(), 1, TouchPhase::Ended, 904.0, 498.0, moment(0));
    assert!(lifted.was_a_press(), "a finger that stayed put pressed nothing");
    assert!(
        lifted.carries_a_point(),
        "the click arrived with no pointer under it, which is how a \
         screen drops it in silence",
    );

    // ...and the other way round: a drag ends with no point and no
    // click, so the row the finger started on is neither pressed nor
    // left lit under a thumb that has gone.
    let mut dragged = Pointer::default();
    dragged.handle(phone(), 1, TouchPhase::Started, 900.0, 900.0, moment(0));
    dragged.handle(phone(), 1, TouchPhase::Moved, 900.0, 500.0, moment(0));
    let end = dragged.handle(phone(), 1, TouchPhase::Ended, 900.0, 500.0, moment(0));
    assert!(!end.was_a_press() && !end.carries_a_point(), "got {end:?}");
}

#[test]
fn a_finger_that_stays_put_is_a_tap() {
    // Including one that rolls a little, which every firm press
    // does: a tap that misses because the thumb flexed is a button
    // the player presses twice and blames the game for.
    let out = gesture(&[(600.0, 400.0), (604.0, 397.0), (602.0, 401.0)]);
    assert_eq!(out.last(), Some(&Gesture::Tapped(Chord::Plain)), "got {out:?}");
}

#[test]
fn a_finger_that_travels_scrolls_and_is_never_also_a_tap() {
    // **The whole point.** A scroll that also presses whatever it
    // started on is worse than a list that does not scroll.
    let out = gesture(&[
        (600.0, 800.0),
        (600.0, 700.0),
        (600.0, 600.0),
        (600.0, 500.0),
    ]);
    assert!(
        out.iter().any(|g| matches!(g, Gesture::Scrolled(_))),
        "nothing scrolled: {out:?}",
    );
    assert_eq!(out.last(), Some(&Gesture::Nothing), "the drag also tapped");
}

#[test]
fn the_list_follows_the_finger_rather_than_running_from_it() {
    // Dragging up shows what was below, the way a sheet of paper
    // moves. `MouseWheel` counts that direction as negative.
    let mut pointer = Pointer::default();
    pointer.handle(phone(), 1, TouchPhase::Started, 600.0, 900.0, moment(0));
    let mut total = 0.0;
    for y in [800.0f32, 700.0, 600.0] {
        if let Gesture::Scrolled(lines) = pointer.handle(phone(), 1, TouchPhase::Moved, 600.0, y, moment(0))
        {
            total += lines;
        }
    }
    assert!(total < 0.0, "dragging up scrolled by {total}");

    // ...and the other way round, symmetrically.
    let mut back = Pointer::default();
    back.handle(phone(), 1, TouchPhase::Started, 600.0, 200.0, moment(0));
    let mut down = 0.0;
    for y in [300.0f32, 400.0, 500.0] {
        if let Gesture::Scrolled(lines) = back.handle(phone(), 1, TouchPhase::Moved, 600.0, y, moment(0)) {
            down += lines;
        }
    }
    assert!(down > 0.0, "dragging down scrolled by {down}");
}

#[test]
fn a_drag_that_wanders_home_is_still_a_drag() {
    // The player has already scrolled the list; pressing whatever
    // has ended up under their thumb is the surprise this exists to
    // prevent.
    let out = gesture(&[
        (600.0, 600.0),
        (600.0, 300.0),
        (600.0, 600.0),
        (600.0, 600.0),
    ]);
    assert_eq!(out.last(), Some(&Gesture::Nothing), "got {out:?}");
}

#[test]
fn a_cancelled_finger_presses_nothing() {
    let mut pointer = Pointer::default();
    pointer.handle(phone(), 1, TouchPhase::Started, 600.0, 400.0, moment(0));
    let out = pointer.handle(phone(), 1, TouchPhase::Cancelled, 600.0, 400.0, moment(0));
    assert_eq!(out, Gesture::Nothing);
}

#[test]
fn a_second_finger_cannot_steal_a_drag_in_progress() {
    // A palm resting on the glass half way through a scroll.
    let mut pointer = Pointer::default();
    pointer.handle(phone(), 1, TouchPhase::Started, 600.0, 800.0, moment(0));
    pointer.handle(phone(), 1, TouchPhase::Moved, 600.0, 500.0, moment(0));
    pointer.handle(phone(), 2, TouchPhase::Started, 200.0, 200.0, moment(0));
    // The first finger still owns the screen, and still ends as the
    // drag it was.
    assert_eq!(
        pointer.handle(phone(), 1, TouchPhase::Ended, 600.0, 500.0, moment(0)),
        Gesture::Nothing,
    );
}

#[test]
fn the_threshold_is_a_distance_rather_than_a_pixel_count() {
    // The same drag in millimetres has to mean the same thing on a
    // screen with four times the pixels.
    let small = Size { width: 1280, height: 720 };
    let large = Size { width: 2712, height: 1220 };
    for size in [small, large] {
        let short = size.height as f32;
        let mut pointer = Pointer::default();
        pointer.handle(size, 1, TouchPhase::Started, 400.0, short * 0.5, moment(0));
        // A tenth of the screen: a drag on any device.
        let moved = pointer.handle(size, 1, TouchPhase::Moved, 400.0, short * 0.4, moment(0));
        assert!(
            matches!(moved, Gesture::Scrolled(_)),
            "{size:?} did not scroll on a tenth of the screen: {moved:?}",
        );
    }
}

use super::*;

/// Whether a gesture was a press of some kind, whichever kind.
///
/// A test's own shorthand rather than a method on `Gesture`: the
/// game is never allowed to ask this -- see the note where
/// `is_click` used to be -- and a test asking it is asking about
/// the shape of the answer, not acting on it.
trait WasAPress {
    fn was_a_press(self) -> bool;
}

impl WasAPress for Gesture {
    fn was_a_press(self) -> bool {
        matches!(self, Gesture::Tapped(_))
    }
}

fn controls() -> Touch {
    let mut touch = Touch::default();
    touch.resize(Size::new(2400, 1080), crate::settings::TouchLayout::default(), 1.5);
    touch
}

/// The slot a button that sends `emits` is in, in the shipped arrangement.
fn slot_of(emits: crate::settings::Emits) -> Slot {
    crate::settings::TouchLayout::default()
        .buttons
        .iter()
        .position(|b| b.emits == emits)
        .expect("the arrangement ships the button")
}

#[test]
fn the_shield_and_bow_buttons_are_on_the_glass_only_with_a_shield_and_a_bow() {
    use crate::settings::Emits;
    let (guard, draw) = (slot_of(Emits::Guard), slot_of(Emits::Act));
    let mut touch = controls();
    touch.set_holding(Holding::default());
    assert!(!touch.layout().buttons[guard].shown, "SHIELD on the glass with no shield");
    assert!(!touch.layout().buttons[draw].shown, "BOW on the glass with no bow");
    touch.set_holding(Holding { shield: true, bow: false, throw: false, no_book: false, riding: false });
    assert!(touch.layout().buttons[guard].shown, "a shield in the belt and no SHIELD");
    assert!(!touch.layout().buttons[draw].shown);
    touch.set_holding(Holding { shield: false, bow: true, throw: false, no_book: false, riding: false });
    assert!(!touch.layout().buttons[guard].shown);
    assert!(touch.layout().buttons[draw].shown, "a bow in the hand and no BOW");
    // ...and a resize -- which is every frame -- keeps the rule.
    touch.resize(Size::new(2400, 1080), crate::settings::TouchLayout::default(), 1.5);
    assert!(!touch.layout().buttons[guard].shown, "a resize put SHIELD back without a shield");
    // A button that is not shown is not pressed either.
    let at = touch.layout().buttons[guard].centre;
    touch.set_holding(Holding::default());
    assert_ne!(touch.handle(1, TouchPhase::Started, at.0, at.1, moment(0)), Hit::Pressed(guard));
}

/// **There is no MAP on the glass, with a map or without one**: the
/// book and the map are reached from the pack's title band, and a thumb
/// button that opened one of them only while a map was carried was the
/// reason a player without a map had no way to the book. Every button
/// left is pressed where it is drawn, on both phones, with a map in the
/// pack or not -- the holding no longer has a map in it to ask about.
#[test]
fn no_thumb_button_opens_the_map_and_the_rest_are_pressed_where_drawn() {
    assert!(
        crate::settings::TouchLayout::default()
            .buttons
            .iter()
            .all(|b| b.emits != crate::settings::Emits::Key(crate::platform::Key::KeyM)),
        "MAP ships on the glass again; the pack's title band is the way to the map",
    );
    for size in [Size::new(1280, 720), Size::new(2400, 1080)] {
        let mut touch = Touch::default();
        touch.resize(size, crate::settings::TouchLayout::default(), 1.0);
        touch.set_holding(Holding::default());
        for (slot, placed) in touch.layout().buttons.iter().enumerate().filter(|(_, b)| b.shown) {
            assert_eq!(touch.layout().button_at(placed.centre.0, placed.centre.1), Some(slot), "{size:?}: {:?} is not pressed where drawn", placed.emits);
        }
    }
}

/// **RECIPES is on the glass from the first minute, with nothing in the
/// hands and no map, and a thumb on it is the book's key** -- on phones of
/// both shapes and a desktop window, held sideways and upright, at every
/// interface size the setting offers, with the wheel shut and open.
///
/// "I found out you get the recipe book only after you get the map": a
/// 1.5.1 player on itch, whose one door to the book on glass was MAP. The
/// button has to be drawn where it is pressed on every one of these, and
/// pressed over the whole of its face rather than its middle alone -- a
/// corner a thumb lands on that answers nothing is the interface looking
/// right and not responding where it is drawn. An open wheel may take it
/// off the glass (`yield_to_the_wheel`); then it must not be pressed either.
#[test]
fn the_recipes_button_is_on_the_glass_without_a_map_and_pressed_over_its_whole_face_on_every_screen() {
    use crate::platform::Key;
    use crate::settings::{Emits, TouchLayout};
    let book = slot_of(Emits::Key(Key::KeyB));
    let keys = crate::ui::keybinds::Keybinds::default();
    assert_eq!(keys.key(crate::ui::keybinds::Action::Recipes), Some(Key::KeyB), "the button sends B and B is not the book's key");
    for size in [Size::new(1280, 720), Size::new(2400, 1080), Size::new(2712, 1220), Size::new(1080, 2400), Size::new(1024, 768)] {
        for scale in [1.0, 1.5, 2.0] {
            for wheel_open in [false, true] {
                let layout = Layout::for_size(size, TouchLayout::default(), scale, wheel_open);
                let button = layout.buttons[book];
                let said = format!("{}x{} at {scale}, wheel open {wheel_open}", size.width, size.height);
                if !button.shown {
                    assert!(wheel_open, "{said}: RECIPES is off the glass with the wheel shut");
                    assert_ne!(layout.button_at(button.centre.0, button.centre.1), Some(book), "{said}: a hidden RECIPES is still pressed");
                    continue;
                }
                let (x, y) = button.centre;
                let (hw, hh) = button.half;
                assert!(x - hw >= 0.0 && y - hh >= 0.0 && x + hw <= size.width as f32 && y + hh <= size.height as f32, "{said}: RECIPES hangs off the glass at {:?}", button.centre);
                for (fx, fy) in [(0.0, 0.0), (-0.9, -0.9), (0.9, -0.9), (-0.9, 0.9), (0.9, 0.9)] {
                    let at = (x + fx * hw, y + fy * hh);
                    assert_eq!(layout.button_at(at.0, at.1), Some(book), "{said}: a thumb at {at:?} on RECIPES' face presses something else");
                }
            }
        }
    }
    // ...and with no map and nothing in the hands, which is what the
    // holding-gate is asked: there is no state in which it goes.
    let mut touch = Touch::default();
    touch.resize(phone(), TouchLayout::default(), 1.0);
    touch.set_holding(Holding::default());
    assert!(touch.layout().buttons[book].shown, "RECIPES went off the glass for a player holding nothing");
    let at = touch.layout().buttons[book].centre;
    assert_eq!(touch.handle(4, TouchPhase::Started, at.0, at.1, moment(0)), Hit::Pressed(book));
    assert_eq!(touch.handle(4, TouchPhase::Ended, at.0, at.1, moment(90)), Hit::Released(book));
}

#[test]
fn the_shield_and_the_bow_are_pressed_where_they_are_drawn() {
    use crate::settings::Emits;
    let mut touch = controls();
    touch.set_holding(Holding { shield: true, bow: true, throw: false, no_book: false, riding: false });
    for emits in [Emits::Guard, Emits::Act] {
        let slot = slot_of(emits);
        let button = touch.layout().buttons[slot];
        assert!(button.shown);
        let r = crate::ui::widgets::FINGER * 1080.0 * 0.5;
        assert!(button.half.0 >= r && button.half.1 >= r, "{emits:?} is smaller than a finger: {:?}", button.half);
        assert_eq!(touch.handle(1, TouchPhase::Started, button.centre.0, button.centre.1, moment(0)), Hit::Pressed(slot));
        assert!(touch.is_held(slot));
        assert_eq!(touch.handle(1, TouchPhase::Ended, button.centre.0, button.centre.1, moment(100)), Hit::Released(slot));
        assert!(!touch.is_held(slot));
    }
}

#[test]
fn a_thumb_holding_the_bow_aims_as_it_holds_and_does_not_let_go_off_the_edge() {
    use crate::settings::Emits;
    let slot = slot_of(Emits::Act);
    let mut touch = controls();
    touch.set_holding(Holding { shield: false, bow: true, throw: false, no_book: false, riding: false });
    let at = touch.layout().buttons[slot].centre;
    assert_eq!(touch.handle(3, TouchPhase::Started, at.0, at.1, moment(0)), Hit::Pressed(slot));
    let _ = touch.take_look_delta();
    // Slid well off the button, to the left and up: the draw holds, and
    // the camera turns by the slide.
    assert_eq!(touch.handle(3, TouchPhase::Moved, at.0 - 300.0, at.1 - 120.0, moment(200)), Hit::Nothing);
    assert!(touch.is_held(slot), "sliding off the bow let the string go");
    let (dx, dy) = touch.take_look_delta();
    assert!((dx + 300.0).abs() < 1.0 && (dy + 120.0).abs() < 1.0, "the aim moved {dx},{dy}");
    // Lifted, wherever it is: the shot.
    assert_eq!(touch.handle(3, TouchPhase::Ended, at.0 - 300.0, at.1 - 120.0, moment(400)), Hit::Released(slot));
}

#[test]
fn a_thumb_at_rest_does_not_walk() {
    // A finger on the glass that has not moved is a hand holding a
    // phone, not a player asking to go somewhere.
    let mut touch = controls();
    touch.handle(1, TouchPhase::Started, 200.0, 800.0, moment(0));
    assert_eq!(touch.stick(), (0.0, 0.0));

    // And a twitch inside the dead zone is still not walking.
    touch.handle(1, TouchPhase::Moved, 205.0, 800.0, moment(0));
    assert_eq!(touch.stick(), (0.0, 0.0));
}

#[test]
fn pushing_the_stick_forward_walks_forward() {
    let mut touch = controls();
    let (ox, oy) = (200.0, 800.0);
    touch.handle(1, TouchPhase::Started, ox, oy, moment(0));
    // Straight up the screen is forward.
    touch.handle(1, TouchPhase::Moved, ox, oy - touch.layout.stick.radius(), moment(0));
    let (x, y) = touch.stick();
    assert!(y > 0.5, "forward push gave {y}");
    assert!(x.abs() < 0.01, "forward push drifted sideways: {x}");
}

#[test]
fn running_diagonally_is_not_faster_than_running_forwards() {
    // The classic bug: clamping each axis on its own lets a
    // diagonal reach 1.41x the length of a straight push, so the
    // fastest way across the world is to walk at 45 degrees.
    let mut touch = controls();
    let (ox, oy) = (200.0, 800.0);
    let far = touch.layout.stick.radius() * 4.0;

    touch.handle(1, TouchPhase::Started, ox, oy, moment(0));
    touch.handle(1, TouchPhase::Moved, ox, oy - far, moment(0));
    let straight = touch.stick();
    let straight_len = (straight.0 * straight.0 + straight.1 * straight.1).sqrt();

    touch.handle(1, TouchPhase::Ended, ox, oy - far, moment(0));
    touch.handle(2, TouchPhase::Started, ox, oy, moment(0));
    touch.handle(2, TouchPhase::Moved, ox + far, oy - far, moment(0));
    let diagonal = touch.stick();
    let diagonal_len = (diagonal.0 * diagonal.0 + diagonal.1 * diagonal.1).sqrt();

    assert!(
        (diagonal_len - straight_len).abs() < 0.02,
        "diagonal {diagonal_len} against straight {straight_len}",
    );
    assert!(straight_len <= 1.001, "the stick pushed past full: {straight_len}");
}

/// A moment `ms` milliseconds after an arbitrary start.
///
/// The clock is handed to `handle` rather than read inside it for
/// exactly this: place-or-mine is decided by elapsed time, and a
/// rule about time that can only be tested by sleeping is a rule
/// that gets tested once.
fn moment(ms: u64) -> std::time::Instant {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    *START.get_or_init(std::time::Instant::now) + std::time::Duration::from_millis(ms)
}

/// Where a finger can look without landing on a button.
///
/// **Searched for rather than written down.** It was a fixed point
/// at 72% across and 25% down, which was empty glass until the
/// buttons were spread out and the top-right corner stopped being
/// empty. A fixture that names a coordinate is a fixture that
/// quietly starts testing something else when the layout moves.
fn empty_look_spot(touch: &Touch) -> (f32, f32) {
    let size = touch.layout.size.non_zero();
    let (w, h) = (size.width as f32, size.height as f32);
    for across in 1..20 {
        for down in 1..20 {
            let point = (w * across as f32 / 20.0, h * down as f32 / 20.0);
            if touch.layout.is_look_area(point.0, point.1)
                && touch.layout.button_at(point.0, point.1).is_none()
            {
                return point;
            }
        }
    }
    panic!("the look area is entirely covered by buttons");
}

/// A short tap in the look area puts a block down.
///
/// The right mouse button, and the whole reason `PLACE` is not a
/// button on the glass any more.
#[test]
fn a_short_tap_in_the_look_area_places_and_does_not_mine() {
    let mut touch = controls();
    let (x, y) = empty_look_spot(&touch);
    touch.handle(1, TouchPhase::Started, x, y, moment(0));
    assert!(!touch.is_mining(moment(80)), "a tap started mining");
    touch.handle(1, TouchPhase::Ended, x, y, moment(90));
    assert!(touch.take_place(), "a short tap did not place");
    assert!(!touch.take_place(), "one tap placed twice");
}

/// A finger that rests starts mining, and keeps mining until it
/// lifts.
#[test]
fn a_resting_finger_in_the_look_area_mines_until_it_lifts() {
    let mut touch = controls();
    let (x, y) = empty_look_spot(&touch);
    touch.handle(1, TouchPhase::Started, x, y, moment(0));
    assert!(!touch.is_mining(moment(100)), "mining began before the hold was up");
    assert!(touch.is_mining(moment(300)), "a rested finger did not start mining");
    assert!(touch.is_mining(moment(5_000)), "mining stopped while the finger was down");
    touch.handle(1, TouchPhase::Ended, x, y, moment(5_100));
    assert!(!touch.is_mining(moment(5_200)), "mining outlived the finger");
    assert!(
        !touch.take_place(),
        "a finger that mined also placed a block when it lifted",
    );
}

/// A finger that travels turns the camera and touches nothing.
///
/// The failure this stops: looking around and putting a block down
/// at the end of every swipe, which on a phone is most of what a
/// player does.
#[test]
fn a_finger_that_drags_the_camera_neither_places_nor_mines() {
    let mut touch = controls();
    let (x, y) = empty_look_spot(&touch);
    let far = touch.layout.size.non_zero().shorter() as f32 * TAP_SLOP * 4.0;
    touch.handle(1, TouchPhase::Started, x, y, moment(0));
    touch.handle(1, TouchPhase::Moved, x + far, y, moment(20));
    assert!(touch.take_look_delta() != (0.0, 0.0), "the camera did not turn");
    assert!(!touch.is_mining(moment(400)), "a drag started mining");
    touch.handle(1, TouchPhase::Ended, x + far, y, moment(500));
    assert!(!touch.take_place(), "a drag placed a block when it ended");
}

/// ...but looking around *while* mining keeps mining.
///
/// A mouse held down does not let go because the mouse moved, and a
/// player breaking a block is allowed to watch what they are doing.
#[test]
fn looking_around_while_mining_does_not_put_the_pick_down() {
    let mut touch = controls();
    let (x, y) = empty_look_spot(&touch);
    let far = touch.layout.size.non_zero().shorter() as f32 * TAP_SLOP * 4.0;
    touch.handle(1, TouchPhase::Started, x, y, moment(0));
    assert!(touch.is_mining(moment(300)));
    touch.handle(1, TouchPhase::Moved, x + far, y, moment(320));
    assert!(touch.is_mining(moment(340)), "mining stopped because the view moved");
}

/// A screen opening lets go of whatever the hand was doing.
///
/// The same rule the buttons keep: a finger that was mining when
/// the world stopped owning the glass must not leave the player
/// breaking a block from inside their inventory.
#[test]
fn opening_a_screen_stops_the_hand_mining() {
    let mut touch = controls();
    let (x, y) = empty_look_spot(&touch);
    touch.handle(1, TouchPhase::Started, x, y, moment(0));
    assert!(touch.is_mining(moment(300)));
    touch.release_all();
    assert!(!touch.is_mining(moment(400)), "still mining after the screen took the glass");
    assert!(!touch.take_place(), "a swallowed tap was owed to the screen");
}

/// Which button the shipped arrangement puts shift on.
///
/// Looked up by what it *sends* rather than by its index, because
/// the index is an implementation detail of the array and the
/// property under test is about the modifier.
fn modifier_slot(touch: &Touch) -> Slot {
    use crate::platform::Key;
    use crate::settings::Emits;
    (0..crate::settings::TouchLayout::BUTTONS)
        .find(|slot| matches!(touch.layout.buttons[*slot].emits, Emits::Key(Key::ShiftLeft)))
        .expect("the shipped arrangement carries a modifier button")
}

/// "Добавь эмуляцию shift путем удерживания": the button is held,
/// and it lets go.
///
/// Both edges and nothing in between, which for *this* button is the
/// whole of it: a modifier whose lift never arrives is a shift held
/// down for the rest of the session, and every tap after it means
/// something other than what the player aimed at -- a log goes onto
/// a pile, a stack leaves the pack whole. The general rule is
/// `a_button_reports_the_lift_as_well_as_the_press`; this is the
/// button where breaking it is silent.
#[test]
fn the_modifier_button_holds_shift_down_and_lets_go_of_it() {
    let mut touch = controls();
    let slot = modifier_slot(&touch);
    assert!(touch.layout.buttons[slot].shown, "the modifier ships switched off");
    let (bx, by) = touch.layout.buttons[slot].centre;
    assert_eq!(touch.handle(1, TouchPhase::Started, bx, by, moment(0)), Hit::Pressed(slot));
    assert!(touch.is_held(slot), "the modifier was not held while the thumb was on it");
    assert_eq!(touch.handle(1, TouchPhase::Ended, bx, by, moment(900)), Hit::Released(slot));
    assert!(!touch.is_held(slot), "shift stayed down after the thumb left");
}

/// Holding the modifier breaks none of the three things a player was
/// already doing.
///
/// **Three fingers at once, which is the case a shared handler gets
/// wrong.** Walking, aiming and the modifier are three zones that do
/// not overlap, each following its own touch id; the failure this
/// forbids is the one the module header describes -- a second or
/// third finger landing and the first one's meaning going with it.
#[test]
fn the_modifier_is_held_while_the_stick_walks_and_the_other_thumb_mines() {
    let mut touch = controls();
    let slot = modifier_slot(&touch);
    let (bx, by) = touch.layout.buttons[slot].centre;

    // The left thumb is walking...
    touch.handle(1, TouchPhase::Started, 200.0, 900.0, moment(0));
    touch.handle(1, TouchPhase::Moved, 200.0, 900.0 - touch.layout.stick.radius(), moment(5));
    // ...a second finger takes the modifier...
    assert_eq!(touch.handle(2, TouchPhase::Started, bx, by, moment(10)), Hit::Pressed(slot));
    // ...and the right thumb rests on the world and breaks a block.
    let (lx, ly) = empty_look_spot(&touch);
    touch.handle(3, TouchPhase::Started, lx, ly, moment(20));

    assert!(touch.is_mining(moment(400)), "the pick stopped swinging while shift was held");
    assert!(touch.stick().1 > 0.5, "the walk stopped when the modifier went down");
    assert!(touch.is_held(slot), "the modifier let go when another finger landed");

    // And letting the modifier go leaves the other two alone.
    assert_eq!(touch.handle(2, TouchPhase::Ended, bx, by, moment(500)), Hit::Released(slot));
    assert!(touch.is_mining(moment(520)), "letting shift go put the pick down");
    assert!(touch.stick().1 > 0.5, "letting shift go stopped the walk");
}

#[test]
fn a_finger_on_a_button_does_not_also_turn_the_camera() {
    // The buttons sit inside the look area. Tested first, or every
    // tap on dig would also spin the view.
    let mut touch = controls();
    let (bx, by) = touch.layout.buttons[0].centre;
    assert_eq!(touch.handle(1, TouchPhase::Started, bx, by, moment(0)), Hit::Pressed(0));
    touch.handle(1, TouchPhase::Moved, bx + 2.0, by + 2.0, moment(0));
    assert_eq!(touch.take_look_delta(), (0.0, 0.0));
    assert!(touch.is_held(0));
}

#[test]
fn a_thumb_that_slides_off_a_button_stops_pressing_it() {
    let mut touch = controls();
    let (bx, by) = touch.layout.buttons[2].centre;
    touch.handle(1, TouchPhase::Started, bx, by, moment(0));
    assert!(touch.is_held(2));
    touch.handle(1, TouchPhase::Moved, bx, by - touch.layout.buttons[0].radius() * 8.0, moment(0));
    assert!(!touch.is_held(2), "the button stayed held after the thumb left");
}

#[test]
fn dragging_the_right_of_the_screen_turns_the_camera() {
    let mut touch = controls();
    touch.handle(1, TouchPhase::Started, 1600.0, 400.0, moment(0));
    touch.handle(1, TouchPhase::Moved, 1650.0, 420.0, moment(0));
    let (dx, dy) = touch.take_look_delta();
    assert_eq!((dx, dy), (50.0, 20.0));
    // Drained, not remembered: the camera has had it.
    assert_eq!(touch.take_look_delta(), (0.0, 0.0));
}

#[test]
fn losing_the_window_forgets_every_finger() {
    // Touch-up never arrives for a finger that was down when the
    // activity went away, so without this the player comes back
    // walking into a wall.
    let mut touch = controls();
    touch.handle(1, TouchPhase::Started, 200.0, 800.0, moment(0));
    touch.handle(1, TouchPhase::Moved, 200.0, 600.0, moment(0));
    touch.handle(2, TouchPhase::Started, touch.layout.buttons[0].centre.0, touch.layout.buttons[0].centre.1, moment(0));
    touch.release_all();
    assert_eq!(touch.stick(), (0.0, 0.0));
    assert!(!touch.is_held(0));
    assert_eq!(touch.take_look_delta(), (0.0, 0.0));
}

// ---- the two-finger and the rested press ----

/// The finger already on the glass is the modifier; the one that
/// lands after it is the click.
///
/// This is the whole of shift-clicking on a phone. Without it the
/// only way to move forty pieces of flint out of a chest was forty
/// taps -- and "a mechanic should create a decision, not a chore"
/// is the rule this game settles arguments with.
#[test]
fn a_finger_already_on_the_glass_makes_the_next_tap_move_the_whole_stack() {
    let mut pointer = Pointer::default();
    // The modifier lands first, the way a hand reaches for shift.
    pointer.handle(phone(), 1, TouchPhase::Started, 300.0, 900.0, moment(0));
    pointer.handle(phone(), 2, TouchPhase::Started, 1400.0, 500.0, moment(120));
    assert_eq!(
        pointer.handle(phone(), 2, TouchPhase::Ended, 1402.0, 501.0, moment(200)),
        Gesture::Tapped(Chord::Quick),
    );
    // ...and the hand that was holding it is not a second click.
    assert_eq!(
        pointer.handle(phone(), 1, TouchPhase::Ended, 300.0, 900.0, moment(260)),
        Gesture::Nothing,
        "the modifier finger clicked as well, so one gesture did two things",
    );
}

/// A modifier that is still down modifies the next tap too.
///
/// The point of holding it rather than tapping it: unloading a
/// chest is a run of these, and a modifier that had to be renewed
/// between every one would be the chore back again in a new shape.
#[test]
fn the_modifier_finger_keeps_modifying_until_it_leaves() {
    let mut pointer = Pointer::default();
    pointer.handle(phone(), 1, TouchPhase::Started, 300.0, 900.0, moment(0));
    for (finger, at) in [(2, 120u64), (3, 400), (4, 700)] {
        pointer.handle(phone(), finger, TouchPhase::Started, 1400.0, 500.0, moment(at));
        assert_eq!(
            pointer.handle(phone(), finger, TouchPhase::Ended, 1400.0, 500.0, moment(at + 80)),
            Gesture::Tapped(Chord::Quick),
            "tap {finger} was not modified",
        );
    }
}

/// Lifting the modifier first is a change of mind, not a click.
///
/// **Where the click would have landed is the whole argument.** The
/// modifier finger is resting wherever it fell -- for a right-handed
/// player, off the panel entirely, which is where "cancel" and
/// "close" live on every screen in this game. A rule that let the
/// elder finger click would put a cancel under a thumb that was
/// only being a modifier.
///
/// The younger one is still on the glass and still on whatever it
/// was pointing at, so it stays live and its own lift is an
/// ordinary press.
#[test]
fn lifting_the_modifier_first_presses_nothing_and_leaves_the_other_finger_working() {
    let mut pointer = Pointer::default();
    pointer.handle(phone(), 1, TouchPhase::Started, 300.0, 900.0, moment(0));
    pointer.handle(phone(), 2, TouchPhase::Started, 1400.0, 500.0, moment(120));
    assert_eq!(
        pointer.handle(phone(), 1, TouchPhase::Ended, 300.0, 900.0, moment(200)),
        Gesture::Nothing,
    );
    assert_eq!(
        pointer.handle(phone(), 2, TouchPhase::Ended, 1400.0, 500.0, moment(300)),
        Gesture::Tapped(Chord::Plain),
        "the finger that was left could no longer press anything",
    );
}

/// A finger that rests and then lifts is the other mouse button.
///
/// Half of one stack rather than all of it: the right button, which
/// a phone has no way of naming otherwise. Half a second, because
/// that is what Android has called a long press since there were
/// Androids, and an ordinary tap has to stay an ordinary tap.
#[test]
fn a_finger_that_rests_before_it_lifts_is_the_other_button() {
    for (held_for, expected) in [
        (90u64, Chord::Plain),
        (200, Chord::Plain),
        (499, Chord::Plain),
        (500, Chord::Secondary),
        (900, Chord::Secondary),
    ] {
        let mut pointer = Pointer::default();
        pointer.handle(phone(), 1, TouchPhase::Started, 1400.0, 500.0, moment(0));
        assert_eq!(
            pointer.handle(phone(), 1, TouchPhase::Ended, 1403.0, 498.0, moment(held_for)),
            Gesture::Tapped(expected),
            "a press held for {held_for} ms",
        );
    }
}

/// A palm landing during a scroll can neither modify nor press.
///
/// The rule that was already here -- a second finger cannot steal a
/// drag in progress -- said nothing about a second finger that
/// *is* the drag's undoing. Now that a second finger means
/// something, the palm has to be refused twice: it must not become
/// a modifier, and its own lift must not become the press that the
/// scroll was never going to be.
#[test]
fn a_palm_landing_during_a_scroll_neither_modifies_nor_presses() {
    let mut pointer = Pointer::default();
    pointer.handle(phone(), 1, TouchPhase::Started, 600.0, 900.0, moment(0));
    pointer.handle(phone(), 1, TouchPhase::Moved, 600.0, 400.0, moment(100));
    pointer.handle(phone(), 2, TouchPhase::Started, 200.0, 200.0, moment(150));
    assert_eq!(
        pointer.handle(phone(), 2, TouchPhase::Ended, 200.0, 200.0, moment(200)),
        Gesture::Nothing,
        "the palm pressed something at the end of a scroll",
    );
    assert_eq!(
        pointer.handle(phone(), 1, TouchPhase::Ended, 600.0, 400.0, moment(260)),
        Gesture::Nothing,
    );
}

/// A modifier finger does not scroll the list as well.
///
/// Two fingers each handing out lines would move a list twice as far
/// as either of them travelled, which is a list that outruns the
/// hand on it.
#[test]
fn only_one_of_two_fingers_scrolls() {
    let mut pointer = Pointer::default();
    pointer.handle(phone(), 1, TouchPhase::Started, 600.0, 900.0, moment(0));
    pointer.handle(phone(), 2, TouchPhase::Started, 900.0, 900.0, moment(50));
    let mut lines = 0.0;
    for (finger, y) in [(1, 800.0f32), (2, 800.0), (1, 700.0), (2, 700.0)] {
        if let Gesture::Scrolled(by) =
            pointer.handle(phone(), finger, TouchPhase::Moved, 600.0, y, moment(100))
        {
            lines += by;
        }
    }
    // The first finger travelled two hundred pixels, which at this
    // size is three lines. Had the second been listened to as well
    // it would be six.
    let short = phone().shorter() as f32;
    let expected = (-200.0f32 / (SCROLL_LINE * short)).trunc();
    assert_eq!(lines, expected, "both fingers scrolled the same list");
}

// ---- the wheel ----

/// Which slot opens the wheel in the arrangement the game ships.
fn hub_slot() -> Slot {
    let arrangement = crate::settings::TouchLayout::default();
    (0..crate::settings::TouchLayout::BUTTONS)
        .find(|slot| matches!(arrangement.buttons[*slot].emits, crate::settings::Emits::More))
        .expect("the shipped arrangement has a wheel")
}

/// ...and which slots are inside it.
fn member_slots() -> Vec<Slot> {
    let arrangement = crate::settings::TouchLayout::default();
    (0..crate::settings::TouchLayout::BUTTONS)
        .filter(|slot| arrangement.buttons[*slot].in_wheel)
        .collect()
}

/// A shut wheel is not a set of invisible buttons.
///
/// The failure this exists for is the one the arrangement is laid
/// out to avoid in the first place: a thumb swinging for the look
/// area opening the chat box. A member that were hit-tested while
/// it is not drawn would be exactly that, and worse, because there
/// would be nothing on the glass to explain it.
#[test]
fn a_shut_wheel_has_nothing_on_the_glass_to_press() {
    let shut = Layout::for_size(phone(), crate::settings::TouchLayout::default(), 1.5, false);
    for slot in member_slots() {
        assert!(!shut.buttons[slot].shown, "member {slot} is drawn with the wheel shut");
        let (x, y) = shut.buttons[slot].centre;
        assert_ne!(
            shut.button_at(x, y),
            Some(slot),
            "member {slot} answered a touch through a shut wheel",
        );
    }
}

/// ...and an open one is pressable exactly where it is drawn.
///
/// The inverse of the drawing, which is the rule this whole
/// interface is held to: `hud::touch_controls` draws every button
/// the layout says is shown, at the box the layout gives it, so
/// this is the same rectangle from the other side.
#[test]
fn every_button_the_open_wheel_puts_out_is_pressed_where_it_is_drawn() {
    let open = Layout::for_size(phone(), crate::settings::TouchLayout::default(), 1.5, true);
    let members = member_slots();
    assert!(members.len() > 1, "a wheel of one is not a wheel");
    for slot in &members {
        assert!(open.buttons[*slot].shown);
        let (x, y) = open.buttons[*slot].centre;
        assert_eq!(open.button_at(x, y), Some(*slot));
    }
    // ...and the members do not sit on top of one another or on the
    // hub, which is what an arc that is too small looks like.
    let mut all = members.clone();
    all.push(hub_slot());
    for (index, a) in all.iter().enumerate() {
        for b in &all[index + 1..] {
            let (one, two) = (&open.buttons[*a], &open.buttons[*b]);
            let apart_x = (one.centre.0 - two.centre.0).abs() - (one.half.0 + two.half.0);
            let apart_y = (one.centre.1 - two.centre.1).abs() - (one.half.1 + two.half.1);
            assert!(
                apart_x > 0.0 || apart_y > 0.0,
                "wheel buttons {a} and {b} overlap: {one:?} against {two:?}",
            );
        }
    }
}

/// Pressing the `...` button opens the wheel and pressing it again
/// puts it away.
///
/// On the press rather than on the lift, because everything else on
/// this glass happens when the thumb lands, and one control that
/// waits for the lift is one control that feels broken.
#[test]
fn the_wheel_opens_under_the_thumb_that_asked_for_it() {
    let mut touch = controls();
    let hub = hub_slot();
    let (x, y) = touch.layout.buttons[hub].centre;

    assert_eq!(touch.handle(1, TouchPhase::Started, x, y, moment(0)), Hit::Pressed(hub));
    assert!(touch.wheel_open, "the wheel did not open");
    for slot in member_slots() {
        assert!(touch.layout.buttons[slot].shown, "member {slot} stayed away");
    }
    touch.handle(1, TouchPhase::Ended, x, y, moment(80));
    assert!(touch.wheel_open, "the wheel shut again when the thumb left it");

    touch.handle(2, TouchPhase::Started, x, y, moment(400));
    assert!(!touch.wheel_open, "a second press did not put the wheel away");
}

/// Choosing something from the wheel puts the wheel away.
///
/// On the lift and not on the press, so the button is still there,
/// and still drawn as held, for as long as the thumb is on it --
/// a control that vanishes underneath the finger pressing it gives
/// no sign that it was pressed at all.
#[test]
fn choosing_from_the_wheel_shuts_it_when_the_thumb_lifts() {
    let mut touch = controls();
    let hub = hub_slot();
    let member = member_slots()[0];
    let (hx, hy) = touch.layout.buttons[hub].centre;
    touch.handle(1, TouchPhase::Started, hx, hy, moment(0));
    touch.handle(1, TouchPhase::Ended, hx, hy, moment(80));

    let (mx, my) = touch.layout.buttons[member].centre;
    assert_eq!(
        touch.handle(2, TouchPhase::Started, mx, my, moment(200)),
        Hit::Pressed(member),
    );
    assert!(touch.wheel_open, "the wheel went away under the thumb pressing it");
    assert_eq!(
        touch.handle(2, TouchPhase::Ended, mx, my, moment(280)),
        Hit::Released(member),
        "the key the member emulates was never released",
    );
    assert!(!touch.wheel_open, "the wheel stayed open after a choice was made");
}

/// A touch beside an open wheel puts it away and does nothing else.
///
/// Dismissing is what a finger outside an open menu means on every
/// phone there is. Doing nothing else with the same touch is the
/// part worth stating: the wheel sits over the look area, so a
/// dismissal that also counted as a tap there would put a block in
/// a wall the player never meant to build.
#[test]
fn a_touch_beside_an_open_wheel_dismisses_it_and_places_nothing() {
    let mut touch = controls();
    let hub = hub_slot();
    let (hx, hy) = touch.layout.buttons[hub].centre;
    touch.handle(1, TouchPhase::Started, hx, hy, moment(0));
    touch.handle(1, TouchPhase::Ended, hx, hy, moment(80));
    assert!(touch.wheel_open);

    let (x, y) = empty_look_spot(&touch);
    touch.handle(2, TouchPhase::Started, x, y, moment(200));
    assert!(!touch.wheel_open, "the wheel ignored a touch beside it");
    assert!(!touch.is_mining(moment(900)), "the dismissal started mining");
    touch.handle(2, TouchPhase::Ended, x, y, moment(950));
    assert!(!touch.take_place(), "the dismissal put a block down");
}

/// A screen opening takes the wheel with it.
///
/// A player who opens their pack and comes back to a wheel they
/// left out two minutes ago has been handed a control they did not
/// choose, sitting where they are about to aim.
#[test]
fn the_wheel_does_not_survive_the_world_losing_the_glass() {
    let mut touch = controls();
    let hub = hub_slot();
    let (hx, hy) = touch.layout.buttons[hub].centre;
    touch.handle(1, TouchPhase::Started, hx, hy, moment(0));
    assert!(touch.wheel_open);
    touch.release_all();
    assert!(!touch.wheel_open);
    for slot in member_slots() {
        assert!(!touch.layout.buttons[slot].shown);
    }
}

/// A thumb that slides off a button lets go of the key it was
/// holding.
///
/// **The release used to be dropped on the floor here**, and the
/// bug was the one `Hit::Released` exists to prevent, one level
/// further in: the slot came out of `held` and nothing was
/// returned, so the key the button emulates was never released. A
/// thumb that pressed JUMP and slid off towards the stick left
/// SPACE down for the rest of the session.
#[test]
fn a_thumb_sliding_off_a_button_reports_letting_go_of_it() {
    let mut touch = controls();
    let (bx, by) = touch.layout.buttons[0].centre;
    touch.handle(1, TouchPhase::Started, bx, by, moment(0));
    // Somewhere that is on no button at all, found rather than
    // guessed: the first version of this slid straight up and
    // landed on the wheel, which is a finger that moved from one
    // button to another and is not what this is about.
    let (ax, ay) = empty_look_spot(&touch);
    assert_eq!(
        touch.handle(1, TouchPhase::Moved, ax, ay, moment(60)),
        Hit::Released(0),
        "the button stopped being held and nobody was told",
    );
    assert!(!touch.is_held(0));
}

#[test]
fn the_controls_stay_on_screen_whatever_the_shape() {
    // A phone is not one aspect ratio. Every control has to be
    // somewhere a thumb can reach and the glass actually is.
    for ((w, h), wheel_open) in [(2400, 1080), (1080, 2400), (1280, 720), (2960, 1440)]
        .into_iter()
        .flat_map(|shape| [(shape, false), (shape, true)])
    {
        let layout = Layout::for_size(
            Size::new(w, h),
            crate::settings::TouchLayout::default(),
            1.5,
            wheel_open,
        );
        let (fw, fh) = (w as f32, h as f32);
        let on_screen = |(x, y): (f32, f32), r: f32| {
            x - r >= 0.0 && y - r >= 0.0 && x + r <= fw && y + r <= fh
        };
        assert!(
            on_screen(layout.stick.centre, layout.stick.radius()),
            "stick off screen at {w}x{h}",
        );
        for (index, button) in layout.buttons.iter().enumerate() {
            assert!(
                on_screen(button.centre, button.radius()),
                "button {index} off screen at {w}x{h}",
            );
        }
    }
}

/// Was `the_dig_up_button_is_on_the_glass_only_at_a_plant_crowds_nothing_and_is_pressed_where_it_is_drawn`,
/// and went red the day the bow and the dig were merged in beside each
/// other: the dig's button had been moved to the top corner under the
/// wheel to get out of the bow's way, and at 1280x720 and INTERFACE SIZE
/// 2.0 it crowded PACK there. The same promises, made now of the one
/// button in both its roles -- with SHIELD on the glass beside it, which
/// is the button it would crowd if anything did.
#[test]
fn the_act_button_is_on_the_glass_only_as_the_bow_or_the_dig_crowds_nothing_and_is_pressed_where_it_is_drawn() {
    use crate::settings::{Emits, TouchLayout};
    let arrangement = TouchLayout::default();
    let slot = (0..TouchLayout::BUTTONS)
        .find(|&i| arrangement.buttons[i].emits == Emits::Act)
        .expect("the arrangement ships no act button");
    for (w, h) in [(2712, 1220), (2400, 1080), (1080, 2400), (1280, 720), (2960, 1440)] {
        let size = Size::new(w, h);
        let short = w.min(h) as f32;
        for scale in [1.0f32, 1.5, 2.0] {
            let off = Layout::for_size_in(size, arrangement, scale, false, ActOnGlass::Off);
            assert!(!off.buttons[slot].shown, "{w}x{h} at {scale}: the act button stood there with nothing to draw or dig");
            assert_eq!(off.button_at(off.buttons[slot].centre.0, off.buttons[slot].centre.1), None, "{w}x{h} at {scale}: the act button is off the glass and still pressed");
            for role in [ActOnGlass::Bow, ActOnGlass::Uproot] {
                let here = Layout::for_size_in(size, arrangement, scale, false, role);
                let button = here.buttons[slot];
                assert!(button.shown, "{w}x{h} at {scale}: the act button did not come as {role:?}");
                assert!(
                    button.half.0 * 2.0 >= short * crate::ui::widgets::FINGER_SIDE,
                    "{w}x{h} at {scale}: the act button is narrower than a finger"
                );
                for (other, placed) in here.buttons.iter().enumerate() {
                    if other != slot && placed.shown {
                        assert!(
                            !crowds(&button, placed, short),
                            "{w}x{h} at {scale}: the act button as {role:?} crowds {:?}",
                            placed.emits
                        );
                    }
                }
                assert!(!crowds(&button, &here.stick, short), "{w}x{h} at {scale}: the act button crowds the stick");
                // Pressed where it is drawn: its middle, and each edge a hair in.
                let (cx, cy) = button.centre;
                let (hx, hy) = button.half;
                for (x, y) in [(cx, cy), (cx - hx + 1.0, cy), (cx + hx - 1.0, cy), (cx, cy - hy + 1.0), (cx, cy + hy - 1.0)] {
                    assert_eq!(here.button_at(x, y), Some(slot), "{w}x{h} at {scale}: a thumb at ({x}, {y}) on the drawn button missed it");
                }
            }
        }
    }
    // ...and the glass follows what is aimed at, at once.
    let mut touch = Touch::default();
    touch.resize(phone(), arrangement, 1.0);
    assert!(!touch.layout().buttons[slot].shown);
    touch.set_uproot_here(true);
    assert!(touch.layout().buttons[slot].shown, "the button did not come the frame the plant was aimed at");
    let (cx, cy) = touch.layout().buttons[slot].centre;
    assert_eq!(touch.handle(3, TouchPhase::Started, cx, cy, std::time::Instant::now()), Hit::Pressed(slot));
    assert!(touch.is_uprooting());
    // The plant comes up: the held thumb stops counting -- it does not go
    // on into the turf -- and the button stays under it, as DIG UP, until
    // it lifts.
    touch.set_uproot_here(false);
    assert!(!touch.is_uprooting(), "a held thumb went on digging after the plant was gone");
    assert!(touch.layout().buttons[slot].shown, "the button went out from under the thumb holding it");
    assert_eq!(touch.layout().act(), ActOnGlass::Uproot);
    assert_eq!(touch.handle(3, TouchPhase::Ended, cx, cy, std::time::Instant::now()), Hit::Released(slot));
    assert!(!touch.layout().buttons[slot].shown, "the button stayed with nothing to dig after the thumb lifted");
}

#[test]
fn the_act_button_is_the_bow_with_a_bow_the_dig_at_a_plant_and_off_the_glass_with_neither() {
    use crate::settings::Emits;
    use crate::ui::lang::Language;
    let slot = slot_of(Emits::Act);
    // (bow in the hand, crosshair on a plant) -> what the button is.
    for (bow, plant, role) in [
        (true, true, ActOnGlass::Bow),
        (true, false, ActOnGlass::Bow),
        (false, true, ActOnGlass::Uproot),
        (false, false, ActOnGlass::Off),
    ] {
        let mut touch = controls();
        touch.set_holding(Holding { shield: false, bow, throw: false, no_book: false, riding: false });
        touch.set_uproot_here(plant);
        let said = format!("bow {bow}, plant {plant}");
        assert_eq!(touch.act_now(), role, "{said}");
        assert_eq!(touch.layout().act(), role, "{said}: laid out as another role than it is");
        let button = touch.layout().buttons[slot];
        assert_eq!(button.shown, role != ActOnGlass::Off, "{said}: shown wrong");
        let label = Emits::Act.label_as(touch.layout().act(), Language::English);
        match role {
            ActOnGlass::Bow => assert_eq!(label, "BOW", "{said}"),
            ActOnGlass::Uproot => assert_eq!(label, "DIG UP", "{said}"),
            _ => {}
        }
        if role == ActOnGlass::Off {
            assert_ne!(touch.handle(1, TouchPhase::Started, button.centre.0, button.centre.1, moment(0)), Hit::Pressed(slot), "{said}: pressed off the glass");
            continue;
        }
        assert_eq!(touch.handle(1, TouchPhase::Started, button.centre.0, button.centre.1, moment(0)), Hit::Pressed(slot), "{said}");
        assert_eq!(touch.is_drawing(), role == ActOnGlass::Bow, "{said}: drawing wrong");
        assert_eq!(touch.is_uprooting(), role == ActOnGlass::Uproot, "{said}: digging wrong");
        assert_eq!(touch.handle(1, TouchPhase::Ended, button.centre.0, button.centre.1, moment(100)), Hit::Released(slot));
        assert!(!touch.is_drawing() && !touch.is_uprooting(), "{said}: still acting after the lift");
    }
}

#[test]
fn the_act_button_is_the_rein_in_the_saddle_and_the_bags_at_a_laden_horse_and_the_bow_before_both() {
    // The order: the bow, the horse, the plant.
    for (bow, horse, plant, role) in [
        (true, HorseAtHand::Riding, true, ActOnGlass::Bow),
        (false, HorseAtHand::Riding, true, ActOnGlass::Rein),
        (false, HorseAtHand::Bags, true, ActOnGlass::Bags),
        (false, HorseAtHand::None, true, ActOnGlass::Uproot),
        (false, HorseAtHand::None, false, ActOnGlass::Off),
    ] {
        assert_eq!(act_for(bow, horse, false, plant, false), role, "bow {bow}, horse {horse:?}, plant {plant}");
        // ...and a stone in the hand changes none of them.
        if role != ActOnGlass::Off {
            assert_eq!(act_for(bow, horse, false, plant, true), role, "a stone in the hand took the {role:?}");
        }
    }
    // On the glass and held as the rein for as long as the thumb is on it.
    let mut touch = Touch::default();
    touch.resize(Size::new(2400, 1080), crate::settings::TouchLayout::default(), 1.0);
    touch.set_horse_here(HorseAtHand::Riding);
    let slot = touch.layout().buttons.iter().position(|b| b.emits == crate::settings::Emits::Act).expect("an act button");
    let button = touch.layout().buttons[slot];
    assert!(button.shown, "no rein on the glass in the saddle");
    let t0 = std::time::Instant::now();
    assert_eq!(touch.handle(1, TouchPhase::Started, button.centre.0, button.centre.1, t0), Hit::Pressed(slot));
    assert!(touch.is_reining(), "a thumb on REIN is not reining");
    touch.handle(1, TouchPhase::Ended, button.centre.0, button.centre.1, t0);
    assert!(!touch.is_reining(), "the rein outlived the thumb");
}

#[test]
fn the_act_button_keeps_the_role_it_was_pressed_in_until_the_thumb_lifts() {
    use crate::settings::Emits;
    let slot = slot_of(Emits::Act);
    // Drawn, then swung across a fern: still the bow, still aiming.
    let mut touch = controls();
    touch.set_holding(Holding { shield: false, bow: true, throw: false, no_book: false, riding: false });
    let at = touch.layout().buttons[slot].centre;
    assert_eq!(touch.handle(1, TouchPhase::Started, at.0, at.1, moment(0)), Hit::Pressed(slot));
    touch.set_uproot_here(true);
    // ...and even the bow going back into the pack under the thumb does
    // not make the held draw a dig.
    touch.set_holding(Holding::default());
    assert_eq!(touch.act_now(), ActOnGlass::Bow, "a held draw became something else");
    assert_eq!(touch.layout().act(), ActOnGlass::Bow, "the label changed under the thumb");
    assert!(touch.is_drawing());
    assert!(!touch.is_uprooting(), "a draw swung across a fern dug it up");
    let _ = touch.take_look_delta();
    assert_eq!(touch.handle(1, TouchPhase::Moved, at.0 - 200.0, at.1, moment(100)), Hit::Nothing, "the draw let go when it was slid");
    assert!(touch.take_look_delta().0 < -150.0, "the held draw stopped aiming");
    // Lifted: now it is what is at hand -- the dig, at the fern.
    assert_eq!(touch.handle(1, TouchPhase::Ended, at.0 - 200.0, at.1, moment(200)), Hit::Released(slot));
    assert_eq!(touch.act_now(), ActOnGlass::Uproot);
    assert_eq!(touch.layout().act(), ActOnGlass::Uproot);

    // Pressed as the dig, a bow taken into the hand does not make it a
    // draw; and the dig, slid off, lets go like any other button.
    let mut touch = controls();
    touch.set_uproot_here(true);
    let at = touch.layout().buttons[slot].centre;
    assert_eq!(touch.handle(2, TouchPhase::Started, at.0, at.1, moment(0)), Hit::Pressed(slot));
    touch.set_holding(Holding { shield: false, bow: true, throw: false, no_book: false, riding: false });
    assert_eq!(touch.act_now(), ActOnGlass::Uproot);
    assert!(!touch.is_drawing(), "a held dig became a draw");
    assert!(touch.is_uprooting());
    let (lx, ly) = empty_look_spot(&touch);
    assert_eq!(touch.handle(2, TouchPhase::Moved, lx, ly, moment(100)), Hit::Released(slot), "a dig slid off was not let go");
    assert_eq!(touch.act_now(), ActOnGlass::Bow, "the role did not follow the hands once the thumb was off");
    assert_eq!(touch.layout().act(), ActOnGlass::Bow);
}

/// **A thing lying in the crosshair: PICK UP**, after the bow and the horse
/// and before the plant and the throw (`act_for` says why each), and gone
/// from the glass the moment there is nothing to take.
#[test]
fn a_thing_lying_in_the_crosshair_puts_pick_up_on_the_act_button_before_the_plant_and_the_throw() {
    // (bow, horse, thing lying, plant, stone in the hand) -> the role.
    for (bow, horse, lying, plant, throw, role) in [
        (true, HorseAtHand::None, true, false, false, ActOnGlass::Bow),
        (false, HorseAtHand::Riding, true, false, false, ActOnGlass::Rein),
        (false, HorseAtHand::Bags, true, false, false, ActOnGlass::Bags),
        (false, HorseAtHand::None, true, true, false, ActOnGlass::PickUp),
        (false, HorseAtHand::None, true, false, true, ActOnGlass::PickUp),
        (false, HorseAtHand::None, false, true, true, ActOnGlass::Uproot),
    ] {
        assert_eq!(act_for(bow, horse, lying, plant, throw), role, "bow {bow}, horse {horse:?}, lying {lying}, plant {plant}, throw {throw}");
    }
    let mut touch = Touch::default();
    touch.resize(Size::new(2400, 1080), crate::settings::TouchLayout::default(), 1.0);
    let slot = touch.layout().buttons.iter().position(|b| b.emits == crate::settings::Emits::Act).expect("an act button");
    assert!(!touch.layout().buttons[slot].shown, "the act button stood on the glass with nothing at hand");
    touch.set_pick_up_here(true);
    let button = touch.layout().buttons[slot];
    assert!(button.shown, "no PICK UP on the glass with a thing in the crosshair");
    for language in crate::ui::lang::Language::ALL.iter().copied() {
        assert_eq!(button.emits.label_as(touch.layout().act(), language), language.text(crate::ui::lang::Msg::ThumbPickUp));
    }
    touch.set_pick_up_here(false);
    assert!(!touch.layout().buttons[slot].shown, "PICK UP stayed on the glass with nothing to take");
}

#[test]
fn a_stone_in_the_hand_puts_throw_on_the_act_button_and_a_thumb_on_it_is_throwing() {
    let mut touch = Touch::default();
    touch.resize(Size::new(2400, 1080), crate::settings::TouchLayout::default(), 1.0);
    let slot = touch.layout().buttons.iter().position(|b| b.emits == crate::settings::Emits::Act).expect("an act button");
    touch.set_holding(Holding { shield: false, bow: false, throw: false, no_book: false, riding: false });
    assert!(!touch.layout().buttons[slot].shown, "the act button stood on the glass with nothing in the hand");
    touch.set_holding(Holding { shield: false, bow: false, throw: true, no_book: false, riding: false });
    let button = touch.layout().buttons[slot];
    assert!(button.shown, "no THROW on the glass with a stone in the hand");
    assert_eq!(touch.act_now(), ActOnGlass::Throw);
    assert_eq!(
        button.emits.label_as(touch.act_now(), crate::ui::lang::Language::Russian),
        crate::ui::lang::Language::Russian.text(crate::ui::lang::Msg::ThumbThrow)
    );
    assert_eq!(touch.handle(1, TouchPhase::Started, button.centre.0, button.centre.1, moment(0)), Hit::Pressed(slot));
    assert!(touch.is_throwing(), "a thumb on THROW is not throwing");
    assert!(!touch.is_drawing());
    touch.handle(1, TouchPhase::Ended, button.centre.0, button.centre.1, moment(100));
    assert!(!touch.is_throwing(), "the throw outlived the thumb");
}

// ---- the stick's corner of the glass ----

/// The top of the stick's side turns the camera rather than walking.
///
/// **The zone used to be the whole half opposite the camera**, top to
/// bottom, so a thumb reaching up the left edge to look round walked
/// instead. The zone is the low corner now (`Layout::is_stick_zone`), and
/// above it is the camera's.
#[test]
fn the_top_of_the_stick_side_turns_the_camera_rather_than_walking() {
    let mut touch = controls();
    let (w, h) = (2400.0, 1080.0);
    let (x, y) = (w * 0.25, h * 0.15);
    assert_eq!(touch.layout.button_at(x, y), None, "the fixture landed on a button");
    touch.handle(1, TouchPhase::Started, x, y, moment(0));
    touch.handle(1, TouchPhase::Moved, x + 200.0, y, moment(20));
    assert_eq!(touch.stick(), (0.0, 0.0), "a thumb at the top of the left walked");
    assert!(touch.take_look_delta().0 > 100.0, "...and did not turn the camera");
}

/// Anywhere low on the stick's side walks, from where the thumb landed --
/// the ring in the corner is not where walking has to start.
#[test]
fn a_thumb_anywhere_low_on_the_stick_side_walks_from_where_it_landed() {
    let (w, h) = (2400.0, 1080.0);
    for (x, y) in [(w * 0.45, h * 0.9), (w * 0.3, h * 0.5), (w * 0.05, h * 0.98)] {
        let mut touch = controls();
        assert_eq!(touch.layout.button_at(x, y), None, "the fixture at {x},{y} landed on a button");
        touch.handle(1, TouchPhase::Started, x, y, moment(0));
        assert_eq!(
            touch.stick_thumb(),
            Some(StickThumb { origin: (x, y), at: (x, y) }),
            "a thumb at {x},{y} did not start the stick under itself",
        );
        let push = touch.layout.stick.radius();
        touch.handle(1, TouchPhase::Moved, x, y - push, moment(20));
        assert!(touch.stick().1 > 0.5, "a push up from {x},{y} did not walk forward");
    }
}

/// A stick the player carried to the right takes its corner with it, so a
/// left-handed arrangement walks under the right thumb and looks with the
/// left.
#[test]
fn a_stick_moved_to_the_other_side_takes_its_corner_with_it() {
    let mut arrangement = crate::settings::TouchLayout::default();
    arrangement.stick.corner = crate::settings::Corner::BottomRight;
    let mut touch = Touch::default();
    touch.resize(Size::new(2400, 1080), arrangement, 1.5);
    let right = (2400.0 * 0.6, 1080.0 * 0.85);
    let left = (2400.0 * 0.2, 1080.0 * 0.85);
    assert_eq!(touch.layout.button_at(right.0, right.1), None);
    assert_eq!(touch.layout.button_at(left.0, left.1), None);
    touch.handle(1, TouchPhase::Started, right.0, right.1, moment(0));
    assert!(touch.stick_thumb().is_some(), "the low right did not walk with the stick on the right");
    touch.handle(2, TouchPhase::Started, left.0, left.1, moment(0));
    touch.handle(2, TouchPhase::Moved, left.0 + 200.0, left.1, moment(20));
    assert!(touch.take_look_delta().0 > 100.0, "the low left did not turn the camera");
}

/// The walking thumb landing does not shut the wheel the other thumb is
/// reaching for.
///
/// **It used to**, as "a touch outside the menu": a player opened `...`,
/// adjusted their stride, and the CHAT their other thumb was on its way to
/// vanished -- so the tap landed in the look area and put a block down. A
/// button that had been pressed, and then taken away.
#[test]
fn a_walking_thumb_landing_does_not_shut_the_wheel_the_other_thumb_is_reaching_for() {
    let mut touch = controls();
    let hub = hub_slot();
    let (hx, hy) = touch.layout.buttons[hub].centre;
    touch.handle(1, TouchPhase::Started, hx, hy, moment(0));
    touch.handle(1, TouchPhase::Ended, hx, hy, moment(80));
    assert!(touch.wheel_open);

    touch.handle(2, TouchPhase::Started, 2400.0 * 0.3, 1080.0 * 0.8, moment(150));
    assert!(touch.wheel_open, "the walking thumb shut the wheel");
    assert!(touch.stick_thumb().is_some(), "...or did not walk");

    // MENU's slot, not CHAT's: CHAT's key goes down on the lift, so a tap
    // can still become a whistle (`WHISTLE_HOLD`).
    let member = member_slots()[0];
    let (mx, my) = touch.layout.buttons[member].centre;
    assert_eq!(
        touch.handle(3, TouchPhase::Started, mx, my, moment(300)),
        Hit::Pressed(member),
        "the button the other thumb reached for was not there",
    );
    touch.handle(3, TouchPhase::Ended, mx, my, moment(380));
    assert!(!touch.take_place(), "the reach put a block down");
}

/// A finger landing under a number the camera still holds is a new finger.
///
/// The phone numbers fingers lowest-free-first, so a number still held
/// means the old finger's lift went elsewhere. Kept, it made the look area
/// "busy" for good -- one finger at a time is its rule -- and the next tap,
/// the one that opens a workbench, came to nothing.
#[test]
fn a_finger_landing_under_a_number_the_camera_still_holds_is_a_new_finger() {
    let mut touch = controls();
    let (x, y) = empty_look_spot(&touch);
    touch.handle(1, TouchPhase::Started, x, y, moment(0));
    touch.handle(1, TouchPhase::Moved, x + 300.0, y, moment(30));
    // Its lift never arrives. The next finger is given the same number.
    touch.handle(1, TouchPhase::Started, x, y, moment(500));
    touch.handle(1, TouchPhase::Ended, x, y, moment(580));
    assert!(touch.take_place(), "the tap on the workbench did nothing");
}

/// ...and the same on a screen: a number the pointer still holds belongs to
/// a finger whose lift went to the world.
#[test]
fn a_finger_landing_under_a_number_the_pointer_still_holds_is_a_new_finger() {
    let mut pointer = Pointer::default();
    pointer.handle(phone(), 0, TouchPhase::Started, 600.0, 900.0, moment(0));
    pointer.handle(phone(), 0, TouchPhase::Moved, 600.0, 500.0, moment(60));
    // The screen shut under it; it came up in the world.
    pointer.handle(phone(), 0, TouchPhase::Started, 1300.0, 600.0, moment(900));
    assert_eq!(
        pointer.handle(phone(), 0, TouchPhase::Ended, 1300.0, 600.0, moment(980)),
        Gesture::Tapped(Chord::Plain),
        "the first tap on the next screen did nothing",
    );
}

/// The thumb controls as `hud::touch_controls` draws them, reduced to the
/// numbers that tell one picture from another.
fn drawn_controls(touch: &Touch) -> Vec<u32> {
    let mut painter = crate::ui::widgets::Painter::new(crate::engine::texture::FontAtlas::for_size(32, 1_000));
    crate::ui::hud::touch_controls(
        &mut painter,
        touch.layout(),
        |slot| touch.is_held(slot),
        touch.stick_thumb(),
        crate::ui::lang::Language::English,
    );
    painter
        .into_vertices()
        .iter()
        .flat_map(|v| [v.position[0].to_bits(), v.position[1].to_bits(), v.tint[0].to_bits(), v.tint[3].to_bits()])
        .collect()
}

/// What the glass draws is never older than what it presses.
///
/// The interface is laid out again only when its key changes (`UiKey` in
/// `lib.rs`), and the thumb controls were not in it: a tap on `...` opened
/// the wheel under the finger -- MENU, CHAT and F3 out and answering -- and
/// the picture went on showing it shut until a jump happened to spend
/// stamina and move something that *was* on the key. Played here the way
/// the player played it, a step at a time, with the controls drawn after
/// each step: whenever the drawing moved, the key has to have moved too.
#[test]
fn whatever_changes_the_drawn_controls_changes_the_key_they_are_rebuilt_on() {
    let mut touch = controls();
    let hub = hub_slot();
    let menu = member_slots()[0];
    let jump = (0..crate::settings::TouchLayout::BUTTONS)
        .find(|&slot| touch.layout.buttons[slot].emits == crate::settings::Emits::Key(crate::platform::Key::Space))
        .expect("no JUMP on the glass");
    let stick = touch.layout.stick.centre;
    let press = |touch: &mut Touch, finger: TouchId, slot: Slot, phase: TouchPhase, ms: u64| {
        let (x, y) = touch.layout.buttons[slot].centre;
        touch.handle(finger, phase, x, y, moment(ms));
    };

    let mut picture = drawn_controls(&touch);
    let mut key = touch.ui_key();
    let mut check = |touch: &Touch, what: &str| {
        let (now_picture, now_key) = (drawn_controls(touch), touch.ui_key());
        assert!(
            now_picture == picture || now_key != key,
            "after \"{what}\" the controls look different and the interface would not be rebuilt for it",
        );
        (picture, key) = (now_picture, now_key);
    };
    press(&mut touch, 1, hub, TouchPhase::Started, 0);
    check(&touch, "the thumb lands on ...");
    press(&mut touch, 1, hub, TouchPhase::Ended, 80);
    check(&touch, "the thumb lifts off ...");
    press(&mut touch, 2, menu, TouchPhase::Started, 300);
    check(&touch, "the thumb lands on MENU");
    touch.release_all();
    check(&touch, "the pause menu takes the glass");
    press(&mut touch, 3, hub, TouchPhase::Started, 5_000);
    check(&touch, "... again, after the menu");
    press(&mut touch, 3, hub, TouchPhase::Ended, 5_080);
    check(&touch, "... let go");
    press(&mut touch, 4, jump, TouchPhase::Started, 6_000);
    check(&touch, "the thumb lands on JUMP");
    press(&mut touch, 4, jump, TouchPhase::Ended, 6_080);
    check(&touch, "JUMP let go");
    touch.handle(5, TouchPhase::Started, stick.0, stick.1, moment(7_000));
    check(&touch, "a thumb on the stick");
    touch.handle(5, TouchPhase::Moved, stick.0 + 40.0, stick.1 - 30.0, moment(7_050));
    check(&touch, "the stick pushed");
}

/// **A butcher's table the cleaver goes into or out of: CLEAVER**, after the
/// bow and the horse and before the thing lying, the plant and the throw
/// (`act_for_at` says why), and gone from the glass when the crosshair leaves
/// the table.
#[test]
fn a_table_the_cleaver_goes_into_puts_cleaver_on_the_act_button_after_the_bow_and_the_horse() {
    assert_eq!(act_for_at(false, HorseAtHand::None, true, true, true, true), ActOnGlass::Cleaver);
    assert_eq!(act_for_at(true, HorseAtHand::None, true, false, false, false), ActOnGlass::Bow);
    assert_eq!(act_for_at(false, HorseAtHand::Riding, true, false, false, false), ActOnGlass::Rein);
    assert_eq!(act_for_at(false, HorseAtHand::None, false, false, false, true), ActOnGlass::Throw, "no table took the throw away");
    let mut touch = Touch::default();
    touch.resize(Size::new(2400, 1080), crate::settings::TouchLayout::default(), 1.0);
    let slot = touch.layout().buttons.iter().position(|b| b.emits == crate::settings::Emits::Act).expect("an act button");
    touch.set_cleaver_here(true);
    let button = touch.layout().buttons[slot];
    assert!(button.shown, "no CLEAVER on the glass at the table");
    for language in crate::ui::lang::Language::ALL.iter().copied() {
        assert_eq!(button.emits.label_as(touch.layout().act(), language), language.text(crate::ui::lang::Msg::ThumbCleaver));
    }
    touch.set_cleaver_here(false);
    assert!(!touch.layout().buttons[slot].shown, "CLEAVER stayed on the glass away from the table");
}

/// A world that keeps no recipe book (`journal::Pages`) has no RECIPES on
/// the glass: a button that opens nothing is the dead MAP button again.
#[test]
fn recipes_leaves_the_glass_in_a_world_without_the_book() {
    let book = slot_of(crate::settings::Emits::Key(crate::platform::Key::KeyB));
    let mut touch = controls();
    touch.set_holding(Holding::default());
    assert!(touch.layout().buttons[book].shown, "RECIPES is not on the glass of a world with the book");
    touch.set_holding(Holding { no_book: true, ..Holding::default() });
    assert!(!touch.layout().buttons[book].shown, "RECIPES is on the glass of a world without the book");
}

/// **CHAT: a tap opens the box, a hold whistles** (`WHISTLE_HOLD`). The tap's
/// key goes down on the lift, so a hold never opens the box on its way to
/// the whistle; the whistle is taken once, and the lift after it sends
/// nothing.
#[test]
fn a_short_tap_on_chat_opens_the_chat_and_a_long_hold_whistles_instead() {
    use crate::settings::Emits;
    let mut touch = Touch::default();
    touch.resize(phone(), crate::settings::TouchLayout::default(), 1.5);
    let slot_of = |touch: &Touch, emits: Emits| touch.layout.buttons.iter().position(|b| b.emits == emits).expect("no such button");
    let open_the_wheel = |touch: &mut Touch, finger: u64, at: u64| {
        let hub = slot_of(touch, Emits::More);
        let (x, y) = touch.layout.buttons[hub].centre;
        touch.handle(finger, TouchPhase::Started, x, y, moment(at));
        touch.handle(finger, TouchPhase::Ended, x, y, moment(at));
    };
    let chat = slot_of(&touch, Emits::Key(crate::platform::Key::Enter));

    open_the_wheel(&mut touch, 1, 0);
    let (x, y) = touch.layout.buttons[chat].centre;
    assert_eq!(touch.handle(2, TouchPhase::Started, x, y, moment(10)), Hit::Nothing, "CHAT pressed its key as the thumb landed");
    assert!(!touch.take_whistle(moment(200)), "a fifth of a second on CHAT whistled");
    assert_eq!(touch.handle(2, TouchPhase::Ended, x, y, moment(200)), Hit::Pressed(chat), "a tap on CHAT did not open the box");

    open_the_wheel(&mut touch, 3, 1000);
    let (x, y) = touch.layout.buttons[chat].centre;
    assert_eq!(touch.handle(4, TouchPhase::Started, x, y, moment(1010)), Hit::Nothing);
    assert!(!touch.take_whistle(moment(1300)), "CHAT whistled before the half second");
    assert!(touch.take_whistle(moment(1520)), "CHAT held past the half second did not whistle");
    assert!(!touch.take_whistle(moment(1800)), "one hold whistled twice");
    assert_eq!(touch.whistle_hold(), Some((chat, true)), "the held button does not say it whistled");
    assert_eq!(touch.handle(4, TouchPhase::Ended, x, y, moment(1900)), Hit::Nothing, "the lift after a whistle opened the chat");
    assert_eq!(touch.whistle_hold(), None);
}

/// **CROUCH is on the glass on foot and off it in the saddle**, where the
/// act button is the rein.
#[test]
fn the_crouch_button_is_on_the_glass_on_foot_and_not_in_the_saddle() {
    let mut touch = Touch::default();
    touch.resize(phone(), crate::settings::TouchLayout::default(), 1.5);
    let crouch = touch.layout.buttons.iter().position(|b| b.emits == crate::settings::Emits::Crouch).expect("no CROUCH");
    assert!(touch.layout.buttons[crouch].shown, "CROUCH is not on the glass on foot");
    touch.set_holding(Holding { riding: true, ..Holding::default() });
    assert!(!touch.layout.buttons[crouch].shown, "CROUCH is on the glass in the saddle");
}

// ---- the player's own buttons (`settings::TouchLayout::custom`) ----

/// The shipped arrangement with as many of the player's own buttons as
/// `room_for` finds room for, up to `n`, each added the way the editor
/// adds one.
fn with_own_buttons(size: Size, scale: f32, n: usize) -> crate::settings::TouchLayout {
    use crate::settings::Emits;
    use crate::ui::keybinds::Action as Bind;
    let mut arrangement = crate::settings::TouchLayout::default();
    for bind in Bind::ALL.into_iter().take(n) {
        let Some(placement) = room_for(&arrangement, size, scale, size.height as f32 / 3.0, Emits::Bound(bind)) else {
            break;
        };
        arrangement.add_custom(placement).expect("a slot under the cap");
    }
    arrangement
}

/// **A new button of the player's own is put where it crowds nothing, on
/// every phone and at every interface size** -- all eight of them on the
/// phones this game is played on held sideways, as the cap promises
/// (`TouchLayout::CUSTOM`) -- and below the arrangement screen's own band,
/// where a control would be grabbed by the finger that meant DONE.
#[test]
fn every_new_button_of_the_players_own_crowds_nothing_and_stays_below_the_editors_band() {
    use crate::settings::TouchLayout;
    for size in [Size::new(1280, 720), Size::new(2400, 1080), Size::new(2712, 1220), Size::new(1080, 2400), Size::new(1024, 768)] {
        for scale in [1.0f32, 1.5, 2.0] {
            let said = format!("{}x{} at {scale}", size.width, size.height);
            let arrangement = with_own_buttons(size, scale, TouchLayout::CUSTOM);
            // A phone held sideways is 16:9 or longer; 4:3 is a desktop
            // window, where a mouse arranges and a keyboard has the keys.
            let a_phone_sideways = size.width as f32 / size.height as f32 >= 1.7;
            if a_phone_sideways && scale <= 1.5 {
                assert_eq!(arrangement.custom_count(), TouchLayout::CUSTOM, "{said}: only {} of the eight found room", arrangement.custom_count());
            }
            assert!(arrangement.custom_count() >= 1, "{said}: not even one button found room");
            let layout = Layout::for_arranging(size, arrangement, scale);
            let short = size.width.min(size.height) as f32;
            for slot in (TouchLayout::BUTTONS..TouchLayout::SLOTS).filter(|s| arrangement.is_custom(*s)) {
                let mine = layout.buttons[slot];
                assert!(mine.shown, "{said}: button {slot} is not on the glass");
                assert!(mine.centre.1 - mine.half.1 >= size.height as f32 / 3.0, "{said}: button {slot} is up in the editor's band");
                for other in layout.others_than(slot) {
                    assert!(!crowds(&other, &mine, short), "{said}: button {slot} at {:?} crowds {:?} at {:?}", mine.centre, other.emits, other.centre);
                }
            }
        }
    }
}

/// **The player's own button is a key: down when the thumb lands, up when
/// it lifts, and pressed over its whole face** -- through the same `Touch`
/// every shipped button goes through, with no case of its own.
#[test]
fn a_players_own_button_is_held_while_the_thumb_is_on_it_and_let_go_when_it_lifts() {
    use crate::settings::{Emits, TouchLayout};
    use crate::ui::keybinds::Action as Bind;
    let size = Size::new(2400, 1080);
    let arrangement = with_own_buttons(size, 1.5, 2);
    let mut touch = Touch::default();
    touch.resize(size, arrangement, 1.5);
    touch.set_holding(Holding::default());
    for (slot, bind) in [(TouchLayout::BUTTONS, Bind::Forward), (TouchLayout::BUTTONS + 1, Bind::Back)] {
        let button = touch.layout().buttons[slot];
        assert_eq!(button.emits, Emits::Bound(bind));
        assert!(button.shown, "{bind:?} is not on the glass in play");
        let (x, y) = button.centre;
        assert_eq!(touch.handle(7, TouchPhase::Started, x, y, moment(0)), Hit::Pressed(slot));
        assert!(touch.is_held(slot), "{bind:?} is not held while the thumb is on it");
        assert_eq!(touch.handle(7, TouchPhase::Ended, x, y, moment(400)), Hit::Released(slot));
        assert!(!touch.is_held(slot), "{bind:?} stayed down after the thumb lifted");
        for (fx, fy) in [(-0.9, -0.9), (0.9, -0.9), (-0.9, 0.9), (0.9, 0.9)] {
            let at = (x + fx * button.half.0, y + fy * button.half.1);
            assert_eq!(touch.layout().button_at(at.0, at.1), Some(slot), "a thumb at {at:?} on {bind:?}'s face presses something else");
        }
    }
}

/// Every face a drawing of the glass paints, as boxes in pixels: the
/// quads `hud::touch_controls` lays down, brought back from interface units
/// the way the cursor comes.
fn drawn_boxes(layout: &Layout) -> Vec<(f32, f32, f32, f32)> {
    let font = crate::engine::texture::FontAtlas::for_test();
    let mut painter = crate::ui::widgets::Painter::new(font);
    crate::ui::hud::touch_controls(&mut painter, layout, |_| false, None, crate::ui::lang::Language::English);
    let size = (layout.size.width, layout.size.height);
    painter
        .into_vertices()
        .chunks_exact(6)
        .map(|quad| {
            let (lo, hi) = quad.iter().fold(((f32::MAX, f32::MAX), (f32::MIN, f32::MIN)), |(lo, hi), v| {
                ((lo.0.min(v.position[0]), lo.1.min(v.position[1])), (hi.0.max(v.position[0]), hi.1.max(v.position[1])))
            });
            let (x0, y0) = crate::ui::widgets::ui_to_cursor((lo.0, hi.1), size, 1.0);
            let (x1, y1) = crate::ui::widgets::ui_to_cursor((hi.0, lo.1), size, 1.0);
            (x0, y0, x1, y1)
        })
        .collect()
}

/// **A button made bigger or smaller is pressed exactly where it is drawn**:
/// its face is a quad of the very box `button_at` asks first, to the pixel,
/// and a thumb on any corner of that face presses it -- at every step from
/// the smallest a finger allows to the largest there is.
#[test]
fn a_resized_button_is_pressed_exactly_where_its_face_is_drawn_at_every_step() {
    use crate::settings::{Emits, TouchLayout};
    for (w, h, density) in [(2712u32, 1220u32, 3.0f32), (1600, 720, 2.0)] {
        let size = Size::new(w, h);
        crate::ui::widgets::as_a_display(density, h, || {
            let mut arrangement = TouchLayout::default();
            let jump = arrangement.buttons.iter().position(|b| b.emits == Emits::Key(crate::platform::Key::Space)).expect("JUMP");
            // Down to the floor, then up to the top, checking each size.
            for bigger in [false, true] {
                for _ in 0..12 {
                    let layout = Layout::for_size(size, arrangement, 1.5, false);
                    let placed = layout.buttons[jump];
                    let face = (placed.centre.0 - placed.half.0, placed.centre.1 - placed.half.1, placed.centre.0 + placed.half.0, placed.centre.1 + placed.half.1);
                    let drawn = drawn_boxes(&layout).into_iter().any(|quad| {
                        (quad.0 - face.0).abs() < 0.5 && (quad.1 - face.1).abs() < 0.5 && (quad.2 - face.2).abs() < 0.5 && (quad.3 - face.3).abs() < 0.5
                    });
                    assert!(drawn, "{w}x{h}: JUMP at {:?} is pressed in a box nothing is drawn as", placed.half);
                    for (fx, fy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                        let at = (placed.centre.0 + fx * (placed.half.0 - 0.5), placed.centre.1 + fy * (placed.half.1 - 0.5));
                        assert_eq!(layout.button_at(at.0, at.1), Some(jump), "{w}x{h}: a corner of JUMP's face at {:?} presses something else", placed.half);
                    }
                    if !resize_in(&mut arrangement, jump, bigger, size, 1.5, &[]) {
                        break;
                    }
                }
            }
        });
    }
}

/// **SMALLER stops at a finger and BIGGER at the stick's size**, and neither
/// ever leaves the button drawn through another one.
#[test]
fn smaller_stops_at_a_finger_bigger_stops_at_the_stick_and_neither_crowds_a_neighbour() {
    use crate::settings::TouchLayout;
    for (w, h, density) in [(2712u32, 1220u32, 3.0f32), (1600, 720, 2.0)] {
        let size = Size::new(w, h);
        let short = w.min(h) as f32;
        crate::ui::widgets::as_a_display(density, h, || {
            for slot in 0..TouchLayout::BUTTONS {
                let mut arrangement = TouchLayout::default();
                if arrangement.buttons[slot].in_wheel {
                    continue;
                }
                for bigger in [false, true] {
                    for _ in 0..20 {
                        if !resize_in(&mut arrangement, slot, bigger, size, 1.5, &[]) {
                            break;
                        }
                        let placement = arrangement.placement(slot);
                        assert!(placement.width.min(placement.height) + 1e-4 >= smallest_side(size), "{w}x{h}: slot {slot} shrank under a finger");
                        assert!(placement.width.max(placement.height) <= LARGEST_BUTTON_SIDE + 1e-4, "{w}x{h}: slot {slot} grew past the stick");
                        let layout = Layout::for_arranging(size, arrangement, 1.5);
                        let mine = layout.buttons[slot];
                        for other in layout.others_than(slot) {
                            assert!(!crowds(&other, &mine, short), "{w}x{h}: slot {slot} grown to {:?} crowds {:?}", mine.half, other.emits);
                        }
                        // The dp floor holds whatever the share says.
                        assert!(mine.radius() * 2.0 / density + 0.5 >= crate::ui::widgets::MIN_TARGET_DP, "{w}x{h}: slot {slot} is under a finger");
                    }
                }
            }
        });
    }
}
